//! La biblioteca como fichero (T090, L1–L11): dañada, ajena, sin permiso u ocupada; su copia de cada día, y recuperarla.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use cedar_develop::{Develop, Document};
use cedar_engine::Error;
use cedar_engine::pipeline::ImageInfo;
use cedar_library::copias::{self, copies, copy_if_due, restore, start_over};
use cedar_library::{Library, RollFields};
use rusqlite::Connection;

fn dir() -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("cedar-copias-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn info(k: usize) -> ImageInfo {
    ImageInfo {
        path: Some(format!("/fotos/{k:04}.tif")),
        format: "tiff",
        width: 6000,
        height: 4000,
        channels: 3,
        bits: 16,
        sha256: format!("{k:064x}"),
        file_bytes: 1,
        color_source: "embedded",
        profile: "sRGB".into(),
        trc: "sRGB".into(),
        notes: vec![],
        engine: "de prueba",
    }
}

fn doc(ev: f64) -> Document {
    let mut d = Develop::neutral();
    d.set("light.exposure", ev).unwrap();
    Document::from(d)
}

fn hacer(p: &Path, fotos: std::ops::Range<usize>) {
    let lib = Library::open(p).unwrap();
    let campos = RollFields { name: format!("Carrete {}", fotos.start), ..Default::default() };
    let r = lib.create_roll(&campos).unwrap().id;
    for k in fotos {
        let f = lib.import(&info(k), Some(r)).unwrap().id;
        for (p, paso) in ["Exposición", "Contraste", "Recorte"].into_iter().enumerate() {
            lib.save_edit_step(f, &doc(0.1 * (k % 9 + p + 1) as f64), Some(paso)).unwrap();
        }
    }
}

/// Todo lo que se ve de una biblioteca.
fn todo(p: &Path) -> Result<BTreeMap<String, String>, Error> {
    let lib = Library::open(p)?;
    let mut m = BTreeMap::from([("carretes".to_string(), format!("{:?}", lib.rolls()?))]);
    for f in lib.frames(None)? {
        m.insert(format!("foto {}", f.id), format!("{f:?}"));
        for v in lib.versions(f.id)? {
            m.insert(format!("versión {}", v.id), lib.load_version(v.id)?.to_json());
            for s in lib.history(v.id)? {
                let d = lib.load_step(v.id, s.seq)?.to_json();
                m.insert(format!("paso {}.{}", v.id, s.seq), format!("{s:?} {d}"));
            }
        }
    }
    Ok(m)
}

fn aux(p: &Path, fin: &str) -> PathBuf {
    PathBuf::from(format!("{}{fin}", p.display()))
}

/// Lo que hay en la carpeta de una biblioteca, menos el `-shm`, que no guarda nada.
fn nombres(p: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(p.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| !n.ends_with("-shm"))
        .collect();
    v.sort();
    v
}

/// La copia de hoy pasa a ser de otro día.
fn envejecer(copia: &Path, dia: &str) -> PathBuf {
    let a = copia.with_file_name(format!("biblioteca.copia.{dia}_120000.sqlite"));
    std::fs::rename(copia, &a).unwrap();
    a
}

/// L8: cortada por cada página, y con cada página a cero, una a una. O se dice, o está todo; y no se toca.
#[test]
fn una_pagina_perdida_se_dice_siempre() {
    let p = dir().join("biblioteca.sqlite");
    hacer(&p, 0..6);
    let (bytes, buena) = (std::fs::read(&p).unwrap(), todo(&p).unwrap());
    let paginas = bytes.len() / 4096;
    assert!(paginas > 25, "{paginas}");
    let (mut dichas, mut enteras) = (0, 0);
    let mut probar = |b: Vec<u8>, que: String| {
        for fin in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(aux(&p, fin));
        }
        std::fs::write(&p, &b).unwrap();
        // Al abrirla, y no al llegar a la foto que falta.
        match Library::open(&p) {
            Err(e) => {
                assert_eq!(e.code(), 11, "{que}: {e}");
                assert!(std::fs::read(&p).unwrap() == b, "{que}: se ha escrito en una dañada");
                dichas += 1;
            }
            Ok(lib) => {
                drop(lib);
                let m = todo(&p).unwrap_or_else(|e| panic!("{que}: se abre, y después falla: {e}"));
                assert!(m == buena, "{que}: se calla que falta algo");
                enteras += 1;
            }
        }
    };
    for k in 0..paginas {
        probar(bytes[..k * 4096].to_vec(), format!("cortada en la página {k}"));
        probar(bytes[..k * 4096 + 1000].to_vec(), format!("cortada a mitad de la página {k}"));
        let mut b = bytes.clone();
        b[k * 4096..(k + 1) * 4096].fill(0);
        probar(b, format!("la página {k} a cero"));
    }
    // Una página de la lista de libres, o vacía de por sí, puede perderse sin que falte nada; las demás se tienen que decir.
    assert!(dichas > paginas * 5 / 2, "{dichas} dichas y {enteras} enteras de {paginas} páginas");
}

/// L2 y L3: lo que no es una biblioteca, y la de una versión futura. Se dice, y sus bytes siguen iguales.
#[test]
fn lo_que_no_es_suyo_no_se_toca() {
    let d = dir();
    let otra = d.join("otra.sqlite");
    let sql = "CREATE TABLE recetas (id INTEGER); INSERT INTO recetas VALUES (1);";
    Connection::open(&otra).unwrap().execute_batch(sql).unwrap();
    let futura = d.join("futura.sqlite");
    hacer(&futura, 0..1);
    Connection::open(&futura).unwrap().pragma_update(None, "user_version", 999).unwrap();
    let casos: [(&str, Vec<u8>, i32); 5] = [
        ("de 0 bytes", vec![], 11),
        ("un texto", b"esto no es una biblioteca\n".repeat(400), 11),
        ("un PNG", [b"\x89PNG\r\n\x1a\n".to_vec(), vec![7; 9000]].concat(), 11),
        ("de otro programa", std::fs::read(&otra).unwrap(), 11),
        ("futura", std::fs::read(&futura).unwrap(), 9),
    ];
    for (que, bytes, codigo) in casos {
        let p = dir().join("biblioteca.sqlite");
        std::fs::write(&p, &bytes).unwrap();
        let e = Library::open(&p).err().unwrap_or_else(|| panic!("{que}: se abre"));
        assert_eq!(e.code(), codigo, "{que}: {e}");
        assert!(std::fs::read(&p).unwrap() == bytes, "{que}: se ha tocado");
        assert!(!nombres(&p).iter().any(|n| n.contains("esquema") || n.contains("copia")), "{que}");
    }
    let p = dir().join("biblioteca.sqlite");
    std::fs::create_dir(&p).unwrap();
    assert_eq!(Library::open(&p).err().unwrap().code(), 11);
}

/// L4: sin permiso, en el fichero o en su carpeta, se dice al abrir.
#[test]
fn sin_permiso_se_dice() {
    let p = dir().join("biblioteca.sqlite");
    hacer(&p, 0..1);
    let modo = |q: &Path, m: u32| std::fs::set_permissions(q, std::fs::Permissions::from_mode(m)).unwrap();
    for (que, fichero, carpeta) in
        [("el fichero, sólo leer", 0o444, 0o755), ("la carpeta", 0o644, 0o555), ("el fichero, nada", 0o000, 0o755)]
    {
        modo(&p, fichero);
        modo(p.parent().unwrap(), carpeta);
        let r = Library::open(&p);
        modo(p.parent().unwrap(), 0o755);
        modo(&p, 0o644);
        let e = r.err().unwrap_or_else(|| panic!("{que}: se abre sin decir nada"));
        assert_eq!(e.code(), 9, "{que}: {e}");
    }
    assert_eq!(Library::open(&p).unwrap().frames(None).unwrap().len(), 1);
}

/// L5: ocupada por otro programa, guardar espera, lo dice, y después se puede.
#[test]
fn ocupada_se_dice_y_despues_se_guarda() {
    let p = dir().join("biblioteca.sqlite");
    hacer(&p, 0..1);
    let lib = Library::open(&p).unwrap();
    let f = lib.frames(None).unwrap()[0].id;
    let otro = Connection::open(&p).unwrap();
    otro.execute_batch("BEGIN IMMEDIATE").unwrap();
    let t = std::time::Instant::now();
    let e = lib.save_edit(f, &doc(2.0)).unwrap_err().to_string();
    let s = t.elapsed().as_secs_f64();
    assert!(e.contains("otro programa la tiene ocupada"), "{e}");
    assert!((4.0..8.0).contains(&s), "{s} s");
    otro.execute_batch("ROLLBACK").unwrap();
    lib.save_edit(f, &doc(2.0)).unwrap();
    assert_eq!(lib.load_edit(f).unwrap().unwrap().to_json(), doc(2.0).to_json());
}

/// L11: con la biblioteca recién abierta, o tras `flush`, el fichero solo lo lleva todo.
#[test]
fn el_fichero_solo_lo_lleva_todo() {
    let p = dir().join("biblioteca.sqlite");
    hacer(&p, 0..4);
    let lib = Library::open(&p).unwrap();
    let f = lib.frames(None).unwrap()[0].id;
    let copiado_solo = || {
        let q = dir().join("biblioteca.sqlite");
        std::fs::copy(&p, &q).unwrap();
        Library::open(&q).unwrap().load_edit(f).unwrap().unwrap().to_json()
    };
    lib.save_edit(f, &doc(3.0)).unwrap();
    // El control: sin juntar, a quien copie sólo el fichero le falta lo último.
    assert_ne!(copiado_solo(), doc(3.0).to_json());
    lib.request(r#"{"op":"flush"}"#).unwrap();
    assert_eq!(copiado_solo(), doc(3.0).to_json());
    // La app muerta sin cerrar deja el auxiliar; al abrir otra vez, se junta.
    lib.save_edit(f, &doc(3.5)).unwrap();
    let q = dir().join("biblioteca.sqlite");
    std::fs::copy(&p, &q).unwrap();
    std::fs::copy(aux(&p, "-wal"), aux(&q, "-wal")).unwrap();
    let otra = Library::open(&q).unwrap();
    assert_eq!(std::fs::metadata(aux(&q, "-wal")).unwrap().len(), 0);
    assert_eq!(otra.load_edit(f).unwrap().unwrap().to_json(), doc(3.5).to_json());
}

/// L9: una al día, entera (también lo que siga en el auxiliar), y quedan cinco. No se borra nada que no sea una diaria.
#[test]
fn una_copia_al_dia_y_quedan_cinco() {
    let p = dir().join("biblioteca.sqlite");
    let lib = Library::open(&p).unwrap();
    assert_eq!(copy_if_due(&p).unwrap(), None, "una biblioteca sin fotos no gasta una copia");
    let f = lib.import(&info(0), None).unwrap().id;
    let ajenos = [
        "biblioteca.copia.sqlite",
        "biblioteca.copia.la buena de verdad.sqlite",
        "biblioteca.esquema-6.2020-01-01_000000.sqlite",
        "otra.copia.2020-01-01_000000.sqlite",
    ];
    for a in ajenos {
        std::fs::write(p.with_file_name(a), "de alguien").unwrap();
    }
    for dia in 1..=8 {
        lib.save_edit(f, &doc(dia as f64 * 0.5)).unwrap();
        let c = copy_if_due(&p).unwrap().expect("la de hoy");
        assert_eq!(copy_if_due(&p).unwrap(), None, "la de hoy ya está");
        // Con la biblioteca abierta y sin juntar: la copia lleva lo último.
        let mirada = dir().join("biblioteca.sqlite");
        std::fs::copy(&c, &mirada).unwrap(); // Abrirla la cambiaría, y no sería igual que la siguiente.
        let suya = Library::open(&mirada).unwrap().load_edit(f).unwrap().unwrap().to_json();
        assert_eq!(suya, doc(dia as f64 * 0.5).to_json());
        // Y un cambio más tarde, el mismo día, no gasta otra.
        let hoy = c.file_name().unwrap().to_str().unwrap()["biblioteca.copia.".len()..][..10].to_string();
        let temprano = p.with_file_name(format!("biblioteca.copia.{hoy}_000000.sqlite"));
        std::fs::rename(&c, &temprano).unwrap();
        lib.save_edit(f, &doc(dia as f64 * 0.5 + 0.1)).unwrap();
        assert_eq!(copy_if_due(&p).unwrap(), None, "dos el mismo día");
        envejecer(&temprano, &format!("2026-01-{dia:02}"));
    }
    let v = copies(&p).unwrap();
    let vistas: Vec<String> = v.iter().map(|c| format!("{} {} {}", c.when, c.kind, c.photos)).collect();
    assert_eq!(vistas, [8, 7, 6, 5, 4].map(|d| format!("2026-01-{d:02} 12:00:00 daily 1")));
    let hay = nombres(&p);
    assert!(ajenos.iter().all(|a| hay.iter().any(|h| h == a)), "{hay:?}");
    assert!(!hay.iter().any(|n| n.ends_with(".parcial")), "{hay:?}");
    // Sin cambios desde la última, no se gasta otra: cinco días sin tocar nada no borran lo de antes.
    let nueve = envejecer(&copy_if_due(&p).unwrap().expect("la del cambio de después"), "2026-01-09");
    let v = copies(&p).unwrap();
    assert_eq!(copy_if_due(&p).unwrap(), None);
    assert_eq!(copies(&p).unwrap(), v);
    assert_eq!((v.len(), v[0].path.as_str()), (5, nueve.to_str().unwrap()));
}

/// L8: lo que se lee sin error pero no cuadra. Una fila que apunta a otra que no está, y un índice al que le falta una entrada:
/// con él, una foto que está no se encuentra. Se dicen al abrir, y al ir a hacer la copia de hoy.
#[test]
fn lo_que_no_cuadra_se_dice() {
    let sueltas = dir().join("biblioteca.sqlite");
    hacer(&sueltas, 0..3);
    let c = Connection::open(&sueltas).unwrap();
    c.execute_batch("PRAGMA foreign_keys = OFF; DELETE FROM photos WHERE id = 2;").unwrap();
    drop(c);

    let indice = dir().join("biblioteca.sqlite");
    hacer(&indice, 0..3);
    let sql = |s: &str| Connection::open(&indice).unwrap().execute_batch(s).unwrap();
    sql("CREATE INDEX de_prueba ON frames (number)");
    sql("PRAGMA writable_schema = ON; CREATE TABLE aparte AS SELECT * FROM sqlite_schema WHERE name = 'de_prueba';
         DELETE FROM sqlite_schema WHERE name = 'de_prueba';");
    sql("DROP TRIGGER frames_huella_u; UPDATE frames SET number = 77 WHERE id = 2;");
    sql("PRAGMA writable_schema = ON; INSERT INTO sqlite_schema SELECT * FROM aparte;");
    for (que, p) in [("referencias", &sueltas), ("índice", &indice)] {
        let bytes = std::fs::read(p).unwrap();
        let e = Library::open(p).err().unwrap_or_else(|| panic!("{que}: se abre"));
        assert_eq!(e.code(), 11, "{que}: {e}");
        // Por lo suyo, y no por la huella de la fila (T091), que se mira después.
        assert!(!e.to_string().contains("como se guardó"), "{que}: {e}");
        assert_eq!(copy_if_due(p).unwrap_err().code(), 11, "{que}");
        assert!(std::fs::read(p).unwrap() == bytes, "{que}: se ha tocado");
        assert!(!nombres(p).iter().any(|n| n.contains("copia")), "{que}");
    }
}

/// L8: dañada y con cosas en su auxiliar, como la deja una app muerta: los dos ficheros, igual que estaban.
#[test]
fn una_danada_con_auxiliar_no_se_junta() {
    let p = dir().join("biblioteca.sqlite");
    hacer(&p, 0..5);
    let lib = Library::open(&p).unwrap();
    lib.save_edit(1, &doc(3.0)).unwrap();
    std::mem::forget(lib);
    let q = dir().join("biblioteca.sqlite");
    let mut b = std::fs::read(&p).unwrap();
    let ultima = b.len() / 4096 - 1;
    b[ultima * 4096..].fill(0);
    let wal = std::fs::read(aux(&p, "-wal")).unwrap();
    std::fs::write(&q, &b).unwrap();
    std::fs::write(aux(&q, "-wal"), &wal).unwrap();
    assert_eq!(Library::open(&q).err().unwrap().code(), 11);
    assert!(std::fs::read(&q).unwrap() == b, "se ha escrito en la dañada");
    assert!(std::fs::read(aux(&q, "-wal")).unwrap() == wal, "se ha tocado su auxiliar");
}

/// L9: de una biblioteca dañada no se hace copia (acabaría borrando una buena).
#[test]
fn de_una_danada_no_se_copia() {
    let p = dir().join("biblioteca.sqlite");
    hacer(&p, 0..5);
    let mut b = std::fs::read(&p).unwrap();
    let medio = b.len() / 2 / 4096 * 4096;
    b[medio..medio + 4096].fill(0);
    std::fs::write(&p, &b).unwrap();
    assert_eq!(copy_if_due(&p).unwrap_err().code(), 11);
    assert!(!nombres(&p).iter().any(|n| n.contains("copia")));
}

/// L10: recuperar una copia. La dañada queda aparte, byte a byte y con su auxiliar, que no se mezcla con la recuperada.
#[test]
fn recuperar_una_copia() {
    let p = dir().join("biblioteca.sqlite");
    hacer(&p, 0..3);
    let ayer = envejecer(&copy_if_due(&p).unwrap().unwrap(), "2026-01-01");
    let de_ayer = todo(&ayer).unwrap();
    // Hoy hay más fotos, siguen en el auxiliar, y el fichero principal se daña.
    let lib = Library::open(&p).unwrap();
    for k in 10..14 {
        lib.import(&info(k), None).unwrap();
    }
    let wal = std::fs::read(aux(&p, "-wal")).unwrap();
    assert!(wal.len() > 4096);
    let mut b = std::fs::read(&p).unwrap();
    std::mem::forget(lib); // Como una app muerta: nadie junta nada.
    b.truncate(b.len() / 2);
    std::fs::write(&p, &b).unwrap();
    // Una copia rota no se ofrece, y no se puede poner.
    let rota = p.with_file_name("biblioteca.copia.2026-01-02_120000.sqlite");
    std::fs::write(&rota, &std::fs::read(&ayer).unwrap()[..9000]).unwrap();
    let ofrecidas: Vec<String> = copies(&p).unwrap().into_iter().map(|c| c.path).collect();
    assert_eq!(ofrecidas, [ayer.to_str().unwrap()]);
    assert!(restore(&p, &rota).is_err());
    assert!(restore(&p, &p).is_err());
    assert!(std::fs::read(&p).unwrap() == b && std::fs::read(aux(&p, "-wal")).unwrap() == wal, "se ha tocado");

    let pide = format!(r#"{{"op":"restore","copy":{:?}}}"#, ayer.to_str().unwrap());
    let r = copias::request(&p, &pide).unwrap();
    let aparte = PathBuf::from(serde_json::from_str::<String>(&r).unwrap());
    assert!(todo(&p).unwrap() == de_ayer);
    assert!(std::fs::read(&aparte).unwrap() == b, "la apartada no es la que era");
    assert!(std::fs::read(aux(&aparte, "-wal")).unwrap() == wal, "la apartada ha perdido su auxiliar");
    // Las diarias de antes ya no caducan.
    std::fs::remove_file(p.with_file_name("biblioteca.guardada.2026-01-02_120000.sqlite")).unwrap();
    let clases: Vec<_> = copies(&p).unwrap().iter().map(|c| c.kind).collect();
    assert_eq!(clases, ["kept"]);
    let lib = Library::open(&p).unwrap();
    for dia in 1..=7 {
        lib.import(&info(20 + dia), None).unwrap();
        envejecer(&copy_if_due(&p).unwrap().unwrap(), &format!("2026-02-{dia:02}"));
    }
    let v = copies(&p).unwrap();
    assert_eq!((v.len(), v.last().unwrap().kind), (6, "kept"));
}

/// L10: empezar una vacía. La de antes queda aparte, y sus copias no se borran solas.
#[test]
fn empezar_de_nuevo() {
    let p = dir().join("biblioteca.sqlite");
    hacer(&p, 0..3);
    copy_if_due(&p).unwrap().unwrap();
    std::fs::write(&p, "rota").unwrap();
    let aparte = start_over(&p).unwrap().unwrap();
    assert_eq!(std::fs::read(&aparte).unwrap(), b"rota");
    assert!(!p.exists());
    assert_eq!(Library::open(&p).unwrap().frames(None).unwrap().len(), 0);
    let v = copies(&p).unwrap();
    assert_eq!(v.iter().map(|c| (c.kind, c.photos)).collect::<Vec<_>>(), [("kept", 3)]);
    // Sin biblioteca no hay nada que apartar.
    let q = dir().join("biblioteca.sqlite");
    assert_eq!(start_over(&q).unwrap(), None);
}

/// Si no se puede apartar (sin permiso en la carpeta), no se cambia nada ni queda nada a medias.
#[test]
fn si_no_se_puede_apartar_no_se_toca() {
    let p = dir().join("biblioteca.sqlite");
    hacer(&p, 0..3);
    let copia = copy_if_due(&p).unwrap().unwrap();
    std::fs::write(&p, "rota").unwrap();
    let antes = nombres(&p);
    let carpeta = p.parent().unwrap();
    std::fs::set_permissions(carpeta, std::fs::Permissions::from_mode(0o555)).unwrap();
    let (a, b) = (restore(&p, &copia), start_over(&p));
    std::fs::set_permissions(carpeta, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(a.is_err() && b.is_err());
    assert_eq!(nombres(&p), antes);
    assert_eq!(std::fs::read(&p).unwrap(), b"rota");
    // Y si lo que falla es apartar, con la copia ya preparada, tampoco queda nada a medias.
    std::fs::remove_file(&p).unwrap();
    std::fs::create_dir(&p).unwrap();
    assert!(restore(&p, &copia).is_err());
    assert_eq!(nombres(&p), antes);
}
