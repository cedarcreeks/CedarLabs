//! I13.5, G1 (DT044): el recorte, el enderezado, el giro y el volteo, contra Lightcraft. Criterio escrito antes
//! (`docs/ROADMAP.md`): las mismas secuencias de órdenes en su `Session` (el oráculo, `oraculo_lightcraft recorte`) y
//! aquí dan el mismo recorte, la misma orientación, la misma geometría y las mismas reparaciones (máscaras, puntos de
//! clonar, ojos rojos: giran con la foto) tras cada orden, y fallan las mismas.
//!
//! Diferencias aprobadas, escritas antes de comparar: **ninguna en los estados** (igualdad exacta de los números), y desde el
//! 24-dic una en las órdenes (T074): con la foto volteada en un solo eje, girar a la derecha es en Lightcraft girar a la izquierda
//! lo que se ve, y al revés; aquí, su orden se compara con la contraria nuestra (`la_que_hace_lo_mismo`). Y otra del mismo día (T076):
//! al girar con la perspectiva puesta, Lightcraft la deja como estaba y aquí gira. En esos giros se exigen iguales el recorte, la
//! orientación y las máscaras, y la secuencia sigue desde su estado; la geometría y las reparaciones las juzga `t076_…`. Los textos de los errores no se comparan (los de CedarLabs van en español), sólo que haya error.

use std::collections::BTreeMap;

use cedar_develop::recorte::{self, ORDENES};
use cedar_develop::{Develop, ORACULO_REV};
use cedar_develop::{manos, mascaras};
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

/// La orden nuestra que hace lo que `orden` en Lightcraft con la foto como está en `d`.
fn la_que_hace_lo_mismo<'a>(orden: &'a str, d: &DevelopSettings) -> &'a str {
    match orden {
        "photo.rotateRight" if d.crop.flip_h != d.crop.flip_v => "photo.rotateLeft",
        "photo.rotateLeft" if d.crop.flip_h != d.crop.flip_v => "photo.rotateRight",
        o => o,
    }
}

#[test]
fn g1_las_ordenes_de_recorte_son_las_de_lightcraft() {
    let t = tabla();
    assert_eq!(t["lightcraft"], ORACULO_REV, "la tabla es de otra rev de Lightcraft");
    let casos = t["casos"].as_array().expect("casos");
    let mut diferencias = Vec::new();
    let (mut al_reves, mut con_perspectiva) = (0, 0);
    // por orden: (pasos, errores)
    let mut cuenta: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (i, c) in casos.iter().enumerate() {
        let (ancho, alto) = (c["ancho"].as_u64().unwrap() as u32, c["alto"].as_u64().unwrap() as u32);
        // un revelado entero, o varios guardados uno tras otro (como `set_develop` en el oráculo)
        let pedidos = c["inicial"].as_array().cloned().unwrap_or_else(|| vec![c["inicial"].clone()]);
        let mut inicial = cedar_develop::por_defecto();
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
            let nuestra = la_que_hace_lo_mismo(orden, &doc.develop);
            al_reves += usize::from(nuestra != orden);
            let r = recorte::aplicar(&doc, ancho, alto, nuestra, &p["params"]);
            let e = cuenta.entry(orden.to_string()).or_default();
            e.0 += 1;
            e.1 += usize::from(r.is_err());
            if r.is_err() != p["error"].as_bool().unwrap() {
                diferencias.push(format!("caso {i} paso {j} {orden} {}: error {:?}", p["params"], r.as_ref().err()));
            }
            if let Ok(d) = r {
                doc = d;
            }
            let suyo = &p["estado"];
            let nuestro = estado(&doc.develop);
            if orden.starts_with("photo.rotate") && nuestro["geometry"] != suyo["geometry"] {
                con_perspectiva += 1;
                for k in ["crop", "orientation", "masks"] {
                    if nuestro[k] != suyo[k] {
                        diferencias
                            .push(format!("caso {i} paso {j} {orden}, {k}: {} frente a {}", nuestro[k], suyo[k]));
                    }
                }
                let de = |k: &str| suyo[k].clone();
                let d = &mut doc.develop;
                d.geometry = serde_json::from_value(de("geometry")).expect("geometría");
                d.spots = serde_json::from_value(de("spots")).expect("puntos");
                d.red_eye = serde_json::from_value(de("red_eye")).expect("ojos");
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
    assert_eq!(
        (al_reves, con_perspectiva),
        (17, 28),
        "giros con la foto volteada en un solo eje, y con la perspectiva puesta"
    );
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
    let mut d = cedar_develop::por_defecto();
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

fn todas_las_orientaciones() -> Vec<lightcraft_geom::Orientation> {
    use lightcraft_geom::Orientation;
    let giros = |o: Orientation| std::iter::successors(Some(o), |o| Some(o.rotated(true))).take(4);
    giros(Orientation::Normal).chain(giros(Orientation::Normal.flipped_h())).collect()
}

/// T074: girar a la derecha es girar a la derecha lo que se ve, volteada o no: lo de arriba queda a la derecha. En las 8
/// orientaciones y los 4 volteos, con recorte y ángulo, punto a punto; y a la izquierda, al revés.
#[test]
fn t074_girar_gira_lo_que_se_ve() {
    use lightcraft_geom::Point;
    use lightcraft_pipeline::geometry::Frame;
    let (w, h) = (3000u32, 2000u32);
    // dónde se ve un punto de la foto tal como está guardada
    let se_ve = |d: &DevelopSettings, x: f64, y: f64| {
        let (x, y) = d.orientation.map(x, y, 1.0, 1.0);
        Frame::new(w as usize, h as usize, d, true).norm_to_out(1, 1).apply(Point::new(x, y))
    };
    for (i, o) in todas_las_orientaciones().into_iter().enumerate() {
        for (flip_h, flip_v) in [(false, false), (true, false), (false, true), (true, true)] {
            for angulo in [0.0, 7.5] {
                let mut d = DevelopSettings { orientation: o, ..Default::default() };
                (d.crop.flip_h, d.crop.flip_v) = (flip_h, flip_v);
                d.crop.geometry.rect = lightcraft_geom::Rect { x0: 0.2, y0: 0.1, x1: 0.7, y1: 0.8 };
                d.crop.geometry.angle = angulo;
                let doc = Develop { develop: d, ..Develop::neutral() };
                for (orden, derecha) in [("photo.rotateRight", true), ("photo.rotateLeft", false)] {
                    let g = recorte::aplicar(&doc, w, h, orden, &json!({})).unwrap();
                    for (x, y) in [(0.3, 0.2), (0.6, 0.35), (0.45, 0.7)] {
                        let (a, b) = (se_ve(&doc.develop, x, y), se_ve(&g.develop, x, y));
                        let va = if derecha { (1.0 - a.y, a.x) } else { (a.y, 1.0 - a.x) };
                        assert!(
                            (b.x - va.0).abs() < 1e-9 && (b.y - va.1).abs() < 1e-9,
                            "{orden}, orientación {i} {o:?}, volteo {flip_h} {flip_v}, {angulo}°: {a:?} → {b:?}, y tocaba {va:?}"
                        );
                    }
                }
            }
        }
    }
}

/// Y en los píxeles, con una máscara: la foto volteada y girada a la derecha es la volteada, girada.
#[test]
fn t074_girar_volteada_en_los_pixeles() {
    let s = cedar_develop::Session::open(&ruta("p3_16.tif")).unwrap();
    let (w, h) = (s.engine().image().width, s.engine().image().height);
    let mut d = recorte::aplicar(&Develop::neutral(), w, h, "photo.flipHorizontal", &json!({})).unwrap();
    let sin = exportar(&s, &d, "t074_sin.tif").2;
    // un degradado en diagonal, que gire con la foto
    let (desde, hasta) = ([0.1, 0.2], [0.6, 0.9]);
    let a = manos::Arrastre { desde, hasta, alt: false, mayusculas: false, fino: false };
    let (m, id) = manos::dibujar(&d, w, h, None, "linear", &json!({}), a).unwrap();
    d = mascaras::aplicar(&m, w, h, id, "mask.adjust", &json!({"values": {"exposure": 1.0}})).unwrap().0;
    let (wa, ha, a) = exportar(&s, &d, "t074_antes.tif");
    let g = recorte::aplicar(&d, w, h, "photo.rotateRight", &json!({})).unwrap();
    let (wb, hb, b) = exportar(&s, &g, "t074_girada.tif");
    assert_eq!((wb, hb), (ha, wa));
    assert!(sin.iter().zip(&a).any(|(x, y)| x.abs_diff(*y) > 5000), "la máscara no se nota");
    let canales = a.len() / (wa * ha) as usize;
    let (wa, ha) = (wa as usize, ha as usize);
    let mut peor = 0;
    for y in 0..ha {
        for x in 0..wa {
            for c in 0..canales {
                // lo de arriba a la izquierda queda arriba a la derecha
                let (p, q) = (a[(y * wa + x) * canales + c], b[(x * ha + (ha - 1 - y)) * canales + c]);
                peor = peor.max(p.abs_diff(q));
            }
        }
    }
    assert!(peor <= 8, "hasta {peor} niveles de 65.535");
}

/// T076: girar gira también la perspectiva, la que guardó un modo automático y la de los deslizadores. Documentos al azar: cada punto de
/// la foto cae donde toca en la vista girada, un punto de clonar sigue sobre lo que tapaba, y desgirar o dar la vuelta entera lo
/// devuelven.
#[test]
fn t076_girar_gira_la_perspectiva() {
    use lightcraft_geom::{Homography, Point};
    use lightcraft_pipeline::geometry::Frame;
    let mut semilla = 0x0076_0001u64;
    let mut azar = |a: f64, b: f64| {
        semilla = semilla.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        a + (b - a) * ((semilla >> 33) as f64 / (1u64 << 31) as f64)
    };
    let (mut peor, mut peor_punto, mut lo_que_seria, mut con_las_dos) = (0f64, 0f64, 0f64, 0);
    for i in 0..400 {
        let (w, h) = [(3000u32, 2000u32), (2000, 3000), (1200, 1801)][i % 3];
        let lado = f64::from(w.max(h));
        let mut d = DevelopSettings { orientation: todas_las_orientaciones()[i % 8], ..Default::default() };
        (d.crop.flip_h, d.crop.flip_v) = (azar(0.0, 1.0) < 0.5, azar(0.0, 1.0) < 0.5);
        let (x, y) = (azar(0.0, 0.3), azar(0.0, 0.3));
        d.crop.geometry.rect = lightcraft_geom::Rect { x0: x, y0: y, x1: x + 0.6, y1: y + 0.6 };
        d.crop.geometry.angle = azar(-15.0, 15.0);
        // uno solo, o todos
        let g = &mut d.geometry;
        let todos = i % 2 == 0;
        let pone = |k: usize| todos || i / 2 % 7 == k;
        let mut v = |k: usize, tope: f64| if pone(k) { azar(-tope, tope) } else { 0.0 };
        (g.vertical, g.horizontal, g.rotate) = (v(0, 60.0), v(1, 60.0), v(2, 8.0));
        (g.aspect, g.scale) = (v(3, 40.0), 100.0 + v(4, 20.0));
        (g.offset_x, g.offset_y) = (v(5, 20.0), v(6, 20.0));
        con_las_dos += usize::from(g.vertical != 0.0 && g.horizontal != 0.0);
        if i % 3 != 0 {
            g.upright = lightcraft_develop::Upright::Full;
            let mut e = |a: f64| azar(-a, a);
            g.upright_transform =
                Some(Homography([1.0 + e(0.1), e(0.1), e(0.1), e(0.1), 1.0 + e(0.1), e(0.1), e(0.2), e(0.2), 1.0]));
        }
        let punto = Point::new(0.5 + azar(-0.2, 0.2), 0.5 + azar(-0.2, 0.2));
        d.spots.push(lightcraft_develop::Spot { points: vec![punto], ..Default::default() });
        let doc = Develop { develop: d, ..Develop::neutral() };
        // dónde se ve un punto de la foto como está guardada, en píxeles de la vista desde su centro
        let se_ve = |d: &DevelopSettings, x: f64, y: f64| {
            let m = Frame::new(w as usize, h as usize, d, true);
            let r = d.crop.geometry.rect_px(m.ow, m.oh);
            let (x, y) = d.orientation.map(x, y, 1.0, 1.0);
            let v = m.norm_to_out(1, 1).apply(m.corrected_to_transformed(Point::new(x, y)));
            ((v.x - 0.5) * r.width(), (v.y - 0.5) * r.height())
        };
        // y qué hay en la foto debajo del punto de clonar
        let tapa = |d: &DevelopSettings| {
            let p = Frame::new(w as usize, h as usize, d, true).transformed_to_corrected(d.spots[0].points[0]);
            let (x, y) = d.orientation.inverse().map(p.x, p.y, 1.0, 1.0);
            (x * f64::from(w), y * f64::from(h))
        };
        for (orden, vuelta, s) in
            [("photo.rotateRight", "photo.rotateLeft", 1.0), ("photo.rotateLeft", "photo.rotateRight", -1.0)]
        {
            let gira = |d: &Develop, orden: &str| recorte::aplicar(d, w, h, orden, &json!({})).unwrap();
            let g = gira(&doc, orden);
            let sin = {
                let mut d = g.develop.clone();
                d.geometry = doc.develop.geometry.clone();
                d
            };
            for (x, y) in [(0.35, 0.35), (0.65, 0.4), (0.5, 0.65), (0.4, 0.6)] {
                let (a, b, c) = (se_ve(&doc.develop, x, y), se_ve(&g.develop, x, y), se_ve(&sin, x, y));
                let va = (-s * a.1, s * a.0);
                let lejos = |q: (f64, f64)| (q.0 - va.0).hypot(q.1 - va.1) / lado;
                peor = peor.max(lejos(b));
                lo_que_seria = lo_que_seria.max(lejos(c));
                assert!(lejos(b) < 1e-4, "{i} {orden}: {a:?} → {b:?}, y tocaba {va:?}\n{:?}", doc.develop.geometry);
            }
            let (a, b) = (tapa(&doc.develop), tapa(&g.develop));
            let mueve = (a.0 - b.0).hypot(a.1 - b.1) / lado;
            peor_punto = peor_punto.max(mueve);
            assert!(mueve < 1e-4, "{i} {orden}: el punto de clonar pasa de {a:?} a {b:?}");
            let entera = (0..4).fold(doc.clone(), |d, _| gira(&d, orden));
            for (que, d) in [("desgirar", gira(&g, vuelta)), ("la vuelta entera", entera)] {
                let (a, b) = (estado(&doc.develop), estado(&d.develop));
                assert!(casi(&a, &b), "{i} {orden}, {que}:\n{a}\n{b}");
            }
        }
    }
    println!("a {peor:.1e} como mucho, el punto a {peor_punto:.1e}; sin girar la geometría, {lo_que_seria:.2}");
    assert!(lo_que_seria > 0.1 && con_las_dos == 200, "el caso difícil: {lo_que_seria}, {con_las_dos}");
}

/// Y en los píxeles: la foto con la perspectiva corregida, exportada girada, es la exportada sin girar, girada.
#[test]
fn t076_girar_con_perspectiva_en_los_pixeles() {
    let s = cedar_develop::Session::open(&ruta("p3_16.tif")).unwrap();
    let (w, h) = (s.engine().image().width, s.engine().image().height);
    let geometria =
        json!({"geometry": {"vertical": 40.0, "horizontal": -25.0, "aspect": 15.0, "scale": 110.0, "offset_x": 5.0}});
    let develop: DevelopSettings = serde_json::from_value(geometria).unwrap();
    let d = Develop { develop, ..Develop::neutral() };
    let (wa, ha, a) = exportar(&s, &d, "t076_antes.tif");
    let g = recorte::aplicar(&d, w, h, "photo.rotateRight", &json!({})).unwrap();
    let mut sin = g.clone();
    sin.develop.geometry = d.develop.geometry.clone();
    let canales = a.len() / (wa * ha) as usize;
    // cuánto cambia de media un píxel, en niveles de 65.535
    let lejos = |d: &Develop, nombre: &str| {
        let (wb, hb, b) = exportar(&s, d, nombre);
        assert_eq!((wb, hb), (ha, wa));
        let (wa, ha) = (wa as usize, ha as usize);
        let mut suma = 0f64;
        for y in 0..ha {
            for x in 0..wa {
                for c in 0..canales {
                    let (p, q) = (a[(y * wa + x) * canales + c], b[(x * ha + (ha - 1 - y)) * canales + c]);
                    suma += f64::from(p.abs_diff(q));
                }
            }
        }
        suma / a.len() as f64
    };
    let (con, sin) = (lejos(&g, "t076_girada.tif"), lejos(&sin, "t076_sin.tif"));
    println!("{con:.2} niveles de media; sin girar la geometría, {sin:.0}");
    assert!(con < 5.0 && sin > 1000.0, "{con:.2} niveles de media; sin girar la geometría, {sin:.0}");
}

/// Los mismos campos, con los números a 1e-6.
fn casi(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 1e-6,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| casi(a, b)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, a)| y.get(k).is_some_and(|b| casi(a, b)))
        }
        _ => a == b,
    }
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
