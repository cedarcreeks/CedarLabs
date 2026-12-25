//! La biblioteca como fichero (T090, DT121): revisarla antes de abrirla, su copia de cada día, y recuperar una copia cuando se
//! daña. Aquí nunca se borra una biblioteca dañada, ni una copia que no sea de las diarias.

use std::path::{Path, PathBuf};
use std::time::Duration;

use cedar_engine::{Error, Result};
use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::{SCHEMA_VERSION, db, huella};

/// Cuántas copias diarias se guardan.
pub const DIARIAS: usize = 5;

/// Una copia de la biblioteca que se puede recuperar: está entera y este motor la lee.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Copy {
    pub path: String,
    /// Cuándo se hizo, en la hora de aquí: `2026-12-24 17:55:03`.
    pub when: String,
    /// `daily` (la de cada día), `kept` (una diaria de antes de un daño: no caduca) o `schema` (la de antes de migrar).
    pub kind: &'static str,
    pub photos: i64,
    pub schema: i64,
}

/// Lo que se le pide a la biblioteca sin abrirla.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Peticion {
    /// Las copias que se pueden recuperar, la última primero.
    Copies,
    /// La copia de hoy, si no está hecha y hay algo que guardar. Devuelve su ruta, o `null`.
    CopyIfDue,
    /// Aparta la biblioteca y pone en su sitio una copia. Devuelve dónde ha quedado la apartada.
    Restore { copy: String },
    /// Aparta la biblioteca, y la próxima vez que se abra será una nueva.
    StartOver,
}

pub fn request(path: &Path, json: &str) -> Result<String> {
    let p: Peticion =
        serde_json::from_str(json).map_err(|e| Error::Library(format!("petición no válida a la biblioteca: {e}")))?;
    let texto = |p: PathBuf| p.to_string_lossy().into_owned();
    let v = match p {
        Peticion::Copies => serde_json::to_value(copies(path)?),
        Peticion::CopyIfDue => serde_json::to_value(copy_if_due(path)?.map(texto)),
        Peticion::Restore { copy } => serde_json::to_value(restore(path, Path::new(&copy))?.map(texto)),
        Peticion::StartOver => serde_json::to_value(start_over(path)?.map(texto)),
    };
    Ok(v.map_err(|e| Error::Internal(e.to_string()))?.to_string())
}

fn dañada(m: impl Into<String>) -> Error {
    Error::LibraryDamaged(m.into())
}

fn io(que: &str, p: &Path) -> impl Fn(std::io::Error) -> Error {
    let texto = format!("{que} «{}»", p.file_name().unwrap_or(p.as_os_str()).to_string_lossy());
    move |e| Error::Library(format!("{texto}: {e}"))
}

/// El auxiliar de SQLite de una biblioteca: `biblioteca.sqlite-wal`.
fn junto(p: &Path, fin: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(fin);
    PathBuf::from(s)
}

/// Abre una biblioteca y la revisa entera **antes de escribir nada en ella**. `true`, si es nueva.
pub(crate) fn abrir(path: &Path) -> Result<(Connection, bool)> {
    let nueva = match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(e) => return Err(io("no se puede leer", path)(e)),
        Ok(m) if !m.is_file() => return Err(dañada("donde debería estar hay otra cosa, y no un fichero")),
        Ok(m) if m.len() == 0 => return Err(dañada("el fichero está vacío")),
        Ok(_) => {
            // Antes que SQLite: con el fichero de sólo lectura crea su auxiliar también de sólo lectura, y con ése ahí no se
            // puede guardar ni después de arreglar el permiso.
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)
                .map_err(io("no se puede escribir en", path))?;
            false
        }
    };
    let conn = Connection::open(path)
        .map_err(|e| Error::Library(format!("no se puede abrir (¿hay permiso para escribir en su carpeta?): {e}")))?;
    conn.busy_timeout(Duration::from_secs(5)).map_err(db)?;
    if nueva {
        return Ok((conn, true));
    }
    // Si algo no va bien, al cerrar no se junta el auxiliar: una dañada se queda byte a byte como estaba.
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true).map_err(db)?;
    let v = revisar(&conn)?;
    if conn.is_readonly("main").map_err(db)? {
        return Err(Error::Library("sólo se puede leer: no hay permiso para escribir en su fichero".into()));
    }
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false).map_err(db)?;
    Ok((conn, v == 0))
}

/// Que es una biblioteca nuestra, de un esquema que se sabe leer, y que está entera. Devuelve su esquema.
fn revisar(c: &Connection) -> Result<i64> {
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(db)?;
    if v > SCHEMA_VERSION {
        return Err(Error::Library(format!(
            "la biblioteca es del esquema {v} y este motor lee hasta el {SCHEMA_VERSION}: no se toca"
        )));
    }
    let tablas: i64 = c
        .query_row("SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| {
            r.get(0)
        })
        .map_err(db)?;
    let suyas: i64 = c
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name IN ('photos', 'frames')",
            [],
            |r| r.get(0),
        )
        .map_err(db)?;
    if (v == 0 && tablas > 0) || (v > 0 && suyas == 0) {
        return Err(dañada("el fichero es de otro programa, o ha perdido sus tablas"));
    }
    let sana: String = c.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0)).map_err(db)?;
    if sana != "ok" {
        return Err(dañada(sana));
    }
    let sueltas: i64 = c.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).map_err(db)?;
    if sueltas > 0 {
        return Err(dañada(format!("{sueltas} filas apuntan a otras que no están")));
    }
    if v >= huella::DESDE {
        huella::preparar(c)?;
        if let Some(que) = huella::mirar(c)? {
            return Err(dañada(format!("{que} ya no es como se guardó")));
        }
    }
    Ok(v)
}

fn ahora() -> Result<String> {
    Connection::open_in_memory()
        .and_then(|c| c.query_row("SELECT strftime('%Y-%m-%d_%H%M%S', 'now', 'localtime')", [], |r| r.get(0)))
        .map_err(db)
}

fn nombre_base(path: &Path) -> &str {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("biblioteca")
}

/// `biblioteca.CLASE.2026-12-24_175503.sqlite`, con un número detrás si ese nombre ya está.
fn libre(path: &Path, clase: &str, cuando: &str) -> PathBuf {
    let base = nombre_base(path);
    (1..)
        .map(|n| if n == 1 { String::new() } else { format!("-{n}") })
        .map(|n| path.with_file_name(format!("{base}.{clase}.{cuando}{n}.sqlite")))
        .find(|d| !d.exists() && !junto(d, "-wal").exists())
        .expect("algún nombre está libre")
}

/// Escribe en `destino` la biblioteca que lee `conn`, con lo que siga en su auxiliar, y la comprueba antes de darle su nombre.
pub(crate) fn copiar(conn: &Connection, destino: &Path) -> Result<()> {
    let parcial = destino.with_extension("parcial");
    let hacer = || -> Result<()> {
        let texto = parcial.to_str().ok_or_else(|| Error::Library("la ruta no es UTF-8".into()))?;
        conn.execute("VACUUM INTO ?1", [texto]).map_err(db)?;
        let suya: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(db)?;
        let v = revisar(&Connection::open_with_flags(&parcial, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(db)?)?;
        if suya != v {
            return Err(Error::Library(format!("la copia no está bien: esquema {v}, y no {suya}")));
        }
        std::fs::File::open(&parcial).and_then(|f| f.sync_all()).map_err(io("no se puede guardar", &parcial))?;
        std::fs::rename(&parcial, destino).map_err(io("no se puede guardar", destino))
    };
    hacer().inspect_err(|_| {
        let _ = std::fs::remove_file(&parcial);
    })
}

/// La copia de antes de migrar.
pub(crate) fn antes_de_migrar(conn: &Connection, path: &Path, v: i64) -> Result<PathBuf> {
    let destino = libre(path, &format!("esquema-{v}"), &ahora()?);
    copiar(conn, &destino)?;
    Ok(destino)
}

/// Los ficheros de copia que hay junto a una biblioteca, sin mirar dentro: clase, cuándo y ruta, la última primero.
fn ficheros(path: &Path) -> Result<Vec<(&'static str, String, PathBuf)>> {
    let carpeta = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut v = vec![];
    for e in std::fs::read_dir(carpeta).map_err(io("no se puede leer", carpeta))? {
        let p = e.map_err(io("no se puede leer", carpeta))?.path();
        let Some(resto) = p
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix(nombre_base(path)))
            .and_then(|n| n.strip_prefix('.'))
            .and_then(|n| n.strip_suffix(".sqlite"))
        else {
            continue;
        };
        let Some((clase, cuando)) = resto.split_once('.') else { continue };
        let clase = match clase {
            "copia" => "daily",
            "guardada" => "kept",
            c if c.strip_prefix("esquema-").is_some_and(|n| n.parse::<i64>().is_ok()) => "schema",
            _ => continue,
        };
        // 2026-12-24_175503, y a veces -2 detrás.
        let b = cuando.as_bytes();
        if b.len() < 17 || b[10] != b'_' || !b.iter().all(|c| c.is_ascii_digit() || *c == b'-' || *c == b'_') {
            continue;
        }
        v.push((clase, cuando.to_string(), p));
    }
    v.sort_by(|a, b| (&b.1, &b.2).cmp(&(&a.1, &a.2)));
    Ok(v)
}

/// Las copias que se pueden recuperar, la última primero. Una que no está entera no se ofrece.
pub fn copies(path: &Path) -> Result<Vec<Copy>> {
    let mirar = |p: &Path| -> Result<(i64, i64)> {
        let c = Connection::open_with_flags(p, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(db)?;
        let v = revisar(&c)?;
        Ok((v, c.query_row("SELECT count(*) FROM photos", [], |r| r.get(0)).map_err(db)?))
    };
    Ok(ficheros(path)?
        .into_iter()
        .filter_map(|(kind, t, p)| {
            let (schema, photos) = mirar(&p).ok()?;
            let when = format!("{} {}:{}:{}", &t[..10], &t[11..13], &t[13..15], &t[15..17]);
            Some(Copy { path: p.to_str()?.to_string(), when, kind, photos, schema })
        })
        .collect())
}

/// La copia de hoy, si no está hecha. De una dañada no sale: la copia se revisa antes de darle su nombre. Una biblioteca sin fotos, o igual que la última copia, no gasta una. Quedan las
/// [`DIARIAS`] últimas.
pub fn copy_if_due(path: &Path) -> Result<Option<PathBuf>> {
    let hoy = ahora()?;
    let diarias = || -> Result<Vec<(String, PathBuf)>> {
        Ok(ficheros(path)?.into_iter().filter(|f| f.0 == "daily").map(|f| (f.1, f.2)).collect())
    };
    let antes = diarias()?;
    if antes.first().is_some_and(|(t, _)| t[..10] == hoy[..10]) {
        return Ok(None);
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(db)?;
    conn.busy_timeout(Duration::from_secs(5)).map_err(db)?;
    let fotos: i64 = conn.query_row("SELECT count(*) FROM photos", [], |r| r.get(0)).map_err(db)?;
    if fotos == 0 {
        return Ok(None);
    }
    let destino = libre(path, "copia", &hoy);
    copiar(&conn, &destino)?;
    if let Some((_, ultima)) = antes.first()
        && iguales(ultima, &destino)?
    {
        std::fs::remove_file(&destino).map_err(io("no se puede quitar", &destino))?;
        return Ok(None);
    }
    for (_, vieja) in diarias()?.into_iter().skip(DIARIAS) {
        std::fs::remove_file(&vieja).map_err(io("no se puede quitar", &vieja))?;
    }
    Ok(Some(destino))
}

fn iguales(a: &Path, b: &Path) -> Result<bool> {
    let largo = |p: &Path| std::fs::metadata(p).map(|m| m.len()).map_err(io("no se puede leer", p));
    if largo(a)? != largo(b)? {
        return Ok(false);
    }
    let leer = |p: &Path| std::fs::read(p).map_err(io("no se puede leer", p));
    Ok(leer(a)? == leer(b)?)
}

/// Deja una copia exacta de la biblioteca y de su auxiliar con otro nombre, y las diarias pasan a no caducar: después de un
/// daño, nada de lo de antes se borra solo. Devuelve dónde ha quedado, o nada si no había biblioteca.
fn apartar(path: &Path) -> Result<Option<PathBuf>> {
    let aparte = libre(path, "apartada", &ahora()?);
    let hay = copiar_aparte(path, &aparte).inspect_err(|_| {
        // Una apartada a medias sólo confundiría: la biblioteca sigue entera en su sitio.
        for fin in ["-wal", ""] {
            let _ = std::fs::remove_file(junto(&aparte, fin));
        }
    })?;
    for (clase, t, p) in ficheros(path)? {
        if clase == "daily" {
            let a = libre(path, "guardada", &t);
            std::fs::rename(&p, &a).map_err(io("no se puede guardar", &p))?;
        }
    }
    Ok(hay.then_some(aparte))
}

fn copiar_aparte(path: &Path, aparte: &Path) -> Result<bool> {
    let mut hay = false;
    for fin in ["-wal", ""] {
        let (de, a) = (junto(path, fin), junto(aparte, fin));
        match std::fs::metadata(&de) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(io("no se puede leer", &de)(e)),
            Ok(m) if !m.is_file() => return Err(Error::Library("no se puede apartar: no es un fichero".into())),
            Ok(_) => {}
        }
        std::fs::copy(&de, &a).map_err(io("no se puede apartar", &de))?;
        std::fs::File::open(&a).and_then(|f| f.sync_all()).map_err(io("no se puede apartar", &de))?;
        if !iguales(&de, &a)? {
            return Err(Error::Library(
                "la biblioteca ha cambiado mientras se apartaba: ¿está abierta en otra parte?".into(),
            ));
        }
        hay = true;
    }
    Ok(hay)
}

/// Quita los auxiliares de la biblioteca que se acaba de apartar. Antes que ella: SQLite aplicaría uno viejo a la nueva.
fn quitar_auxiliares(path: &Path) -> Result<()> {
    for fin in ["-wal", "-shm"] {
        let p = junto(path, fin);
        match std::fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io("no se puede quitar", &p)(e)),
            _ => {}
        }
    }
    Ok(())
}

/// Pone `copia` en el sitio de la biblioteca, que queda apartada con otro nombre. La copia sigue donde estaba.
pub fn restore(path: &Path, copia: &Path) -> Result<Option<PathBuf>> {
    let elegida = copies(path)?
        .into_iter()
        .find(|c| Path::new(&c.path) == copia)
        .ok_or_else(|| Error::Library("esa copia no está, o no está entera".into()))?;
    // Preparada del todo antes de tocar nada.
    let nueva = path.with_extension("recuperada");
    let preparar = || -> Result<()> {
        std::fs::copy(&elegida.path, &nueva).map_err(io("no se puede copiar", copia))?;
        std::fs::File::open(&nueva).and_then(|f| f.sync_all()).map_err(io("no se puede copiar", copia))?;
        if !iguales(Path::new(&elegida.path), &nueva)? {
            return Err(Error::Library("la copia no se ha leído igual dos veces".into()));
        }
        Ok(())
    };
    let hacer = || -> Result<Option<PathBuf>> {
        preparar()?;
        let aparte = apartar(path)?;
        quitar_auxiliares(path)?;
        std::fs::rename(&nueva, path).map_err(io("no se puede poner la copia en", path))?;
        Ok(aparte)
    };
    hacer().inspect_err(|_| {
        let _ = std::fs::remove_file(&nueva);
    })
}

/// Aparta la biblioteca. La próxima vez que se abra será una nueva.
pub fn start_over(path: &Path) -> Result<Option<PathBuf>> {
    let aparte = apartar(path)?;
    if aparte.is_some() {
        quitar_auxiliares(path)?;
        std::fs::remove_file(path).map_err(io("no se puede apartar", path))?;
    }
    Ok(aparte)
}
