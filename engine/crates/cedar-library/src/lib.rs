//! Biblioteca de CedarLabs: SQLite en Rust (DT007).
//!
//! Guarda **referencias** a los originales (ruta, tamaño, huella SHA-256), nunca copias. Desde el esquema 2 (0.2, §26):
//! - `photos`: el escaneo maestro (§26.4), con sus parámetros de adquisición cuando se conocen;
//! - `rolls`: los carretes (§26.2), con sus ajustes compartidos;
//! - `frames`: los fotogramas (§26.3), uno por original, con su carrete y su número;
//! - `versions`: las interpretaciones de cada fotograma (§26.7), cada una con su documento de edición (§26.5);
//! - `recipes`: ajustes reutilizables (§26.6);
//! - `export_recipes` (esquema 4, I13.4): recetas de exportación propias, con los parámetros de Lightcraft (DT038).
//! - `recipes.groups` (esquema 5, I13.4, X7): los grupos de ajustes (los de D3) que lleva una receta de revelado (DT041).
//! - `photos.orientation` (esquema 7, T018): el giro con que la cámara guardó la foto, con el que empieza su revelado.
//! - `recipes.favorite` y `favorite_presets` (esquema 6, I13.4, X9): las favoritas, recetas propias y presets de fábrica
//!   (DT043).
//!
//! Los originales no se abren aquí salvo para comprobar su huella. Las migraciones van por `PRAGMA user_version`, con
//! una copia antes (B5) y cada una en su transacción; una biblioteca de un esquema más nuevo que el de este motor se
//! rechaza en vez de tocarse.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use cedar_develop::metadatos::Orientation;
use cedar_develop::{Develop, Document, Interpretation};
use cedar_engine::pipeline::{ImageInfo, sha256_hex};
use cedar_engine::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// Versión del esquema que escribe este motor.
pub const SCHEMA_VERSION: i64 = 7;

/// Nombre de la versión que se crea al guardar la primera edición de un fotograma (y al migrar las de 0.1).
pub const PRIMERA_VERSION: &str = "Principal";

const MIGRATIONS: &[&str] = &[
    // 0 → 1 (0.1). No se toca nunca: es la que tienen las bibliotecas que ya existen.
    "CREATE TABLE photos (
        id INTEGER PRIMARY KEY,
        path TEXT NOT NULL UNIQUE,
        file_bytes INTEGER NOT NULL,
        sha256 TEXT NOT NULL,
        width INTEGER NOT NULL,
        height INTEGER NOT NULL,
        channels INTEGER NOT NULL,
        bits INTEGER NOT NULL,
        format TEXT NOT NULL,
        color_source TEXT NOT NULL,
        added_at INTEGER NOT NULL
     );
     CREATE TABLE edits (
        photo_id INTEGER PRIMARY KEY REFERENCES photos(id) ON DELETE CASCADE,
        document TEXT NOT NULL,
        engine TEXT NOT NULL,
        updated_at INTEGER NOT NULL
     );",
    // 1 → 2 (0.2): carretes, fotogramas, versiones y recetas. Cada foto de 0.1 pasa a ser un fotograma suelto, y su
    // edición, su versión «Principal».
    "CREATE TABLE rolls (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL CHECK (length(trim(name)) > 0),
        manufacturer TEXT,
        emulsion TEXT,
        iso_nominal INTEGER CHECK (iso_nominal IS NULL OR iso_nominal > 0),
        iso_exposed INTEGER CHECK (iso_exposed IS NULL OR iso_exposed > 0),
        process TEXT,
        shot_date TEXT,
        notes TEXT,
        shared TEXT,
        created_at INTEGER NOT NULL
     );
     CREATE TABLE frames (
        id INTEGER PRIMARY KEY,
        photo_id INTEGER NOT NULL UNIQUE REFERENCES photos(id) ON DELETE CASCADE,
        roll_id INTEGER REFERENCES rolls(id) ON DELETE SET NULL,
        number INTEGER CHECK (number IS NULL OR number >= 0),
        current_version INTEGER,
        notes TEXT,
        UNIQUE (roll_id, number)
     );
     CREATE TABLE versions (
        id INTEGER PRIMARY KEY,
        frame_id INTEGER NOT NULL REFERENCES frames(id) ON DELETE CASCADE,
        name TEXT NOT NULL CHECK (length(trim(name)) > 0),
        document TEXT NOT NULL,
        engine TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        UNIQUE (frame_id, name)
     );
     CREATE TABLE recipes (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE CHECK (length(trim(name)) > 0),
        document TEXT NOT NULL,
        engine TEXT NOT NULL,
        created_at INTEGER NOT NULL
     );
     ALTER TABLE photos ADD COLUMN scanner TEXT;
     ALTER TABLE photos ADD COLUMN resolution_dpi INTEGER;
     ALTER TABLE photos ADD COLUMN scan_mode TEXT;
     ALTER TABLE photos ADD COLUMN scanned_at INTEGER;
     INSERT INTO frames (photo_id) SELECT id FROM photos ORDER BY id;
     INSERT INTO versions (frame_id, name, document, engine, created_at, updated_at)
        SELECT f.id, 'Principal', e.document, e.engine, e.updated_at, e.updated_at
        FROM edits e JOIN frames f ON f.photo_id = e.photo_id;
     UPDATE frames SET current_version = (SELECT v.id FROM versions v WHERE v.frame_id = frames.id);
     DROP TABLE edits;",
    // 2 → 3 (0.2, I10, DT023): lo compartido del carrete es su interpretación, y cada versión dice si la sigue. Antes de
    // este paso, `comprobar_compartidos` se niega a migrar lo que no tiene interpretación (no se pierde en silencio).
    "ALTER TABLE versions ADD COLUMN follows_roll INTEGER NOT NULL DEFAULT 0 CHECK (follows_roll IN (0, 1));
     UPDATE rolls SET shared = json_extract(shared, '$.interpretation') WHERE shared IS NOT NULL;",
    // 3 → 4 (0.2, I13.4, DT038): las recetas de exportación propias; las de fábrica no se guardan (son del motor).
    "CREATE TABLE export_recipes (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE CHECK (length(trim(name)) > 0),
        params TEXT NOT NULL,
        created_at INTEGER NOT NULL
     );",
    // 4 → 5 (0.2, I13.4, X7, DT041): una receta de revelado de 0.2 lleva sus grupos (los de D3) y se aplica pegándolos;
    // las de antes quedan sin grupos (`NULL`): son el documento entero, como en 0.1.
    "ALTER TABLE recipes ADD COLUMN groups TEXT;",
    // 5 → 6 (0.2, I13.4, X9, DT043): las favoritas. Una receta propia lo lleva en su fila; un preset de fábrica (que es del
    // motor, no de la biblioteca) por su id de Lightcraft.
    "ALTER TABLE recipes ADD COLUMN favorite INTEGER NOT NULL DEFAULT 0 CHECK (favorite IN (0, 1));
     CREATE TABLE favorite_presets (preset_id TEXT PRIMARY KEY);",
    // 6 → 7 (0.2, T018, DT081): el giro con que la cámara guardó la foto (la orientación del EXIF, 1–8). Vacío es que no
    // se ha mirado: se mira al pedir el primer documento de la foto.
    "ALTER TABLE photos ADD COLUMN orientation INTEGER CHECK (orientation IS NULL OR orientation BETWEEN 1 AND 8);",
];

/// Lo compartido de un carrete antes del esquema 3 era un documento entero; desde el 3 es su interpretación. Un documento
/// del proceso 1 no tiene interpretación: migrarlo la perdería, así que la biblioteca no se abre y lo dice.
fn comprobar_compartidos(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    let malos: Vec<i64> = tx
        .prepare("SELECT id FROM rolls WHERE shared IS NOT NULL AND json_extract(shared, '$.schema') IS NOT 2")
        .map_err(db)?
        .query_map([], |r| r.get(0))
        .map_err(db)?
        .collect::<rusqlite::Result<_>>()
        .map_err(db)?;
    if !malos.is_empty() {
        return Err(Error::Library(format!(
            "los carretes {malos:?} comparten un documento del proceso 1, que no tiene interpretación: \
             esta versión no migra la biblioteca para no perderlo (se queda en el esquema 2, sin cambios)"
        )));
    }
    Ok(())
}

/// El escaneo maestro: el fichero original y lo que se sabe de su adquisición (§26.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Photo {
    pub id: i64,
    pub path: String,
    pub file_bytes: u64,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    pub channels: u8,
    pub bits: u8,
    pub format: String,
    pub color_source: String,
    pub added_at: i64,
    pub scanner: Option<String>,
    pub resolution_dpi: Option<u32>,
    pub scan_mode: Option<String>,
    pub scanned_at: Option<i64>,
}

/// Cómo se escaneó un original (§26.4, B2): con qué unidad del escáner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanMode {
    /// La cama, con luz reflejada (copias, documentos).
    Flatbed,
    /// La unidad de transparencias, para positivos (diapositivas).
    PositiveTransparency,
    /// La unidad de transparencias, para negativos.
    NegativeTransparency,
}

impl ScanMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ScanMode::Flatbed => "flatbed",
            ScanMode::PositiveTransparency => "positive_transparency",
            ScanMode::NegativeTransparency => "negative_transparency",
        }
    }
}

/// Lo que se sabe de un escaneo hecho desde la app (§26.4): el escáner (su nombre), la resolución, la unidad y cuándo. La
/// profundidad y el archivo maestro son los del original (`bits`, `path`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScanRecord {
    pub scanner: String,
    pub resolution_dpi: u32,
    pub mode: ScanMode,
    /// Segundos desde 1970 (UTC).
    pub scanned_at: i64,
}

/// Un fotograma (§26.3): un original, su carrete y su número si los tiene, y sus versiones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Frame {
    pub id: i64,
    pub roll_id: Option<i64>,
    pub number: Option<i64>,
    pub current_version: Option<i64>,
    pub versions: u32,
    pub notes: Option<String>,
    pub photo: Photo,
}

/// Un carrete (§26.2). Su interpretación compartida se lee y escribe aparte (`roll_shared`, DT023).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Roll {
    pub id: i64,
    #[serde(flatten)]
    pub fields: RollFields,
    pub created_at: i64,
    pub frames: u32,
}

/// Los datos de un carrete que escribe el fotógrafo. Sólo el nombre es obligatorio.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RollFields {
    pub name: String,
    #[serde(default)]
    pub manufacturer: Option<String>,
    #[serde(default)]
    pub emulsion: Option<String>,
    #[serde(default)]
    pub iso_nominal: Option<u32>,
    #[serde(default)]
    pub iso_exposed: Option<u32>,
    #[serde(default)]
    pub process: Option<String>,
    /// Fecha libre tal como la escribe el fotógrafo («2026-05», «verano de 2024»): no se inventa precisión.
    #[serde(default)]
    pub shot_date: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

/// Una versión (interpretación) de un fotograma, sin su documento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Version {
    pub id: i64,
    pub frame_id: i64,
    pub name: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub current: bool,
    /// Si la versión sigue la interpretación compartida de su carrete (A4, DT023): cuando cambia la del carrete, cambia
    /// la suya. Si no, es una excepción y conserva la propia.
    pub follows_roll: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Recipe {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    /// Los ids de Lightcraft de sus grupos de ajustes, en el orden de D3 (I13.4, X7, DT041); `None` en una receta de
    /// documento entero (las de 0.1 y las de antes del esquema 5).
    pub groups: Option<Vec<String>>,
    /// Si está entre las favoritas, que salen primero (I13.4, X9, DT043).
    pub favorite: bool,
}

/// Una receta de exportación propia (I13.4, X4, DT038): sus parámetros con los nombres de Lightcraft, tal como los escribe
/// `ExportSettings::to_params` (todo explícito).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExportRecipe {
    pub id: i64,
    pub name: String,
    pub params: serde_json::Value,
    pub created_at: i64,
}

/// Una receta de exportación de fábrica, para la frontera: su nombre, el de Lightcraft y sus parámetros.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BuiltinExportRecipe {
    pub name: String,
    pub lightcraft: String,
    pub params: serde_json::Value,
}

/// Estado de un original frente a lo que se guardó al añadirlo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Integrity {
    Unchanged,
    Modified,
    Missing,
}

pub struct Library {
    conn: Mutex<Connection>,
}

fn db(e: rusqlite::Error) -> Error {
    Error::Library(e.to_string())
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// El documento con otra interpretación y el mismo revelado. Uno del proceso 1 no tiene interpretación: error.
fn con_interpretacion(d: &Document, i: &Interpretation, version: i64) -> Result<Document> {
    match d {
        Document::V2(dev) => Ok(Document::from(dev.with_interpretation(i.clone())?)),
        Document::V1(_) => Err(Error::Library(format!(
            "la versión {version} es del proceso 1 (esquema 1): no tiene interpretación que compartir con el carrete"
        ))),
    }
}

/// La interpretación de un documento, si la tiene (sólo el esquema 2).
fn interpretacion(d: &Document) -> Option<&Interpretation> {
    match d {
        Document::V2(dev) => Some(&dev.interpretation),
        Document::V1(_) => None,
    }
}

/// Un texto opcional vacío o de sólo espacios se guarda como «no consta», no como cadena vacía.
fn limpio(s: &Option<String>) -> Option<String> {
    s.as_ref().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

fn nombre(s: &str, que: &str) -> Result<String> {
    let t = s.trim();
    if t.is_empty() {
        return Err(Error::Library(format!("{que} necesita un nombre")));
    }
    Ok(t.to_string())
}

/// Guarda la biblioteca como está, junto a ella, antes de migrarla: `biblioteca.esquema-5.2026-12-22_031500.sqlite`. La
/// escribe SQLite (`VACUUM INTO`), que incluye lo que siga en el WAL; se comprueba antes de darle su nombre y nunca pisa otra.
fn copiar_antes_de_migrar(conn: &Connection, path: &Path, v: i64) -> Result<PathBuf> {
    let cuando: String =
        conn.query_row("SELECT strftime('%Y-%m-%d_%H%M%S', 'now', 'localtime')", [], |r| r.get(0)).map_err(db)?;
    let base = path.file_stem().and_then(|s| s.to_str()).unwrap_or("biblioteca");
    let destino = (1..)
        .map(|n| if n == 1 { String::new() } else { format!("-{n}") })
        .map(|n| path.with_file_name(format!("{base}.esquema-{v}.{cuando}{n}.sqlite")))
        .find(|d| !d.exists())
        .expect("algún nombre está libre");
    let parcial = destino.with_extension("parcial");
    let hacer = || -> Result<()> {
        let texto = parcial.to_str().ok_or_else(|| Error::Library("la ruta no es UTF-8".into()))?;
        conn.execute("VACUUM INTO ?1", [texto]).map_err(db)?;
        {
            let c = Connection::open(&parcial).map_err(db)?;
            let sana: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(db)?;
            let suya: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(db)?;
            if sana != "ok" || suya != v {
                return Err(Error::Library(format!("la copia no está bien: {sana}, esquema {suya}")));
            }
        }
        let io = |e: std::io::Error| Error::Library(e.to_string());
        std::fs::File::open(&parcial).and_then(|f| f.sync_all()).map_err(io)?;
        std::fs::rename(&parcial, &destino).map_err(io)
    };
    hacer().inspect_err(|_| {
        let _ = std::fs::remove_file(&parcial);
    })?;
    Ok(destino)
}

impl Library {
    pub fn open(path: &Path) -> Result<Library> {
        Self::init(Connection::open(path).map_err(db)?, Some(path))
    }

    pub fn open_in_memory() -> Result<Library> {
        Self::init(Connection::open_in_memory().map_err(db)?, None)
    }

    fn init(mut conn: Connection, path: Option<&Path>) -> Result<Library> {
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;").map_err(db)?;
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(db)?;
        if v > SCHEMA_VERSION {
            return Err(Error::Library(format!(
                "la biblioteca es del esquema {v} y este motor lee hasta el {SCHEMA_VERSION}: no se toca"
            )));
        }
        // Una biblioteca con algo dentro que hay que migrar: antes, su copia (B5). Sin copia no se migra.
        if let Some(p) = path.filter(|_| 0 < v && v < SCHEMA_VERSION) {
            copiar_antes_de_migrar(&conn, p, v).map_err(|e| {
                Error::Library(format!("no se migra la biblioteca: su copia de antes no se pudo guardar: {e}"))
            })?;
        }
        for (i, m) in MIGRATIONS.iter().enumerate().skip(v as usize) {
            let tx = conn.transaction().map_err(db)?;
            if i == 2 {
                comprobar_compartidos(&tx)?;
            }
            tx.execute_batch(m).map_err(db)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64).map_err(db)?;
            tx.commit().map_err(db)?;
        }
        Ok(Library { conn: Mutex::new(conn) })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().expect("conexión de la biblioteca")
    }

    pub fn schema_version(&self) -> Result<i64> {
        self.conn().query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(db)
    }

    // ── Originales y fotogramas ──────────────────────────────────────────────────────────────────────────────────

    /// Importa un original (ya leído, con su huella) como fotograma, en un carrete o suelto. En un carrete recibe el
    /// número siguiente al mayor que haya. Si la ruta ya estaba, devuelve su fotograma sin moverlo.
    pub fn import(&self, info: &ImageInfo, roll: Option<i64>) -> Result<Frame> {
        let path =
            info.path.as_deref().ok_or_else(|| Error::Library("una foto sin ruta no se puede guardar".into()))?;
        if let Some(f) = self.frame_by_path(path)? {
            return Ok(f);
        }
        if let Some(r) = roll {
            self.roll(r)?;
        }
        {
            let mut conn = self.conn();
            let tx = conn.transaction().map_err(db)?;
            tx.execute(
                "INSERT INTO photos (path, file_bytes, sha256, width, height, channels, bits, format, color_source, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    path,
                    info.file_bytes as i64,
                    info.sha256,
                    info.width,
                    info.height,
                    info.channels,
                    info.bits,
                    info.format,
                    info.color_source,
                    now()
                ],
            )
            .map_err(db)?;
            let photo = tx.last_insert_rowid();
            let number: Option<i64> = match roll {
                Some(r) => Some(
                    tx.query_row("SELECT coalesce(max(number), 0) + 1 FROM frames WHERE roll_id = ?1", [r], |x| {
                        x.get(0)
                    })
                    .map_err(db)?,
                ),
                None => None,
            };
            tx.execute(
                "INSERT INTO frames (photo_id, roll_id, number) VALUES (?1, ?2, ?3)",
                params![photo, roll, number],
            )
            .map_err(db)?;
            tx.commit().map_err(db)?;
        }
        self.frame_by_path(path)?.ok_or_else(|| Error::Library("el fotograma no quedó guardado".into()))
    }

    const SELECT: &'static str = "SELECT f.id, f.roll_id, f.number, f.current_version,
        (SELECT count(*) FROM versions v WHERE v.frame_id = f.id), f.notes,
        p.id, p.path, p.file_bytes, p.sha256, p.width, p.height, p.channels, p.bits, p.format, p.color_source,
        p.added_at, p.scanner, p.resolution_dpi, p.scan_mode, p.scanned_at
        FROM frames f JOIN photos p ON p.id = f.photo_id";

    fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Frame> {
        Ok(Frame {
            id: r.get(0)?,
            roll_id: r.get(1)?,
            number: r.get(2)?,
            current_version: r.get(3)?,
            versions: r.get(4)?,
            notes: r.get(5)?,
            photo: Photo {
                id: r.get(6)?,
                path: r.get(7)?,
                file_bytes: r.get::<_, i64>(8)? as u64,
                sha256: r.get(9)?,
                width: r.get(10)?,
                height: r.get(11)?,
                channels: r.get(12)?,
                bits: r.get(13)?,
                format: r.get(14)?,
                color_source: r.get(15)?,
                added_at: r.get(16)?,
                scanner: r.get(17)?,
                resolution_dpi: r.get(18)?,
                scan_mode: r.get(19)?,
                scanned_at: r.get(20)?,
            },
        })
    }

    fn frame_by_path(&self, path: &str) -> Result<Option<Frame>> {
        let sql = format!("{} WHERE p.path = ?1", Self::SELECT);
        self.conn().query_row(&sql, [path], Self::row).optional().map_err(db)
    }

    pub fn frame(&self, id: i64) -> Result<Frame> {
        let sql = format!("{} WHERE f.id = ?1", Self::SELECT);
        self.conn()
            .query_row(&sql, [id], Self::row)
            .optional()
            .map_err(db)?
            .ok_or_else(|| Error::Library(format!("no hay fotograma {id}")))
    }

    /// Los fotogramas: todos (`None`), los de un carrete (`Some(Some(id))`) o los sueltos (`Some(None)`). En un carrete,
    /// por número; si no, en el orden en que se importaron.
    pub fn frames(&self, roll: Option<Option<i64>>) -> Result<Vec<Frame>> {
        let (filtro, orden) = match roll {
            None => ("", "f.id"),
            Some(None) => (" WHERE f.roll_id IS NULL", "f.id"),
            Some(Some(_)) => (" WHERE f.roll_id = ?1", "f.number, f.id"),
        };
        let sql = format!("{}{filtro} ORDER BY {orden}", Self::SELECT);
        let conn = self.conn();
        let mut st = conn.prepare(&sql).map_err(db)?;
        let rows = match roll {
            Some(Some(r)) => st.query_map([r], Self::row),
            _ => st.query_map([], Self::row),
        }
        .map_err(db)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db)
    }

    /// Pone un fotograma en un carrete (o lo saca, con `None`) y con un número. Sin número dentro de un carrete, toma el
    /// siguiente libre. Dos fotogramas no comparten número en un carrete.
    /// Mueve un fotograma a un carrete (o lo deja suelto) con su número. Si cambia de carrete, sus versiones dejan de seguir
    /// al anterior y conservan la interpretación que tenían (DT023).
    pub fn place_frame(&self, id: i64, roll: Option<i64>, number: Option<i64>) -> Result<Frame> {
        let antes = self.frame(id)?.roll_id;
        if let Some(r) = roll {
            self.roll(r)?;
        }
        if number.is_some_and(|n| n < 0) {
            return Err(Error::Library("un número de fotograma no puede ser negativo".into()));
        }
        let number = match (roll, number) {
            (Some(r), None) => Some(
                self.conn()
                    .query_row(
                        "SELECT coalesce(max(number), 0) + 1 FROM frames WHERE roll_id = ?1 AND id != ?2",
                        params![r, id],
                        |x| x.get(0),
                    )
                    .map_err(db)?,
            ),
            (_, n) => n,
        };
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db)?;
        tx.execute("UPDATE frames SET roll_id = ?1, number = ?2 WHERE id = ?3", params![roll, number, id]).map_err(
            |e| match e {
                rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
                    Error::Library(format!("el carrete ya tiene un fotograma {}", number.unwrap_or_default()))
                }
                e => db(e),
            },
        )?;
        if antes != roll {
            tx.execute("UPDATE versions SET follows_roll = 0 WHERE frame_id = ?1", [id]).map_err(db)?;
        }
        tx.commit().map_err(db)?;
        drop(conn);
        self.frame(id)
    }

    pub fn set_frame_notes(&self, id: i64, notes: &Option<String>) -> Result<Frame> {
        self.frame(id)?;
        self.conn().execute("UPDATE frames SET notes = ?1 WHERE id = ?2", params![limpio(notes), id]).map_err(db)?;
        self.frame(id)
    }

    /// Apunta cómo se escaneó el original de un fotograma (B2, §26.4). Describe su archivo maestro, así que no se
    /// reescribe: con los mismos datos no cambia nada, y con otros es un error.
    pub fn record_scan(&self, id: i64, s: &ScanRecord) -> Result<Frame> {
        let scanner = s.scanner.trim();
        if scanner.is_empty() || scanner.chars().count() > 200 {
            return Err(Error::Library("el nombre del escáner está vacío o pasa de 200 caracteres".into()));
        }
        if !(1..=100_000).contains(&s.resolution_dpi) {
            return Err(Error::Library(format!("una resolución de {} ppp no tiene sentido", s.resolution_dpi)));
        }
        if s.scanned_at <= 0 {
            return Err(Error::Library("la fecha del escaneo no es válida".into()));
        }
        let f = self.frame(id)?;
        let p = &f.photo;
        let nuevo = (Some(scanner), Some(s.resolution_dpi), Some(s.mode.as_str()), Some(s.scanned_at));
        match (p.scanner.as_deref(), p.resolution_dpi, p.scan_mode.as_deref(), p.scanned_at) {
            (None, None, None, None) => {}
            ya if ya == nuevo => return Ok(f),
            _ => return Err(Error::Library("el original ya tiene apuntado otro escaneo".into())),
        }
        self.conn()
            .execute(
                "UPDATE photos SET scanner = ?1, resolution_dpi = ?2, scan_mode = ?3, scanned_at = ?4 WHERE id = ?5",
                params![scanner, s.resolution_dpi, s.mode.as_str(), s.scanned_at, p.id],
            )
            .map_err(db)?;
        self.frame(id)
    }

    /// Compara el original de un fotograma con su huella guardada.
    pub fn verify(&self, frame: i64) -> Result<Integrity> {
        let p = self.frame(frame)?.photo;
        match std::fs::read(&p.path) {
            Ok(b) if b.len() as u64 == p.file_bytes && sha256_hex(&b) == p.sha256 => Ok(Integrity::Unchanged),
            Ok(_) => Ok(Integrity::Modified),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Integrity::Missing),
            Err(e) => Err(Error::Io(format!("{}: {e}", p.path))),
        }
    }

    /// Quita el fotograma de la biblioteca, con sus versiones. El fichero no se toca.
    pub fn remove_frame(&self, id: i64) -> Result<()> {
        let photo = self.frame(id)?.photo.id;
        self.conn().execute("DELETE FROM photos WHERE id = ?1", [photo]).map_err(db)?;
        Ok(())
    }

    // ── Carretes ─────────────────────────────────────────────────────────────────────────────────────────────────

    fn validar_carrete(f: &RollFields) -> Result<RollFields> {
        if f.iso_nominal == Some(0) || f.iso_exposed == Some(0) {
            return Err(Error::Library("un ISO de 0 no existe; si no consta, se deja vacío".into()));
        }
        Ok(RollFields {
            name: nombre(&f.name, "un carrete")?,
            manufacturer: limpio(&f.manufacturer),
            emulsion: limpio(&f.emulsion),
            iso_nominal: f.iso_nominal,
            iso_exposed: f.iso_exposed,
            process: limpio(&f.process),
            shot_date: limpio(&f.shot_date),
            notes: limpio(&f.notes),
        })
    }

    pub fn create_roll(&self, fields: &RollFields) -> Result<Roll> {
        let f = Self::validar_carrete(fields)?;
        let id = {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO rolls (name, manufacturer, emulsion, iso_nominal, iso_exposed, process, shot_date, notes,
                 created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    f.name,
                    f.manufacturer,
                    f.emulsion,
                    f.iso_nominal,
                    f.iso_exposed,
                    f.process,
                    f.shot_date,
                    f.notes,
                    now()
                ],
            )
            .map_err(db)?;
            conn.last_insert_rowid()
        };
        self.roll(id)
    }

    pub fn update_roll(&self, id: i64, fields: &RollFields) -> Result<Roll> {
        let f = Self::validar_carrete(fields)?;
        self.roll(id)?;
        self.conn()
            .execute(
                "UPDATE rolls SET name = ?1, manufacturer = ?2, emulsion = ?3, iso_nominal = ?4, iso_exposed = ?5,
                 process = ?6, shot_date = ?7, notes = ?8 WHERE id = ?9",
                params![
                    f.name,
                    f.manufacturer,
                    f.emulsion,
                    f.iso_nominal,
                    f.iso_exposed,
                    f.process,
                    f.shot_date,
                    f.notes,
                    id
                ],
            )
            .map_err(db)?;
        self.roll(id)
    }

    const SELECT_ROLL: &'static str = "SELECT r.id, r.name, r.manufacturer, r.emulsion, r.iso_nominal, r.iso_exposed,
        r.process, r.shot_date, r.notes, r.created_at, (SELECT count(*) FROM frames f WHERE f.roll_id = r.id) FROM rolls r";

    fn row_roll(r: &rusqlite::Row<'_>) -> rusqlite::Result<Roll> {
        Ok(Roll {
            id: r.get(0)?,
            fields: RollFields {
                name: r.get(1)?,
                manufacturer: r.get(2)?,
                emulsion: r.get(3)?,
                iso_nominal: r.get(4)?,
                iso_exposed: r.get(5)?,
                process: r.get(6)?,
                shot_date: r.get(7)?,
                notes: r.get(8)?,
            },
            created_at: r.get(9)?,
            frames: r.get(10)?,
        })
    }

    pub fn roll(&self, id: i64) -> Result<Roll> {
        let sql = format!("{} WHERE r.id = ?1", Self::SELECT_ROLL);
        self.conn()
            .query_row(&sql, [id], Self::row_roll)
            .optional()
            .map_err(db)?
            .ok_or_else(|| Error::Library(format!("no hay carrete {id}")))
    }

    /// Los carretes, del más reciente al más antiguo.
    pub fn rolls(&self) -> Result<Vec<Roll>> {
        let sql = format!("{} ORDER BY r.id DESC", Self::SELECT_ROLL);
        let conn = self.conn();
        let mut st = conn.prepare(&sql).map_err(db)?;
        let rows = st.query_map([], Self::row_roll).map_err(db)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db)
    }

    /// Borra el carrete. Sus fotogramas quedan sueltos (sin número), con sus versiones: no se pierde trabajo.
    pub fn remove_roll(&self, id: i64) -> Result<()> {
        self.roll(id)?;
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db)?;
        tx.execute(
            "UPDATE versions SET follows_roll = 0 WHERE frame_id IN (SELECT id FROM frames WHERE roll_id = ?1)",
            [id],
        )
        .map_err(db)?;
        tx.execute("UPDATE frames SET roll_id = NULL, number = NULL WHERE roll_id = ?1", [id]).map_err(db)?;
        tx.execute("DELETE FROM rolls WHERE id = ?1", [id]).map_err(db)?;
        tx.commit().map_err(db)
    }

    /// La interpretación compartida del carrete (material, conversión del negativo y su medida), si la tiene (A4, DT023).
    pub fn roll_shared(&self, id: i64) -> Result<Option<Interpretation>> {
        self.roll(id)?;
        let s: Option<String> =
            self.conn().query_row("SELECT shared FROM rolls WHERE id = ?1", [id], |r| r.get(0)).map_err(db)?;
        s.map(|j| {
            let i: Interpretation = serde_json::from_str(&j)
                .map_err(|e| Error::Library(format!("interpretación del carrete {id}: {e}")))?;
            i.validate()?;
            Ok(i)
        })
        .transpose()
    }

    /// Cambia la interpretación compartida del carrete y, en la misma transacción, la de cada versión que la sigue; el
    /// revelado de cada una no cambia. Con `None`, el carrete deja de compartir y las que la seguían pasan a excepción con
    /// la que tenían, así que nada cambia a la vista. Devuelve cuántas versiones cambiaron.
    pub fn set_roll_shared(&self, id: i64, interp: Option<&Interpretation>) -> Result<u32> {
        self.roll(id)?;
        if let Some(i) = interp {
            i.validate()?;
        }
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db)?;
        let json = interp.map(|i| serde_json::to_string(i).map_err(|e| Error::Internal(e.to_string()))).transpose()?;
        tx.execute("UPDATE rolls SET shared = ?1 WHERE id = ?2", params![json, id]).map_err(db)?;
        let seguidoras: Vec<(i64, String)> = tx
            .prepare(
                "SELECT v.id, v.document FROM versions v JOIN frames f ON f.id = v.frame_id
                 WHERE f.roll_id = ?1 AND v.follows_roll = 1",
            )
            .map_err(db)?
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(db)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db)?;
        match interp {
            None => {
                tx.execute(
                    "UPDATE versions SET follows_roll = 0 WHERE frame_id IN (SELECT id FROM frames WHERE roll_id = ?1)",
                    [id],
                )
                .map_err(db)?;
            }
            Some(i) => {
                let t = now();
                for (v, j) in &seguidoras {
                    let d = con_interpretacion(&Document::from_json(j)?, i, *v)?;
                    tx.execute(
                        "UPDATE versions SET document = ?1, engine = ?2, updated_at = ?3 WHERE id = ?4",
                        params![d.to_json(), cedar_develop::engine_id(&d), t, v],
                    )
                    .map_err(db)?;
                }
            }
        }
        tx.commit().map_err(db)?;
        Ok(seguidoras.len() as u32)
    }

    /// El documento con el que empieza un fotograma sin versiones: el revelado neutro con la interpretación de su carrete
    /// si la comparte (y entonces su primera versión la seguirá), o el neutro digital; y, en los dos casos, con el giro con
    /// que la cámara guardó la foto (T018): empieza derecha.
    pub fn initial_document(&self, frame: i64) -> Result<Document> {
        let mut d = Develop::neutral();
        d.develop.orientation = self.giro_de(frame)?;
        Ok(match self.compartida_de(frame)? {
            Some((_, i)) => Document::from(d.with_interpretation(i)?),
            None => Document::from(d),
        })
    }

    /// El giro de la foto del fotograma, el del EXIF de su original. Se mira una vez y se apunta; si el original no se puede
    /// leer, ninguno, y no se apunta: cuando vuelva, se mira.
    fn giro_de(&self, frame: i64) -> Result<Orientation> {
        let foto = "(SELECT photo_id FROM frames WHERE id = ?1)";
        let (path, visto): (String, Option<u16>) = self
            .conn()
            .query_row(&format!("SELECT path, orientation FROM photos WHERE id = {foto}"), [frame], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .map_err(db)?
            .ok_or_else(|| Error::Library(format!("no hay fotograma {frame}")))?;
        if let Some(v) = visto {
            return Ok(Orientation::from_exif(v));
        }
        let Ok(bytes) = std::fs::read(&path) else { return Ok(Orientation::Normal) };
        let giro = cedar_develop::metadatos::giro(&bytes);
        self.conn()
            .execute(&format!("UPDATE photos SET orientation = ?2 WHERE id = {foto}"), params![frame, giro.to_exif()])
            .map_err(db)?;
        Ok(giro)
    }

    /// Hace que una versión siga la interpretación de su carrete (su documento la toma ya) o que sea una excepción (conserva
    /// la que tiene). Seguirla exige un carrete que comparta interpretación y un documento de revelado (esquema 2).
    pub fn follow_roll(&self, version: i64, follows: bool) -> Result<Version> {
        let v = self.version(version)?;
        if !follows {
            self.conn().execute("UPDATE versions SET follows_roll = 0 WHERE id = ?1", [version]).map_err(db)?;
            return self.version(version);
        }
        let Some((_, i)) = self.compartida_de(v.frame_id)? else {
            return Err(Error::Library(format!(
                "«{}» no puede seguir a su carrete: el fotograma no está en un carrete que comparta interpretación",
                v.name
            )));
        };
        let d = con_interpretacion(&self.load_version(version)?, &i, version)?;
        self.conn()
            .execute(
                "UPDATE versions SET document = ?1, engine = ?2, updated_at = ?3, follows_roll = 1 WHERE id = ?4",
                params![d.to_json(), cedar_develop::engine_id(&d), now(), version],
            )
            .map_err(db)?;
        self.version(version)
    }

    /// El carrete del fotograma y su interpretación compartida, si el fotograma está en uno que la tiene.
    fn compartida_de(&self, frame: i64) -> Result<Option<(i64, Interpretation)>> {
        match self.frame(frame)?.roll_id {
            Some(r) => Ok(self.roll_shared(r)?.map(|i| (r, i))),
            None => Ok(None),
        }
    }

    // ── Versiones ────────────────────────────────────────────────────────────────────────────────────────────────

    const SELECT_VERSION: &'static str = "SELECT v.id, v.frame_id, v.name, v.created_at, v.updated_at,
        coalesce(f.current_version = v.id, 0), v.follows_roll FROM versions v JOIN frames f ON f.id = v.frame_id";

    fn row_version(r: &rusqlite::Row<'_>) -> rusqlite::Result<Version> {
        Ok(Version {
            id: r.get(0)?,
            frame_id: r.get(1)?,
            name: r.get(2)?,
            created_at: r.get(3)?,
            updated_at: r.get(4)?,
            current: r.get(5)?,
            follows_roll: r.get(6)?,
        })
    }

    pub fn version(&self, id: i64) -> Result<Version> {
        let sql = format!("{} WHERE v.id = ?1", Self::SELECT_VERSION);
        self.conn()
            .query_row(&sql, [id], Self::row_version)
            .optional()
            .map_err(db)?
            .ok_or_else(|| Error::Library(format!("no hay versión {id}")))
    }

    /// Las versiones de un fotograma, en el orden en que se crearon.
    pub fn versions(&self, frame: i64) -> Result<Vec<Version>> {
        self.frame(frame)?;
        let sql = format!("{} WHERE v.frame_id = ?1 ORDER BY v.id", Self::SELECT_VERSION);
        let conn = self.conn();
        let mut st = conn.prepare(&sql).map_err(db)?;
        let rows = st.query_map([frame], Self::row_version).map_err(db)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db)
    }

    /// Crea una versión con su documento y la hace la actual del fotograma. Si el fotograma está en un carrete que comparte
    /// interpretación y el documento tiene esa misma, la versión la sigue; si tiene otra, nace como excepción (DT023).
    pub fn create_version(&self, frame: i64, name: &str, doc: &Document) -> Result<Version> {
        doc.validate()?;
        let sigue = self.compartida_de(frame)?.is_some_and(|(_, i)| interpretacion(doc) == Some(&i));
        let name = nombre(name, "una versión")?;
        let id = {
            let mut conn = self.conn();
            let tx = conn.transaction().map_err(db)?;
            let t = now();
            tx.execute(
                "INSERT INTO versions (frame_id, name, document, engine, created_at, updated_at, follows_roll)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6)",
                params![frame, name, doc.to_json(), cedar_develop::engine_id(doc), t, sigue],
            )
            .map_err(|e| match e {
                rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
                    Error::Library(format!("el fotograma ya tiene una versión «{name}»"))
                }
                e => db(e),
            })?;
            let id = tx.last_insert_rowid();
            tx.execute("UPDATE frames SET current_version = ?1 WHERE id = ?2", params![id, frame]).map_err(db)?;
            tx.commit().map_err(db)?;
            id
        };
        self.version(id)
    }

    pub fn load_version(&self, id: i64) -> Result<Document> {
        self.version(id)?;
        let j: String =
            self.conn().query_row("SELECT document FROM versions WHERE id = ?1", [id], |r| r.get(0)).map_err(db)?;
        Document::from_json(&j)
    }

    /// Guarda el documento de una versión. Si sigue al carrete, su interpretación ha de ser la del carrete: cambiarla sólo
    /// aquí se hace convirtiéndola antes en excepción (`follow_roll`), y para todo el carrete, con `set_roll_shared`. Si no,
    /// el cambio se perdería al cambiar el carrete, sin que nadie lo viera (DT023).
    pub fn save_version(&self, id: i64, doc: &Document) -> Result<()> {
        doc.validate()?;
        let v = self.version(id)?;
        if v.follows_roll {
            let compartida = self.compartida_de(v.frame_id)?.map(|(_, i)| i);
            if compartida.is_none() || interpretacion(doc) != compartida.as_ref() {
                return Err(Error::Library(format!(
                    "«{}» sigue la interpretación de su carrete: para cambiarla sólo en este fotograma, hazla excepción; \
                     para todo el carrete, cambia la del carrete",
                    v.name
                )));
            }
        }
        self.conn()
            .execute(
                "UPDATE versions SET document = ?1, engine = ?2, updated_at = ?3 WHERE id = ?4",
                params![doc.to_json(), cedar_develop::engine_id(doc), now(), id],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn rename_version(&self, id: i64, name: &str) -> Result<Version> {
        let v = self.version(id)?;
        let name = nombre(name, "una versión")?;
        self.conn().execute("UPDATE versions SET name = ?1 WHERE id = ?2", params![name, id]).map_err(|e| match e {
            rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
                Error::Library(format!("el fotograma {} ya tiene una versión «{name}»", v.frame_id))
            }
            e => db(e),
        })?;
        self.version(id)
    }

    pub fn set_current_version(&self, id: i64) -> Result<Frame> {
        let v = self.version(id)?;
        self.conn()
            .execute("UPDATE frames SET current_version = ?1 WHERE id = ?2", params![id, v.frame_id])
            .map_err(db)?;
        self.frame(v.frame_id)
    }

    /// Borra una versión que no es la actual: la actual se cambia antes, a propósito (borrar lo que se está viendo no
    /// tiene un deshacer evidente).
    pub fn remove_version(&self, id: i64) -> Result<()> {
        let v = self.version(id)?;
        if v.current {
            return Err(Error::Library(format!("«{}» es la versión actual: elige otra antes de borrarla", v.name)));
        }
        self.conn().execute("DELETE FROM versions WHERE id = ?1", [id]).map_err(db)?;
        Ok(())
    }

    /// El documento de la versión actual del fotograma, o `None` si aún no tiene ninguna. Un documento guardado que este
    /// motor no sabe leer es un error, no un «sin edición»: perderlo en silencio sería perder trabajo del fotógrafo.
    pub fn load_edit(&self, frame: i64) -> Result<Option<Document>> {
        match self.frame(frame)?.current_version {
            Some(v) => self.load_version(v).map(Some),
            None => Ok(None),
        }
    }

    /// Guarda en la versión actual; si el fotograma no tiene ninguna, crea «Principal».
    pub fn save_edit(&self, frame: i64, doc: &Document) -> Result<Version> {
        doc.validate()?;
        match self.frame(frame)?.current_version {
            Some(v) => {
                self.save_version(v, doc)?;
                self.version(v)
            }
            None => self.create_version(frame, PRIMERA_VERSION, doc),
        }
    }

    // ── Recetas ──────────────────────────────────────────────────────────────────────────────────────────────────

    /// Una receta de revelado. Con un documento de 0.2 lleva los grupos que se pegarán al aplicarla (I13.4, X7, DT041):
    /// al menos uno, sin repetir, y se guardan en el orden de D3; con uno de 0.1, ninguno (se aplica entero, como en 0.1).
    pub fn create_recipe(&self, name: &str, doc: &Document, groups: Option<&[String]>) -> Result<Recipe> {
        doc.validate()?;
        let name = nombre(name, "una receta")?;
        let groups = Self::grupos_de_receta(doc, groups)?;
        let id = {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO recipes (name, document, engine, created_at, groups) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![name, doc.to_json(), cedar_develop::engine_id(doc), now(), groups],
            )
            .map_err(Self::ya_hay_receta_de_revelado(&name))?;
            conn.last_insert_rowid()
        };
        self.recipe(id)
    }

    /// Los grupos de una receta, en JSON y en el orden de D3, o `None` para una de documento entero.
    fn grupos_de_receta(doc: &Document, groups: Option<&[String]>) -> Result<Option<String>> {
        match (doc, groups) {
            (Document::V1(_), None) => Ok(None),
            (Document::V1(_), Some(_)) => {
                Err(Error::Library("una receta del proceso 1 es el documento entero: no lleva grupos".into()))
            }
            (Document::V2(_), None) => {
                Err(Error::Library("una receta del revelado de 0.2 lleva los grupos que se pegan al aplicarla".into()))
            }
            (Document::V2(_), Some(ids)) => {
                let pedidos = ids.iter().map(|i| cedar_develop::copiar::grupo(i)).collect::<Result<Vec<_>>>()?;
                if pedidos.is_empty() {
                    return Err(Error::Library("una receta de revelado lleva al menos un grupo de ajustes".into()));
                }
                let en_orden: Vec<String> = cedar_develop::copiar::GRUPOS
                    .iter()
                    .filter(|g| pedidos.contains(&g.group))
                    .map(|g| cedar_develop::copiar::id(g.group))
                    .collect();
                if en_orden.len() != pedidos.len() {
                    return Err(Error::Library(format!("grupos repetidos en la receta: {ids:?}")));
                }
                Ok(Some(serde_json::to_string(&en_orden).map_err(|e| Error::Library(e.to_string()))?))
            }
        }
    }

    fn ya_hay_receta_de_revelado(name: &str) -> impl FnOnce(rusqlite::Error) -> Error + '_ {
        move |e| match e {
            rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
                Error::Library(format!("ya hay una receta «{name}»"))
            }
            e => db(e),
        }
    }

    pub fn recipes(&self) -> Result<Vec<Recipe>> {
        let conn = self.conn();
        let mut st =
            conn.prepare("SELECT id, name, created_at, groups, favorite FROM recipes ORDER BY name").map_err(db)?;
        let filas = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, Option<String>>(3)?, r.get(4)?)))
            .map_err(db)?
            .collect::<rusqlite::Result<Vec<(i64, String, i64, Option<String>, bool)>>>()
            .map_err(db)?;
        filas
            .into_iter()
            .map(|(id, name, created_at, groups, favorite)| {
                let groups = groups
                    .map(|g| serde_json::from_str(&g))
                    .transpose()
                    .map_err(|e| Error::Library(format!("los grupos de la receta {id} están dañados: {e}")))?;
                Ok(Recipe { id, name, created_at, groups, favorite })
            })
            .collect()
    }

    pub fn recipe(&self, id: i64) -> Result<Recipe> {
        self.recipes()?.into_iter().find(|r| r.id == id).ok_or_else(|| Error::Library(format!("no hay receta {id}")))
    }

    pub fn rename_recipe(&self, id: i64, name: &str) -> Result<Recipe> {
        self.recipe(id)?;
        let name = nombre(name, "una receta")?;
        self.conn()
            .execute("UPDATE recipes SET name = ?1 WHERE id = ?2", params![name, id])
            .map_err(Self::ya_hay_receta_de_revelado(&name))?;
        self.recipe(id)
    }

    pub fn load_recipe(&self, id: i64) -> Result<Document> {
        let j: Option<String> = self
            .conn()
            .query_row("SELECT document FROM recipes WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .map_err(db)?;
        Document::from_json(&j.ok_or_else(|| Error::Library(format!("no hay receta {id}")))?)
    }

    /// Marca o desmarca una receta como favorita (I13.4, X9, DT043). No cambia ninguna foto.
    pub fn set_recipe_favorite(&self, id: i64, favorite: bool) -> Result<Recipe> {
        let n =
            self.conn().execute("UPDATE recipes SET favorite = ?1 WHERE id = ?2", params![favorite, id]).map_err(db)?;
        if n == 0 {
            return Err(Error::Library(format!("no hay receta {id}")));
        }
        self.recipe(id)
    }

    /// Los presets de fábrica favoritos, por su id de Lightcraft y en el orden de su lista (I13.4, X9, DT043). Uno que este
    /// motor ya no trae se queda en la tabla (otro motor puede tenerlo) y no se lista.
    pub fn favorite_presets(&self) -> Result<Vec<String>> {
        let conn = self.conn();
        let mut st = conn.prepare("SELECT preset_id FROM favorite_presets").map_err(db)?;
        let ids = st
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(db)?
            .collect::<rusqlite::Result<Vec<String>>>()
            .map_err(db)?;
        Ok(cedar_develop::presets::todos()
            .filter(|p| ids.iter().any(|i| i == p.id))
            .map(|p| p.id.to_string())
            .collect())
    }

    /// Marca o desmarca un preset de fábrica como favorito. Un id que no es de un preset de fábrica es un error.
    pub fn set_preset_favorite(&self, id: &str, favorite: bool) -> Result<Vec<String>> {
        if cedar_develop::presets::preset(id).is_none() {
            return Err(Error::Library(format!("no hay preset de fábrica «{id}»")));
        }
        if favorite {
            self.conn().execute("INSERT OR IGNORE INTO favorite_presets (preset_id) VALUES (?1)", [id]).map_err(db)?;
        } else {
            self.conn().execute("DELETE FROM favorite_presets WHERE preset_id = ?1", [id]).map_err(db)?;
        }
        self.favorite_presets()
    }

    pub fn remove_recipe(&self, id: i64) -> Result<()> {
        let n = self.conn().execute("DELETE FROM recipes WHERE id = ?1", [id]).map_err(db)?;
        if n == 0 {
            return Err(Error::Library(format!("no hay receta {id}")));
        }
        Ok(())
    }

    // ── Recetas de exportación (I13.4, X4, DT038) ───────────────────────────────────────────────────────────────

    /// Las de fábrica: las 6 de Lightcraft que caben en §27.2 (no se guardan: son del motor).
    pub fn builtin_export_recipes() -> Vec<BuiltinExportRecipe> {
        cedar_develop::receta::builtin_export_recipes()
            .into_iter()
            .map(|r| BuiltinExportRecipe { name: r.name.into(), lightcraft: r.lightcraft.into(), params: r.params })
            .collect()
    }

    /// Un nombre para una receta de exportación propia: no vacío y distinto de los de fábrica.
    fn nombre_de_receta(name: &str) -> Result<String> {
        let name = nombre(name, "una receta de exportación")?;
        if cedar_develop::receta::builtin_export_recipes().iter().any(|r| r.name == name) {
            return Err(Error::Library(format!("«{name}» es una receta de exportación de fábrica: elige otro nombre")));
        }
        Ok(name)
    }

    /// Los parámetros que se guardan: los de la receta leídos y escritos otra vez, todo explícito (DT038). Una receta
    /// que no se entiende no se guarda.
    fn parametros_de_receta(params: &serde_json::Value) -> Result<String> {
        let s = cedar_develop::receta::ExportSettings::from_params(params)
            .map_err(|e| Error::Library(format!("receta de exportación: {e}")))?;
        Ok(s.to_params().to_string())
    }

    fn ya_hay_receta(name: &str) -> impl FnOnce(rusqlite::Error) -> Error + '_ {
        move |e| match e {
            rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
                Error::Library(format!("ya hay una receta de exportación «{name}»"))
            }
            e => db(e),
        }
    }

    pub fn create_export_recipe(&self, name: &str, params: &serde_json::Value) -> Result<ExportRecipe> {
        let name = Self::nombre_de_receta(name)?;
        let params = Self::parametros_de_receta(params)?;
        let id = {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO export_recipes (name, params, created_at) VALUES (?1, ?2, ?3)",
                params![name, params, now()],
            )
            .map_err(Self::ya_hay_receta(&name))?;
            conn.last_insert_rowid()
        };
        self.export_recipe(id)
    }

    pub fn export_recipes(&self) -> Result<Vec<ExportRecipe>> {
        let conn = self.conn();
        let mut st =
            conn.prepare("SELECT id, name, params, created_at FROM export_recipes ORDER BY name").map_err(db)?;
        let filas = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get(3)?)))
            .map_err(db)?
            .collect::<rusqlite::Result<Vec<(i64, String, String, i64)>>>()
            .map_err(db)?;
        filas
            .into_iter()
            .map(|(id, name, params, created_at)| {
                let params = serde_json::from_str(&params)
                    .map_err(|e| Error::Library(format!("la receta de exportación {id} está dañada: {e}")))?;
                Ok(ExportRecipe { id, name, params, created_at })
            })
            .collect()
    }

    pub fn export_recipe(&self, id: i64) -> Result<ExportRecipe> {
        self.export_recipes()?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| Error::Library(format!("no hay receta de exportación {id}")))
    }

    pub fn rename_export_recipe(&self, id: i64, name: &str) -> Result<ExportRecipe> {
        self.export_recipe(id)?;
        let name = Self::nombre_de_receta(name)?;
        self.conn()
            .execute("UPDATE export_recipes SET name = ?1 WHERE id = ?2", params![name, id])
            .map_err(Self::ya_hay_receta(&name))?;
        self.export_recipe(id)
    }

    pub fn remove_export_recipe(&self, id: i64) -> Result<()> {
        let n = self.conn().execute("DELETE FROM export_recipes WHERE id = ?1", [id]).map_err(db)?;
        if n == 0 {
            return Err(Error::Library(format!("no hay receta de exportación {id}")));
        }
        Ok(())
    }
}

// ── Peticiones (la frontera con la app) ──────────────────────────────────────────────────────────────────────────

/// Una operación de la biblioteca pedida en JSON (`{"op": "rolls"}`, `{"op": "create_roll", "fields": {…}}`…). La
/// biblioteca no es camino caliente (metadatos, no píxeles): una sola entrada en la frontera C, versionada por este
/// tipo, evita una función C por operación (DT019). Campos de más o que faltan son un error, no se ignoran.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// Todos los fotogramas; con `roll`, los de ese carrete; con `loose: true`, los sueltos.
    Frames {
        #[serde(default)]
        roll: Option<i64>,
        #[serde(default)]
        loose: bool,
    },
    Frame {
        id: i64,
    },
    PlaceFrame {
        id: i64,
        roll: Option<i64>,
        number: Option<i64>,
    },
    FrameNotes {
        id: i64,
        notes: Option<String>,
    },
    /// Cómo se escaneó su original (B2).
    RecordScan {
        id: i64,
        scan: ScanRecord,
    },
    Verify {
        id: i64,
    },
    RemoveFrame {
        id: i64,
    },
    Rolls,
    Roll {
        id: i64,
    },
    CreateRoll {
        fields: RollFields,
    },
    UpdateRoll {
        id: i64,
        fields: RollFields,
    },
    RemoveRoll {
        id: i64,
    },
    RollShared {
        id: i64,
    },
    SetRollShared {
        id: i64,
        /// En caja: la interpretación pesa ~400 bytes y el resto de peticiones, menos de la mitad.
        interpretation: Option<Box<Interpretation>>,
    },
    FollowRoll {
        id: i64,
        follows: bool,
    },
    InitialDocument {
        frame: i64,
    },
    Versions {
        frame: i64,
    },
    CreateVersion {
        frame: i64,
        name: String,
        document: Document,
    },
    LoadVersion {
        id: i64,
    },
    SaveVersion {
        id: i64,
        document: Document,
    },
    RenameVersion {
        id: i64,
        name: String,
    },
    SetCurrentVersion {
        id: i64,
    },
    RemoveVersion {
        id: i64,
    },
    LoadEdit {
        frame: i64,
    },
    SaveEdit {
        frame: i64,
        document: Document,
    },
    Recipes,
    CreateRecipe {
        name: String,
        document: Document,
        #[serde(default)]
        groups: Option<Vec<String>>,
    },
    RenameRecipe {
        id: i64,
        name: String,
    },
    LoadRecipe {
        id: i64,
    },
    RemoveRecipe {
        id: i64,
    },
    SetRecipeFavorite {
        id: i64,
        favorite: bool,
    },
    FavoritePresets,
    SetPresetFavorite {
        id: String,
        favorite: bool,
    },
    /// Las recetas de exportación de fábrica (del motor, no de la biblioteca: van aquí para no abrir otra función C).
    BuiltinExportRecipes,
    ExportRecipes,
    CreateExportRecipe {
        name: String,
        params: serde_json::Value,
    },
    RenameExportRecipe {
        id: i64,
        name: String,
    },
    RemoveExportRecipe {
        id: i64,
    },
}

fn valor<T: Serialize>(v: T) -> Result<serde_json::Value> {
    serde_json::to_value(v).map_err(|e| Error::Internal(e.to_string()))
}

impl Library {
    /// Atiende una petición en JSON y devuelve la respuesta en JSON (`null` para las que no devuelven nada).
    pub fn request(&self, json: &str) -> Result<String> {
        let req: Request = serde_json::from_str(json)
            .map_err(|e| Error::Library(format!("petición a la biblioteca no válida: {e}")))?;
        let v = match req {
            Request::Frames { roll, loose } => match (roll, loose) {
                (Some(_), true) => return Err(Error::Library("«roll» y «loose» a la vez no tienen sentido".into())),
                (Some(r), false) => valor(self.frames(Some(Some(r)))?)?,
                (None, true) => valor(self.frames(Some(None))?)?,
                (None, false) => valor(self.frames(None)?)?,
            },
            Request::Frame { id } => valor(self.frame(id)?)?,
            Request::PlaceFrame { id, roll, number } => valor(self.place_frame(id, roll, number)?)?,
            Request::FrameNotes { id, notes } => valor(self.set_frame_notes(id, &notes)?)?,
            Request::RecordScan { id, scan } => valor(self.record_scan(id, &scan)?)?,
            Request::Verify { id } => valor(self.verify(id)?)?,
            Request::RemoveFrame { id } => valor(self.remove_frame(id)?)?,
            Request::Rolls => valor(self.rolls()?)?,
            Request::Roll { id } => valor(self.roll(id)?)?,
            Request::CreateRoll { fields } => valor(self.create_roll(&fields)?)?,
            Request::UpdateRoll { id, fields } => valor(self.update_roll(id, &fields)?)?,
            Request::RemoveRoll { id } => valor(self.remove_roll(id)?)?,
            Request::RollShared { id } => valor(self.roll_shared(id)?)?,
            Request::SetRollShared { id, interpretation } => {
                valor(self.set_roll_shared(id, interpretation.as_deref())?)?
            }
            Request::FollowRoll { id, follows } => valor(self.follow_roll(id, follows)?)?,
            Request::InitialDocument { frame } => valor(self.initial_document(frame)?)?,
            Request::Versions { frame } => valor(self.versions(frame)?)?,
            Request::CreateVersion { frame, name, document } => valor(self.create_version(frame, &name, &document)?)?,
            Request::LoadVersion { id } => valor(self.load_version(id)?)?,
            Request::SaveVersion { id, document } => valor(self.save_version(id, &document)?)?,
            Request::RenameVersion { id, name } => valor(self.rename_version(id, &name)?)?,
            Request::SetCurrentVersion { id } => valor(self.set_current_version(id)?)?,
            Request::RemoveVersion { id } => valor(self.remove_version(id)?)?,
            Request::LoadEdit { frame } => valor(self.load_edit(frame)?)?,
            Request::SaveEdit { frame, document } => valor(self.save_edit(frame, &document)?)?,
            Request::Recipes => valor(self.recipes()?)?,
            Request::CreateRecipe { name, document, groups } => {
                valor(self.create_recipe(&name, &document, groups.as_deref())?)?
            }
            Request::RenameRecipe { id, name } => valor(self.rename_recipe(id, &name)?)?,
            Request::LoadRecipe { id } => valor(self.load_recipe(id)?)?,
            Request::RemoveRecipe { id } => valor(self.remove_recipe(id)?)?,
            Request::SetRecipeFavorite { id, favorite } => valor(self.set_recipe_favorite(id, favorite)?)?,
            Request::FavoritePresets => valor(self.favorite_presets()?)?,
            Request::SetPresetFavorite { id, favorite } => valor(self.set_preset_favorite(&id, favorite)?)?,
            Request::BuiltinExportRecipes => valor(Self::builtin_export_recipes())?,
            Request::ExportRecipes => valor(self.export_recipes()?)?,
            Request::CreateExportRecipe { name, params } => valor(self.create_export_recipe(&name, &params)?)?,
            Request::RenameExportRecipe { id, name } => valor(self.rename_export_recipe(id, &name)?)?,
            Request::RemoveExportRecipe { id } => valor(self.remove_export_recipe(id)?)?,
        };
        Ok(v.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cedar_engine::codec::{ExportFormat, encode};
    use cedar_engine::edit::{EditDocument, OpKind};
    use cedar_engine::icc::gray_srgb_trc_profile;
    use cedar_engine::pipeline::Session;
    use cedar_engine::tone::{RenderBuffer, RenderData};

    fn dir() -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let d = std::env::temp_dir().join(format!(
            "cedar-lib-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Un TIFF gris de 4×3 escrito con el propio motor, abierto como sesión. `semilla` cambia los píxeles (y la huella).
    fn foto_con(path: &Path, semilla: u8) -> Session {
        let buf = RenderBuffer {
            width: 4,
            height: 3,
            channels: 1,
            data: RenderData::U8((0..12u8).map(|i| i.wrapping_mul(20).wrapping_add(semilla)).collect()),
        };
        std::fs::write(path, encode(&buf, &gray_srgb_trc_profile(), ExportFormat::Tiff8).unwrap()).unwrap();
        Session::open(path).unwrap()
    }

    fn foto(path: &Path) -> Session {
        foto_con(path, 0)
    }

    fn doc(ev: f64) -> Document {
        let mut d = EditDocument::default();
        d.ops[0].kind = OpKind::Exposure { ev };
        Document::V1(d)
    }

    fn escaneo() -> ScanRecord {
        ScanRecord {
            scanner: "EPSON Perfection V100".into(),
            resolution_dpi: 3200,
            mode: ScanMode::NegativeTransparency,
            scanned_at: 1_766_300_000,
        }
    }

    /// B2 (§26.4): los datos del escaneo de un fotograma se guardan con su original y vuelven igual, también por la
    /// petición en JSON; repetirlo con los mismos datos no cambia nada.
    #[test]
    fn el_escaneo_de_un_fotograma_se_guarda_y_vuelve() {
        let d0 = dir();
        let lib = Library::open_in_memory().unwrap();
        let f = lib.import(&foto(&d0.join("e.tif")).info(), None).unwrap();
        assert_eq!(
            (f.photo.scanner.clone(), f.photo.resolution_dpi, f.photo.scan_mode.clone(), f.photo.scanned_at),
            (None, None, None, None)
        );
        let g = lib.record_scan(f.id, &escaneo()).unwrap();
        assert_eq!(g.photo.scanner.as_deref(), Some("EPSON Perfection V100"));
        assert_eq!(g.photo.resolution_dpi, Some(3200));
        assert_eq!(g.photo.scan_mode.as_deref(), Some("negative_transparency"));
        assert_eq!(g.photo.scanned_at, Some(1_766_300_000));
        assert_eq!(lib.frame(f.id).unwrap(), g, "no vuelve igual de la biblioteca");
        assert_eq!(lib.record_scan(f.id, &escaneo()).unwrap(), g, "dos veces con lo mismo no es lo mismo que una");
        let h = lib.import(&foto_con(&d0.join("p.tif"), 3).info(), None).unwrap();
        let j = r#"{"op":"record_scan","id":ID,"scan":{"scanner":"S","resolution_dpi":2400,"mode":"positive_transparency","scanned_at":5}}"#;
        let r: serde_json::Value =
            serde_json::from_str(&lib.request(&j.replace("ID", &h.id.to_string())).unwrap()).unwrap();
        assert_eq!(r["photo"]["scanner"], "S");
        assert_eq!(r["photo"]["resolution_dpi"], 2400);
        assert_eq!(r["photo"]["scan_mode"], "positive_transparency");
    }

    /// Un escaneo ya apuntado no se reescribe con otros datos (describe su archivo maestro), y lo que no tiene sentido es
    /// un error que no toca nada.
    #[test]
    fn el_escaneo_no_se_reescribe_y_valida_lo_que_recibe() {
        let d0 = dir();
        let lib = Library::open_in_memory().unwrap();
        let f = lib.import(&foto(&d0.join("e.tif")).info(), None).unwrap();
        let g = lib.record_scan(f.id, &escaneo()).unwrap();
        let otro = ScanRecord { resolution_dpi: 1200, ..escaneo() };
        assert!(lib.record_scan(f.id, &otro).is_err(), "reescribió un escaneo con otros datos");
        assert_eq!(lib.frame(f.id).unwrap(), g);
        let h = lib.import(&foto_con(&d0.join("v.tif"), 9).info(), None).unwrap();
        for (nombre, s) in [
            ("escáner vacío", ScanRecord { scanner: "  ".into(), ..escaneo() }),
            ("0 ppp", ScanRecord { resolution_dpi: 0, ..escaneo() }),
            ("más de 100.000 ppp", ScanRecord { resolution_dpi: 100_001, ..escaneo() }),
            ("fecha 0", ScanRecord { scanned_at: 0, ..escaneo() }),
        ] {
            assert!(lib.record_scan(h.id, &s).is_err(), "{nombre} pasó");
        }
        assert_eq!(lib.frame(h.id).unwrap().photo.scanner, None, "un error dejó algo apuntado");
        assert!(lib.record_scan(h.id + 100, &escaneo()).is_err(), "un fotograma que no existe");
        let malo = r#"{"op":"record_scan","id":ID,"scan":{"scanner":"S","resolution_dpi":2400,"mode":"negativo","scanned_at":5}}"#;
        assert!(lib.request(&malo.replace("ID", &h.id.to_string())).is_err(), "un modo desconocido pasó");
    }

    #[test]
    fn un_documento_de_revelado_se_guarda_con_su_motor_y_convive_con_los_de_0_1() {
        let d0 = dir();
        let lib = Library::open_in_memory().unwrap();
        let f = lib.import(&foto_con(&d0.join("v2.tif"), 7).info(), None).unwrap();
        lib.save_edit(f.id, &doc(0.5)).unwrap();
        let mut d = cedar_develop::Develop::neutral();
        d.set("light.exposure", 0.8).unwrap();
        let v2 = Document::from(d);
        let v = lib.create_version(f.id, "Revelado", &v2).unwrap();
        assert_eq!(lib.load_version(v.id).unwrap(), v2);
        assert_eq!(lib.load_edit(f.id).unwrap(), Some(v2.clone()), "la nueva es la actual");
        let motores: Vec<String> = lib
            .conn()
            .prepare("SELECT engine FROM versions WHERE frame_id = ?1 ORDER BY id")
            .unwrap()
            .query_map(params![f.id], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(motores[0], cedar_engine::ENGINE_VERSION);
        assert!(motores[1].ends_with(&format!("+lightcraft.{}", &cedar_develop::LIGHTCRAFT_REV[..12])), "{motores:?}");
        // Por la petición JSON: un campo que el revelado no conoce es un error que dice cuál.
        let mut j: serde_json::Value = serde_json::from_str(&v2.to_json()).unwrap();
        j["develop"]["light"]["exposre"] = serde_json::json!(1.0);
        let pet = format!(r#"{{"op":"save_edit","frame":{},"document":{}}}"#, f.id, j);
        match lib.request(&pet) {
            Err(Error::InvalidEdit(m)) | Err(Error::Library(m)) => assert!(m.contains("develop.light.exposre"), "{m}"),
            otro => panic!("{otro:?}"),
        }
        assert_eq!(lib.load_edit(f.id).unwrap(), Some(v2), "la petición rechazada no cambió nada");
    }

    fn carrete(name: &str) -> RollFields {
        RollFields { name: name.into(), ..Default::default() }
    }

    #[test]
    fn migra_una_vez_y_reabre_sin_tocar() {
        let p = dir().join("biblioteca.sqlite");
        assert_eq!(Library::open(&p).unwrap().schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(Library::open(&p).unwrap().schema_version().unwrap(), SCHEMA_VERSION);
    }

    /// Las copias que hay junto a una biblioteca.
    fn copias(p: &Path) -> Vec<PathBuf> {
        let base = p.file_stem().unwrap().to_str().unwrap().to_string();
        let mut v: Vec<PathBuf> = std::fs::read_dir(p.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|q| {
                let n = q.file_name().unwrap().to_str().unwrap();
                n.starts_with(&format!("{base}.esquema-")) && n.ends_with(".sqlite")
            })
            .collect();
        v.sort();
        v
    }

    /// Una biblioteca del esquema 1 con una edición, escrita y **sin volcar el WAL**: lo que dejaría una app abierta.
    fn de_esquema_1(p: &Path) -> Connection {
        let c = Connection::open(p).unwrap();
        c.execute_batch("PRAGMA journal_mode = WAL; PRAGMA wal_autocheckpoint = 0;").unwrap();
        c.execute_batch(MIGRATIONS[0]).unwrap();
        c.pragma_update(None, "user_version", 1).unwrap();
        c.execute(
            "INSERT INTO photos (path, file_bytes, sha256, width, height, channels, bits, format, color_source, added_at)
             VALUES ('/x/a.tif', 1, 'aa', 1, 1, 3, 16, 'tiff', 'srgb', 7)",
            [],
        )
        .unwrap();
        c.execute("INSERT INTO edits VALUES (1, ?1, '0.1.0', 555)", [doc(1.25).to_json()]).unwrap();
        c
    }

    /// B5: antes de migrar se guarda la biblioteca como estaba, entera (también lo que siga en el WAL) y sin migrar.
    #[test]
    fn antes_de_migrar_se_guarda_una_copia_entera() {
        let p = dir().join("biblioteca.sqlite");
        let abierta = de_esquema_1(&p);
        assert_eq!(Library::open(&p).unwrap().schema_version().unwrap(), SCHEMA_VERSION);
        drop(abierta);
        let v = copias(&p);
        assert_eq!(v.len(), 1, "{v:?}");
        assert!(v[0].file_name().unwrap().to_str().unwrap().starts_with("biblioteca.esquema-1."), "{v:?}");
        let c = Connection::open(&v[0]).unwrap();
        assert_eq!(c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        let d: String = c.query_row("SELECT document FROM edits", [], |r| r.get(0)).unwrap();
        assert_eq!(d, doc(1.25).to_json());
        // La copia se puede abrir como una biblioteca más, y reabrir la migrada no deja otra.
        assert_eq!(Library::open(&p).unwrap().schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(copias(&p).len(), 1);
    }

    /// Una biblioteca nueva, o ya al día, no deja copias.
    #[test]
    fn sin_nada_que_migrar_no_hay_copia() {
        let p = dir().join("biblioteca.sqlite");
        drop(Library::open(&p).unwrap());
        drop(Library::open(&p).unwrap());
        assert_eq!(copias(&p), Vec::<PathBuf>::new());
    }

    /// Dos migraciones en el mismo segundo no pisan una copia: ninguna copia se escribe encima de otra.
    #[test]
    fn una_copia_no_pisa_a_otra() {
        let p = dir().join("biblioteca.sqlite");
        for n in 1..=3 {
            for f in ["biblioteca.sqlite", "biblioteca.sqlite-wal", "biblioteca.sqlite-shm"] {
                let _ = std::fs::remove_file(p.with_file_name(f));
            }
            drop(de_esquema_1(&p));
            drop(Library::open(&p).unwrap());
            assert_eq!(copias(&p).len(), n);
        }
    }

    /// Si la copia no se puede guardar, no se migra: la biblioteca se queda como estaba y el error lo dice.
    #[test]
    fn sin_copia_no_se_migra() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir().join("cerrada");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("biblioteca.sqlite");
        let abierta = de_esquema_1(&p);
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o555)).unwrap();
        let r = Library::open(&p);
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        match r {
            Err(Error::Library(m)) => assert!(m.contains("copia"), "{m}"),
            otro => panic!("{:?}", otro.err()),
        }
        assert_eq!(abierta.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        assert_eq!(copias(&p), Vec::<PathBuf>::new());
    }

    #[test]
    fn una_biblioteca_mas_nueva_no_se_toca() {
        let p = dir().join("nueva.sqlite");
        Connection::open(&p).unwrap().pragma_update(None, "user_version", SCHEMA_VERSION + 1).unwrap();
        match Library::open(&p) {
            Err(Error::Library(m)) => assert!(m.contains(&format!("esquema {}", SCHEMA_VERSION + 1)), "{m}"),
            otro => panic!("{:?}", otro.err()),
        }
    }

    /// A1: una biblioteca de 0.1 (el paso 0 → 1 tal cual y las filas como las escribía aquel código) se abre con todo:
    /// cada foto es un fotograma suelto, y su edición, la versión «Principal» y actual.
    #[test]
    fn la_biblioteca_de_0_1_migra_sin_perder_nada() {
        let d = dir();
        let p = d.join("de_0_1.sqlite");
        let (a, b) = (foto_con(&d.join("a.tif"), 0), foto_con(&d.join("b.tif"), 7));
        let editado = doc(1.25).to_json();
        {
            let c = Connection::open(&p).unwrap();
            c.execute_batch(MIGRATIONS[0]).unwrap();
            c.pragma_update(None, "user_version", 1).unwrap();
            for (i, s) in [&a, &b].iter().enumerate() {
                let inf = s.info();
                c.execute(
                    "INSERT INTO photos (path, file_bytes, sha256, width, height, channels, bits, format, color_source,
                     added_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        inf.path,
                        inf.file_bytes as i64,
                        inf.sha256,
                        inf.width,
                        inf.height,
                        inf.channels,
                        inf.bits,
                        inf.format,
                        inf.color_source,
                        100 + i as i64
                    ],
                )
                .unwrap();
            }
            c.execute("INSERT INTO edits VALUES (1, ?1, '0.1.0', 555)", [&editado]).unwrap();
        }
        let lib = Library::open(&p).unwrap();
        assert_eq!(lib.schema_version().unwrap(), SCHEMA_VERSION);
        let fs = lib.frames(None).unwrap();
        assert_eq!(fs.len(), 2);
        assert_eq!(fs[0].photo.path, a.info().path.unwrap());
        assert_eq!(fs[0].photo.sha256, a.info().sha256);
        assert_eq!(fs[0].photo.added_at, 100);
        assert_eq!((fs[0].roll_id, fs[0].number, fs[0].versions), (None, None, 1));
        let vs = lib.versions(fs[0].id).unwrap();
        assert_eq!((vs[0].name.as_str(), vs[0].current, vs[0].updated_at), (PRIMERA_VERSION, true, 555));
        assert_eq!(lib.load_edit(fs[0].id).unwrap(), Some(doc(1.25)));
        assert_eq!((fs[1].versions, fs[1].current_version), (0, None));
        assert_eq!(lib.load_edit(fs[1].id).unwrap(), None);
        let tablas: i64 = lib
            .conn()
            .query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'edits'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tablas, 0, "la tabla de 0.1 ya no hace falta");
        assert_eq!(lib.verify(fs[1].id).unwrap(), Integrity::Unchanged);
    }

    #[test]
    fn importar_en_un_carrete_numera_y_no_duplica() {
        let d = dir();
        let lib = Library::open_in_memory().unwrap();
        let r = lib.create_roll(&carrete("HP5 de mayo")).unwrap();
        let f1 = lib.import(&foto_con(&d.join("1.tif"), 1).info(), Some(r.id)).unwrap();
        let f2 = lib.import(&foto_con(&d.join("2.tif"), 2).info(), Some(r.id)).unwrap();
        let suelto = lib.import(&foto_con(&d.join("3.tif"), 3).info(), None).unwrap();
        assert_eq!((f1.number, f2.number, suelto.number, suelto.roll_id), (Some(1), Some(2), None, None));
        assert_eq!(lib.import(&foto_con(&d.join("1.tif"), 1).info(), None).unwrap().id, f1.id, "dos veces no duplica");
        assert_eq!(lib.roll(r.id).unwrap().frames, 2);
        assert_eq!(lib.frames(Some(Some(r.id))).unwrap().iter().map(|f| f.id).collect::<Vec<_>>(), vec![f1.id, f2.id]);
        assert_eq!(lib.frames(Some(None)).unwrap().len(), 1);
        assert_eq!(lib.frames(None).unwrap().len(), 3);
        assert!(lib.import(&foto_con(&d.join("4.tif"), 4).info(), Some(999)).is_err(), "carrete que no existe");
    }

    #[test]
    fn dos_fotogramas_no_comparten_numero_en_un_carrete() {
        let d = dir();
        let lib = Library::open_in_memory().unwrap();
        let r = lib.create_roll(&carrete("Tri-X")).unwrap();
        let f1 = lib.import(&foto_con(&d.join("1.tif"), 1).info(), Some(r.id)).unwrap();
        let f2 = lib.import(&foto_con(&d.join("2.tif"), 2).info(), None).unwrap();
        match lib.place_frame(f2.id, Some(r.id), f1.number) {
            Err(Error::Library(m)) => assert!(m.contains("ya tiene un fotograma 1"), "{m}"),
            otro => panic!("{otro:?}"),
        }
        assert_eq!(lib.place_frame(f2.id, Some(r.id), None).unwrap().number, Some(2));
        assert_eq!(lib.place_frame(f2.id, Some(r.id), Some(36)).unwrap().number, Some(36));
        assert!(lib.place_frame(f2.id, Some(r.id), Some(-1)).is_err());
        let fuera = lib.place_frame(f1.id, None, None).unwrap();
        assert_eq!((fuera.roll_id, fuera.number), (None, None));
    }

    #[test]
    fn borrar_un_carrete_deja_sus_fotogramas_sueltos_con_su_trabajo() {
        let d = dir();
        let lib = Library::open_in_memory().unwrap();
        let r = lib.create_roll(&carrete("Portra")).unwrap();
        let f = lib.import(&foto(&d.join("1.tif")).info(), Some(r.id)).unwrap();
        lib.save_edit(f.id, &doc(0.5)).unwrap();
        lib.remove_roll(r.id).unwrap();
        let f = lib.frame(f.id).unwrap();
        assert_eq!((f.roll_id, f.number, f.versions), (None, None, 1));
        assert_eq!(lib.load_edit(f.id).unwrap(), Some(doc(0.5)));
        assert!(lib.rolls().unwrap().is_empty());
    }

    #[test]
    fn los_datos_del_carrete_se_validan_y_limpian() {
        let lib = Library::open_in_memory().unwrap();
        assert!(lib.create_roll(&carrete("   ")).is_err());
        assert!(lib.create_roll(&RollFields { iso_nominal: Some(0), ..carrete("x") }).is_err());
        let r = lib
            .create_roll(&RollFields {
                name: "  Ilford HP5  ".into(),
                manufacturer: Some("Ilford".into()),
                emulsion: Some("  ".into()),
                iso_nominal: Some(400),
                iso_exposed: Some(1600),
                process: Some("B/N, Ilfosol 3".into()),
                shot_date: Some("mayo de 2026".into()),
                notes: None,
            })
            .unwrap();
        assert_eq!(r.fields.name, "Ilford HP5");
        assert_eq!(r.fields.emulsion, None, "un texto vacío es «no consta»");
        assert_eq!((r.fields.iso_nominal, r.fields.iso_exposed), (Some(400), Some(1600)));
        let r2 =
            lib.update_roll(r.id, &RollFields { notes: Some("forzado dos pasos".into()), ..r.fields.clone() }).unwrap();
        assert_eq!(r2.fields.notes.as_deref(), Some("forzado dos pasos"));
        assert_eq!(r2.created_at, r.created_at);
        assert!(serde_json::from_str::<RollFields>(r#"{"name":"x","iso":3}"#).is_err(), "campos desconocidos");
    }

    #[test]
    fn la_interpretacion_compartida_del_carrete_va_y_vuelve() {
        let lib = Library::open_in_memory().unwrap();
        let r = lib.create_roll(&carrete("x")).unwrap();
        assert_eq!(lib.roll_shared(r.id).unwrap(), None);
        assert_eq!(lib.set_roll_shared(r.id, Some(&bn(-0.5))).unwrap(), 0, "sin fotogramas, ninguna versión cambia");
        assert_eq!(lib.roll_shared(r.id).unwrap(), Some(bn(-0.5)));
        lib.set_roll_shared(r.id, None).unwrap();
        assert_eq!(lib.roll_shared(r.id).unwrap(), None);
        let mut rota = Interpretation::negative_bw();
        rota.negative.as_mut().unwrap().preset = "Portra".into();
        assert!(lib.set_roll_shared(r.id, Some(&rota)).is_err(), "una interpretación que no valida no se guarda");
        assert_eq!(lib.roll_shared(r.id).unwrap(), None);
    }

    // ── A4: la interpretación del carrete, resuelta en cada fotograma (DT023) ──

    /// Una interpretación de negativo B/N que se distingue por su exposición.
    fn bn(exposicion: f64) -> Interpretation {
        let mut d = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
        d.set("negative.exposure", exposicion).unwrap();
        d.interpretation
    }

    /// Un revelado (con su exposición) sobre una interpretación, o digital.
    fn revelado(ev: f64, i: Option<&Interpretation>) -> Document {
        let mut d = Develop::neutral();
        if let Some(i) = i {
            d = d.with_interpretation(i.clone()).unwrap();
        }
        d.set("light.exposure", ev).unwrap();
        Document::from(d)
    }

    fn develop_de(lib: &Library, v: i64) -> Develop {
        match lib.load_version(v).unwrap() {
            Document::V2(d) => *d,
            otro => panic!("versión {v}: {otro:?}"),
        }
    }

    /// Un carrete con tres fotogramas y una versión en cada uno sobre la interpretación compartida, más un fotograma suelto.
    struct Carrete {
        lib: Library,
        roll: i64,
        frames: Vec<i64>,
        versiones: Vec<i64>,
        suelto: i64,
    }

    fn carrete_con_tres() -> Carrete {
        let d = dir();
        let lib = Library::open_in_memory().unwrap();
        let roll = lib.create_roll(&carrete("HP5")).unwrap().id;
        lib.set_roll_shared(roll, Some(&bn(0.0))).unwrap();
        let mut frames = Vec::new();
        let mut versiones = Vec::new();
        for k in 0..3u8 {
            let f = lib.import(&foto_con(&d.join(format!("f{k}.tif")), k).info(), Some(roll)).unwrap().id;
            let inicial = lib.initial_document(f).unwrap();
            let mut dev = match inicial {
                Document::V2(d) => *d,
                otro => panic!("{otro:?}"),
            };
            dev.set("light.exposure", f64::from(k) * 0.5).unwrap();
            let v = lib.save_edit(f, &Document::from(dev)).unwrap();
            assert!(v.follows_roll, "la primera versión, con la interpretación del carrete, la sigue");
            frames.push(f);
            versiones.push(v.id);
        }
        let suelto = lib.import(&foto_con(&d.join("suelto.tif"), 9).info(), None).unwrap().id;
        lib.save_edit(suelto, &revelado(0.3, Some(&bn(0.0)))).unwrap();
        Carrete { lib, roll, frames, versiones, suelto }
    }

    #[test]
    fn cambiar_la_interpretacion_del_carrete_cambia_la_de_cada_fotograma_que_la_sigue_y_no_su_revelado() {
        let c = carrete_con_tres();
        // El fotograma 2 se hace excepción, con su propia exposición del negativo.
        let v2 = c.lib.follow_roll(c.versiones[2], false).unwrap();
        assert!(!v2.follows_roll);
        let mut d2 = develop_de(&c.lib, c.versiones[2]);
        d2.set("negative.exposure", 2.0).unwrap();
        c.lib.save_version(c.versiones[2], &Document::from(d2)).unwrap();
        let cambiadas = c.lib.set_roll_shared(c.roll, Some(&bn(-1.0))).unwrap();
        assert_eq!(cambiadas, 2, "las dos que la siguen");
        for (k, v) in c.versiones.iter().enumerate() {
            let d = develop_de(&c.lib, *v);
            let esperada = if k == 2 { bn(2.0) } else { bn(-1.0) };
            assert_eq!(d.interpretation, esperada, "fotograma {k}");
            assert_eq!(d.get("light.exposure").unwrap(), k as f64 * 0.5, "el revelado del fotograma {k} no cambia");
        }
        let suelto = c.lib.load_edit(c.suelto).unwrap().unwrap();
        assert_eq!(interpretacion(&suelto), Some(&bn(0.0)), "un fotograma suelto no es del carrete");
        // Y lo mismo leyendo lo que vería la app: la versión actual de cada fotograma.
        for (k, f) in c.frames.iter().enumerate() {
            let d = c.lib.load_edit(*f).unwrap().unwrap();
            assert_eq!(interpretacion(&d), Some(&if k == 2 { bn(2.0) } else { bn(-1.0) }));
        }
    }

    #[test]
    fn guardar_otra_interpretacion_en_una_version_que_sigue_al_carrete_es_un_error_que_dice_que_hacer() {
        let c = carrete_con_tres();
        let mut d = develop_de(&c.lib, c.versiones[0]);
        d.set("light.exposure", 1.5).unwrap();
        c.lib.save_version(c.versiones[0], &Document::from(d.clone())).unwrap();
        d.set("negative.contrast", 20.0).unwrap();
        match c.lib.save_version(c.versiones[0], &Document::from(d.clone())) {
            Err(Error::Library(m)) => assert!(m.contains("hazla excepción") && m.contains("del carrete"), "{m}"),
            otro => panic!("{otro:?}"),
        }
        assert_eq!(develop_de(&c.lib, c.versiones[0]).interpretation, bn(0.0), "no cambió nada");
        assert_eq!(develop_de(&c.lib, c.versiones[0]).get("light.exposure").unwrap(), 1.5);
        // Como excepción, sí.
        c.lib.follow_roll(c.versiones[0], false).unwrap();
        c.lib.save_version(c.versiones[0], &Document::from(d)).unwrap();
        assert_eq!(develop_de(&c.lib, c.versiones[0]).get("negative.contrast").unwrap(), 20.0);
        // Y al volver a seguir al carrete, toma la suya.
        assert!(c.lib.follow_roll(c.versiones[0], true).unwrap().follows_roll);
        assert_eq!(develop_de(&c.lib, c.versiones[0]).interpretation, bn(0.0));
    }

    #[test]
    fn seguir_al_carrete_exige_carrete_con_interpretacion_y_un_revelado() {
        let c = carrete_con_tres();
        let sv = c.lib.load_edit(c.suelto).unwrap();
        assert!(sv.is_some());
        let v_suelto = c.lib.frame(c.suelto).unwrap().current_version.unwrap();
        match c.lib.follow_roll(v_suelto, true) {
            Err(Error::Library(m)) => assert!(m.contains("no está en un carrete"), "{m}"),
            otro => panic!("{otro:?}"),
        }
        let otro = c.lib.create_roll(&carrete("sin compartir")).unwrap().id;
        c.lib.place_frame(c.suelto, Some(otro), None).unwrap();
        assert!(c.lib.follow_roll(v_suelto, true).is_err(), "un carrete que no comparte no se sigue");
        // Un documento del proceso 1 no tiene interpretación.
        let v1 = c.lib.create_version(c.frames[0], "De 0.1", &doc(0.5)).unwrap();
        assert!(!v1.follows_roll);
        match c.lib.follow_roll(v1.id, true) {
            Err(Error::Library(m)) => assert!(m.contains("proceso 1"), "{m}"),
            otro => panic!("{otro:?}"),
        }
        assert_eq!(c.lib.load_version(v1.id).unwrap(), doc(0.5), "no cambió");
    }

    #[test]
    fn una_version_nueva_sigue_al_carrete_si_trae_su_interpretacion_y_si_no_nace_excepcion() {
        let c = carrete_con_tres();
        let igual = c.lib.create_version(c.frames[1], "B", &revelado(0.7, Some(&bn(0.0)))).unwrap();
        assert!(igual.follows_roll);
        let otra = c.lib.create_version(c.frames[1], "C", &revelado(0.7, Some(&bn(1.0)))).unwrap();
        assert!(!otra.follows_roll);
        let digital = c.lib.create_version(c.frames[1], "D", &revelado(0.7, None)).unwrap();
        assert!(!digital.follows_roll);
        assert_eq!(c.lib.set_roll_shared(c.roll, Some(&bn(0.5))).unwrap(), 4, "las tres de antes y «B»");
        assert_eq!(develop_de(&c.lib, otra.id).interpretation, bn(1.0));
        assert_eq!(develop_de(&c.lib, digital.id).interpretation, Interpretation::digital());
        // Sin carrete que comparta, el documento inicial es el neutro digital.
        assert_eq!(c.lib.initial_document(c.suelto).unwrap(), Document::from(Develop::neutral()));
    }

    #[test]
    fn salir_del_carrete_o_dejar_de_compartir_no_cambia_lo_que_se_ve() {
        let c = carrete_con_tres();
        // Sacar el fotograma 0: deja de seguir y conserva la interpretación.
        c.lib.place_frame(c.frames[0], None, None).unwrap();
        assert!(!c.lib.version(c.versiones[0]).unwrap().follows_roll);
        // Moverlo dentro del mismo carrete (otro número) no lo saca.
        c.lib.place_frame(c.frames[1], Some(c.roll), Some(40)).unwrap();
        assert!(c.lib.version(c.versiones[1]).unwrap().follows_roll);
        assert_eq!(c.lib.set_roll_shared(c.roll, Some(&bn(1.5))).unwrap(), 2);
        assert_eq!(develop_de(&c.lib, c.versiones[0]).interpretation, bn(0.0), "ya no es del carrete");
        // Dejar de compartir: las que la seguían pasan a excepción con la que tenían.
        c.lib.set_roll_shared(c.roll, None).unwrap();
        for v in &c.versiones[1..] {
            assert!(!c.lib.version(*v).unwrap().follows_roll);
            assert_eq!(develop_de(&c.lib, *v).interpretation, bn(1.5));
        }
        // Borrar el carrete: igual.
        let c = carrete_con_tres();
        c.lib.remove_roll(c.roll).unwrap();
        for v in &c.versiones {
            assert!(!c.lib.version(*v).unwrap().follows_roll);
            assert_eq!(develop_de(&c.lib, *v).interpretation, bn(0.0));
        }
    }

    #[test]
    fn la_interpretacion_del_carrete_por_la_peticion_json() {
        let c = carrete_con_tres();
        let i = serde_json::to_value(bn(-2.0)).unwrap();
        let n = c.lib.request(&format!(r#"{{"op":"set_roll_shared","id":{},"interpretation":{i}}}"#, c.roll)).unwrap();
        assert_eq!(n, "3");
        let vuelta = c.lib.request(&format!(r#"{{"op":"roll_shared","id":{}}}"#, c.roll)).unwrap();
        assert_eq!(serde_json::from_str::<Interpretation>(&vuelta).unwrap(), bn(-2.0));
        let v = c.lib.request(&format!(r#"{{"op":"follow_roll","id":{},"follows":false}}"#, c.versiones[1])).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&v).unwrap()["follows_roll"], false);
        let ini = c.lib.request(&format!(r#"{{"op":"initial_document","frame":{}}}"#, c.frames[0])).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&ini).unwrap()["interpretation"]["negative"]["exposure"],
            -2.0
        );
        let viejo = format!(r#"{{"op":"set_roll_shared","id":{},"document":null}}"#, c.roll);
        assert!(c.lib.request(&viejo).is_err(), "la forma de antes del esquema 3 ya no se acepta");
    }

    /// Una biblioteca del esquema 2 con un carrete que compartía un revelado: el 3 se queda con su interpretación; uno que
    /// compartía un documento de 0.1 no se migra, y la biblioteca queda como estaba.
    #[test]
    fn migrar_al_esquema_3_conserva_la_interpretacion_compartida_o_no_migra() {
        let d = dir();
        let crea = |p: &Path, compartido: &str| {
            let c = Connection::open(p).unwrap();
            c.execute_batch(MIGRATIONS[0]).unwrap();
            c.execute_batch(MIGRATIONS[1]).unwrap();
            c.pragma_update(None, "user_version", 2).unwrap();
            c.execute("INSERT INTO rolls (name, shared, created_at) VALUES ('HP5', ?1, 1)", [compartido]).unwrap();
        };
        let bueno = d.join("con_revelado.sqlite");
        crea(&bueno, &revelado(0.4, Some(&bn(0.75))).to_json());
        let lib = Library::open(&bueno).unwrap();
        assert_eq!(lib.schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(lib.roll_shared(1).unwrap(), Some(bn(0.75)));
        let malo = d.join("con_0_1.sqlite");
        crea(&malo, &doc(0.5).to_json());
        match Library::open(&malo) {
            Err(Error::Library(m)) => assert!(m.contains("[1]") && m.contains("proceso 1"), "{m}"),
            otro => panic!("{:?}", otro.err()),
        }
        let c = Connection::open(&malo).unwrap();
        assert_eq!(c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
        let guardado: String = c.query_row("SELECT shared FROM rolls", [], |r| r.get(0)).unwrap();
        assert_eq!(guardado, doc(0.5).to_json(), "intacto");
    }

    /// El invariante de A4: tras cualquier secuencia de operaciones, toda versión que sigue a su carrete está en él, el
    /// carrete comparte interpretación y la de la versión es esa; y el revelado de cada versión no lo cambia el carrete.
    fn comprobar_invariante(lib: &Library, revelados: &std::collections::HashMap<i64, f64>) {
        for f in lib.frames(None).unwrap() {
            for v in lib.versions(f.id).unwrap() {
                let d = develop_de(lib, v.id);
                if let Some(ev) = revelados.get(&v.id) {
                    assert_eq!(d.get("light.exposure").unwrap(), *ev, "el revelado de la versión {}", v.id);
                }
                if v.follows_roll {
                    let r = f.roll_id.unwrap_or_else(|| panic!("la versión {} sigue sin carrete", v.id));
                    let i = lib.roll_shared(r).unwrap().unwrap_or_else(|| panic!("el carrete {r} no comparte"));
                    assert_eq!(d.interpretation, i, "la versión {} sigue al carrete {r}", v.id);
                }
            }
        }
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig { cases: 64, failure_persistence: None, ..Default::default() })]

        #[test]
        fn p_la_interpretacion_compartida_se_mantiene_con_cualquier_secuencia(
            ops in proptest::collection::vec((0u8..6, 0usize..4, -3i8..4), 1..25)
        ) {
            let c = carrete_con_tres();
            let otro = c.lib.create_roll(&carrete("otro")).unwrap().id;
            let mut revelados: std::collections::HashMap<i64, f64> =
                c.versiones.iter().enumerate().map(|(k, v)| (*v, k as f64 * 0.5)).collect();
            for (op, k, x) in ops {
                let (f, v) = (c.frames[k % 3], c.versiones[k % 3]);
                let x = f64::from(x) * 0.5;
                let _ = match op {
                    0 => c.lib.set_roll_shared(c.roll, Some(&bn(x))).map(|_| ()),
                    1 => c.lib.set_roll_shared(c.roll, None).map(|_| ()),
                    2 => c.lib.follow_roll(v, k % 2 == 0).map(|_| ()),
                    3 => c.lib.place_frame(f, [Some(c.roll), Some(otro), None][k % 3], None).map(|_| ()),
                    4 => {
                        // Guardar otro revelado con la interpretación que ya tiene: siempre vale.
                        let mut d = develop_de(&c.lib, v);
                        d.set("light.exposure", x).unwrap();
                        let r = c.lib.save_version(v, &Document::from(d));
                        if r.is_ok() {
                            revelados.insert(v, x);
                        }
                        proptest::prop_assert!(r.is_ok(), "{r:?}");
                        Ok(())
                    }
                    _ => {
                        // Guardar otra interpretación: sólo vale en una excepción.
                        let mut d = develop_de(&c.lib, v);
                        // 1,75–4,75: nunca la del carrete, que va de −1,5 a 1,5 en pasos de 0,5.
                        d.interpretation = bn(x + 3.25);
                        let sigue = c.lib.version(v).unwrap().follows_roll;
                        let r = c.lib.save_version(v, &Document::from(d));
                        proptest::prop_assert_eq!(r.is_ok(), !sigue, "{:?}", r);
                        Ok(())
                    }
                };
                comprobar_invariante(&c.lib, &revelados);
            }
        }
    }

    #[test]
    fn versiones_crear_cambiar_renombrar_y_borrar() {
        let lib = Library::open_in_memory().unwrap();
        let f = lib.import(&foto(&dir().join("a.tif")).info(), None).unwrap();
        assert_eq!(lib.load_edit(f.id).unwrap(), None);
        let v1 = lib.save_edit(f.id, &doc(0.75)).unwrap();
        assert_eq!((v1.name.as_str(), v1.current), (PRIMERA_VERSION, true));
        let v2 = lib.create_version(f.id, "Más contraste", &doc(0.25)).unwrap();
        assert!(v2.current && !lib.version(v1.id).unwrap().current, "la nueva pasa a ser la actual");
        assert_eq!(lib.load_edit(f.id).unwrap(), Some(doc(0.25)));
        assert!(lib.create_version(f.id, " Más contraste ", &doc(0.0)).is_err(), "nombre repetido");
        lib.save_edit(f.id, &doc(-1.0)).unwrap();
        assert_eq!(lib.load_version(v2.id).unwrap(), doc(-1.0), "guardar va a la actual");
        assert_eq!(lib.load_version(v1.id).unwrap(), doc(0.75), "y no toca las otras");
        assert!(lib.remove_version(v2.id).is_err(), "la actual no se borra");
        lib.set_current_version(v1.id).unwrap();
        assert_eq!(lib.rename_version(v2.id, "Dura").unwrap().name, "Dura");
        assert!(lib.rename_version(v2.id, PRIMERA_VERSION).is_err());
        lib.remove_version(v2.id).unwrap();
        assert_eq!(lib.versions(f.id).unwrap().len(), 1);
        assert_eq!(lib.frame(f.id).unwrap().versions, 1);
    }

    #[test]
    fn un_documento_guardado_ilegible_es_un_error_no_un_vacio() {
        let lib = Library::open_in_memory().unwrap();
        let f = lib.import(&foto(&dir().join("b.tif")).info(), None).unwrap();
        let v = lib.save_edit(f.id, &Document::V1(EditDocument::default())).unwrap();
        lib.conn()
            .execute("UPDATE versions SET document = '{\"schema\":99,\"ops\":[]}' WHERE id = ?1", [v.id])
            .unwrap();
        assert!(matches!(lib.load_edit(f.id), Err(Error::InvalidEdit(_))));
    }

    #[test]
    fn la_integridad_ve_cambios_y_ausencias() {
        let ruta = dir().join("c.tif");
        let lib = Library::open_in_memory().unwrap();
        let f = lib.import(&foto(&ruta).info(), None).unwrap();
        assert_eq!(lib.verify(f.id).unwrap(), Integrity::Unchanged);
        let mut b = std::fs::read(&ruta).unwrap();
        let n = b.len();
        b[n - 1] ^= 1;
        std::fs::write(&ruta, &b).unwrap();
        assert_eq!(lib.verify(f.id).unwrap(), Integrity::Modified);
        std::fs::remove_file(&ruta).unwrap();
        assert_eq!(lib.verify(f.id).unwrap(), Integrity::Missing);
    }

    #[test]
    fn quitar_de_la_biblioteca_no_borra_el_fichero() {
        let ruta = dir().join("d.tif");
        let lib = Library::open_in_memory().unwrap();
        let f = lib.import(&foto(&ruta).info(), None).unwrap();
        lib.save_edit(f.id, &Document::V1(EditDocument::default())).unwrap();
        lib.remove_frame(f.id).unwrap();
        assert!(lib.frames(None).unwrap().is_empty());
        assert_eq!(lib.conn().query_row("SELECT count(*) FROM versions", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        assert!(ruta.exists());
    }

    #[test]
    fn recetas_guardar_leer_y_borrar() {
        let lib = Library::open_in_memory().unwrap();
        let r = lib.create_recipe("Suave", &doc(0.3), None).unwrap();
        assert!(lib.create_recipe("Suave", &doc(0.0), None).is_err());
        assert!(lib.create_recipe(" ", &doc(0.0), None).is_err());
        lib.create_recipe("Abierta", &doc(1.0), None).unwrap();
        assert_eq!(r.groups, None, "una receta del proceso 1 es el documento entero");
        assert_eq!(
            lib.recipes().unwrap().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            vec!["Abierta", "Suave"]
        );
        assert_eq!(lib.load_recipe(r.id).unwrap(), doc(0.3));
        lib.remove_recipe(r.id).unwrap();
        assert!(lib.load_recipe(r.id).is_err());
        assert!(lib.remove_recipe(r.id).is_err());
    }

    #[test]
    fn las_peticiones_en_json_hacen_lo_mismo_que_la_api() {
        let lib = Library::open_in_memory().unwrap();
        let f = lib.import(&foto(&dir().join("p.tif")).info(), None).unwrap();
        let r: serde_json::Value = serde_json::from_str(
            &lib.request(r#"{"op":"create_roll","fields":{"name":"HP5","iso_nominal":400}}"#).unwrap(),
        )
        .unwrap();
        assert_eq!(
            (r["name"].as_str(), r["iso_nominal"].as_u64(), r["frames"].as_u64()),
            (Some("HP5"), Some(400), Some(0))
        );
        let id = r["id"].as_i64().unwrap();
        let movido: serde_json::Value = serde_json::from_str(
            &lib.request(&format!(r#"{{"op":"place_frame","id":{},"roll":{id},"number":null}}"#, f.id)).unwrap(),
        )
        .unwrap();
        assert_eq!(movido["number"].as_i64(), Some(1));
        let d = doc(0.5).to_json();
        lib.request(&format!(r#"{{"op":"save_edit","frame":{},"document":{d}}}"#, f.id)).unwrap();
        assert_eq!(lib.load_edit(f.id).unwrap(), Some(doc(0.5)));
        let leido = lib.request(&format!(r#"{{"op":"load_edit","frame":{}}}"#, f.id)).unwrap();
        assert_eq!(Document::from_json(&leido).unwrap(), doc(0.5));
        assert_eq!(lib.request(&format!(r#"{{"op":"verify","id":{}}}"#, f.id)).unwrap(), r#""Unchanged""#);
        assert_eq!(
            lib.request(r#"{"op":"remove_recipe","id":99}"#).map_err(|e| e.code()),
            Err(Error::Library(String::new()).code())
        );
    }

    #[test]
    fn una_peticion_mal_formada_es_un_error_que_dice_por_que() {
        let lib = Library::open_in_memory().unwrap();
        for (p, trozo) in [
            (r#"{"op":"borrar_todo"}"#, "borrar_todo"),
            (r#"{"op":"frame"}"#, "id"),
            (r#"{"op":"frame","id":1,"extra":2}"#, "extra"),
            (r#"{"op":"frames","roll":1,"loose":true}"#, "a la vez"),
            (
                r#"{"op":"save_edit","frame":1,"document":{"schema":1,"ops":[{"id":"e","kind":"exposure","params":{"ev":99},"version":1,"enabled":true}]}}"#,
                "exposure.ev",
            ),
            ("no es json", "no válida"),
        ] {
            match lib.request(p) {
                Err(e) => assert!(e.to_string().contains(trozo), "{p}: {e}"),
                Ok(v) => panic!("{p} debía fallar y dio {v}"),
            }
        }
    }

    // ── Recetas de exportación (I13.4, X4, DT038) ───────────────────────────────────────────────────────────────

    fn ajustes(p: &serde_json::Value) -> cedar_develop::receta::ExportSettings {
        cedar_develop::receta::ExportSettings::from_params(p).unwrap()
    }

    #[test]
    fn x4_recetas_de_exportacion_crear_renombrar_borrar() {
        let lib = Library::open_in_memory().unwrap();
        assert_eq!(Library::builtin_export_recipes().len(), 6);
        let web = serde_json::json!({"format": "jpg", "longEdge": 1600, "sharpen": "Screen", "colorSpace": "srgb"});
        let r = lib.create_export_recipe("  Web 1600 ", &web).unwrap();
        assert_eq!(r.name, "Web 1600");
        assert_eq!(ajustes(&r.params), ajustes(&web), "se guarda lo mismo, escrito entero");
        assert_eq!(r.params["format"], "jpeg");
        assert_eq!(r.params["quality"], 90, "lo implícito queda explícito");
        let errores = [
            lib.create_export_recipe("Web 1600", &web),
            lib.create_export_recipe(" ", &web),
            lib.create_export_recipe("JPEG pequeño", &web),
            lib.create_export_recipe("Mala", &serde_json::json!({"format": "png"})),
            lib.create_export_recipe("Mala", &serde_json::json!({"qualty": 90})),
        ];
        for (i, e) in errores.iter().enumerate() {
            assert!(e.is_err(), "caso {i} se aceptó");
        }
        assert_eq!(lib.export_recipes().unwrap().len(), 1, "un error no deja nada guardado");
        let tif = lib.create_export_recipe("Archivo", &serde_json::json!({"format": "tiff"})).unwrap();
        assert_eq!(
            lib.export_recipes().unwrap().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["Archivo", "Web 1600"],
            "por nombre"
        );
        assert!(lib.rename_export_recipe(tif.id, "Web 1600").is_err());
        assert!(lib.rename_export_recipe(tif.id, "Máster a resolución completa").is_err());
        assert!(lib.rename_export_recipe(99, "Otra").is_err());
        let renombrada = lib.rename_export_recipe(tif.id, "Archivo 16 bits").unwrap();
        assert_eq!((renombrada.name.as_str(), &renombrada.params), ("Archivo 16 bits", &tif.params));
        lib.remove_export_recipe(r.id).unwrap();
        assert!(lib.remove_export_recipe(r.id).is_err());
        assert_eq!(lib.export_recipes().unwrap(), [renombrada]);
    }

    #[test]
    fn x4_recetas_de_exportacion_por_peticiones() {
        let lib = Library::open_in_memory().unwrap();
        let v = |s: &str| -> serde_json::Value { serde_json::from_str(&lib.request(s).unwrap()).unwrap() };
        let fabrica = v(r#"{"op":"builtin_export_recipes"}"#);
        assert_eq!(fabrica.as_array().unwrap().len(), 6);
        assert_eq!(fabrica[0]["name"], "JPEG pequeño");
        assert_eq!(fabrica[0]["lightcraft"], "JPEG (Small)");
        let r = v(r#"{"op":"create_export_recipe","name":"Copia","params":{"format":"tiff","bitDepth":8}}"#);
        let id = r["id"].as_i64().unwrap();
        assert_eq!(r["params"]["bitDepth"], 8);
        assert_eq!(v(r#"{"op":"export_recipes"}"#)[0]["name"], "Copia");
        assert_eq!(v(&format!(r#"{{"op":"rename_export_recipe","id":{id},"name":"Copia 8"}}"#))["name"], "Copia 8");
        assert!(lib.request(r#"{"op":"create_export_recipe","name":"X","params":{"format":"png"}}"#).is_err());
        assert!(lib.request(r#"{"op":"create_export_recipe","name":"X"}"#).is_err(), "sin parámetros");
        v(&format!(r#"{{"op":"remove_export_recipe","id":{id}}}"#));
        assert_eq!(v(r#"{"op":"export_recipes"}"#), serde_json::json!([]));
    }

    fn ids(g: &[&str]) -> Vec<String> {
        g.iter().map(|s| s.to_string()).collect()
    }

    /// Las recetas de revelado de 0.2 (X7, DT041): llevan sus grupos, en el orden de D3, y se renombran.
    #[test]
    fn x7_recetas_de_revelado_con_grupos() {
        let lib = Library::open_in_memory().unwrap();
        let d = revelado(0.7, None);
        let r = lib.create_recipe("Cálida", &d, Some(&ids(&["color", "light"]))).unwrap();
        assert_eq!(r.groups, Some(ids(&["light", "color"])), "en el orden de D3, no en el pedido");
        assert_eq!(lib.load_recipe(r.id).unwrap(), d);
        // Lo que no se guarda: sin grupos, ninguno, uno desconocido, repetidos, y grupos en una del proceso 1.
        for (g, que) in [
            (None, "lleva los grupos"),
            (Some(ids(&[])), "al menos un grupo"),
            (Some(ids(&["luz"])), "desconocido"),
            (Some(ids(&["light", "light"])), "repetidos"),
        ] {
            let e = lib.create_recipe("Otra", &d, g.as_deref()).unwrap_err().to_string();
            assert!(e.contains(que), "{e}");
        }
        let e = lib.create_recipe("Otra", &doc(0.1), Some(&ids(&["light"]))).unwrap_err().to_string();
        assert!(e.contains("documento entero"), "{e}");
        assert_eq!(lib.recipes().unwrap().len(), 1, "ningún intento malo dejó nada");
        // Renombrar: el nombre cambia y lo demás no; repetido, en blanco o una que no existe, no.
        lib.create_recipe("Fría", &revelado(-0.2, None), Some(&ids(&["whiteBalance"]))).unwrap();
        let r2 = lib.rename_recipe(r.id, "  Cálida suave ").unwrap();
        assert_eq!(
            (r2.name.as_str(), r2.groups.clone(), r2.created_at),
            ("Cálida suave", r.groups.clone(), r.created_at)
        );
        assert_eq!(lib.load_recipe(r.id).unwrap(), d);
        assert!(lib.rename_recipe(r.id, "Fría").unwrap_err().to_string().contains("ya hay una receta"));
        assert!(lib.rename_recipe(r.id, " ").is_err());
        assert!(lib.rename_recipe(999, "X").is_err());
        assert_eq!(
            lib.recipes().unwrap().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            vec!["Cálida suave", "Fría"]
        );
        // Por la petición en JSON, lo mismo.
        let v = |s: &str| -> serde_json::Value { serde_json::from_str(&lib.request(s).unwrap()).unwrap() };
        let creada = v(&format!(
            r#"{{"op":"create_recipe","name":"Por JSON","document":{},"groups":["detail","grain"]}}"#,
            revelado(0.1, None).to_json()
        ));
        assert_eq!(creada["groups"], serde_json::json!(["grain", "detail"]));
        let id = creada["id"].as_i64().unwrap();
        assert_eq!(v(&format!(r#"{{"op":"rename_recipe","id":{id},"name":"JSON"}}"#))["name"], "JSON");
        assert!(lib.request(&format!(r#"{{"op":"create_recipe","name":"Sin","document":{}}}"#, d.to_json())).is_err());
    }

    /// El criterio de X7 (DT041): aplicar una receta (pegar sus grupos desde el revelado guardado) da lo mismo que pegar
    /// desde la foto de la que se guardó, con esos grupos. Revelados reales y variados: los 41 presets de fábrica sobre
    /// los tres materiales; cada uno, guardado como receta con unos grupos y leído de la biblioteca, pegado sobre otro.
    #[test]
    fn x7_aplicar_una_receta_es_pegar_desde_su_foto() {
        use cedar_develop::copiar::{GRUPOS, grupo, paste};
        let lib = Library::open_in_memory().unwrap();
        let materiales = [Interpretation::digital(), Interpretation::negative_bw(), Interpretation::positive_colour()];
        let mut revelados = vec![];
        for (k, p) in cedar_develop::presets::PRESETS.iter().enumerate() {
            let base = Develop::neutral().with_interpretation(materiales[k % 3].clone()).unwrap();
            revelados.push(base.with_preset(p.id, [100.0, 60.0, 180.0][k % 3]).unwrap());
        }
        // Grupos: cada uno solo, los de por defecto, todos, y 40 combinaciones fijas (una semilla, sin azar entre pasadas).
        let todos: Vec<String> = GRUPOS.iter().map(|g| cedar_develop::copiar::id(g.group)).collect();
        let mut juegos: Vec<Vec<String>> = todos.iter().map(|g| vec![g.clone()]).collect();
        juegos.push(cedar_develop::copiar::por_defecto().into_iter().map(cedar_develop::copiar::id).collect());
        juegos.push(todos.clone());
        let mut x: u64 = 0x5eed_cafe;
        for _ in 0..40 {
            let mut j = vec![];
            for g in &todos {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                if x.is_multiple_of(3) {
                    j.push(g.clone());
                }
            }
            if !j.is_empty() {
                juegos.push(j);
            }
        }
        let mut n = 0;
        for (i, src) in revelados.iter().enumerate() {
            for (k, juego) in juegos.iter().enumerate().filter(|(k, _)| (k + i).is_multiple_of(5)) {
                let dst = &revelados[(i + k + 1) % revelados.len()];
                let r = lib.create_recipe(&format!("r{i}-{k}"), &Document::from(src.clone()), Some(juego)).unwrap();
                let Document::V2(guardado) = lib.load_recipe(r.id).unwrap() else {
                    panic!("la receta {i} volvió del proceso 1")
                };
                let g: Vec<_> = r.groups.unwrap().iter().map(|s| grupo(s).unwrap()).collect();
                let pedidos: Vec<_> = juego.iter().map(|s| grupo(s).unwrap()).collect();
                assert_eq!(*guardado, *src, "la receta {i}-{k} no vuelve igual de la biblioteca");
                assert_eq!(
                    paste(dst, &guardado, &g).unwrap(),
                    paste(dst, src, &pedidos).unwrap(),
                    "receta {i}, grupos {juego:?}"
                );
                n += 1;
            }
        }
        assert!(n >= 300, "sólo {n} casos");
    }

    /// Una biblioteca del esquema 4 se abre y pasa al 5: sus recetas quedan sin grupos (documento entero) y se leen igual.
    #[test]
    fn x7_migrar_al_esquema_5() {
        let p = dir().join("esquema4.sqlite");
        let d = revelado(0.3, None);
        {
            let c = Connection::open(&p).unwrap();
            for m in &MIGRATIONS[..4] {
                c.execute_batch(m).unwrap();
            }
            c.pragma_update(None, "user_version", 4).unwrap();
            c.execute(
                "INSERT INTO recipes (name, document, engine, created_at) VALUES ('Suave', ?1, 'x', 1)",
                [d.to_json()],
            )
            .unwrap();
            c.execute("INSERT INTO export_recipes (name, params, created_at) VALUES ('Web', '{}', 1)", []).unwrap();
        }
        let lib = Library::open(&p).unwrap();
        assert_eq!(lib.schema_version().unwrap(), SCHEMA_VERSION);
        let r = lib.recipes().unwrap();
        assert_eq!((r.len(), r[0].name.as_str(), r[0].groups.clone()), (1, "Suave", None));
        assert_eq!(lib.load_recipe(r[0].id).unwrap(), d);
        assert_eq!(lib.export_recipes().unwrap().len(), 1);
        lib.create_recipe("Nueva", &d, Some(&ids(&["light"]))).unwrap();
        drop(lib);
        assert_eq!(Library::open(&p).unwrap().recipes().unwrap().len(), 2, "y se queda al reabrir");
    }

    /// Una biblioteca del esquema 5 pasa al 6: sus recetas, sin marcar como favoritas, y ningún preset favorito.
    #[test]
    fn x9_migrar_al_esquema_6() {
        let p = dir().join("esquema5.sqlite");
        let d = revelado(0.3, None);
        {
            let c = Connection::open(&p).unwrap();
            for m in &MIGRATIONS[..5] {
                c.execute_batch(m).unwrap();
            }
            c.pragma_update(None, "user_version", 5).unwrap();
            c.execute(
                "INSERT INTO recipes (name, document, engine, created_at, groups) VALUES ('Suave', ?1, 'x', 1, NULL)",
                [d.to_json()],
            )
            .unwrap();
        }
        let lib = Library::open(&p).unwrap();
        assert_eq!(lib.schema_version().unwrap(), SCHEMA_VERSION);
        let r = lib.recipes().unwrap();
        assert_eq!((r.len(), r[0].name.as_str(), r[0].favorite), (1, "Suave", false));
        assert_eq!(lib.load_recipe(r[0].id).unwrap(), d);
        assert!(lib.favorite_presets().unwrap().is_empty());
    }

    /// Una biblioteca del esquema 6 pasa al 7 con su foto, que aún no dice su giro: se mira al pedir su documento.
    #[test]
    fn t018_migrar_al_esquema_7() {
        let d = dir();
        let p = d.join("esquema6.sqlite");
        let f = d.join("vertical.jpg");
        std::fs::write(&f, jpeg_girado(6)).unwrap();
        {
            let c = Connection::open(&p).unwrap();
            for m in &MIGRATIONS[..6] {
                c.execute_batch(m).unwrap();
            }
            c.pragma_update(None, "user_version", 6).unwrap();
            c.execute(
                "INSERT INTO photos (path, file_bytes, sha256, width, height, channels, bits, format, color_source, added_at)
                 VALUES (?1, 1, 'aa', 48, 32, 3, 8, 'jpeg', 'srgb', 7)",
                [f.to_str().unwrap()],
            )
            .unwrap();
            c.execute("INSERT INTO frames (photo_id) VALUES (1)", []).unwrap();
        }
        let lib = Library::open(&p).unwrap();
        assert_eq!(lib.schema_version().unwrap(), 7);
        let guardado = |l: &Library| {
            l.conn().query_row("SELECT orientation FROM photos", [], |r| r.get::<_, Option<i64>>(0)).unwrap()
        };
        assert_eq!(guardado(&lib), None);
        assert_eq!(giro(&lib.initial_document(1).unwrap()), Orientation::Rotate90);
        assert_eq!(guardado(&lib), Some(6));
    }

    fn giro(d: &Document) -> Orientation {
        match d {
            Document::V2(d) => d.develop.orientation,
            otro => panic!("{otro:?}"),
        }
    }

    /// Una foto de 48×32 sin ninguna simetría, en JPEG, con la orientación EXIF `o` en su cabecera (0, sin EXIF).
    fn jpeg_girado(o: u8) -> Vec<u8> {
        let px = (0..32u32)
            .flat_map(|y| (0..48u32).flat_map(move |x| [x * 5, y * 7, if x < 12 && y < 10 { 240 } else { 20 }, 255]));
        let buf =
            RenderBuffer { width: 48, height: 32, channels: 4, data: RenderData::U8(px.map(|v| v as u8).collect()) };
        let j = encode(&buf, &cedar_engine::icc::srgb_profile(), ExportFormat::Jpeg { quality: 95 }).unwrap();
        if o == 0 {
            return j;
        }
        let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        exif.extend([o, 0, 0, 0, 0, 0, 0, 0]);
        let mut v = j[..2].to_vec();
        v.extend([0xff, 0xe1]);
        v.extend(((exif.len() + 2) as u16).to_be_bytes());
        v.extend(exif);
        v.extend(&j[2..]);
        v
    }

    /// El revelado a tamaño completo, en 16 bits (el de 8 lleva un tramado que depende del sitio): ancho, alto y los RGB por
    /// filas.
    fn revelada(s: &cedar_develop::Session, d: &Document) -> (u32, u32, Vec<[u16; 3]>) {
        let req = cedar_engine::pipeline::RenderRequest { max_side: 0, bits: 16, clip_overlay: false };
        let r = s.render(d, req, &std::sync::atomic::AtomicBool::new(false)).unwrap().buffer;
        let RenderData::U16(v) = r.data else { panic!("16 bits") };
        let n = v.len() / (r.width as usize * r.height as usize);
        (r.width, r.height, v.chunks(n).map(|p| [p[0], p[1], p[2]]).collect())
    }

    /// Las ocho orientaciones: la foto empieza derecha. Lo que se compara es una segunda cuenta, la definición del EXIF
    /// (qué lado de la foto es la primera fila guardada y cuál la primera columna), sobre el revelado sin girar.
    #[test]
    fn t018_la_foto_empieza_con_el_giro_de_la_camara() {
        let d = dir();
        let lib = Library::open_in_memory().unwrap();
        for o in 0..=8u8 {
            let p = d.join(format!("o{o}.jpg"));
            std::fs::write(&p, jpeg_girado(o)).unwrap();
            let s = cedar_develop::Session::open(&p).unwrap();
            let f = lib.import(&Session::open(&p).unwrap().info(), None).unwrap().id;
            let doc = lib.initial_document(f).unwrap();
            let (w, h, antes) = revelada(&s, &Document::from(Develop::neutral()));
            assert_eq!((w, h), (48, 32));
            if o <= 1 {
                assert_eq!(doc, Document::from(Develop::neutral()), "orientación {o}");
                continue;
            }
            let (gw, gh, ahora) = revelada(&s, &doc);
            assert_eq!((gw, gh), if o >= 5 { (h, w) } else { (w, h) }, "orientación {o}");
            for y in 0..gh {
                for x in 0..gw {
                    // el píxel guardado que se ve en (x, y): fila y columna, contadas desde el lado que dice el EXIF
                    let (fila, columna) = match o {
                        2 => (y, w - 1 - x),
                        3 => (h - 1 - y, w - 1 - x),
                        4 => (h - 1 - y, x),
                        5 => (x, y),
                        6 => (h - 1 - x, y),
                        7 => (h - 1 - x, w - 1 - y),
                        _ => (x, w - 1 - y),
                    };
                    let (a, b) = (ahora[(y * gw + x) as usize], antes[(fila * w + columna) as usize]);
                    assert_eq!(a, b, "orientación {o}, ({x}, {y})");
                }
            }
        }
    }

    /// El mismo TIFF con la etiqueta de orientación (274) puesta: su primer directorio, copiado al final con una entrada más.
    fn con_orientacion(mut t: Vec<u8>, o: u8) -> Vec<u8> {
        assert_eq!(&t[..4], b"II*\0");
        let i = u32::from_le_bytes(t[4..8].try_into().unwrap()) as usize;
        let n = u16::from_le_bytes(t[i..i + 2].try_into().unwrap()) as usize;
        let mut e: Vec<[u8; 12]> = (0..n).map(|k| t[i + 2 + 12 * k..i + 14 + 12 * k].try_into().unwrap()).collect();
        e.push([0x12, 1, 3, 0, 1, 0, 0, 0, o, 0, 0, 0]);
        e.sort_by_key(|x| u16::from_le_bytes([x[0], x[1]]));
        t.resize(t.len().next_multiple_of(2), 0);
        let nuevo = (t.len() as u32).to_le_bytes();
        t.extend(((n + 1) as u16).to_le_bytes());
        t.extend(e.concat());
        t.extend([0; 4]);
        t[4..8].copy_from_slice(&nuevo);
        t
    }

    /// Un TIFF girado también empieza derecho, y la nota de su lectura no dice lo contrario.
    #[test]
    fn t018_un_tiff_tambien() {
        let p = dir().join("a.tif");
        foto_con(&p, 3);
        std::fs::write(&p, con_orientacion(std::fs::read(&p).unwrap(), 6)).unwrap();
        let s = Session::open(&p).unwrap();
        let lib = Library::open_in_memory().unwrap();
        let f = lib.import(&s.info(), None).unwrap().id;
        assert_eq!(giro(&lib.initial_document(f).unwrap()), Orientation::Rotate90);
        assert!(!s.info().notes.iter().any(|n| n.contains("sin girar")), "{:?}", s.info().notes);
    }

    /// Lo que no cambia: una versión guardada antes, aunque la foto diga otro giro; la interpretación del carrete, que va
    /// además del giro; y, si el original no está, se empieza sin girar y no se apunta: cuando vuelva, se mira.
    #[test]
    fn t018_ni_las_versiones_guardadas_ni_el_carrete_ni_un_original_que_falta() {
        let d = dir();
        let lib = Library::open_in_memory().unwrap();
        let roll = lib.create_roll(&carrete("HP5")).unwrap().id;
        lib.set_roll_shared(roll, Some(&bn(0.0))).unwrap();
        let p = d.join("a.jpg");
        std::fs::write(&p, jpeg_girado(8)).unwrap();
        let f = lib.import(&Session::open(&p).unwrap().info(), Some(roll)).unwrap().id;
        std::fs::rename(&p, d.join("fuera.jpg")).unwrap();
        assert_eq!(giro(&lib.initial_document(f).unwrap()), Orientation::Normal);
        std::fs::rename(d.join("fuera.jpg"), &p).unwrap();
        let ini = lib.initial_document(f).unwrap();
        assert_eq!(giro(&ini), Orientation::Rotate270);
        let Document::V2(i) = &ini else { panic!() };
        assert_eq!(i.interpretation, bn(0.0));
        // apuntado: ya no hace falta el fichero
        std::fs::remove_file(&p).unwrap();
        assert_eq!(lib.initial_document(f).unwrap(), ini);
        let guardada = revelado(0.3, None);
        lib.save_edit(f, &guardada).unwrap();
        assert_eq!(lib.load_edit(f).unwrap(), Some(guardada));
    }

    /// Las favoritas van y vuelven de la biblioteca: una receta, por su fila; los presets de fábrica, en el orden de su
    /// lista sea cual sea el de marcarlos, sin repetir, y un id que no es de un preset es un error. Al reabrir, siguen.
    #[test]
    fn x9_las_favoritas_de_ida_y_vuelta() {
        let p = dir().join("favoritas.sqlite");
        let lib = Library::open(&p).unwrap();
        let d = revelado(0.2, None);
        let a = lib.create_recipe("A", &d, Some(&ids(&["light"]))).unwrap();
        let b = lib.create_recipe("B", &d, Some(&ids(&["color"]))).unwrap();
        assert!(!a.favorite && !b.favorite);
        assert!(lib.set_recipe_favorite(b.id, true).unwrap().favorite);
        let favs = |l: &Library| l.recipes().unwrap().iter().map(|r| (r.name.clone(), r.favorite)).collect::<Vec<_>>();
        assert_eq!(favs(&lib), [("A".to_string(), false), ("B".to_string(), true)]);
        assert!(lib.set_recipe_favorite(999, true).unwrap_err().to_string().contains("no hay receta 999"));
        let (p0, p5) = (cedar_develop::presets::PRESETS[0].id, cedar_develop::presets::PRESETS[5].id);
        lib.set_preset_favorite(p5, true).unwrap();
        lib.set_preset_favorite(p0, true).unwrap();
        assert_eq!(lib.set_preset_favorite(p5, true).unwrap(), [p0, p5], "en el orden de la lista, sin repetir");
        let e = lib.set_preset_favorite("lc.no-existe", true).unwrap_err().to_string();
        assert!(e.contains("no hay preset de fábrica «lc.no-existe»"), "{e}");
        lib.conn().execute("INSERT INTO favorite_presets (preset_id) VALUES ('lc.de-otro-motor')", []).unwrap();
        assert_eq!(lib.favorite_presets().unwrap(), [p0, p5], "uno que este motor no trae no se lista");
        drop(lib);
        let lib = Library::open(&p).unwrap();
        assert_eq!(favs(&lib), [("A".to_string(), false), ("B".to_string(), true)]);
        assert_eq!(lib.favorite_presets().unwrap(), [p0, p5]);
        assert_eq!(lib.set_preset_favorite(p0, false).unwrap(), [p5]);
        assert!(!lib.set_recipe_favorite(b.id, false).unwrap().favorite);
        let v: serde_json::Value = serde_json::from_str(
            &lib.request(&format!(r#"{{"op":"set_recipe_favorite","id":{},"favorite":true}}"#, a.id)).unwrap(),
        )
        .unwrap();
        assert_eq!(v["favorite"], true);
        let v: serde_json::Value = serde_json::from_str(&lib.request(r#"{"op":"favorite_presets"}"#).unwrap()).unwrap();
        assert_eq!(v, serde_json::json!([p5]));
    }

    /// Una biblioteca del esquema 3 se abre y pasa al 4 con todo lo suyo y sin recetas de exportación.
    #[test]
    fn x4_migrar_al_esquema_4() {
        let p = dir().join("esquema3.sqlite");
        {
            let c = Connection::open(&p).unwrap();
            for m in &MIGRATIONS[..3] {
                c.execute_batch(m).unwrap();
            }
            c.pragma_update(None, "user_version", 3).unwrap();
            c.execute("INSERT INTO rolls (name, created_at) VALUES ('HP5', 1)", []).unwrap();
            c.execute(
                "INSERT INTO recipes (name, document, engine, created_at) VALUES ('Suave', ?1, 'x', 1)",
                [revelado(0.3, None).to_json()],
            )
            .unwrap();
        }
        let lib = Library::open(&p).unwrap();
        assert_eq!(lib.schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(lib.rolls().unwrap().len(), 1);
        assert_eq!(lib.recipes().unwrap().len(), 1);
        assert_eq!(lib.export_recipes().unwrap(), []);
        lib.create_export_recipe("Nueva", &serde_json::json!({})).unwrap();
        drop(lib);
        assert_eq!(Library::open(&p).unwrap().export_recipes().unwrap().len(), 1, "y se queda al reabrir");
    }

    /// Ida y vuelta por la biblioteca de cada receta que acepta la tabla del oráculo (DT038): lo guardado se lee igual.
    #[test]
    fn x4_cada_receta_de_la_tabla_vuelve_igual() {
        let ruta = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/oraculo_recetas.json");
        let t: serde_json::Value = serde_json::from_slice(&std::fs::read(ruta).unwrap()).unwrap();
        let lib = Library::open_in_memory().unwrap();
        let mut n = 0;
        for (i, c) in t["casos"].as_array().unwrap().iter().enumerate() {
            let Ok(s) = cedar_develop::receta::ExportSettings::from_params(&c["params"]) else { continue };
            let r = lib.create_export_recipe(&format!("caso {i}"), &c["params"]).unwrap();
            assert_eq!(ajustes(&lib.export_recipe(r.id).unwrap().params), s, "caso {i}: {}", c["params"]);
            n += 1;
        }
        assert!(n >= 300, "{n} recetas");
    }
}
