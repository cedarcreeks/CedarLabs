//! Intenta reventar la exportación (T090, R4), siempre con fotos hechas aquí y en una carpeta temporal.
//!
//! `cargo run --release -p cedar-develop --example romper_exportar -- nombres CASOS [SEMILLA]`: plantillas, carretes y originales con
//! nombres disparatados. `… -- sitios`: lo que no se puede escribir, y lo que iría encima de un original. `… -- lleno` y
//! `… -- desaparece`: un disco de 6 MB hecho con `hdiutil`, que se llena o se quita a mitad de un lote; `… -- lectura`, el mismo en sólo lectura.

use std::collections::{BTreeMap, HashSet};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use cedar_develop::lote::{Batch, BatchExtras, BatchItem, BatchReport, Conflict, Film, Outcome, export_batch_with};
use cedar_develop::nombres::Naming;
use cedar_develop::receta::ExportSettings;
use cedar_develop::{Develop, Document, Session};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::tone::{RenderBuffer, RenderData};

struct Azar(u64);

impl Azar {
    fn n(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn hasta(&mut self, n: usize) -> usize {
        (self.n() % n.max(1) as u64) as usize
    }
    /// Un texto que nadie en su sano juicio escribiría, salvo que lo pegue de otro sitio.
    fn texto(&mut self) -> String {
        const TROZOS: &[&str] = &[
            "{name}",
            "{seq}",
            "{date}",
            "{carrete}",
            "{fotograma}",
            "{emulsion}",
            "{folder}",
            "{hour}",
            "{seq:9}",
            "{date:%Y/%m}",
            "{",
            "}",
            "/",
            "//",
            "..",
            "../..",
            ".",
            "\\",
            ":",
            "\0",
            "\n",
            "\r",
            "\t",
            " ",
            "  ",
            "-",
            "~",
            "$HOME",
            "*",
            "?",
            "\"",
            "<",
            "|",
            "CON",
            "nul.txt",
            "😀",
            "👨‍👩‍👧",
            "é",
            "e\u{301}",
            "ñ",
            "ﬀ",
            "ß",
            "ẞ",
            "\u{202e}",
            "\u{200b}",
            "\u{feff}",
            "𝒳",
            "Kodak",
            "a",
            "01",
        ];
        let mut s = String::new();
        for _ in 0..self.hasta(7) {
            let t = TROZOS[self.hasta(TROZOS.len())];
            let veces = if self.hasta(8) == 0 { 1 + self.hasta(400) } else { 1 };
            s.push_str(&t.repeat(veces));
        }
        s
    }
}

fn foto(p: &Path, lado: u32, k: u8) {
    let n = (lado * lado * 4) as usize;
    let mut r = Azar(u64::from(k));
    let data = RenderData::U8((0..n).map(|i| if i % 4 == 3 { 255 } else { r.n() as u8 }).collect());
    let buf = RenderBuffer { width: lado, height: lado, channels: 4, data };
    let icc = cedar_engine::icc::srgb_profile();
    std::fs::write(p, encode(&buf, &icc, ExportFormat::Tiff8).unwrap()).unwrap();
}

fn huella(p: &Path) -> (Vec<u8>, i64, i64) {
    let m = std::fs::metadata(p).unwrap();
    (std::fs::read(p).unwrap(), m.mtime(), m.mtime_nsec())
}

fn ajustes(naming: &str, subfolder: &str, format: ExportFormat) -> ExportSettings {
    ExportSettings {
        format,
        space: None,
        options: Default::default(),
        naming: Naming { naming: naming.into(), subfolder: subfolder.into(), ..Naming::default() },
    }
}

fn items(v: &[PathBuf]) -> Vec<BatchItem> {
    v.iter().map(|p| BatchItem { source: p.clone(), document: Document::from(Develop::neutral()) }).collect()
}

fn ficheros(d: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) { v.extend(ficheros(&p)) } else { v.push(p) }
    }
    v
}

fn lote(
    v: &[BatchItem],
    dir: &Path,
    s: &ExportSettings,
    conflict: Conflict,
    films: &[Film],
) -> cedar_engine::Result<BatchReport> {
    let b = Batch { items: v, dir, settings: s, conflict, protect: &[], lanes: None };
    export_batch_with(&b, &BatchExtras { films, ..BatchExtras::default() }, &AtomicBool::new(false), &mut |_, _| {})
}

/// Lo que ha pasado, contado, con tres ejemplos de cada cosa.
#[derive(Default)]
struct Cuenta(BTreeMap<String, (u64, Vec<String>)>);

impl Cuenta {
    fn va(&mut self, que: &str, ejemplo: impl FnOnce() -> String) {
        let e = self.0.entry(que.into()).or_default();
        e.0 += 1;
        if e.1.len() < 3 {
            e.1.push(ejemplo().chars().take(230).collect::<String>().escape_debug().to_string());
        }
    }
    /// Lo que empieza por mayúsculas es un fallo.
    fn di(&self) -> bool {
        for (q, (n, v)) in &self.0 {
            println!("{n:>7}  {q}");
            for e in v {
                println!("           {e}");
            }
        }
        !self.0.keys().any(|q| q.chars().take(2).all(char::is_uppercase))
    }
}

fn nombres(d: &Path, casos: u64, semilla: u64) -> bool {
    let mut c = Cuenta::default();
    for caso in 0..casos {
        let mut r = Azar(semilla.wrapping_mul(1_000_003).wrapping_add(caso));
        let (origen, destino) = (d.join("origen"), d.join("destino"));
        for x in [&origen, &destino] {
            let _ = std::fs::remove_dir_all(x);
            std::fs::create_dir_all(x).unwrap();
        }
        let mut v = vec![];
        for k in 0..3u8 {
            // Un original con el nombre más raro que admita el disco.
            let n: String = r.texto().replace(['/', '\0'], "_").chars().take(60).collect();
            let p = origen.join(format!("{n}{k}.tif"));
            foto(&p, 4, k);
            v.push(p);
        }
        let films: Vec<Film> = if r.hasta(2) == 0 {
            vec![]
        } else {
            (0..3).map(|_| Film { roll: r.texto(), frame: Some(r.n() as i64), emulsion: r.texto() }).collect()
        };
        let (nombre, sub) = (r.texto(), if r.hasta(2) == 0 { String::new() } else { r.texto() });
        let que = || format!("caso {caso}: nombre «{nombre}», carpeta «{sub}»");
        let antes: Vec<_> = v.iter().map(|p| huella(p)).collect();
        let s = ajustes(&nombre, &sub, ExportFormat::Jpeg { quality: 80 });
        let informe = match lote(&items(&v), &destino, &s, Conflict::Unique, &films) {
            Ok(i) => i,
            Err(e) => {
                c.va("EL LOTE ENTERO FALLA", || format!("{e} · {}", que()));
                continue;
            }
        };
        let mut vistos = HashSet::new();
        for e in &informe.entries {
            match &e.outcome {
                Outcome::Exported(x) => {
                    let p = PathBuf::from(&x.path);
                    let dentro = std::fs::canonicalize(&p)
                        .is_ok_and(|q| q.starts_with(std::fs::canonicalize(&destino).unwrap()));
                    if !dentro {
                        c.va("FUERA DE LA CARPETA", || format!("{} · {}", x.path, que()));
                    } else if !Session::open(&p).is_ok_and(|s| s.info().width == 4) {
                        c.va("NO SE ABRE", || format!("{} · {}", x.path, que()));
                    } else if !vistos.insert(std::fs::metadata(&p).unwrap().ino()) {
                        c.va("PISA A OTRA DEL LOTE", || format!("{} · {}", x.path, que()));
                    } else {
                        c.va("bien", String::new);
                    }
                }
                o => c.va("FOTO QUE NO SALE", || format!("{o:?} · {}", que())),
            }
        }
        let hay = ficheros(&destino);
        if hay.len() != vistos.len() {
            c.va("SOBRAN FICHEROS", || format!("{hay:?} · {}", que()));
        }
        if v.iter().map(|p| huella(p)).collect::<Vec<_>>() != antes {
            c.va("ORIGINAL TOCADO", que);
        }
    }
    c.di()
}

fn sitios(d: &Path) -> bool {
    let mut c = Cuenta::default();
    let modo = |p: &Path, m: u32| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
    // E2: no se puede escribir. Cada uno: qué, y cómo se prepara el destino.
    type Prepara = fn(&Path);
    let casos: [(&str, Prepara); 4] = [
        ("carpeta sin permiso", |d| std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o555)).unwrap()),
        ("una carpeta donde va el fichero", |d| std::fs::create_dir_all(d.join("a.jpg/dentro")).unwrap()),
        ("un fichero donde va la subcarpeta", |d| std::fs::write(d.join("sub"), "de alguien").unwrap()),
        ("un fichero que es la carpeta", |d| {
            std::fs::remove_dir(d).unwrap();
            std::fs::write(d, "de alguien").unwrap();
        }),
    ];
    for (que, prepara) in casos {
        let (origen, destino) = (d.join("o"), d.join("e2"));
        let _ = std::fs::remove_dir_all(&origen);
        std::fs::create_dir_all(&origen).unwrap();
        std::fs::create_dir_all(&destino).unwrap();
        let o = origen.join("a.tif");
        foto(&o, 8, 1);
        prepara(&destino);
        let hay = ficheros(&destino);
        let sub = if que.contains("subcarpeta") { "sub" } else { "" };
        let r = lote(
            &items(&[o]),
            &destino,
            &ajustes("", sub, ExportFormat::Jpeg { quality: 80 }),
            Conflict::Overwrite,
            &[],
        );
        let dice = match &r {
            Err(e) => Some(e.to_string()),
            Ok(i) => match &i.entries[0].outcome {
                Outcome::Failed { error, .. } => Some(error.clone()),
                _ => None,
            },
        };
        match dice {
            None => c.va("SE CALLA", || format!("{que}: {r:?}")),
            Some(e) if e.contains("os error") => c.va("LO DICE EN INGLÉS", || format!("{que}: {e}")),
            Some(e) => c.va("se dice", || format!("{que}: {e}")),
        }
        if ficheros(&destino) != hay {
            c.va("DEJA ALGO", || format!("{que}: {:?}", ficheros(&destino)));
        }
        if destino.is_dir() {
            modo(&destino, 0o755);
            std::fs::remove_dir_all(&destino).unwrap();
        } else {
            std::fs::remove_file(&destino).unwrap();
        }
    }
    // E3: encima del original, por cada camino. El formato es TIFF, así que `{name}` da su mismo nombre.
    for conflicto in [Conflict::Overwrite, Conflict::Unique, Conflict::Skip] {
        for que in [
            "su ruta",
            "mayúsculas",
            "otra forma de la tilde",
            "carpeta enlazada",
            "enlace al original",
            "enlace duro",
            "con ../",
        ] {
            let origen = d.join("e3");
            let _ = std::fs::remove_dir_all(&origen);
            let _ = std::fs::remove_dir_all(d.join("e3b"));
            let _ = std::fs::remove_file(d.join("e3b"));
            std::fs::create_dir_all(origen.join("x")).unwrap();
            let o = origen.join("caf\u{e9}.tif");
            foto(&o, 8, 2);
            let antes = huella(&o);
            let (mut nombre, mut destino) = ("{name}", origen.clone());
            match que {
                "mayúsculas" => nombre = "CAF\u{c9}",
                "otra forma de la tilde" => nombre = "cafe\u{301}",
                "carpeta enlazada" => {
                    destino = d.join("e3b");
                    symlink(&origen, &destino).unwrap();
                }
                "enlace al original" | "enlace duro" => {
                    destino = d.join("e3b");
                    std::fs::create_dir_all(&destino).unwrap();
                    let a = destino.join("caf\u{e9}.tif");
                    if que == "enlace duro" { std::fs::hard_link(&o, a).unwrap() } else { symlink(&o, a).unwrap() }
                }
                "con ../" => destino = origen.join("x/.."),
                _ => {}
            }
            let r = lote(
                &items(std::slice::from_ref(&o)),
                &destino,
                &ajustes(nombre, "", ExportFormat::Tiff8),
                conflicto,
                &[],
            )
            .unwrap();
            if huella(&o) != antes {
                c.va("ORIGINAL TOCADO", || format!("{que}, {conflicto:?}"));
            } else {
                let x = match &r.entries[0].outcome {
                    Outcome::Exported(x) => {
                        format!("sale como {}", Path::new(&x.path).file_name().unwrap().to_string_lossy())
                    }
                    Outcome::Failed { error, code: 7 } => format!("se niega: {}", &error[..error.len().min(45)]),
                    Outcome::Skipped { .. } => "se salta".into(),
                    o => format!("NO LLEGÓ: {o:?}"),
                };
                c.va(if x.starts_with("NO") { "NO LLEGÓ A INTENTARLO" } else { "original intacto" }, String::new);
                println!("  {que}, {conflicto:?}: {x}");
            }
        }
    }
    c.di()
}

/// E2: un disco de sólo lectura. Se dice, y no cambia nada.
fn lectura(d: &Path) -> bool {
    let mut c = Cuenta::default();
    let o = d.join("a.tif");
    foto(&o, 8, 1);
    let mut disco = Disco::nuevo(d, 6);
    disco.solo_lectura();
    for sub in ["", "sub"] {
        let r = lote(
            &items(std::slice::from_ref(&o)),
            &disco.monte,
            &ajustes("", sub, ExportFormat::Jpeg { quality: 80 }),
            Conflict::Unique,
            &[],
        );
        let e = match r {
            Err(e) => e.to_string(),
            Ok(i) => match &i.entries[0].outcome {
                Outcome::Failed { error, .. } => error.clone(),
                o => format!("SE CALLA {o:?}"),
            },
        };
        c.va(if e.contains("sólo se puede leer") { "se dice" } else { "NO SE DICE BIEN" }, || e.clone());
    }
    c.di()
}

/// Un disco pequeño en un fichero. Se quita al soltarlo.
struct Disco {
    imagen: PathBuf,
    monte: PathBuf,
}

impl Disco {
    fn nuevo(d: &Path, megas: u32) -> Disco {
        // Donde los monta macOS: al quitarlo desaparece también su carpeta.
        let nombre = format!("cedar-prueba-{}", std::process::id());
        let x = Disco { imagen: d.join("disco.dmg"), monte: Path::new("/Volumes").join(&nombre) };
        let ok = |c: &mut Command| assert!(c.output().unwrap().status.success(), "{c:?}");
        let mb = format!("{megas}m");
        ok(Command::new("hdiutil")
            .args(["create", "-size", &mb, "-fs", "HFS+", "-volname", &nombre, "-ov"])
            .arg(&x.imagen));
        ok(Command::new("hdiutil").args(["attach", "-nobrowse"]).arg(&x.imagen));
        assert!(x.monte.is_dir(), "no está en {}", x.monte.display());
        x
    }
    /// Lo quita y lo vuelve a poner sin permiso para escribir en él.
    fn solo_lectura(&mut self) {
        self.quitar();
        let r = Command::new("hdiutil").args(["attach", "-nobrowse", "-readonly"]).arg(&self.imagen).output().unwrap();
        assert!(r.status.success() && self.monte.is_dir(), "no se monta en sólo lectura");
    }
    fn quitar(&self) {
        let _ = Command::new("hdiutil").args(["detach", "-force"]).arg(&self.monte).output();
    }
}

impl Drop for Disco {
    fn drop(&mut self) {
        self.quitar();
        let _ = std::fs::remove_file(&self.imagen);
    }
}

fn disco(d: &Path, desaparece: bool) -> bool {
    let mut c = Cuenta::default();
    let origen = d.join("origen");
    std::fs::create_dir_all(&origen).unwrap();
    let v: Vec<PathBuf> = (0..12u8)
        .map(|k| {
            let p = origen.join(format!("foto_{k:02}.tif"));
            foto(&p, 600, k);
            p
        })
        .collect();
    let disco = Disco::nuevo(d, 6);
    let suyo = disco.monte.join("de alguien.txt");
    std::fs::write(&suyo, "esto ya estaba").unwrap();
    let s = ajustes("", "", ExportFormat::Tiff8);
    let b = Batch {
        items: &items(&v),
        dir: &disco.monte,
        settings: &s,
        conflict: Conflict::Unique,
        protect: &[],
        lanes: None,
    };
    let t = Instant::now();
    let r = export_batch_with(&b, &BatchExtras::default(), &AtomicBool::new(false), &mut |k, _| {
        if desaparece && k == 2 {
            disco.quitar();
        }
    })
    .unwrap();
    println!("{} fotos en {:.1} s", v.len(), t.elapsed().as_secs_f64());
    let mut escritas = 0;
    for (k, e) in r.entries.iter().enumerate() {
        match &e.outcome {
            Outcome::Exported(x) if desaparece => c.va("salió", || x.path.clone()),
            Outcome::Exported(x) => {
                escritas += 1;
                let bien =
                    Session::open(Path::new(&x.path)).is_ok_and(|s| (s.info().width, s.info().height) == (600, 600));
                c.va(if bien { "salió entera" } else { "SALIÓ A MEDIAS" }, || x.path.clone());
            }
            Outcome::Failed { error, .. } if error.contains("os error") => c.va("LO DICE EN INGLÉS", || error.clone()),
            Outcome::Failed { error, .. } if !error.contains(&format!("foto_{k:02}")) => {
                c.va("NO DICE CUÁL", || error.clone())
            }
            Outcome::Failed { error, .. } => c.va("se dice", || error.clone()),
            o => c.va("OTRA COSA", || format!("{o:?}")),
        }
    }
    if !desaparece {
        let hay: Vec<_> =
            ficheros(&disco.monte).into_iter().filter(|p| !p.to_string_lossy().contains("/.fseventsd")).collect();
        if hay.len() != escritas + 1 {
            c.va("SOBRAN FICHEROS", || format!("{hay:?}"));
        }
        if std::fs::read(&suyo).unwrap() != b"esto ya estaba" {
            c.va("LO QUE HABÍA HA CAMBIADO", String::new);
        }
        if escritas == 0 || escritas == v.len() {
            c.va("EL DISCO NO SE LLENÓ A MITAD", || format!("{escritas}"));
        }
    }
    c.di()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |k: usize, d: u64| a.get(k).and_then(|s| s.parse().ok()).unwrap_or(d);
    let d = std::env::temp_dir().join(format!("romper-exportar-{}", std::process::id()));
    std::fs::create_dir_all(&d).expect("carpeta");
    let bien = match a.first().map(String::as_str) {
        Some("nombres") => nombres(&d, n(1, 300), n(2, 1)),
        Some("sitios") => sitios(&d),
        Some("lleno") => disco(&d, false),
        Some("desaparece") => disco(&d, true),
        Some("lectura") => lectura(&d),
        _ => {
            eprintln!("romper_exportar nombres CASOS [SEMILLA] | sitios | lleno | desaparece | lectura");
            false
        }
    };
    let _ = std::fs::remove_dir_all(&d);
    std::process::exit(if bien { 0 } else { 1 });
}
