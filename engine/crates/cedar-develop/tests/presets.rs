//! I13.2, D4: los ajustes preestablecidos de fábrica de Lightcraft. Criterio escrito antes (`docs/ROADMAP.md`): con su
//! fuerza 0–200 % y nombre en español; aplicar da lo mismo que Lightcraft (diferencial contra `Preset::apply_on` sobre
//! documentos al azar), y la lista portada es la suya (un test la compara con el código de la rev fijada: cuenta y
//! contenido). Y C1 de I13.1 extendido: cada preset se ve con cada material.
//!
//! Los presets viven en el crate `engine` de Lightcraft, que no se enlaza: se portan como datos (`presets::PRESETS`), y el
//! diferencial lee los suyos del código de la rev, no de la tabla portada.

#[path = "comun/lightcraft.rs"]
#[allow(dead_code)] // de lo común sólo usa `fuente`
mod lightcraft;
#[path = "comun/prueba.rs"]
mod prueba;

use std::sync::atomic::AtomicBool;

use cedar_develop::inspector::PERFILES;
use cedar_develop::presets::{self, GRUPOS_PRESETS, PRESETS, PROPIOS};
use cedar_develop::{DEFAULT_BORDER, Develop, Document, Interpretation, Material, Session};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use lightcraft_develop::Preset;
use lightcraft_develop::controls::CONTROLS;
use proptest::prelude::*;
use serde_json::Value;

const MATERIALES: [Material; 3] = [Material::Digital, Material::NegativeBw, Material::PositiveColour];

/// Los presets de fábrica tal como los escribe `builtin()` en `crates/engine/src/presets.rs` de la rev fijada: cada
/// `p("Grupo", "id", "Nombre", json!({…}))`, con el JSON entre los paréntesis de `json!` (es JSON válido: claves entre
/// comillas y números con su punto).
fn de_lightcraft() -> &'static [Preset] {
    // Una vez por proceso: cada lectura pasa por `cargo metadata`, y la propiedad la pide en cada caso.
    static LISTA: std::sync::OnceLock<Vec<Preset>> = std::sync::OnceLock::new();
    LISTA.get_or_init(leer_de_lightcraft)
}

fn leer_de_lightcraft() -> Vec<Preset> {
    let t = lightcraft::fuente("crates/engine/src/presets.rs");
    let i = t.find("pub fn builtin() -> Vec<Preset> {").expect("builtin() en la rev fijada");
    let b = &t[i..];
    let b = &b[..b.find("\n}\n").expect("el final de builtin()")];
    let mut out = Vec::new();
    let mut k = 0;
    while let Some(j) = b[k..].find("p(") {
        let mut q = k + j + 2;
        let mut textos = Vec::new();
        while textos.len() < 3 {
            let a = q + b[q..].find('"').unwrap() + 1;
            let z = a + b[a..].find('"').unwrap();
            textos.push(b[a..z].to_string());
            q = z + 1;
        }
        let a = q + b[q..].find("json!(").unwrap() + 6;
        let (mut prof, mut z) = (1, a);
        for (n, c) in b[a..].char_indices() {
            match c {
                '(' => prof += 1,
                ')' => {
                    prof -= 1;
                    if prof == 0 {
                        z = a + n;
                        break;
                    }
                }
                _ => {}
            }
        }
        let settings: Value = serde_json::from_str(&b[a..z]).unwrap_or_else(|e| panic!("{}: {e}", textos[1]));
        out.push(Preset {
            id: format!("lc.{}", textos[1]),
            name: textos[2].clone(),
            group: textos[0].clone(),
            settings,
            favorite: false,
            builtin: true,
        });
        k = z;
    }
    out
}

#[test]
fn d4_la_lista_es_la_de_lightcraft() {
    let lc = de_lightcraft();
    assert_eq!(lc.len(), 41, "la ficha contó 41 en la rev fijada");
    assert_eq!(PRESETS.len(), lc.len(), "cuántos");
    for (p, q) in PRESETS.iter().zip(lc) {
        assert_eq!(
            (p.id, p.original, p.grupo),
            (q.id.as_str(), q.name.as_str(), q.group.as_str()),
            "orden, id y nombre"
        );
        let ajustes: Value = serde_json::from_str(p.ajustes).unwrap();
        assert_eq!(ajustes, q.settings, "{}: los ajustes portados", p.id);
    }
    // Los grupos, en el orden en que aparecen por primera vez, y cada uno con nombre en español.
    let mut orden: Vec<&str> = vec![];
    for q in lc {
        if !orden.contains(&q.group.as_str()) {
            orden.push(&q.group);
        }
    }
    assert_eq!(GRUPOS_PRESETS.iter().map(|g| g.0).collect::<Vec<_>>(), orden);
    // En español: sólo «Color» (el grupo) se escribe igual en los dos idiomas.
    for (g, nombre) in GRUPOS_PRESETS {
        assert!(nombre != g || g == "Color", "el grupo «{g}» sin traducir");
    }
    let mut vistos = std::collections::HashSet::new();
    for p in PRESETS.iter() {
        assert!(!p.nombre.is_empty() && p.nombre != p.original, "{}: sin nombre en español", p.id);
        assert!(vistos.insert(p.nombre), "{}: nombre repetido «{}»", p.id, p.nombre);
    }
}

/// Lo que hace que `apply_preset_to_photo` de Lightcraft (lo que usan su orden `preset.apply` y su panel) sea
/// `Preset::apply_on` sin más con estos presets: ninguno nombra sólo uno de `temp` y `tint` (entonces prepararía el
/// balance de la foto, `wb_partial_names_one_field`), ni la conversión del negativo (la mediría otra vez,
/// `measure_for_preset_choice`), ni máscaras. Si una rev nueva trae uno así, esto falla antes de pintarlo distinto.
#[test]
fn d4_ningún_preset_necesita_la_foto_para_aplicarse() {
    for q in de_lightcraft() {
        let s = q.settings.as_object().unwrap();
        if let Some(wb) = s.get("wb").and_then(Value::as_object) {
            assert_eq!(wb.contains_key("temp"), wb.contains_key("tint"), "{}: un solo número del balance", q.id);
        }
        for k in ["negative", "masks", "spots", "red_eye", "crop", "geometry", "orientation"] {
            assert!(!s.contains_key(k), "{}: nombra «{k}»", q.id);
        }
    }
}

fn documento(material: usize, controles: &[(usize, f64)], perfil: usize, bn: bool) -> Develop {
    let m = MATERIALES[material % 3];
    let mut d = Develop::neutral().with_material(m).unwrap();
    for &(i, t) in controles {
        let c = &CONTROLS[i % CONTROLS.len()];
        let _ = d.set(c.id, c.min + t * (c.max - c.min));
    }
    d = d.with_profile(PERFILES[perfil % PERFILES.len()].id).unwrap();
    if m != Material::NegativeBw {
        d = d.with_bw(bn).unwrap();
    }
    d
}

fn estrategia() -> impl Strategy<Value = (Develop, usize, f64)> {
    (0..3usize, proptest::collection::vec((0..1000usize, 0.0..=1.0f64), 0..12), 0..64usize, any::<bool>())
        .prop_map(|(m, c, p, bn)| documento(m, &c, p, bn))
        .prop_flat_map(|d| (Just(d), 0..41usize, prop_oneof![Just(0.0), Just(100.0), Just(200.0), 0.0..=200.0f64]))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, failure_persistence: None, ..ProptestConfig::default() })]

    /// El diferencial: con un documento, un preset y una cantidad al azar, `with_preset` da el revelado de
    /// `Preset::apply_on` de Lightcraft (con los ajustes leídos de su código, no de la tabla portada), la misma
    /// interpretación, y un documento válido (Lightcraft recorta cada deslizador a su rango al componer, también al
    /// 200 %). A 0 % no cambia nada; al 100 %, aplicarlo dos veces es aplicarlo una.
    #[test]
    fn d4_aplicar_es_lo_de_lightcraft((d, i, cantidad) in estrategia()) {
        let lc = &de_lightcraft()[i];
        let r = d.with_preset(&lc.id, cantidad).unwrap();
        // (al 0 %, la foto sin tocar: Lightcraft 0.24 pone ya los tonos del preset donde la saturación es 0)
        if cantidad > 0.0 {
            prop_assert_eq!(&r.develop, &lc.apply_on(&d.develop, &d.develop, cantidad / 100.0));
        }
        prop_assert_eq!(&r.interpretation, &d.interpretation);
        prop_assert!(r.validate().is_ok());
        if cantidad == 0.0 {
            prop_assert_eq!(&r, &d);
        }
        if cantidad == 100.0 {
            prop_assert_eq!(&r.with_preset(&lc.id, 100.0).unwrap(), &r);
        }
    }
}

#[test]
fn d4_lo_que_no_es_un_preset_o_una_cantidad_es_un_error() {
    let d = Develop::neutral();
    assert!(d.with_preset("lc.no-existe", 100.0).is_err());
    assert!(d.with_preset("warm-glow", 100.0).is_err(), "el id lleva «lc.»");
    for c in [-1.0, 200.5, f64::NAN, f64::INFINITY] {
        assert!(d.with_preset("lc.warm-glow", c).is_err(), "cantidad {c}");
    }
    assert!(d.with_preset("lc.warm-glow", 0.0).is_ok() && d.with_preset("lc.warm-glow", 200.0).is_ok());
}

#[test]
fn d4_la_lista_para_la_app() {
    let v: Value = serde_json::from_str(&presets::presets_json()).unwrap();
    let grupos = v["grupos"].as_array().unwrap();
    assert_eq!(grupos.len(), GRUPOS_PRESETS.len() + 1);
    assert_eq!(grupos[10], serde_json::json!({"id": "Lab", "nombre": "Laboratorio"}));
    assert_eq!(grupos[3], serde_json::json!({"id": "Landscape", "nombre": "Paisaje"}));
    let lista = v["presets"].as_array().unwrap();
    assert_eq!(lista.len(), 47);
    assert_eq!(lista[41], serde_json::json!({"id": "cl.noritsu", "nombre": "Noritsu", "grupo": "Lab"}));
    assert_eq!(lista[42], serde_json::json!({"id": "cl.tri-x", "nombre": "Estilo Tri-X", "grupo": "B&W"}));
    assert_eq!(lista[43], serde_json::json!({"id": "cl.double-x", "nombre": "Estilo Double-X", "grupo": "B&W"}));
    assert_eq!(lista[44], serde_json::json!({"id": "cl.eggers", "nombre": "Eggers", "grupo": "B&W"}));
    assert_eq!(lista[45], serde_json::json!({"id": "cl.wes-anderson", "nombre": "Wes Anderson", "grupo": "Style"}));
    assert_eq!(lista[46], serde_json::json!({"id": "cl.eggers-color", "nombre": "Eggers en color", "grupo": "Style"}));
    assert_eq!(lista[0], serde_json::json!({"id": "lc.warm-glow", "nombre": PRESETS[0].nombre, "grupo": "Color"}));
}

/// La vista en 16 bits a 256 px, para medir si un cambio se ve (un nivel de 8 bits, como C1 de I13.1).
fn vista16(s: &Session, d: &Develop) -> Vec<u16> {
    let no = AtomicBool::new(false);
    let r = s.render(&Document::from(d.clone()), RenderRequest { max_side: 256, bits: 16, clip_overlay: false }, &no);
    let RenderData::U16(v) = r.unwrap().buffer.data else { panic!("16 bits") };
    v
}

/// C1 extendido: con cada material, cada preset al 100 % mueve la vista al menos un nivel de 8 bits en algún píxel.
#[test]
fn d4_cada_preset_se_ve_con_cada_material() {
    let (sd, sn, sp) = (
        Session::from_bytes(&prueba::tiff()).unwrap(),
        Session::from_bytes(&prueba::tiff_negativo_bn()).unwrap(),
        Session::from_bytes(&prueba::tiff_diapositiva()).unwrap(),
    );
    let bn = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    let pc = Develop::neutral().with_interpretation(Interpretation::positive_colour()).unwrap();
    let (bn, pc) = (sn.measure_negative(&bn, DEFAULT_BORDER).unwrap(), sp.measure_slide(&pc, DEFAULT_BORDER).unwrap());
    let mut no_se_ven = vec![];
    for (m, s, base) in [
        (Material::Digital, sd, Develop::neutral()),
        (Material::NegativeBw, sn, bn),
        (Material::PositiveColour, sp, pc),
    ] {
        let b = vista16(&s, &base);
        for p in presets::todos() {
            let v = vista16(&s, &base.with_preset(p.id, 100.0).unwrap());
            if !v.iter().zip(&b).any(|(x, y)| x.abs_diff(*y) >= 257) {
                no_se_ven.push(format!("{} con {}", p.id, m.as_str()));
            }
        }
    }
    assert!(no_se_ven.is_empty(), "no se ven: {no_se_ven:?}");
}

/// Los de CedarLabs cumplen lo que los de Lightcraft: nada que necesite la foto para aplicarse, un id propio y, como los
/// suyos, la cantidad compone sobre lo que había: 0 no cambia nada y aplicarlo dos veces es aplicarlo una.
#[test]
fn t042_los_propios_se_aplican_como_los_de_lightcraft() {
    let mut vistos: Vec<&str> = vec![];
    for p in PROPIOS.iter() {
        assert!(p.id.starts_with("cl.") && !vistos.contains(&p.id), "{}", p.id);
        vistos.push(p.id);
        let s: Value = serde_json::from_str(p.ajustes).unwrap();
        for k in ["wb", "negative", "masks", "spots", "red_eye", "crop", "geometry", "orientation"] {
            assert!(s.get(k).is_none(), "{}: nombra «{k}»", p.id);
        }
        for m in MATERIALES {
            let d = Develop::neutral().with_material(m).unwrap();
            assert_eq!(d.with_preset(p.id, 0.0).unwrap(), d);
            let r = d.with_preset(p.id, 100.0).unwrap();
            assert_eq!(r.with_preset(p.id, 100.0).unwrap(), r);
            assert!(d.with_preset(p.id, 200.0).unwrap().validate().is_ok());
        }
    }
}

/// Un TIFF de 16 bits en sRGB (sin perfil: se lee así), de una fila por serie de colores.
fn carta(filas: &[Vec<[f64; 3]>]) -> Vec<u8> {
    let (w, h) = (filas[0].len(), filas.len() * 4);
    let px: Vec<u16> = filas
        .iter()
        .flat_map(|f| std::iter::repeat_n(f, 4))
        .flatten()
        .flat_map(|c| c.map(|v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16))
        .collect();
    let mut out = std::io::Cursor::new(Vec::new());
    tiff::encoder::TiffEncoder::new(&mut out)
        .unwrap()
        .write_image::<tiff::encoder::colortype::RGB16>(w as u32, h as u32, &px)
        .unwrap();
    out.into_inner()
}

/// Un color de la vista, que sale en Display P3, en sRGB: el espacio de la carta. Sin esto los colores parecen un 15 % menos
/// vivos, y así se ajustó y se juzgó la primera versión de «Noritsu» (T052).
fn a_srgb(c: [f64; 3]) -> [f64; 3] {
    let l = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    [
        1.2249402 * l[0] - 0.2249402 * l[1],
        -0.0420569 * l[0] + 1.0420569 * l[1],
        -0.0196376 * l[0] - 0.0786361 * l[1] + 1.0982735 * l[2],
    ]
    .map(|v: f64| if v <= 0.0031308 { 12.92 * v.max(0.0) } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }.min(1.0))
}

/// El control de las lecturas de este fichero: un revelado neutro devuelve los colores de la carta (menos de 1,5 de 255).
#[test]
fn t052_la_carta_se_lee_en_el_espacio_en_que_se_pinta() {
    let filas = vec![
        (0..24)
            .map(|i| [f64::from(i % 3) / 2.0, f64::from(i % 4) / 3.0, f64::from(i % 8) / 7.0])
            .flat_map(|c| [c; 24])
            .collect::<Vec<_>>(),
    ];
    let r = &revelada(&filas, 0.0)[0];
    for i in (12..filas[0].len()).step_by(24) {
        let d = (0..3).map(|c| (r[i][c] - filas[0][i][c]).abs()).fold(0.0, f64::max) * 255.0;
        assert!(d < 1.5, "{:.3?} vuelve como {:.3?}", filas[0][i], r[i]);
    }
}

/// Las filas de la carta, reveladas con el preset (o sin él), en 0..1.
fn revelada(filas: &[Vec<[f64; 3]>], cantidad: f64) -> Vec<Vec<[f64; 3]>> {
    revelada_con("cl.noritsu", filas, cantidad)
}

fn revelada_con(id: &str, filas: &[Vec<[f64; 3]>], cantidad: f64) -> Vec<Vec<[f64; 3]>> {
    let s = Session::from_bytes(&carta(filas)).unwrap();
    let d = Develop::neutral().with_preset(id, cantidad).unwrap();
    let req = RenderRequest { max_side: 0, bits: 16, clip_overlay: false };
    let r = s.render(&Document::from(d), req, &AtomicBool::new(false)).unwrap().buffer;
    let RenderData::U16(v) = r.data else { panic!("16 bits") };
    let (w, n) = (filas[0].len(), v.len() / (filas.len() * 4 * filas[0].len()));
    (0..filas.len())
        .map(|f| {
            (0..w).map(|x| a_srgb([0, 1, 2].map(|c| f64::from(v[((f * 4 + 2) * w + x) * n + c]) / 65535.0))).collect()
        })
        .collect()
}

/// «Noritsu» no tiñe: una escala de grises sigue gris (medio nivel de 8 bits), sube sin vueltas atrás, y tiene el
/// contraste del laboratorio (las sombras bajan y las luces suben). Y la cantidad gradúa: al 50 % queda en medio.
#[test]
fn t042_noritsu_deja_grises_los_grises_y_la_cantidad_lo_gradua() {
    let grises = vec![(0..=100).map(|i| [f64::from(i) / 100.0; 3]).collect::<Vec<_>>()];
    let (antes, medio, r) = (&revelada(&grises, 0.0)[0], &revelada(&grises, 50.0)[0], &revelada(&grises, 100.0)[0]);
    for (i, p) in r.iter().enumerate() {
        let (lo, hi) = (p.iter().copied().fold(1.0, f64::min), p.iter().copied().fold(0.0, f64::max));
        assert!(hi - lo <= 0.5 / 255.0, "gris {i}: {p:?}");
        assert!(i == 0 || p[1] >= r[i - 1][1], "la escala baja en {i}");
    }
    assert!(r[20][1] < antes[20][1] - 0.03 && r[75][1] > antes[75][1] + 0.03, "{:?} {:?}", r[20], r[75]);
    for i in [15, 20, 75, 80] {
        let t = (medio[i][1] - antes[i][1]) / (r[i][1] - antes[i][1]);
        assert!((0.25..=0.75).contains(&t), "gris {i} al 50 %: {t:.2} del camino");
    }
}

/// «Estilo Tri-X» y «Estilo Double-X» (T045): sobre una escala de grises, la curva que sale de las fichas de Kodak y del
/// papel (`datos/tira_bn_2026-12-22/curva_preset.py`; estos valores no son puntos de la curva del preset), a 0,015 como
/// mucho, sin el grano. Y en color dejan la foto en gris.
#[test]
fn t045_la_curva_es_la_de_la_pelicula_y_el_papel() {
    // entrada, Tri-X, Double-X: los del guion, en valores de pantalla
    const FICHA: [(usize, f64, f64); 10] = [
        (5, 0.02, 0.02),
        (10, 0.033, 0.033),
        (22, 0.139, 0.093),
        (30, 0.237, 0.203),
        (40, 0.381, 0.345),
        (50, 0.506, 0.486),
        (55, 0.561, 0.547),
        (68, 0.72, 0.712),
        (82, 0.88, 0.88),
        (95, 0.98, 0.981),
    ];
    let grises = vec![(0..=100).map(|i| [f64::from(i) / 100.0; 3]).collect::<Vec<_>>()];
    let mut color = Develop::neutral();
    for (id, cual) in [("cl.tri-x", 0), ("cl.double-x", 1)] {
        for cantidad in [100.0, 200.0] {
            let r = sin_grano(id, &grises, cantidad);
            for i in 1..=100 {
                let (lo, hi) = (r[i].iter().copied().fold(1.0, f64::min), r[i].iter().copied().fold(0.0, f64::max));
                assert!(hi - lo <= 0.5 / 255.0, "{id}, gris {i} al {cantidad} %: {:?}", r[i]);
                assert!(r[i][1] >= r[i - 1][1], "{id} al {cantidad} %: la escala baja en {i}");
            }
            if cantidad == 100.0 {
                for (i, trix, doublex) in FICHA {
                    let v = [trix, doublex][cual];
                    assert!((r[i][1] - v).abs() <= 0.015, "{id}, gris {i}: {:.3}, y la ficha da {v}", r[i][1]);
                }
                assert!(
                    r[1][1] > 0.0 && r[3][1] - r[1][1] >= 2.0 / 255.0,
                    "{id}: las sombras hondas se pegan: {:?}",
                    &r[..4]
                );
            }
        }
        color = color.with_preset(id, 100.0).unwrap();
        assert_eq!(color.develop.treatment, lightcraft_develop::Treatment::Bw, "{id}");
    }
}

/// La escala revelada con la curva del preset y sin su grano (que en una carta de un píxel por paso taparía la curva).
fn sin_grano(id: &str, filas: &[Vec<[f64; 3]>], cantidad: f64) -> Vec<[f64; 3]> {
    let s = Session::from_bytes(&carta(filas)).unwrap();
    let mut d = Develop::neutral().with_preset(id, cantidad).unwrap();
    assert!(d.develop.grain.amount > 0.0, "{id}: sin grano");
    d.develop.grain.amount = 0.0;
    let req = RenderRequest { max_side: 0, bits: 16, clip_overlay: false };
    let r = s.render(&Document::from(d), req, &AtomicBool::new(false)).unwrap().buffer;
    let RenderData::U16(v) = r.data else { panic!("16 bits") };
    let (w, n) = (filas[0].len(), v.len() / (filas.len() * 4 * filas[0].len()));
    (0..w).map(|x| a_srgb([0, 1, 2].map(|c| f64::from(v[(2 * w + x) * n + c]) / 65535.0))).collect()
}

/// Los dos se distinguen: Double-X hunde más las sombras y tiene menos grano, como en las fichas (γ 0,66 frente a 0,56;
/// rms 14 frente a 17).
#[test]
fn t045_double_x_es_mas_duro_y_de_grano_mas_fino() {
    let grises = vec![(0..=100).map(|i| [f64::from(i) / 100.0; 3]).collect::<Vec<_>>()];
    let (t, d) = (sin_grano("cl.tri-x", &grises, 100.0), sin_grano("cl.double-x", &grises, 100.0));
    assert!((18..=45).all(|i| d[i][1] < t[i][1] - 0.01), "{:?} {:?}", d[30], t[30]);
    let grano = |id| Develop::neutral().with_preset(id, 100.0).unwrap().develop.grain.amount;
    assert!(grano("cl.double-x") < grano("cl.tri-x"));
}

/// Un color de pantalla en Lab: claridad, croma y tono en grados.
fn lch(c: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    let f = |t: f64| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let x = f((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047);
    let y = f(0.2126 * r + 0.7152 * g + 0.0722 * b);
    let z = f((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883);
    let (a, b) = (500.0 * (x - y), 200.0 * (y - z));
    [116.0 * y - 16.0, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0)]
}

/// Tono HSV, saturación y valor → pantalla.
fn hsv(h: f64, s: f64, v: f64) -> [f64; 3] {
    let f = |n: f64| {
        let k = (n + h / 60.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    [f(5.0), f(3.0), f(1.0)]
}

/// Cada color, en claridad, croma y tono, sin el preset y con él (sin su grano), y lo que ha girado.
fn antes_y_despues(id: &str, colores: &[[f64; 3]], cantidad: f64) -> Vec<([f64; 3], [f64; 3], f64)> {
    // 24 píxeles por color: con uno, la reducción de ruido de color los mezcla con sus vecinos
    let ancha: Vec<_> = colores.iter().flat_map(|&c| [c; 24]).collect();
    let despues = sin_grano(id, &[ancha], cantidad).into_iter().skip(12).step_by(24).map(lch);
    let giro = |a: f64, b: f64| (b - a + 540.0).rem_euclid(360.0) - 180.0;
    colores.iter().map(|&c| lch(c)).zip(despues).map(|(a, d)| (a, d, giro(a[2], d[2]))).collect()
}

/// «Eggers en color» (T062): lo que su criterio pide a una carta (`docs/PENDIENTES.md`). Todo apagado, el cielo y la hierba más, la
/// llama con su color, la piel viva pero menos, las luces con tope y un gris apenas frío.
#[test]
fn t062_eggers_en_color_cumple_su_criterio_en_la_carta() {
    let id = "cl.eggers-color";
    let grises = vec![(0..=100).map(|i| [f64::from(i) / 100.0; 3]).collect::<Vec<_>>()];
    for cantidad in [100.0, 200.0] {
        let r: Vec<_> = sin_grano(id, &grises, cantidad).into_iter().map(lch).collect();
        assert!(r.windows(2).all(|p| p[1][0] >= p[0][0] - 0.01), "al {cantidad} % la escala baja");
        if cantidad == 100.0 {
            for p in &r {
                assert!(p[1] <= 4.0 && (p[1] < 0.5 || (170.0..=280.0).contains(&p[2])), "un gris coge color: {p:.1?}");
            }
            assert!(r[30][1] > 0.5, "las sombras, algo frías: {:?}", r[30]);
            assert!(
                (2.0..=8.0).contains(&r[0][0]) && (90.0..=96.0).contains(&r[100][0]),
                "{:.1?} {:.1?}",
                r[0],
                r[100]
            );
        }
    }
    let fila = |hs: &[f64], ss: &[f64], vs: &[f64]| -> Vec<[f64; 3]> {
        hs.iter().flat_map(|&h| ss.iter().flat_map(move |&s| vs.iter().map(move |&v| hsv(h, s, v)))).collect()
    };
    let guarda = |hs: &[f64]| {
        let v = antes_y_despues(id, &fila(hs, &[0.3, 0.55, 0.8], &[0.35, 0.55, 0.8]), 100.0);
        v.iter().map(|x| x.1[1]).sum::<f64>() / v.iter().map(|x| x.0[1]).sum::<f64>()
    };
    let todos: Vec<f64> = (0..24).map(|i| f64::from(i) * 15.0).collect();
    let (cielo, hierba, seca, carta) =
        (guarda(&[195.0, 210.0, 225.0]), guarda(&[90.0, 105.0, 120.0, 135.0]), guarda(&[60.0, 75.0]), guarda(&todos));
    assert!(
        cielo <= 0.45 && hierba <= 0.5 && seca <= 0.7 && carta <= 0.75,
        "{cielo:.2} {hierba:.2} {seca:.2} {carta:.2}"
    );
    for (a, d, giro) in antes_y_despues(id, &fila(&[20.0, 28.0, 36.0, 44.0], &[0.8, 1.0], &[0.8, 0.9, 1.0]), 100.0) {
        assert!(d[1] >= 0.845 * a[1] && giro.abs() <= 8.0, "la llama {a:.1?} → {d:.1?}, giro {giro:.1}");
    }
    for (a, d, giro) in antes_y_despues(id, &fila(&[15.0, 30.0], &[0.3, 0.55], &[0.35, 0.55, 0.8]), 100.0) {
        assert!(
            (0.65..=0.9).contains(&(d[1] / a[1])) && giro.abs() <= 6.0 && (-8.0..=3.0).contains(&(d[0] - a[0])),
            "piel {a:.1?} → {d:.1?}, giro {giro:.1}"
        );
    }
    for (a, d, giro) in antes_y_despues(id, &fila(&[0.0, 345.0], &[0.55, 0.8], &[0.35, 0.55, 0.8]), 100.0) {
        assert!(giro.abs() <= 6.0, "un rojo sigue rojo: {a:.1?} → {d:.1?}, giro {giro:.1}");
    }
}

/// «Wes Anderson» con colores claros y vivos (T054): el primero dejaba en crema el amarillo de un coche, con el 18 % de su
/// croma. Los amarillos y naranjas guardan tres cuartos o más, los demás la mitad, y un amarillo que se aclara no baja.
#[test]
fn t054_wes_anderson_no_apaga_los_colores_claros() {
    let id = "cl.wes-anderson";
    let tonos = [0.0, 20.0, 30.0, 40.0, 50.0, 56.0, 62.0, 80.0, 110.0, 150.0, 185.0, 210.0, 240.0, 280.0, 320.0];
    for (s, v) in [(0.6, 0.9), (0.6, 1.0), (0.85, 0.9), (0.85, 1.0)] {
        let r = antes_y_despues(id, &tonos.map(|h| hsv(h, s, v)), 100.0);
        for (h, (a, d, _)) in tonos.iter().zip(r) {
            let minimo = if (20.0..=62.0).contains(h) { 0.75 } else { 0.5 };
            assert!(d[1] >= minimo * a[1], "tono {h}, saturación {s}, valor {v}: croma {:.0} → {:.0}", a[1], d[1]);
        }
    }
    for cantidad in [100.0, 200.0] {
        for h in [45.0, 52.0, 60.0] {
            let rampa: Vec<_> = (0..29).map(|i| hsv(h, 0.85, 0.3 + 0.025 * f64::from(i))).collect();
            let r = antes_y_despues(id, &rampa, cantidad);
            assert!(
                r.windows(2).all(|p| p[1].1[0] >= p[0].1[0] - 0.01),
                "tono {h} al {cantidad} %: la rampa se oscurece"
            );
        }
    }
}

/// «Wes Anderson» (T051): lo que su criterio pide a una carta. Los números de la paleta salen de `datos/wes_2026-12-22/`;
/// aquí, que cada pieza haga lo suyo: gris apenas crema, negro levantado, la piel en su sitio, el cielo hacia el turquesa,
/// la hierba apagada, y el mostaza y el rojo, vivos.
#[test]
fn t051_wes_anderson_cumple_su_criterio_en_la_carta() {
    let id = "cl.wes-anderson";
    let grises = vec![(0..=100).map(|i| [f64::from(i) / 100.0; 3]).collect::<Vec<_>>()];
    for cantidad in [100.0, 200.0] {
        let r: Vec<_> = sin_grano(id, &grises, cantidad).into_iter().map(lch).collect();
        assert!(r.windows(2).all(|p| p[1][0] >= p[0][0] - 0.01), "al {cantidad} % la escala baja");
        if cantidad == 100.0 {
            assert!(
                r.iter().all(|p| p[1] <= 5.0),
                "un gris coge color: {:.1}",
                r.iter().map(|p| p[1]).fold(0.0, f64::max)
            );
            assert!(
                (4.0..=12.0).contains(&r[0][0]) && r[100][0] < 99.5,
                "negro {:.1}, blanco {:.1}",
                r[0][0],
                r[100][0]
            );
            assert!(r[90][1] > 1.5 && (40.0..=110.0).contains(&r[90][2]), "las luces, crema: {:?}", r[90]);
        }
    }
    let fila = |hs: &[f64], ss: &[f64]| -> Vec<[f64; 3]> {
        hs.iter().flat_map(|&h| ss.iter().flat_map(move |&s| [0.35, 0.55, 0.8].map(|v| hsv(h, s, v)))).collect()
    };
    let ver = |f: Vec<[f64; 3]>| antes_y_despues(id, &f, 100.0);
    for (a, d, giro) in ver(fila(&[15.0, 30.0], &[0.3, 0.55])) {
        assert!(giro.abs() <= 5.0 && (-3.0..=10.0).contains(&(d[0] - a[0])), "piel {a:.1?} → {d:.1?}, giro {giro:.1}");
    }
    let media = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let cielo = ver(fila(&[210.0], &[0.3, 0.55, 0.8]));
    let (giro, sube) = (
        media(&cielo.iter().map(|x| x.2).collect::<Vec<_>>()),
        media(&cielo.iter().map(|x| x.1[0] - x.0[0]).collect::<Vec<_>>()),
    );
    assert!(giro <= -15.0 && sube > 5.0, "cielo: giro {giro:.1}, claridad {sube:+.1}");
    let croma = |hs: &[f64]| {
        let v = ver(fila(hs, &[0.3, 0.55, 0.8]));
        media(&v.iter().map(|x| x.1[1]).collect::<Vec<_>>()) / media(&v.iter().map(|x| x.0[1]).collect::<Vec<_>>())
    };
    assert!(croma(&[105.0, 120.0]) <= 0.75, "hierba: {:.2}", croma(&[105.0, 120.0]));
    for (h, minimo) in [(0.0, 0.95), (45.0, 1.1), (180.0, 0.95)] {
        assert!(croma(&[h]) >= minimo, "tono {h}: croma {:.2}", croma(&[h]));
    }
}

/// «Eggers» (T048): la curva calculada (`curva_faro.py`; tampoco aquí son puntos del preset), a 0,015; un gris
/// sigue gris y la escala no baja, al 100 y al 200 %; sin blanco quemado. Y el filtro: frente al mismo preset sin él, el
/// rojo y la piel, más oscuros, y el azul del cielo, más claro; el gris, igual.
#[test]
fn t048_eggers_es_su_curva_y_su_filtro() {
    const CURVA: [(usize, f64); 10] = [
        (5, 0.014),
        (10, 0.022),
        (22, 0.065),
        (30, 0.15),
        (40, 0.281),
        (50, 0.407),
        (55, 0.463),
        (68, 0.603),
        (82, 0.758),
        (95, 0.872),
    ];
    let id = "cl.eggers";
    let grises = vec![(0..=100).map(|i| [f64::from(i) / 100.0; 3]).collect::<Vec<_>>()];
    let con = |filas: &[Vec<[f64; 3]>], cantidad: f64, filtro: bool| {
        let s = Session::from_bytes(&carta(filas)).unwrap();
        let mut d = Develop::neutral().with_preset(id, cantidad).unwrap();
        assert!(d.develop.grain.amount > 0.0 && d.develop.effects.clarity > 0.0 && d.develop.bw_mix.red < 0.0);
        // sin el grano ni el contraste local, que en una carta de un píxel por paso taparían la curva
        d.develop.grain.amount = 0.0;
        (d.develop.effects.clarity, d.develop.effects.texture) = (0.0, 0.0);
        if !filtro {
            d.develop.bw_mix = Default::default();
        }
        let req = RenderRequest { max_side: 0, bits: 16, clip_overlay: false };
        let r = s.render(&Document::from(d), req, &AtomicBool::new(false)).unwrap().buffer;
        let RenderData::U16(v) = r.data else { panic!("16 bits") };
        let (w, n) = (filas[0].len(), v.len() / (filas.len() * 4 * filas[0].len()));
        (0..w).map(|x| a_srgb([0, 1, 2].map(|c| f64::from(v[(2 * w + x) * n + c]) / 65535.0))).collect::<Vec<_>>()
    };
    for cantidad in [100.0, 200.0] {
        let r = con(&grises, cantidad, true);
        for i in 1..=100 {
            let (lo, hi) = (r[i].iter().copied().fold(1.0, f64::min), r[i].iter().copied().fold(0.0, f64::max));
            assert!(hi - lo <= 0.5 / 255.0, "gris {i} al {cantidad} %: {:?}", r[i]);
            assert!(r[i][1] >= r[i - 1][1], "al {cantidad} %: la escala baja en {i}");
        }
        assert!(r[100][1] < 0.95, "al {cantidad} %, el blanco: {:.3}", r[100][1]);
    }
    let r = con(&grises, 100.0, true);
    for (i, v) in CURVA {
        assert!((r[i][1] - v).abs() <= 0.015, "gris {i}: {:.3}, y la cuenta da {v}", r[i][1]);
    }
    // rojo, piel, cielo y gris
    let colores = vec![vec![[0.7, 0.3, 0.3], [0.78, 0.62, 0.52], [0.4, 0.55, 0.7], [0.5, 0.5, 0.5]]];
    let (f, s) = (con(&colores, 100.0, true), con(&colores, 100.0, false));
    assert!(f[0][1] < s[0][1] - 0.05 && f[1][1] < s[1][1] - 0.03, "rojo y piel: {f:?} {s:?}");
    assert!(f[2][1] > s[2][1] + 0.04 && (f[3][1] - s[3][1]).abs() < 0.005, "cielo y gris: {f:?} {s:?}");
}

/// Que no rompa las fotos que no se usaron para ajustarlo (el criterio de T042, escrito antes): en una rueda de tonos de
/// CIELAB, a tres luces y tres cromas, los tonos salen en el mismo orden, sin saltos de más de 4° entre vecinos y sin
/// que ninguno gire más de 25°.
#[test]
fn t042_noritsu_no_desordena_los_tonos() {
    const BLANCO: [f64; 3] = [0.95047, 1.0, 1.08883];
    let a_rgb = |l: f64, a: f64, b: f64| {
        let y = (l + 16.0) / 116.0;
        let f = |t: f64| if t > 6.0 / 29.0 { t.powi(3) } else { 3.0 * (6.0f64 / 29.0).powi(2) * (t - 4.0 / 29.0) };
        let (x, y, z) = (BLANCO[0] * f(y + a / 500.0), f(y), BLANCO[2] * f(y - b / 200.0));
        [
            3.2404542 * x - 1.5371385 * y - 0.4985314 * z,
            -0.969266 * x + 1.8760108 * y + 0.041556 * z,
            0.0556434 * x - 0.2040259 * y + 1.0572252 * z,
        ]
        .map(|v: f64| if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 })
    };
    let tono = |c: &[f64; 3]| {
        let [r, g, b] = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
        let f = |t: f64| {
            if t > (6.0f64 / 29.0).powi(3) { t.cbrt() } else { t / (3.0 * (6.0f64 / 29.0).powi(2)) + 4.0 / 29.0 }
        };
        let x = f((0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / BLANCO[0]);
        let y = f(0.2126729 * r + 0.7151522 * g + 0.072175 * b);
        let z = f((0.0193339 * r + 0.119192 * g + 0.9503041 * b) / BLANCO[2]);
        (200.0 * (y - z)).atan2(500.0 * (x - y)).to_degrees()
    };
    let giro = |a: f64, b: f64| (b - a + 540.0).rem_euclid(360.0) - 180.0;
    let combinaciones: Vec<(f64, f64)> =
        [30.0, 50.0, 70.0].iter().flat_map(|&l| [15.0, 30.0, 45.0].map(|c| (l, c))).collect();
    let filas: Vec<Vec<[f64; 3]>> = combinaciones
        .iter()
        .map(|&(l, c)| {
            (0..360).map(|t| f64::from(t).to_radians()).map(|t| a_rgb(l, c * t.cos(), c * t.sin())).collect()
        })
        .collect();
    let (antes, r) = (revelada(&filas, 0.0), revelada(&filas, 100.0));
    for ((lc, a), b) in combinaciones.iter().zip(&antes).zip(&r) {
        for t in 0..360 {
            let g = giro(tono(&a[t]), tono(&b[t]));
            assert!(g.abs() <= 25.0, "luz y croma {lc:?}, tono {t}: gira {g:.1}°");
            let paso = giro(tono(&b[t]), tono(&b[(t + 1) % 360]));
            assert!((0.0..=4.0).contains(&paso), "luz y croma {lc:?}, tono {t}: paso de {paso:.2}°");
        }
    }
}
