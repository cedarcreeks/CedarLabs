//! T080: la curva de puntos. Criterio escrito antes (`docs/PENDIENTES.md`, C1–C9).
//!
//! Diferencias con Lightcraft aprobadas, escritas antes de comparar (C1): una curva recta se guarda sin puntos, y de dos puntos
//! con la misma entrada queda uno. Ninguna más en los estados (igualdad exacta de los números).

#[path = "comun/prueba.rs"]
#[allow(dead_code)]
mod prueba;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use cedar_develop::curva::{self, CANALES, HECHAS, ORDENES};
use cedar_develop::documento::Material;
use cedar_develop::{Develop, Document, Interpretation, ORACULO_REV, Session, VIEW_SPACE, presets};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_profile;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use lightcraft_develop::{DevelopSettings, ToneCurve};
use serde_json::{Value, json};

fn tabla() -> Value {
    let t = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/oraculo_curva.json"))
        .expect("la tabla del oráculo");
    serde_json::from_str(&t).expect("json")
}

/// La curva de Lightcraft con las diferencias aprobadas.
fn esperada(v: &Value) -> ToneCurve {
    let mut c: ToneCurve = serde_json::from_value(v.clone()).expect("curva");
    for p in [&mut c.master, &mut c.red, &mut c.green, &mut c.blue] {
        p.dedup_by(|a, b| (a.x - b.x).abs() < 1e-6);
        if p.len() < 2 || p.iter().all(|q| q.x == q.y) {
            p.clear();
        }
    }
    c
}

/// Los ajustes de la tabla, en el proceso con que se hizo, el 19 (sin él serían del 1, que aplica la curva en otro sitio).
fn con(ajustes: &Value) -> Develop {
    let d: DevelopSettings = serde_json::from_value(ajustes.clone()).expect("ajustes");
    Develop {
        develop: DevelopSettings { process: lightcraft_develop::Process::V19.version(), ..d },
        ..Develop::neutral()
    }
}

#[test]
fn c1_las_ordenes_son_las_de_lightcraft() {
    let t = tabla();
    assert_eq!(t["lightcraft"], ORACULO_REV, "la tabla es de otra rev de Lightcraft");
    let mut cuenta: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut diferencias = Vec::new();
    for (i, c) in t["casos"].as_array().expect("casos").iter().enumerate() {
        let mut doc = con(&c["inicial"]);
        for (j, p) in c["pasos"].as_array().expect("pasos").iter().enumerate() {
            let orden = p["orden"].as_str().expect("orden");
            assert!(ORDENES.contains(&orden), "la tabla trae una orden que no está en ORDENES: {orden}");
            let r = curva::aplicar(&doc, orden, &p["params"]);
            let e = cuenta.entry(orden.to_string()).or_default();
            e.0 += 1;
            e.1 += usize::from(r.is_err());
            if r.is_err() != p["error"].as_bool().expect("error") {
                diferencias.push(format!("caso {i} paso {j} {orden} {}: error {:?}", p["params"], r.as_ref().err()));
            }
            if let Ok(d) = r {
                doc = d;
            }
            let (es, toca) = (&doc.develop.curve, esperada(&p["curve"]));
            if *es != toca {
                diferencias.push(format!(
                    "caso {i} paso {j} {orden} {}:\n  CedarLabs  {es:?}\n  Lightcraft {toca:?}",
                    p["params"]
                ));
            }
        }
    }
    let n = diferencias.len();
    diferencias.truncate(5);
    assert!(n == 0, "{n} diferencias; las primeras:\n{}", diferencias.join("\n"));
    println!("{cuenta:?}");
    for (orden, (veces, errores)) in &cuenta {
        assert!(*veces >= 100 && *errores >= 5, "{orden}: {veces} veces, {errores} errores: juzga poco");
    }
    assert_eq!(cuenta.len(), ORDENES.len());
}

const LADO: usize = 256;

/// Una rampa de grises en sRGB: una columna por código, y 8 filas.
fn rampa() -> Session {
    let q = |x: usize| (x as f64 / 255.0 * 65535.0).round() as u16;
    let datos: Vec<u16> = (0..LADO * 8).flat_map(|i| [q(i % LADO), q(i % LADO), q(i % LADO), u16::MAX]).collect();
    let buf = RenderBuffer { width: LADO as u32, height: 8, channels: 4, data: RenderData::U16(datos) };
    Session::from_bytes(&encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap()
}

/// Lo que sale de cada código de la rampa, en los números sobre los que actúa la curva (ProPhoto con la codificación de sRGB).
/// `None`, si toca un tope de la vista (P3): ahí recorta la vista y no se sabe qué dio la curva.
fn sale(s: &Session, d: &Develop) -> Vec<Option<[f64; 3]>> {
    let v = s
        .render(
            &Document::from(d.clone()),
            RenderRequest { max_side: 0, bits: 16, clip_overlay: false },
            &AtomicBool::new(false),
        )
        .expect("render");
    let RenderData::U16(v) = v.buffer.data else { panic!("16 bits") };
    let m = VIEW_SPACE.rgb_space().to_space(&lightcraft_color::PROPHOTO).to_f32();
    (0..LADO)
        .map(|x| {
            let n: [u16; 3] = std::array::from_fn(|c| v[(4 * LADO + x) * 4 + c]);
            if n[0] != n[1] && n.iter().any(|v| *v == 0 || *v == u16::MAX) {
                return None;
            }
            let p = n.map(|v| prueba::srgb_decodificar(v as f64 / 65535.0));
            Some(std::array::from_fn(|c| {
                prueba::srgb_codificar((0..3).map(|k| m[c][k] as f64 * p[k]).sum::<f64>().clamp(0.0, 1.0))
            }))
        })
        .collect()
}

/// Lo que dibuja el editor.
struct Dibujo {
    canales: BTreeMap<String, Vec<[f64; 2]>>,
    puntos: BTreeMap<String, Vec<[f64; 2]>>,
    zonas: Option<Vec<[f64; 2]>>,
    hecha: Option<String>,
}

fn dibujo(d: &Develop) -> Dibujo {
    let v: Value = serde_json::from_str(&curva::vista_json(d)).expect("json");
    let pares = |v: &Value| -> Vec<[f64; 2]> { serde_json::from_value(v.clone()).expect("pares") };
    let de = |k: &str| {
        v["canales"].as_array().unwrap().iter().map(|c| (c["id"].as_str().unwrap().to_string(), pares(&c[k]))).collect()
    };
    Dibujo {
        canales: de("linea"),
        puntos: de("puntos"),
        zonas: (!v["zonas"].is_null()).then(|| pares(&v["zonas"])),
        hecha: v["hecha"].as_str().map(str::to_string),
    }
}

/// La línea a la altura `x`, como la une quien la dibuja: por rectas.
fn en(linea: &[[f64; 2]], x: f64) -> f64 {
    let i = linea.partition_point(|p| p[0] < x).clamp(1, linea.len() - 1);
    let ([x0, y0], [x1, y1]) = (linea[i - 1], linea[i]);
    if x1 <= x0 { y1 } else { y0 + (y1 - y0) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0) }
}

impl Dibujo {
    /// Las zonas, la general y la del canal, una detrás de otra.
    fn valor(&self, x: f64, c: usize) -> f64 {
        let z = self.zonas.as_ref().map_or(x, |l| en(l, x));
        en(&self.canales[CANALES[c + 1]], en(&self.canales["master"], z))
    }
}

struct Azar(u64);

impl Azar {
    fn uno(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn poner(d: &Develop, canal: &str, puntos: &[[f64; 2]]) -> Develop {
    curva::aplicar(d, "develop.curve", &json!({"channel": canal, "points": puntos})).expect("curva")
}

/// La línea dibujada y lo revelado, en una rampa: el mayor error, en códigos de 255.
fn error_del_dibujo(s: &Session, d: &Develop) -> f64 {
    let (dib, v) = (dibujo(d), sale(s, d));
    let (mut peor, mut vistos) = (0f64, 0);
    for (x, p) in v.iter().enumerate().filter_map(|(x, p)| p.map(|p| (x, p))) {
        vistos += 1;
        for (c, sale) in p.iter().enumerate() {
            peor = peor.max((sale - dib.valor(x as f64 / 255.0, c)).abs() * 255.0);
        }
    }
    assert!(vistos >= LADO * 3 / 4, "sólo {vistos} códigos sin recortar en la vista: juzga poco");
    peor
}

#[test]
fn c2_la_linea_dibujada_es_la_que_se_aplica() {
    let s = rampa();
    let base = Develop::neutral();
    assert!(
        error_del_dibujo(&s, &base) < 0.5,
        "sin tocar nada, la rampa ya no sale igual: {}",
        error_del_dibujo(&s, &base)
    );
    let mut casos: Vec<(String, Develop)> = HECHAS
        .iter()
        .map(|(n, _)| (n.to_string(), curva::aplicar(&base, "curve.applyPreset", &json!({"name": n})).unwrap()))
        .collect();
    casos.push(("inversa".into(), poner(&base, "master", &[[0.0, 1.0], [1.0, 0.0]])));
    casos.push(("niveles".into(), poner(&base, "master", &[[0.1, 0.0], [0.85, 1.0]])));
    casos.push(("con esquina".into(), poner(&base, "master", &[[0.0, 0.0], [0.4, 0.1], [0.42, 0.7], [1.0, 1.0]])));
    for (i, canal) in CANALES.iter().enumerate().skip(1) {
        casos.push((
            format!("sólo {canal}"),
            poner(&base, canal, &[[0.0, 0.04], [0.5, 0.45 + 0.03 * i as f64], [1.0, 0.95]]),
        ));
    }
    let mut r = Azar(0x5eed_0080);
    for k in 0..40 {
        let mut d = base.clone();
        if k % 2 == 0 {
            for id in ["curve.highlights", "curve.lights", "curve.darks", "curve.shadows"] {
                d.set(id, (r.uno() * 120.0 - 60.0).round()).unwrap();
            }
        }
        // la general, a su aire; las de color, cerca de ella: un gris no puede salirse de lo que cabe en la vista (P3)
        let n = 3 + (r.uno() * 4.0) as usize;
        let puntos: Vec<[f64; 2]> = (0..n).map(|i| [i as f64 / (n - 1) as f64, r.uno()]).collect();
        d = poner(&d, "master", &puntos);
        for canal in &CANALES[1..] {
            let puntos = [0.0, 0.3, 0.7, 1.0].map(|x: f64| [x, (x + (r.uno() - 0.5) * 0.08).clamp(0.0, 1.0)]);
            d = poner(&d, canal, &puntos);
        }
        casos.push((format!("al azar {k}"), d));
    }
    let mut peor = (0f64, String::new());
    for (n, d) in &casos {
        let e = error_del_dibujo(&s, d);
        if e > peor.0 {
            peor = (e, n.clone());
        }
        assert!(e <= 2.0, "{n}: lo revelado se aparta {e:.2} códigos de lo dibujado");
    }
    println!("{} curvas; la peor, {} con {:.2} códigos", casos.len(), peor.1, peor.0);
}

#[test]
fn c2_el_canal_general_no_tine_un_gris() {
    let (s, mut r) = (rampa(), Azar(0x5eed_0081));
    for _ in 0..10 {
        let puntos = [0.0, 0.25, 0.5, 0.75, 1.0].map(|x| [x, r.uno()]);
        for (x, p) in sale(&s, &poner(&Develop::neutral(), "master", &puntos)).iter().flatten().enumerate() {
            let (a, b) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
            assert!((a - b) * 255.0 < 0.5, "el gris {x} sale {p:?} con {puntos:?}");
        }
    }
}

#[test]
fn c4_la_recta_deja_la_foto_como_si_no_se_hubiera_tocado() {
    let d = Develop::neutral();
    for canal in CANALES {
        for recta in [vec![[0.0, 0.0], [1.0, 1.0]], vec![[0.0, 0.0], [0.4, 0.4], [1.0, 1.0]], vec![]] {
            let tocada = poner(&d, canal, &[[0.0, 0.1], [1.0, 1.0]]);
            assert_ne!(tocada, d);
            assert_eq!(poner(&tocada, canal, &recta), d, "{canal} {recta:?}");
        }
    }
    // el mismo punto dos veces es uno, y lo que se sale del cuadro o no es un número no entra
    let p = poner(&d, "master", &[[0.5, 0.7], [0.5, 0.2], [-1.0, 2.0], [3.0, 0.5]]);
    assert_eq!(
        p.develop.curve.master.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>(),
        [[0.0, 1.0], [0.5, 0.7], [1.0, 0.5]]
    );
}

fn ruta(f: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures")).join(f)
}

/// Por dónde de la curva entra cada punto de la foto, contra `develop.targeted`. Cada uno mide sobre su propia reducción de la
/// foto (la suya, una miniatura de 512 px; la nuestra, la foto entera), así que en un borde no dan el mismo número.
#[test]
fn c6_un_punto_de_la_foto_entra_por_donde_en_lightcraft() {
    let t = tabla();
    let mut errores: Vec<(f64, String)> = Vec::new();
    let mut sesiones: BTreeMap<String, Session> = BTreeMap::new();
    for q in t["toques"].as_array().unwrap() {
        let f = q["foto"].as_str().unwrap();
        let s = sesiones.entry(f.into()).or_insert_with(|| Session::open(&ruta(f)).unwrap());
        let d = con(&q["inicial"]);
        let (canal, x, y) = (q["canal"].as_str().unwrap(), q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap());
        let v = s.curve_input(&d, canal, x, y).unwrap();
        // si cae junto a un extremo, Lightcraft mueve el extremo y no apunta la entrada
        let suyos = q["puntos"].as_array().unwrap();
        if let [_, medio, _] = suyos.as_slice() {
            errores.push(((v - medio["x"].as_f64().unwrap()).abs() * 255.0, q.to_string()));
        } else {
            assert!(!(0.035..=0.965).contains(&v), "{q}: aquí entra por {v}, lejos de los extremos");
        }
    }
    errores.sort_by(|a, b| a.0.total_cmp(&b.0));
    let n = errores.len();
    println!(
        "{n} toques; mediana {:.2}, p90 {:.2}, el peor {:.2} códigos: {}",
        errores[n / 2].0,
        errores[n * 9 / 10].0,
        errores[n - 1].0,
        errores[n - 1].1
    );
    // el criterio eran 2 códigos en 9 de cada 10; con el mismo origen salen iguales, y con medio se ve si deja de promediar 3 × 3
    assert!(n >= 150 && errores[n - 1].0 <= 0.5, "{n} toques, el peor a {:.2} códigos", errores[n - 1].0);
}

#[test]
fn c6_en_la_rampa_el_punto_cae_en_lo_que_se_pulsa() {
    let s = rampa();
    let base = Develop::neutral();
    for canal in CANALES {
        for codigo in (4..=251).step_by(13) {
            let x = (codigo as f64 + 0.5) / LADO as f64;
            let v = s.curve_input(&base, canal, x, 0.5).unwrap();
            assert!((v * 255.0 - codigo as f64).abs() <= 2.0, "{canal}: el gris {codigo} entra por {}", v * 255.0);
        }
    }
    // la curva que se mira no cuenta (si no, cada toque la movería otra vez); la de antes, sí
    let general = poner(&base, "master", &[[0.0, 0.0], [0.5, 0.8], [1.0, 1.0]]);
    let x = 128.5 / 256.0;
    assert!((s.curve_input(&general, "master", x, 0.5).unwrap() * 255.0 - 128.0).abs() <= 2.0);
    let rojo = s.curve_input(&general, "red", x, 0.5).unwrap() * 255.0;
    assert!(
        (rojo - en(&dibujo(&general).canales["master"], 128.0 / 255.0) * 255.0).abs() <= 2.0,
        "el rojo entra por {rojo}"
    );
    for (x, y) in [(-0.1, 0.5), (0.5, 1.1), (f64::NAN, 0.5)] {
        assert!(s.curve_input(&base, "master", x, y).is_err());
    }
    assert!(s.curve_input(&base, "alfa", 0.5, 0.5).is_err() && s.curve_histogram(&base, "alfa").is_err());
}

#[test]
fn el_histograma_es_el_de_lo_que_entra() {
    let s = rampa();
    let base = Develop::neutral();
    let h = s.curve_histogram(&base, "master").unwrap();
    assert_eq!((h.len(), h.iter().sum::<u32>()), (256, 256 * 8));
    // una columna por nivel: cada uno, lo mismo (con el redondeo, a un nivel de su sitio)
    for n in 1..255 {
        let cerca: u32 = h[n - 1..=n + 1].iter().sum();
        assert!((16..=32).contains(&cerca), "nivel {n}: {:?}", &h[n - 1..=n + 1]);
    }
    let c = poner(&base, "master", &[[0.0, 0.0], [0.5, 0.9], [1.0, 1.0]]);
    assert_eq!(s.curve_histogram(&c, "master").unwrap(), h, "la curva que se mira no cuenta");
    assert_ne!(s.curve_histogram(&c, "blue").unwrap(), h, "la general cuenta en las de color");
}

/// En una foto de un solo color, cada canal tiene un sitio, y es el mismo que dice el cuentagotas: los del histograma no se cruzan.
#[test]
fn el_histograma_de_cada_canal_es_el_suyo() {
    let s = Session::from_bytes(&prueba::tiff_rgb(|_| [0.55, 0.12, 0.03])).unwrap();
    let mut vistos = Vec::new();
    for canal in CANALES {
        let h = s.curve_histogram(&Develop::neutral(), canal).unwrap();
        let pico = (0..256).max_by_key(|i| h[*i]).unwrap() as f64;
        let entra = s.curve_input(&Develop::neutral(), canal, 0.5, 0.5).unwrap() * 255.0;
        assert!((pico - entra).abs() <= 1.0, "{canal}: el pico, en {pico}, y lo que hay entra por {entra}");
        vistos.push(entra);
    }
    vistos.sort_by(f64::total_cmp);
    assert!(vistos.windows(2).all(|v| v[1] - v[0] > 3.0), "los cuatro sitios se confunden: {vistos:?}");
}

#[test]
fn c8_los_presets_con_curva_la_ensenan() {
    let base = Develop::neutral();
    let mut con_curva = 0;
    for p in presets::todos() {
        let d = base.with_preset(p.id, 100.0).expect(p.id);
        let c = &d.develop.curve;
        let dib = dibujo(&d);
        for (id, puntos) in CANALES.iter().zip([&c.master, &c.red, &c.green, &c.blue]) {
            if ToneCurve::point_curve_is_identity(puntos) {
                assert_eq!(dib.puntos[*id], [[0.0, 0.0], [1.0, 1.0]], "{}", p.id);
            } else {
                con_curva += 1;
                assert_eq!(dib.puntos[*id], puntos.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>(), "{} {id}", p.id);
            }
        }
    }
    println!("{con_curva} curvas en los presets");
    assert!(con_curva >= 5, "sólo {con_curva}");
    assert_eq!(dibujo(&base).hecha.as_deref(), Some("Linear"));
    for (n, _) in HECHAS {
        let d = curva::aplicar(&base, "curve.applyPreset", &json!({"name": n})).unwrap();
        assert_eq!(dibujo(&d).hecha.as_deref(), Some(n));
        assert_eq!(dibujo(&poner(&d, "red", &[[0.0, 0.1], [1.0, 1.0]])).hecha, None);
    }
    assert_eq!(dibujo(&poner(&base, "master", &[[0.0, 0.0], [0.3, 0.2], [1.0, 1.0]])).hecha, None);
}

#[test]
fn c9_en_un_negativo() {
    let negativo = |bytes: Vec<u8>, i: Interpretation| {
        let s = Session::from_bytes(&bytes).unwrap();
        let d = Develop { interpretation: i, ..Develop::neutral() };
        let d = s.measure_negative(&d, 0.05).unwrap();
        (s, d)
    };
    let (s, d) = negativo(prueba::tiff_negativo_color(), Interpretation::negative_colour());
    assert_eq!(dibujo(&d).canales.len(), 4);
    let media = |s: &Session, d: &Develop| {
        let v = s
            .render(
                &Document::from(d.clone()),
                RenderRequest { max_side: 0, bits: 16, clip_overlay: false },
                &AtomicBool::new(false),
            )
            .unwrap();
        let RenderData::U16(v) = v.buffer.data else { panic!("16 bits") };
        let n = (v.len() / 4) as f64;
        [0, 1, 2].map(|c| v.iter().skip(c).step_by(4).map(|x| *x as f64 / 65535.0).sum::<f64>() / n)
    };
    let (antes, alto) = (media(&s, &d), poner(&d, "master", &[[0.0, 0.0], [0.4, 0.6], [1.0, 1.0]]));
    let despues = media(&s, &alto);
    assert!((0..3).all(|c| despues[c] > antes[c] + 0.02), "subir la curva aclara el positivo: {antes:?} → {despues:?}");
    let azul = media(&s, &poner(&d, "blue", &[[0.0, 0.0], [0.4, 0.6], [1.0, 1.0]]));
    assert!(azul[2] - antes[2] > 0.02 && azul[2] - antes[2] > 3.0 * (azul[0] - antes[0]).abs(), "{antes:?} → {azul:?}");
    // lo que entra es el positivo que se ve, no el negativo: la media de su histograma, la de la vista al mismo tamaño (en los números de la curva)
    let m = VIEW_SPACE.rgb_space().to_space(&lightcraft_color::PROPHOTO).to_f32();
    let vista = s
        .render(
            &Document::from(d.clone()),
            RenderRequest { max_side: 256, bits: 16, clip_overlay: false },
            &AtomicBool::new(false),
        )
        .unwrap();
    let RenderData::U16(v) = vista.buffer.data else { panic!("16 bits") };
    for (c, canal) in ["red", "green", "blue"].into_iter().enumerate() {
        let h = s.curve_histogram(&d, canal).unwrap();
        let entra = h.iter().enumerate().map(|(i, n)| i as f64 * *n as f64).sum::<f64>() / h.iter().sum::<u32>() as f64;
        let sale = v
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| (0..3).map(|k| m[c][k] as f64 * prueba::srgb_decodificar(p[k] as f64 / 65535.0)).sum::<f64>())
            .map(|x| prueba::srgb_codificar(x.clamp(0.0, 1.0)) * 255.0)
            .sum::<f64>()
            / (v.len() / 4) as f64;
        assert!((entra - sale).abs() <= 0.5, "{canal}: entra de media por {entra}, y en la vista hay {sale}");
        // y lo mismo en un punto: lo que hay en 3 × 3 alrededor
        let (an, al) = (vista.buffer.width as usize, vista.buffer.height as usize);
        let (cx, cy) = (an / 3, al / 3);
        let ahi = (cy - 1..=cy + 1)
            .flat_map(|y| (cx - 1..=cx + 1).map(move |x| (y * an + x) * 4))
            .map(|i| (0..3).map(|k| m[c][k] as f64 * prueba::srgb_decodificar(v[i + k] as f64 / 65535.0)).sum::<f64>())
            .map(|x| prueba::srgb_codificar(x.clamp(0.0, 1.0)) * 255.0)
            .sum::<f64>()
            / 9.0;
        let toque = s.curve_input(&d, canal, (cx as f64 + 0.5) / an as f64, (cy as f64 + 0.5) / al as f64).unwrap();
        println!(
            "negativo {an} × {al}, {canal}: entra {entra:.2}, sale {sale:.2}; ahí {:.2} y {ahi:.2}",
            toque * 255.0
        );
        assert!((toque * 255.0 - ahi).abs() <= 0.5, "{canal}: ahí entra {}, y en la vista hay {ahi}", toque * 255.0);
    }

    let (_, d) = negativo(prueba::tiff_negativo_bn(), Interpretation::negative_bw());
    assert_eq!(d.interpretation.material, Material::NegativeBw);
    assert_eq!(dibujo(&d).canales.into_keys().collect::<Vec<_>>(), ["master"]);
    let e = curva::aplicar(&d, "develop.curve", &json!({"channel": "red", "points": [[0.0, 0.1], [1.0, 1.0]]}))
        .unwrap_err();
    assert!(e.to_string().contains("teñiría"), "{e}");
    poner(&d, "master", &[[0.0, 0.1], [1.0, 1.0]]);
    assert_eq!(poner(&d, "red", &[[0.0, 0.0], [1.0, 1.0]]), d, "quitar la que no hay no es un error");
    // la que ya traía se ve, se cambia y se quita
    let mut traia = d.clone();
    traia.develop.curve.red = vec![lightcraft_geom::Point::new(0.0, 0.1), lightcraft_geom::Point::new(1.0, 1.0)];
    assert_eq!(dibujo(&traia).canales.len(), 2);
    poner(&traia, "red", &[[0.0, 0.05], [1.0, 1.0]]);
    assert_eq!(curva::aplicar(&traia, "curve.reset", &json!({"channel": "red"})).unwrap(), d);
}

#[test]
#[ignore = "mide tiempos: `cargo test --release -- --ignored --nocapture c7`"]
fn c7_lo_que_cuesta() {
    let (w, h) = (6000usize, 4000usize);
    let datos: Vec<u16> = (0..w * h)
        .flat_map(|i| [(i % w * 10) as u16, (i / w * 15) as u16, ((i * 7) % 65536) as u16, u16::MAX])
        .collect();
    let buf = RenderBuffer { width: w as u32, height: h as u32, channels: 4, data: RenderData::U16(datos) };
    let s = Session::from_bytes(&encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap();
    let mut r = Azar(0x5eed_0082);
    let p95 = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        (v[v.len() / 2], v[v.len() * 95 / 100])
    };
    let d = Develop::neutral();
    let mover: Vec<f64> = (0..200)
        .map(|_| {
            let t = Instant::now();
            let c = poner(&d, "master", &[[0.0, 0.0], [0.3, r.uno()], [0.6, r.uno()], [1.0, 1.0]]);
            std::hint::black_box((Document::from(c.clone()).to_json(), curva::vista_json(&c)));
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    let histograma: Vec<f64> = (0..20)
        .map(|i| {
            let mut c = d.clone();
            c.set("light.exposure", i as f64 / 20.0).unwrap();
            let t = Instant::now();
            s.curve_histogram(&c, "master").unwrap();
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    let toque: Vec<f64> = (0..20)
        .map(|_| {
            let t = Instant::now();
            s.curve_input(&d, "master", r.uno(), r.uno()).unwrap();
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    println!(
        "24 Mpx, mediana y p95 en ms: mover {:?}, histograma {:?}, toque {:?}",
        p95(mover),
        p95(histograma),
        p95(toque)
    );
}
