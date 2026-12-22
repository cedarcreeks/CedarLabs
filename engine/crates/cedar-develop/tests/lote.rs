//! Exportar por lotes (I13.4, X5, DT039), de punta a punta sobre ficheros de verdad: cada fichero del lote es la
//! exportación suelta de su foto, con 1, 2 y 4 carriles; las tres políticas con un fichero que ya está; nunca sobre un
//! original; cancelar a mitad no deja temporales ni ficheros a medias; un fallo no para el lote; y los nombres, como los
//! de Lightcraft (su tabla, `engine/fixtures/oraculo_nombres.json`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use cedar_develop::lote::{Batch, BatchItem, BatchReport, Conflict, Outcome, export_batch, file_name_for};
use cedar_develop::receta::{ExportSettings, builtin_export_recipes};
use cedar_develop::{Develop, Document, Session};
use cedar_engine::codec::ExportFormat;
use serde_json::{Value, json};

fn fx(nombre: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(nombre)
}

/// Una carpeta vacía y propia de este test.
fn carpeta(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cedar-lote-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Copia un fixture como original en `dir/nombre`.
fn original(dir: &Path, fixture: &str, nombre: &str) -> PathBuf {
    let p = dir.join(nombre);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::copy(fx(fixture), &p).unwrap();
    p
}

fn neutro() -> Document {
    Document::from(Develop::neutral())
}

fn editado() -> Document {
    let base = Develop::neutral();
    let mut v = serde_json::to_value(&base.develop).unwrap();
    v["exposure"] = json!(0.4);
    Document::from(Develop { develop: serde_json::from_value(v).unwrap(), ..base })
}

fn no() -> AtomicBool {
    AtomicBool::new(false)
}

/// La exportación suelta de una foto con la receta: lo que tiene que ser su fichero del lote.
fn suelta(it: &BatchItem, receta: &Value, tag: &str) -> Vec<u8> {
    let d = carpeta(&format!("suelta-{tag}"));
    let dest = d.join("x.out");
    Session::open(&it.source).unwrap().export_recipe(&it.document, &dest, receta, &no()).unwrap();
    let b = std::fs::read(&dest).unwrap();
    let _ = std::fs::remove_dir_all(&d);
    b
}

/// Lo que hay en una carpeta, ordenado por nombre, ocultos incluidos (un temporal empieza por punto).
fn contenido(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap())
        })
        .collect();
    v.sort();
    v
}

fn lote(items: &[BatchItem], dir: &Path, s: &ExportSettings, conflict: Conflict, lanes: Option<usize>) -> BatchReport {
    let b = Batch { items, dir, settings: s, conflict, protect: &[], lanes };
    export_batch(&b, &no(), &mut |_, _| {}).unwrap()
}

fn exportado(o: &Outcome) -> &cedar_engine::pipeline::ExportReport {
    match o {
        Outcome::Exported(r) => r,
        o => panic!("se esperaba exportada y fue {o:?}"),
    }
}

fn nombre_de(r: &cedar_engine::pipeline::ExportReport) -> String {
    Path::new(&r.path).file_name().unwrap().to_string_lossy().into_owned()
}

/// Diferencial (el criterio de X5): cada fichero del lote es, byte a byte, la exportación suelta de esa foto con esa
/// receta, con 1, 2 y 4 carriles; el pico de fotos a la vez no pasa del límite; y los originales no cambian.
#[test]
fn x5_cada_fichero_del_lote_es_su_exportacion_suelta() {
    let o = carpeta("dif-orig");
    let items: Vec<BatchItem> = [
        ("p3_16.tif", neutro()),
        ("meta_camara.jpg", editado()),
        ("srgb_q90.jpg", neutro()),
        ("adobe_8.tif", editado()),
        ("gris_16.png", editado()),
    ]
    .into_iter()
    .map(|(f, d)| BatchItem { source: original(&o, f, f), document: d })
    .collect();
    let antes: Vec<Vec<u8>> = items.iter().map(|i| std::fs::read(&i.source).unwrap()).collect();
    let recetas = [
        builtin_export_recipes()[0].params.clone(),
        json!({"format": "tiff", "bitDepth": 16, "longEdge": 300, "sharpen": "matte", "colorSpace": "rec2020"}),
    ];
    for (ri, receta) in recetas.iter().enumerate() {
        let s = ExportSettings::from_params(receta).unwrap();
        let sueltas: Vec<Vec<u8>> = items.iter().map(|it| suelta(it, receta, "dif")).collect();
        for lanes in [1, 2, 4] {
            let out = carpeta(&format!("dif-{ri}-{lanes}"));
            let rep = lote(&items, &out, &s, Conflict::Unique, Some(lanes));
            assert_eq!(rep.lanes, lanes, "receta {ri}");
            assert!(rep.peak >= 1 && rep.peak <= rep.lanes, "receta {ri}: pico {} con {lanes} carriles", rep.peak);
            assert!(!rep.cancelled);
            assert_eq!(rep.entries.len(), items.len());
            for (k, e) in rep.entries.iter().enumerate() {
                assert_eq!(e.source, items[k].source.display().to_string(), "en orden");
                let r = exportado(&e.outcome);
                let nombre = items[k].source.file_name().unwrap().to_string_lossy().into_owned();
                assert_eq!(nombre_de(r), file_name_for(&nombre, s.format), "receta {ri}, {lanes} carriles");
                assert!(
                    std::fs::read(&r.path).unwrap() == sueltas[k],
                    "receta {ri}, {lanes} carriles: {} no es su exportación suelta",
                    r.path
                );
            }
            assert_eq!(
                contenido(&out).len(),
                items.len(),
                "ni temporales ni nada más: {:?}",
                contenido(&out).iter().map(|c| &c.0).collect::<Vec<_>>()
            );
            let _ = std::fs::remove_dir_all(&out);
        }
    }
    for (it, a) in items.iter().zip(&antes) {
        assert!(&std::fs::read(&it.source).unwrap() == a, "{} cambió", it.source.display());
    }
}

/// Las tres políticas con un fichero que ya está, y dos fotos del lote con el mismo nombre (en dos carpetas): la segunda
/// se numera siempre, nunca pisa a la primera ni se omite por ella.
#[test]
fn x5_las_tres_politicas_con_un_fichero_que_ya_esta() {
    let o = carpeta("pol-orig");
    let items = [
        BatchItem { source: original(&o, "p3_16.tif", "a/foto.tif"), document: neutro() },
        BatchItem { source: original(&o, "adobe_8.tif", "b/foto.tif"), document: editado() },
    ];
    let receta = builtin_export_recipes()[0].params.clone();
    let s = ExportSettings::from_params(&receta).unwrap();
    let sueltas: Vec<Vec<u8>> = items.iter().map(|it| suelta(it, &receta, "pol")).collect();
    let viejo = b"un fichero que ya estaba".to_vec();
    for c in [Conflict::Unique, Conflict::Overwrite, Conflict::Skip] {
        let out = carpeta(&format!("pol-{c:?}"));
        std::fs::write(out.join("foto.jpg"), &viejo).unwrap();
        let rep = lote(&items, &out, &s, c, Some(2));
        let dentro = contenido(&out);
        match c {
            Conflict::Unique => {
                let r: Vec<String> = rep.entries.iter().map(|e| nombre_de(exportado(&e.outcome))).collect();
                assert_eq!(r, ["foto-2.jpg", "foto-3.jpg"]);
                assert_eq!(
                    dentro,
                    [
                        ("foto-2.jpg".into(), sueltas[0].clone()),
                        ("foto-3.jpg".into(), sueltas[1].clone()),
                        ("foto.jpg".into(), viejo.clone())
                    ]
                );
            }
            Conflict::Overwrite => {
                let r: Vec<String> = rep.entries.iter().map(|e| nombre_de(exportado(&e.outcome))).collect();
                assert_eq!(r, ["foto.jpg", "foto-2.jpg"]);
                assert_eq!(
                    dentro,
                    [("foto-2.jpg".into(), sueltas[1].clone()), ("foto.jpg".into(), sueltas[0].clone())]
                );
            }
            Conflict::Skip => {
                // La primera se omite por el que ya estaba; la segunda también: «foto.jpg» no es del lote.
                for e in &rep.entries {
                    assert!(matches!(&e.outcome, Outcome::Skipped { path } if path.ends_with("/foto.jpg")), "{e:?}");
                }
                assert_eq!(dentro, [("foto.jpg".into(), viejo.clone())]);
            }
        }
        let _ = std::fs::remove_dir_all(&out);
    }
}

/// Nunca se escribe sobre un original: los del lote y los que se pasan en `protect`. Sin pasarlo, un fichero cualquiera
/// con ese nombre sí se sobrescribe.
#[test]
fn x5_nunca_sobre_un_original() {
    let o = carpeta("orig-orig");
    let x_tif = original(&o, "p3_16.tif", "x.tif");
    let x_jpg = original(&o, "srgb_q90.jpg", "x.jpg");
    let y_tif = original(&o, "adobe_8.tif", "y.tif");
    let y_jpg = original(&o, "meta_camara.jpg", "y.jpg");
    let antes: Vec<Vec<u8>> = [&x_tif, &x_jpg, &y_tif, &y_jpg].iter().map(|p| std::fs::read(p).unwrap()).collect();
    let receta = builtin_export_recipes()[0].params.clone();
    let s = ExportSettings::from_params(&receta).unwrap();
    let items = [
        BatchItem { source: x_tif.clone(), document: neutro() },
        BatchItem { source: x_jpg.clone(), document: neutro() },
    ];
    // Con «sobrescribir», a la carpeta de los originales: las dos chocan con x.jpg, que es original.
    let rep = lote(&items, &o, &s, Conflict::Overwrite, Some(2));
    for e in &rep.entries {
        assert!(matches!(&e.outcome, Outcome::Failed { code: 7, .. }), "{e:?}");
    }
    // Con «numerar», x-2.jpg y x-3.jpg.
    let rep = lote(&items, &o, &s, Conflict::Unique, Some(2));
    let r: Vec<String> = rep.entries.iter().map(|e| nombre_de(exportado(&e.outcome))).collect();
    assert_eq!(r, ["x-2.jpg", "x-3.jpg"]);
    // y.jpg no es del lote: protegido si se pasa, y si no, un fichero más.
    let solo_y = [BatchItem { source: y_tif.clone(), document: neutro() }];
    let protect = [y_jpg.clone()];
    let b =
        Batch { items: &solo_y, dir: &o, settings: &s, conflict: Conflict::Overwrite, protect: &protect, lanes: None };
    let rep = export_batch(&b, &no(), &mut |_, _| {}).unwrap();
    assert!(matches!(&rep.entries[0].outcome, Outcome::Failed { code: 7, .. }), "{:?}", rep.entries[0]);
    for (p, a) in [&x_tif, &x_jpg, &y_tif, &y_jpg].iter().zip(&antes) {
        assert!(&std::fs::read(p).unwrap() == a, "{} cambió", p.display());
    }
    let rep = lote(&solo_y, &o, &s, Conflict::Overwrite, None);
    assert_eq!(nombre_de(exportado(&rep.entries[0].outcome)), "y.jpg", "sin protegerlo, se sobrescribe");
}

/// Cancelar a mitad: lo escrito está entero y es su exportación suelta, lo demás dice `cancelled`, y no queda ningún
/// temporal ni fichero a medias; cancelar antes de empezar no escribe nada.
#[test]
fn x5_cancelar_a_mitad_no_deja_nada_a_medias() {
    let o = carpeta("can-orig");
    let items: Vec<BatchItem> = ["p3_16.tif", "meta_camara.jpg", "srgb_q90.jpg", "adobe_8.tif", "gris_16.png"]
        .into_iter()
        .map(|f| BatchItem { source: original(&o, f, f), document: editado() })
        .collect();
    let receta = json!({"format": "tiff", "bitDepth": 16});
    let s = ExportSettings::from_params(&receta).unwrap();
    for lanes in [1, 2] {
        let out = carpeta(&format!("can-{lanes}"));
        let cancel = AtomicBool::new(false);
        let mut avisos = Vec::new();
        let b = Batch {
            items: &items,
            dir: &out,
            settings: &s,
            conflict: Conflict::Unique,
            protect: &[],
            lanes: Some(lanes),
        };
        let rep = export_batch(&b, &cancel, &mut |hechas, total| {
            avisos.push((hechas, total));
            if hechas == 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
        assert_eq!(avisos, [(1, 5)], "{lanes} carriles");
        assert!(rep.cancelled);
        let r = exportado(&rep.entries[0].outcome);
        for e in &rep.entries[1..] {
            assert!(matches!(e.outcome, Outcome::Cancelled {}), "{lanes} carriles: {e:?}");
        }
        let dentro = contenido(&out);
        assert_eq!(dentro.len(), 1, "{lanes} carriles: {:?}", dentro.iter().map(|c| &c.0).collect::<Vec<_>>());
        assert_eq!(dentro[0].0, nombre_de(r));
        assert!(dentro[0].1 == suelta(&items[0], &receta, "can"), "lo escrito está entero");
        let _ = std::fs::remove_dir_all(&out);
    }
    let out = carpeta("can-antes");
    let b = Batch { items: &items, dir: &out, settings: &s, conflict: Conflict::Unique, protect: &[], lanes: None };
    let rep = export_batch(&b, &AtomicBool::new(true), &mut |_, _| panic!("no se colocó nada")).unwrap();
    assert!(rep.cancelled && rep.entries.iter().all(|e| matches!(e.outcome, Outcome::Cancelled {})));
    assert!(contenido(&out).is_empty());
}

/// Un fallo es el informe de su foto y el lote sigue: un original que no existe y un documento de 0.1 con tamaño de
/// salida, entre dos que salen bien.
#[test]
fn x5_un_fallo_no_para_el_lote() {
    let o = carpeta("fallo-orig");
    let items = [
        BatchItem { source: o.join("no-existe.tif"), document: neutro() },
        BatchItem { source: original(&o, "p3_16.tif", "bien.tif"), document: neutro() },
        BatchItem {
            source: original(&o, "srgb_q90.jpg", "v1.jpg"),
            document: Document::V1(cedar_engine::edit::EditDocument::default()),
        },
        BatchItem { source: original(&o, "adobe_8.tif", "bien2.tif"), document: editado() },
    ];
    let s = ExportSettings::from_params(&builtin_export_recipes()[0].params).unwrap();
    let out = carpeta("fallo-out");
    let rep = lote(&items, &out, &s, Conflict::Unique, Some(2));
    assert!(
        matches!(&rep.entries[0].outcome, Outcome::Failed { code: 1, error } if error.contains("no-existe")),
        "{:?}",
        rep.entries[0]
    );
    assert!(
        matches!(&rep.entries[2].outcome, Outcome::Failed { code: 5, error } if error.contains("tamaño")),
        "{:?}",
        rep.entries[2]
    );
    assert_eq!(nombre_de(exportado(&rep.entries[1].outcome)), "bien.jpg");
    assert_eq!(nombre_de(exportado(&rep.entries[3].outcome)), "bien2.jpg");
    assert!(!rep.cancelled);
    assert_eq!(contenido(&out).len(), 2);
}

/// Los nombres, contra la tabla de Lightcraft: iguales salvo los nombres de dispositivo de Windows (DT039, diferencia 6),
/// reconocidos por el nombre del original y no por el resultado, a los que Lightcraft añade `_` antes del primer punto.
#[test]
fn x5_los_nombres_son_los_de_lightcraft() {
    let t: Value = serde_json::from_slice(&std::fs::read(fx("oraculo_nombres.json")).unwrap()).unwrap();
    assert_eq!(t["lightcraft"], "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023");
    let dispositivo = |original: &str| {
        let base = original.split('.').next().unwrap_or("").to_uppercase();
        matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (base.len() == 4
                && (base.starts_with("COM") || base.starts_with("LPT"))
                && base.ends_with(|c: char| c.is_ascii_digit()))
    };
    let (mut iguales, mut aprobadas) = (0, 0);
    for c in t["casos"].as_array().unwrap() {
        let original = c["original"].as_str().unwrap();
        for (fmt, lc) in [(ExportFormat::Jpeg { quality: 90 }, &c["jpeg"]), (ExportFormat::Tiff16, &c["tiff"])] {
            let nuestro = file_name_for(original, fmt);
            let lc = lc.as_str().unwrap();
            if dispositivo(original) {
                let i = nuestro.find('.').unwrap_or(nuestro.len());
                assert_eq!(lc, format!("{}_{}", &nuestro[..i], &nuestro[i..]), "{original:?}");
                aprobadas += 1;
            } else {
                assert_eq!(nuestro, lc, "{original:?} {fmt:?}");
                iguales += 1;
            }
        }
    }
    assert_eq!((iguales, aprobadas), (46, 6));
}

/// T037 (§18.2): cada foto de un lote se revela en el pool de fondo (QoS `utility`, `cedar_develop::fondo`), no en el pool
/// global de rayon que usa la vista; sus bytes los juzga `x5_cada_fichero_del_lote_es_su_exportacion_suelta`.
#[test]
fn t037_cada_foto_del_lote_pasa_por_el_pool_de_fondo() {
    let o = carpeta("fondo-orig");
    let items: Vec<BatchItem> = ["p3_16.tif", "srgb_q90.jpg", "gris_16.png"]
        .into_iter()
        .map(|f| BatchItem { source: original(&o, f, f), document: neutro() })
        .collect();
    let s = ExportSettings::from_params(&builtin_export_recipes()[0].params).unwrap();
    let antes = cedar_develop::fondo::trabajos_de_fondo();
    let out = carpeta("fondo-out");
    let rep = lote(&items, &out, &s, Conflict::Unique, Some(2));
    assert_eq!(rep.entries.len(), 3);
    let pasaron = cedar_develop::fondo::trabajos_de_fondo() - antes;
    assert!(pasaron >= 3, "de 3 fotos del lote, {pasaron} pasaron por el pool de fondo");
    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::remove_dir_all(&o);
}
