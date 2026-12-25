//! Un texto guardado que ya no es el que se guardó se nota al abrir la biblioteca (T091, DT142).

use std::path::{Path, PathBuf};

use cedar_develop::datos::Datos;
use cedar_develop::{Develop, Document};
use cedar_engine::Error;
use cedar_engine::pipeline::ImageInfo;
use cedar_library::copias::{copies, copy_if_due};
use cedar_library::{Flag, Info, Library, Mark, RollFields};
use proptest::prelude::*;
use rusqlite::Connection;
use serde_json::json;

const TEXTOS: [(&str, &str); 7] = [
    ("versions", "document"),
    ("history", "document"),
    ("recipes", "document"),
    ("rolls", "shared"),
    ("mask_effects", "adjust"),
    ("export_recipes", "params"),
    ("removed", "rows"),
];

fn dir(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cedar-huellas-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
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

/// Una con algo en cada una de las tablas que guardan texto.
fn hacer(p: &Path) {
    let lib = Library::open(p).unwrap();
    let r = lib.create_roll(&RollFields { name: "Uno".into(), ..Default::default() }).unwrap().id;
    let ids: Vec<i64> = (0..3).map(|k| lib.import(&info(k), Some(r)).unwrap().id).collect();
    for (k, f) in ids.iter().enumerate() {
        for paso in 1..4 {
            lib.save_edit_step(*f, &doc(0.123 * (k * 4 + paso) as f64), Some("Exposición")).unwrap();
        }
    }
    let Document::V2(d) = doc(1.0) else { unreachable!() };
    lib.set_roll_shared(r, Some(&d.interpretation)).unwrap();
    lib.create_recipe("Suave", &doc(0.777), Some(&["light".to_string()])).unwrap();
    lib.create_mask_effect("Cielo", &json!({"exposure": -0.55, "contrast": 12.0}), &Some("Kit".into())).unwrap();
    lib.create_export_recipe("Web", &json!({"format": "jpeg", "longEdge": 2048})).unwrap();
    lib.remove_frames(&ids[2..]).unwrap();
}

/// El fichero, con todo junto y sin su auxiliar.
fn compacta(p: &Path) -> Vec<u8> {
    let c = Connection::open(p).unwrap();
    c.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
    drop(c);
    std::fs::read(p).unwrap()
}

/// Los textos de una columna, como están en la base.
fn textos(p: &Path, tabla: &str, columna: &str) -> Vec<String> {
    let c = Connection::open(p).unwrap();
    let sql = format!("SELECT {columna} FROM {tabla} WHERE {columna} IS NOT NULL");
    c.prepare(&sql).unwrap().query_map([], |r| r.get(0)).unwrap().map(|t| t.unwrap()).collect()
}

/// Dónde está cada texto de una columna dentro del fichero.
fn sitios(p: &Path, b: &[u8], tabla: &str, columna: &str) -> Vec<(usize, usize)> {
    let textos = textos(p, tabla, columna);
    // Uno que no cabe en una página sigue en otras: a trozos, y los que caigan en medio de dos no se encuentran.
    let trozos = textos.iter().flat_map(|t| t.as_bytes().chunks(if t.len() > 3000 { 200 } else { t.len() }));
    trozos
        .flat_map(|t| b.windows(t.len()).enumerate().filter(move |(_, w)| *w == t).map(|(k, w)| (k, w.len())))
        .collect()
}

/// S1: un dígito cambiado en cualquiera de ellos no se calla, no se le escribe nada, y una copia así ni se hace ni se ofrece.
#[test]
fn t091_un_digito_cambiado_se_dice() {
    let d = dir("digito");
    let p = d.join("biblioteca.sqlite");
    hacer(&p);
    let b = compacta(&p);
    let copia = d.join("biblioteca.copia.2020-01-01_100000.sqlite");
    let (mut callados, mut dichos) = (vec![], 0);
    for (tabla, columna) in TEXTOS {
        let (donde, buenos, antes) = (sitios(&p, &b, tabla, columna), textos(&p, tabla, columna), dichos);
        for (n, (desde, largo)) in donde.into_iter().enumerate() {
            // Una cifra por otra, que es lo que se calla; lo que comparte un carrete puede no tener, y entonces una letra.
            let de = |f: fn(&u8) -> bool| (desde..desde + largo).filter(|k| f(&b[*k])).collect::<Vec<_>>();
            let cifras =
                Some(de(u8::is_ascii_digit)).filter(|v| !v.is_empty()).unwrap_or_else(|| de(u8::is_ascii_lowercase));
            if cifras.is_empty() {
                continue;
            }
            // El primero, el último y uno de en medio.
            for k in [0, cifras.len() / 2, cifras.len() - 1].map(|i| cifras[i]) {
                let mut m = b.clone();
                m[k] = if matches!(m[k], b'9' | b'z') { m[k] - 1 } else { m[k] + 1 };
                std::fs::write(&p, &m).unwrap();
                match Library::open(&p) {
                    Err(Error::LibraryDamaged(_)) => {
                        assert!(std::fs::read(&p).unwrap() == m, "{tabla}: se ha escrito en una dañada");
                        dichos += 1;
                    }
                    Err(e) => panic!("{tabla}: {e}"),
                    // SQLite deja trozos viejos en los huecos de sus páginas: ahí no es de nadie, y todo sigue igual.
                    Ok(_) if textos(&p, tabla, columna) == buenos => {
                        std::fs::write(&p, &b).unwrap();
                        continue;
                    }
                    Ok(_) => callados.push(format!("{tabla}, texto {n}, byte {}", k - desde)),
                }
                std::fs::write(&copia, &m).unwrap();
                if copies(&p).unwrap().iter().any(|c| c.kind == "daily") || copy_if_due(&p).is_ok_and(|c| c.is_some()) {
                    callados.push(format!("{tabla}: se ofrece o se hace una copia así"));
                }
                for f in std::fs::read_dir(&d).unwrap() {
                    std::fs::remove_file(f.unwrap().path()).unwrap();
                }
            }
        }
        std::fs::write(&p, &b).unwrap();
        assert!(dichos >= antes + 3 || !callados.is_empty(), "{tabla}: no se ha llegado a cambiar ningún texto suyo");
    }
    assert!(callados.is_empty(), "{} callados: {:?}", callados.len(), &callados[..callados.len().min(8)]);
    std::fs::write(&p, &b).unwrap();
    assert!(Library::open(&p).is_ok(), "la buena no se abre");
}

/// Lo demás de una fila: de qué tipo es el texto, la huella misma, una fecha, una nota, una ruta.
#[test]
fn t091_lo_que_no_es_un_texto_tampoco() {
    let d = dir("tipo");
    let p = d.join("biblioteca.sqlite");
    for sql in [
        "UPDATE versions SET document = CAST(document AS BLOB) WHERE id = 1",
        "UPDATE rolls SET shared = NULL",
        "UPDATE recipes SET checksum = NULL",
        "UPDATE history SET checksum = checksum + 1 WHERE seq = 2",
        "UPDATE history SET created_at = created_at + 36 WHERE seq = 2",
        "UPDATE frames SET rating = 5 WHERE id = 1",
        "UPDATE photos SET path = '/fotos/0009.tif' WHERE id = 1",
    ] {
        let _ = std::fs::remove_file(&p);
        hacer(&p);
        let c = Connection::open(&p).unwrap();
        let disparadores: Vec<String> = c
            .prepare("SELECT name FROM sqlite_schema WHERE type = 'trigger'")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|x| x.unwrap())
            .collect();
        for t in disparadores {
            c.execute_batch(&format!("DROP TRIGGER {t}")).unwrap();
        }
        c.execute_batch(sql).unwrap();
        drop(c);
        assert!(matches!(Library::open(&p), Err(Error::LibraryDamaged(_))), "{sql}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 40, ..ProptestConfig::default() })]

    /// S2: hagan lo que hagan las órdenes de la biblioteca, después se vuelve a abrir.
    #[test]
    fn t091_ninguna_falsa_alarma(ordenes in prop::collection::vec((0..23u8, 0..6usize, 0..40u32), 1..60)) {
        let d = dir(&format!("azar-{:?}", std::thread::current().id()).replace(['(', ')'], ""));
        let p = d.join("biblioteca.sqlite");
        hacer(&p);
        let lib = Library::open(&p).unwrap();
        let elegir = |v: Vec<i64>, k: usize| (!v.is_empty()).then(|| v[k % v.len()]);
        let mut n = 0;
        for (que, k, x) in ordenes {
            n += 1;
            let ev = f64::from(x) * 0.05 - 1.0;
            let fotos: Vec<i64> = lib.frames(None).unwrap().iter().map(|f| f.id).collect();
            let foto = elegir(fotos.clone(), k);
            let version = foto.and_then(|f| elegir(lib.versions(f).unwrap().iter().map(|v| v.id).collect(), x as usize));
            let receta = elegir(lib.recipes().unwrap().iter().map(|r| r.id).collect(), k);
            let mascara = elegir(lib.mask_effects().unwrap().iter().map(|r| r.id).collect(), k);
            let carrete = elegir(lib.rolls().unwrap().iter().map(|r| r.id).collect(), k);
            // Las que se niegan (un nombre repetido, una versión que es la última) no son el asunto: que no estropeen nada, sí.
            match que {
                0 | 1 => { let _ = foto.map(|f| lib.save_edit_step(f, &doc(ev), Some("Exposición"))); }
                2 => { let _ = foto.map(|f| lib.create_version(f, &format!("V{n}"), &doc(ev))); }
                3 => { let _ = foto.map(|f| lib.remove_frames(&[f])); }
                4 => { let _ = lib.restore_frames(&[k as i64 + 1]); }
                5 => { let _ = carrete.map(|r| {
                    let Document::V2(d) = doc(ev) else { unreachable!() };
                    lib.set_roll_shared(r, (x % 3 > 0).then_some(&d.interpretation))
                }); }
                6 => { let _ = lib.create_recipe(&format!("R{n}"), &doc(ev), Some(&["light".to_string()])); }
                7 => { let _ = receta.map(|r| lib.rename_recipe(r, &format!("R{n}"))); let _ = receta.map(|r| lib.set_recipe_favorite(r, x % 2 == 0)); }
                8 => { let _ = lib.create_mask_effect(&format!("M{n}"), &json!({"exposure": ev}), &None); }
                9 => { let _ = mascara.map(|r| lib.update_mask_effect(r, &json!({"contrast": x + 1}))); }
                10 => { let _ = lib.create_export_recipe(&format!("E{n}"), &json!({"format": "jpeg", "longEdge": 100 + x})); }
                11 => { let _ = version.map(|v| lib.follow_roll(v, x % 2 == 0)); }
                12 => { let _ = version.map(|v| lib.remove_version(v)); }
                13 => { let _ = lib.import(&info(10 + n), carrete); }
                14 => { let _ = carrete.map(|r| lib.remove_roll(r)); }
                15 => { let _ = lib.create_roll(&RollFields { name: format!("C{n}"), ..Default::default() }); }
                16 => { let _ = carrete.map(|r| lib.update_roll(r, &RollFields { name: format!("C{n}"), notes: Some("a contraluz".into()), ..Default::default() })); }
                17 => { let _ = foto.map(|f| lib.set_marks(&[Mark { id: f, rating: (x % 6) as u8, flag: Flag::Reject }])); }
                18 => { let _ = foto.map(|f| lib.place_frame(f, carrete, Some(i64::from(x)))); let _ = foto.map(|f| lib.set_frame_notes(f, &Some(format!("nota {x}"))));
                    let info = Datos { title: (x % 2 == 0).then(|| format!("t{x}")), ..Datos::default() };
                    let _ = foto.map(|f| lib.set_info(&[Info { id: f, info }])); }
                19 => { let _ = version.map(|v| lib.set_current_version(v)); let _ = version.map(|v| lib.rename_version(v, &format!("W{n}"))); }
                20 => { let _ = lib.set_preset_favorite("lc.film.x", x % 2 == 0); }
                21 => { let _ = receta.map(|r| lib.update_recipe(r, &doc(ev))); let _ = receta.map(|r| lib.set_recipe_folder(r, &(x % 2 == 0).then(|| format!("F{x}")))); }
                _ => { let _ = receta.map(|r| lib.remove_recipe(r)); let _ = mascara.map(|r| lib.rename_mask_effect(r, &format!("M{n}"))); }
            }
        }
        drop(lib);
        let otra = Library::open(&p);
        prop_assert!(otra.is_ok(), "{:?}", otra.err());
        drop(otra);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
