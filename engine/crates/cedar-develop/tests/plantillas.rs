//! Nombres, subcarpetas y destino de la exportación (I13.4, X8, DT042): contra la tabla de Lightcraft (su `file_name_for`
//! y su `subfolder_for` por `prepare_batch`, `engine/fixtures/oraculo_plantillas.json`), con las diferencias aprobadas
//! antes de comparar; y de punta a punta, un lote con plantilla, subcarpeta y carretes deja en disco los nombres esperados,
//! y «junto al original» nunca escribe sobre él.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use cedar_develop::lote::{Batch, BatchExtras, BatchItem, BatchReport, Conflict, Film, Outcome, export_batch_with};
use cedar_develop::nombres::{Facts, Naming, file_name_for, subfolder_for, template_error};
use cedar_develop::receta::ExportSettings;
use cedar_develop::{Develop, Document};
use cedar_engine::codec::ExportFormat;
use serde_json::{Value, json};

fn fx(nombre: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(nombre)
}

fn tabla() -> Value {
    serde_json::from_slice(&std::fs::read(fx("oraculo_plantillas.json")).expect("la tabla del oráculo")).expect("json")
}

/// Lo que sabe Lightcraft de cada foto de la tabla, como lo sabría CedarLabs: el nombre y la carpeta salen de la ruta, y la
/// fecha es la de captura o, sin ella, la que Lightcraft usa en su lugar.
fn hechos(f: &Value) -> Facts {
    let mut x = Facts::of_path(Path::new(f["path"].as_str().unwrap()));
    x.date = f["captured"].as_str().unwrap_or_else(|| f["imported"].as_str().unwrap()).into();
    let t = |k: &str| f[k].as_str().unwrap().to_string();
    (x.camera, x.lens, x.title, x.creator) = (t("camera"), t("lens"), t("title"), t("creator"));
    x.iso = f["iso"].as_u64().map(|v| v as u32);
    x
}

/// La regla de Lightcraft para los nombres de dispositivo de Windows (su `sync::asks_the_disk`), que CedarLabs no porta
/// (DT039, 6; DT042, 4): con ella se predice, a partir del nuestro, el nombre que da Lightcraft.
fn dispositivo(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end_matches(' ').to_ascii_lowercase();
    let numbered = ["com", "lpt"].iter().any(|port| {
        let mut rest = stem.strip_prefix(port).unwrap_or_default().chars();
        matches!((rest.next(), rest.next()), (Some(d), None) if d.is_ascii_digit() || ['\u{b9}', '\u{b2}', '\u{b3}'].contains(&d))
    });
    numbered || ["con", "prn", "aux", "nul", "conin$", "conout$", "clock$"].contains(&stem.as_str())
}

fn con_guion(s: &str) -> String {
    let mut s = s.to_string();
    if dispositivo(&s) {
        s.insert(s.find('.').unwrap_or(s.len()), '_');
    }
    s
}

/// Las fichas de la tabla que CedarLabs no sabe llenar (DT042, 1), por su texto.
fn sin_llenar(plantilla: &str) -> bool {
    ["{typo}", "{rating}", "{hour}", "{album}"].iter().any(|f| plantilla.contains(f))
}

/// El diferencial de X8: cada nombre de la tabla es el nuestro (con el `_` de los nombres de dispositivo que pone
/// Lightcraft), y cada plantilla con una ficha que CedarLabs no sabe llenar es un error de la receta. Los que en Lightcraft
/// pasan de 255 bytes, que ningún disco admite, son los suyos recortados (DT122).
#[test]
fn x8_los_nombres_con_plantilla_son_los_de_lightcraft() {
    let t = tabla();
    assert_eq!(t["lightcraft"], cedar_develop::ORACULO_REV);
    let fotos: Vec<Facts> = t["fotos"].as_array().unwrap().iter().map(hechos).collect();
    let creador = t["creador"].as_str().unwrap();
    let (mut iguales, mut con_dispositivo, mut errores, mut recortados) = (0, 0, 0, 0);
    let mut fallos = Vec::new();
    for c in t["nombres"].as_array().unwrap() {
        let plantilla = c["plantilla"].as_str().unwrap();
        if sin_llenar(plantilla) {
            assert!(template_error(plantilla, false).is_some(), "{plantilla:?} debería ser un error (DT042, 1)");
            errores += 1;
            continue;
        }
        assert_eq!(template_error(plantilla, false), None, "{plantilla:?}");
        let n = Naming {
            naming: plantilla.into(),
            start_number: c["inicio"].as_u64().unwrap() as u32,
            ..Naming::default()
        };
        let format = if c["formato"] == "jpeg" { ExportFormat::Jpeg { quality: 90 } } else { ExportFormat::Tiff16 };
        let creator = c["creador"].as_bool().unwrap().then_some(creador);
        let f = &fotos[c["foto"].as_u64().unwrap() as usize];
        let nuestro = file_name_for(&n, creator, f, c["seq"].as_u64().unwrap() as usize, format);
        let lc = c["nombre"].as_str().unwrap();
        let esperado = con_guion(&nuestro);
        if esperado != nuestro {
            con_dispositivo += 1;
        }
        let ext = nuestro.rsplit('.').next().unwrap();
        let trozo = nuestro.strip_suffix(ext).and_then(|s| s.strip_suffix('.')).unwrap();
        if esperado == lc {
            iguales += 1;
        } else if lc.len() > 255 && lc.ends_with(ext) && lc.starts_with(trozo) && (240..=248).contains(&nuestro.len()) {
            recortados += 1;
        } else {
            fallos.push(format!("{plantilla:?} foto {} → CedarLabs {nuestro:?}, Lightcraft {lc:?}", c["foto"]));
        }
    }
    assert!(fallos.is_empty(), "{} nombres distintos:\n{}", fallos.len(), fallos.join("\n"));
    // Que la tabla ejercite lo que dice.
    assert_eq!((iguales, recortados, con_dispositivo, errores), (876, 20, 56, 112), "la tabla ya no ejercita lo mismo");
}

/// Igual con las subcarpetas: la hora del lote, la de la tabla; los niveles con nombre de dispositivo, con su `_`.
#[test]
fn x8_las_subcarpetas_son_las_de_lightcraft() {
    let t = tabla();
    let fotos: Vec<Facts> = t["fotos"].as_array().unwrap().iter().map(hechos).collect();
    let creador = t["creador"].as_str().unwrap();
    let hora = t["hora_del_lote"].as_str().unwrap();
    assert_eq!(hora.len(), 16, "{hora}");
    let (mut iguales, mut con_dispositivo, mut errores, mut con_hora) = (0, 0, 0, 0);
    let mut fallos = Vec::new();
    for c in t["subcarpetas"].as_array().unwrap() {
        let plantilla = c["plantilla"].as_str().unwrap();
        if ["{typo}", "{rating}"].iter().any(|f| plantilla.contains(f)) {
            assert!(template_error(plantilla, true).is_some(), "{plantilla:?} debería ser un error (DT042, 1)");
            errores += 1;
            continue;
        }
        assert_eq!(template_error(plantilla, true), None, "{plantilla:?}");
        // Como la guarda una receta: con fichas, tal cual; sin ellas, limpia.
        let r = ExportSettings::from_params(&json!({"subfolder": plantilla})).unwrap();
        let n = Naming { start_number: c["inicio"].as_u64().unwrap() as u32, ..r.naming };
        let creator = c["creador"].as_bool().unwrap().then_some(creador);
        if plantilla.contains("{date}") || plantilla.contains("{hour}") {
            con_hora += 1;
        }
        for (i, lc) in c["subcarpetas"].as_array().unwrap().iter().enumerate() {
            let nuestro = subfolder_for(&n, creator, &fotos[i], i + 1, hora);
            let esperado: Vec<String> = nuestro.split('/').map(con_guion).collect();
            let esperado = if nuestro.is_empty() { String::new() } else { esperado.join("/") };
            if esperado != nuestro {
                con_dispositivo += 1;
            }
            if esperado == lc.as_str().unwrap() {
                iguales += 1;
            } else {
                fallos.push(format!("{plantilla:?} foto {i} → CedarLabs {nuestro:?}, Lightcraft {lc}"));
            }
        }
    }
    assert!(fallos.is_empty(), "{} subcarpetas distintas:\n{}", fallos.len(), fallos.join("\n"));
    assert_eq!((iguales, con_dispositivo, errores, con_hora), (651, 30, 6, 9), "la tabla ya no ejercita lo mismo");
}

// ── De punta a punta ────────────────────────────────────────────────────────────────────────────────────────────────

fn carpeta(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cedar-x8-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Copia un fixture como original en `dir/nombre`, con fecha de modificación el 15-jun-2024 a mediodía UTC (el 15 en
/// cualquier zona de −11 a +11 h).
fn original(dir: &Path, fixture: &str, nombre: &str) -> PathBuf {
    let p = dir.join(nombre);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::copy(fx(fixture), &p).unwrap();
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_718_452_800);
    std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
    p
}

fn neutro() -> Document {
    Document::from(Develop::neutral())
}

fn lote(items: &[BatchItem], dir: &Path, receta: Value, conflict: Conflict, x: &BatchExtras<'_>) -> BatchReport {
    let s = ExportSettings::from_params(&receta).unwrap();
    let b = Batch { items, dir, settings: &s, conflict, protect: &[], lanes: Some(2) };
    export_batch_with(&b, x, &AtomicBool::new(false), &mut |_, _| {}).unwrap()
}

fn ruta(o: &Outcome) -> PathBuf {
    match o {
        Outcome::Exported(r) => PathBuf::from(&r.path),
        o => panic!("se esperaba exportada y fue {o:?}"),
    }
}

/// Todos los ficheros bajo `dir`, relativos y ordenados.
fn arbol(dir: &Path) -> Vec<String> {
    fn bajar(base: &Path, d: &Path, v: &mut Vec<String>) {
        for e in std::fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                bajar(base, &p, v);
            } else {
                v.push(p.strip_prefix(base).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    let mut v = Vec::new();
    bajar(dir, dir, &mut v);
    v.sort();
    v
}

/// El guion de X8 en el motor: un lote con plantilla de nombre, número de inicio, subcarpeta con fichas de carrete y de
/// fecha, y la hora del lote, deja en disco exactamente los nombres esperados (escritos aquí a mano, no con el código).
#[test]
fn x8_un_lote_con_plantilla_y_subcarpeta_deja_los_nombres_esperados() {
    let o = carpeta("pl-orig");
    let out = carpeta("pl-out");
    let items = [
        BatchItem { source: original(&o, "p3_16.tif", "Carrete 12/scan 007.tif"), document: neutro() },
        BatchItem { source: original(&o, "adobe_8.tif", "Carrete 12/scan 008.tif"), document: neutro() },
        BatchItem { source: original(&o, "gris_16.png", "sueltas/IMG_0042.png"), document: neutro() },
    ];
    let films = [
        Film { roll: "Verano / Cabo".into(), frame: Some(7), emulsion: "HP5 Plus".into() },
        Film { roll: "Verano / Cabo".into(), frame: Some(8), emulsion: "HP5 Plus".into() },
        Film::default(),
    ];
    let receta = json!({
        "format": "jpeg", "colorSpace": "srgb", "longEdge": 64,
        "naming": "{carrete}_{fotograma:2}_{seq}", "startNumber": 5,
        "subfolder": "{date}/{carrete}/{date:%Y}-{emulsion}",
    });
    let rep = lote(
        &items,
        &out,
        receta,
        Conflict::Unique,
        &BatchExtras { films: &films, now: Some("2026-12-18T14:10:00"), ..BatchExtras::default() },
    );
    assert!(!rep.cancelled);
    for e in &rep.entries {
        ruta(&e.outcome);
    }
    assert_eq!(
        arbol(&out),
        [
            // la foto suelta: sin carrete, el hueco; su nombre, `__007` (seq 5 + 2)
            "20261218/2024-/__007.jpg",
            "20261218/Verano - Cabo/2024-HP5 Plus/Verano _ Cabo_07_005.jpg",
            "20261218/Verano - Cabo/2024-HP5 Plus/Verano _ Cabo_08_006.jpg",
        ]
    );
}

/// «Junto al original»: cada fichero en la carpeta de su original (más la subcarpeta), y nunca sobre él: con «numerar»,
/// un número; con «sobrescribir», el error de esa foto; con «omitir», omitida. Los originales no cambian.
#[test]
fn x8_junto_al_original_nunca_escribe_sobre_el() {
    let o = carpeta("junto-orig");
    let a = original(&o, "srgb_q90.jpg", "a/x.jpg");
    let b = original(&o, "p3_16.tif", "b/y.tif");
    let antes = [std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap()];
    let items =
        [BatchItem { source: a.clone(), document: neutro() }, BatchItem { source: b.clone(), document: neutro() }];
    let junto = json!({"format": "jpeg", "colorSpace": "srgb", "longEdge": 64, "destinationMode": "sameAsOriginal"});
    let nada = BatchExtras::default();
    // La carpeta del lote no se usa (ni se crea).
    let sin_usar = o.join("no-se-usa");
    let rep = lote(&items, &sin_usar, junto.clone(), Conflict::Unique, &nada);
    assert_eq!(ruta(&rep.entries[0].outcome), o.join("a/x-2.jpg"), "x.jpg es el original: se numera");
    assert_eq!(ruta(&rep.entries[1].outcome), o.join("b/y.jpg"));
    assert!(!sin_usar.exists());
    let rep = lote(&items, &sin_usar, junto.clone(), Conflict::Overwrite, &nada);
    assert!(matches!(&rep.entries[0].outcome, Outcome::Failed { code: 7, .. }), "{:?}", rep.entries[0]);
    assert_eq!(ruta(&rep.entries[1].outcome), o.join("b/y.jpg"), "y.jpg es del lote anterior, no un original");
    let rep = lote(&items, &sin_usar, junto.clone(), Conflict::Skip, &nada);
    assert!(matches!(&rep.entries[0].outcome, Outcome::Skipped { .. }), "{:?}", rep.entries[0]);
    // Con subcarpeta, dentro de la carpeta de cada original.
    let mut con_sub = junto;
    con_sub["subfolder"] = json!("exportadas/{folder}");
    let rep = lote(&items, &sin_usar, con_sub, Conflict::Unique, &nada);
    assert_eq!(ruta(&rep.entries[0].outcome), o.join("a/exportadas/a/x.jpg"));
    assert_eq!(ruta(&rep.entries[1].outcome), o.join("b/exportadas/b/y.jpg"));
    for (p, x) in [&a, &b].iter().zip(&antes) {
        assert!(&std::fs::read(p).unwrap() == x, "{} cambió", p.display());
    }
}

/// Las fichas de los metadatos del original, en un lote: la cámara y la fecha de la toma de un JPEG que las trae, y sin
/// fecha, la de su última modificación.
#[test]
fn x8_las_fichas_de_los_metadatos_del_original() {
    let o = carpeta("meta-orig");
    let out = carpeta("meta-out");
    let items = [
        BatchItem { source: original(&o, "meta_camara.jpg", "con/m.jpg"), document: neutro() },
        BatchItem { source: original(&o, "p3_16.tif", "sin/p.tif"), document: neutro() },
    ];
    let receta =
        json!({"format": "jpeg", "colorSpace": "srgb", "longEdge": 64, "naming": "{folder}_{date:%Y%m%d}_{camera}"});
    let rep = lote(&items, &out, receta, Conflict::Unique, &BatchExtras::default());
    let nombres: Vec<String> =
        rep.entries.iter().map(|e| ruta(&e.outcome).file_name().unwrap().to_string_lossy().into_owned()).collect();
    let m = cedar_develop::Session::open(&items[0].source).unwrap();
    let mut f = Facts::default();
    m.metadatos().para_nombres(&mut f);
    assert!(!f.camera.is_empty() && !f.date.is_empty(), "el fixture trae cámara y fecha: {f:?}");
    assert_eq!(nombres[0], "con_20260621_Nikon FM2.jpg", "{f:?}");
    assert_eq!(nombres[1], "sin_20240615_.jpg", "sin fecha de la toma, la de modificación; sin cámara, el hueco");
}

/// Una receta con una ficha que CedarLabs no sabe llenar no llega a exportar: es un error de la receta, que lo dice.
#[test]
fn x8_una_ficha_que_no_se_puede_llenar_es_un_error() {
    for (p, texto) in [
        (json!({"naming": "{name}_{rating}"}), "valoraciones"),
        (json!({"subfolder": "{album}"}), "álbumes"),
        (json!({"naming": "{nombre}"}), "«{nombre}» no es una ficha de un nombre"),
        (json!({"subfolder": "{date}/{hora}"}), "«{hora}» no es una ficha de una subcarpeta"),
    ] {
        let e = ExportSettings::from_params(&p).unwrap_err();
        assert!(e.contains(texto), "{p}: {e}");
    }
}
