//! I13.5, G1 (DT044): el recorte, el enderezado, el giro y el volteo, contra Lightcraft. Criterio escrito antes
//! (`docs/ROADMAP.md`): las mismas secuencias de órdenes en su `Session` (el oráculo, `oraculo_lightcraft recorte`) y
//! aquí dan el mismo recorte, la misma orientación, la misma geometría y las mismas reparaciones (máscaras, puntos de
//! clonar, ojos rojos: giran con la foto) tras cada orden, y fallan las mismas.
//!
//! Diferencias aprobadas, escritas antes de comparar: **ninguna en los estados** (igualdad exacta de los números); los
//! textos de los errores no se comparan (los de CedarLabs van en español), sólo que haya error.

use std::collections::BTreeMap;

use cedar_develop::recorte::{self, ORDENES};
use cedar_develop::{Develop, LIGHTCRAFT_REV};
use lightcraft_develop::DevelopSettings;
use serde_json::{Value, json};

fn tabla() -> Value {
    let t = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/oraculo_recorte.json"))
        .expect("la tabla del oráculo");
    serde_json::from_str(&t).expect("json")
}

fn estado(d: &DevelopSettings) -> Value {
    json!({
        "crop": d.crop, "orientation": d.orientation, "geometry": d.geometry,
        "masks": d.masks, "spots": d.spots, "red_eye": d.red_eye,
    })
}

#[test]
fn g1_las_ordenes_de_recorte_son_las_de_lightcraft() {
    let t = tabla();
    assert_eq!(t["lightcraft"], LIGHTCRAFT_REV, "la tabla es de otra rev de Lightcraft");
    let casos = t["casos"].as_array().expect("casos");
    let mut diferencias = Vec::new();
    // por orden: (pasos, errores)
    let mut cuenta: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (i, c) in casos.iter().enumerate() {
        let (ancho, alto) = (c["ancho"].as_u64().unwrap() as u32, c["alto"].as_u64().unwrap() as u32);
        // un revelado entero, o varios guardados uno tras otro (como `set_develop` en el oráculo)
        let pedidos = c["inicial"].as_array().cloned().unwrap_or_else(|| vec![c["inicial"].clone()]);
        let mut inicial = DevelopSettings::default();
        for v in pedidos {
            let pedido: DevelopSettings = serde_json::from_value(v).expect("inicial");
            inicial = recorte::guardar(ancho, alto, &inicial, pedido);
        }
        if estado(&inicial) != c["estado0"] {
            diferencias.push(format!("caso {i}, estado inicial: {} frente a {}", estado(&inicial), c["estado0"]));
        }
        let mut doc = Develop { develop: inicial, ..Develop::neutral() };
        for (j, p) in c["pasos"].as_array().unwrap().iter().enumerate() {
            let orden = p["orden"].as_str().unwrap();
            assert!(ORDENES.contains(&orden), "la tabla trae una orden que no está en ORDENES: {orden}");
            let r = recorte::aplicar(&doc, ancho, alto, orden, &p["params"]);
            let e = cuenta.entry(orden.to_string()).or_default();
            e.0 += 1;
            e.1 += usize::from(r.is_err());
            if r.is_err() != p["error"].as_bool().unwrap() {
                diferencias.push(format!("caso {i} paso {j} {orden} {}: error {:?}", p["params"], r.as_ref().err()));
            }
            if let Ok(d) = r {
                doc = d;
            }
            if estado(&doc.develop) != p["estado"] {
                diferencias.push(format!(
                    "caso {i} paso {j} {orden} {}:\n  CedarLabs  {}\n  Lightcraft {}",
                    p["params"],
                    estado(&doc.develop),
                    p["estado"]
                ));
            }
        }
    }
    assert!(diferencias.is_empty(), "{} diferencias:\n{}", diferencias.len(), diferencias.join("\n"));
    // la tabla que se juzgó, contada: si se regenera con otro sorteo, se ve aquí
    let total: usize = cuenta.values().map(|c| c.0).sum();
    let errores: usize = cuenta.values().map(|c| c.1).sum();
    assert_eq!((casos.len(), total, errores), (528, 1863, 333), "{cuenta:?}");
    // cada orden se ejercitó, y las que pueden fallar fallaron alguna vez
    for o in ORDENES {
        let (n, e) = cuenta.get(*o).copied().unwrap_or_default();
        assert!(n >= 30, "{o}: sólo {n} pasos");
        if o.starts_with("crop.") && !matches!(*o, "crop.reset" | "crop.rotateAspect") {
            assert!(e > 0 && e < n, "{o}: {e} errores de {n}");
        }
    }
}

#[test]
fn g1_una_orden_desconocida_es_un_error_y_no_toca_el_documento() {
    let doc = Develop::neutral();
    assert!(recorte::aplicar(&doc, 3000, 2000, "crop.nada", &json!({})).is_err());
    assert!(recorte::aplicar(&doc, 3000, 2000, "crop.set", &json!({"rect": [0.1, 0.1, 0.11, 0.11]})).is_err());
}

#[test]
fn g1_el_marco_sigue_a_la_orientacion() {
    let mut d = DevelopSettings::default();
    assert_eq!(recorte::marco(3000, 2000, &d), (3000.0, 2000.0));
    d.orientation = d.orientation.rotated(true);
    assert_eq!(recorte::marco(3000, 2000, &d), (2000.0, 3000.0));
    assert_eq!(recorte::marco(0, 0, &d), (1.0, 1.0));
}

fn ruta(n: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(n)
}

fn exportar(s: &cedar_develop::Session, doc: &Develop, nombre: &str) -> (u32, u32, Vec<u16>) {
    use cedar_develop::Document;
    use cedar_develop::salida::ExportOptions;
    use cedar_engine::codec::ExportFormat;
    use cedar_engine::image::Pixels;
    let dir = std::env::temp_dir().join(format!("cedar-recorte-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dest = dir.join(nombre);
    let no = std::sync::atomic::AtomicBool::new(false);
    let o = ExportOptions::default();
    s.export_with_options(&Document::from(doc.clone()), &dest, ExportFormat::Tiff16, None, &o, &no).unwrap();
    let r = cedar_engine::pipeline::Session::open(&dest).unwrap();
    let i = r.image();
    let Pixels::U16(p) = &i.pixels else { panic!("16 bits") };
    (i.width, i.height, p.clone())
}

/// De punta a punta (criterio de G1): lo recortado con las órdenes llega al fichero. Sin ángulo, la exportación recortada
/// es, píxel a píxel, el trozo de la exportación entera; con ángulo, sale del tamaño del recorte; girar un cuarto de
/// vuelta cambia el ancho por el alto, y voltear pone el último píxel de la fila el primero.
#[test]
fn g1_el_recorte_llega_a_la_exportacion() {
    let s = cedar_develop::Session::open(&ruta("p3_16.tif")).unwrap();
    let (w, h) = (s.engine().image().width, s.engine().image().height);
    assert_eq!((w, h), (240, 160));
    let neutro = Develop::neutral();
    let (we, he, entera) = exportar(&s, &neutro, "entera.tif");
    assert_eq!((we, he), (240, 160));

    let doc = recorte::aplicar(&neutro, w, h, "crop.set", &json!({"rect": [0.25, 0.25, 0.75, 0.75]})).unwrap();
    let (wr, hr, recortada) = exportar(&s, &doc, "recortada.tif");
    assert_eq!((wr, hr), (120, 80));
    let canales = entera.len() / (240 * 160);
    for y in 0..80usize {
        let fila = |v: &[u16], ancho: usize, x0: usize, yy: usize| {
            v[(yy * ancho + x0) * canales..(yy * ancho + x0 + 120) * canales].to_vec()
        };
        assert_eq!(fila(&recortada, 120, 0, y), fila(&entera, 240, 60, y + 40), "fila {y}");
    }

    // enderezar conserva el recorte si cabe girado (el del centro cabe); el de la foto entera no, y encoge
    let girada = recorte::aplicar(&neutro, w, h, "crop.straighten", &json!({"angle": 10.0})).unwrap();
    let px = girada.develop.crop.geometry.rect_px(240.0, 160.0);
    let (wg, hg, _) = exportar(&s, &girada, "girada.tif");
    assert!(
        (wg as f64 - px.width()).abs() <= 1.0 && (hg as f64 - px.height()).abs() <= 1.0,
        "{wg} × {hg} frente al recorte de {:.1} × {:.1}",
        px.width(),
        px.height()
    );
    assert!(wg < 240 && hg < 160, "enderezar la foto entera encoge el recorte para que quepa: {wg} × {hg}");

    let cuarto = recorte::aplicar(&neutro, w, h, "photo.rotateRight", &json!({})).unwrap();
    assert_eq!(exportar(&s, &cuarto, "cuarto.tif").0, 160);
    let volteada = recorte::aplicar(&neutro, w, h, "photo.flipHorizontal", &json!({})).unwrap();
    let (_, _, v) = exportar(&s, &volteada, "volteada.tif");
    assert_eq!(
        &v[..canales],
        &entera[239 * canales..240 * canales],
        "volteada, el primer píxel es el último de la fila"
    );
}

/// Las proporciones que añade CedarLabs (T049): el recorte más grande que cabe, a lo ancho en una foto apaisada y a lo alto
/// en una vertical, y las diez de Lightcraft, delante y como estaban.
#[test]
fn t049_las_proporciones_de_papel_y_de_cine() {
    // id y ancho entre alto, escritos aquí y no leídos del código
    const NUEVAS: [(&str, f64); 8] = [
        ("13x18", 18.0 / 13.0),
        ("210x297", 297.0 / 210.0),
        ("1.19x1", 1.19),
        ("11x8", 1.375),
        ("1.66x1", 1.66),
        ("1.85x1", 1.85),
        ("2.39x1", 2.39),
        ("65x24", 65.0 / 24.0),
    ];
    let ids: Vec<&str> = recorte::PROPORCIONES.iter().map(|p| p.id).collect();
    assert_eq!(ids[..10], ["free", "original", "1x1", "4x5", "8.5x11", "5x7", "2x3", "4x3", "16x9", "16x10"]);
    assert_eq!(ids[10..], NUEVAS.map(|(id, _)| id));
    for (id, razon) in NUEVAS {
        for (w, h) in [(6000_u32, 4000_u32), (4000, 6000)] {
            let d = recorte::aplicar(&Develop::neutral(), w, h, "crop.aspect", &json!({"aspect": id})).unwrap();
            let r = d.develop.crop.geometry.rect_px(f64::from(w), f64::from(h));
            let (largo, corto) = (r.width().max(r.height()), r.width().min(r.height()));
            assert!((largo / corto - razon).abs() < 1e-3, "{id} en {w}×{h}: {largo:.1}×{corto:.1}, y es {razon:.4}");
            assert_eq!(r.width() > r.height(), w > h, "{id} en {w}×{h}: la orientación");
            // toca los dos bordes de la foto: no cabe uno mayor
            let lleno = (r.width() / f64::from(w)).max(r.height() / f64::from(h));
            assert!((lleno - 1.0).abs() < 1e-9, "{id} en {w}×{h}: ocupa {lleno}");
        }
    }
    // el nombre se busca a menos del 0,4 % (`VistaRecorte.nombreProporcion`): ninguna a esa distancia de otra
    let razones: Vec<(&str, f64)> = recorte::PROPORCIONES[2..]
        .iter()
        .map(|p| {
            let (x, y) = p.id.split_once('x').unwrap();
            let r = x.parse::<f64>().unwrap() / y.parse::<f64>().unwrap();
            (p.id, r.max(1.0 / r))
        })
        .collect();
    for (i, (a, x)) in razones.iter().enumerate() {
        for (b, y) in &razones[i + 1..] {
            assert!((x - y).abs() / y > 0.0045, "{a} y {b} se llamarían igual: {x:.4} y {y:.4}");
        }
    }
}
