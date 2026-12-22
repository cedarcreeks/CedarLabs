//! I13.2, D7: el negativo avanzado en 0.2 (DT033). Criterio escrito antes (`docs/ROADMAP.md`): cada elección cambia la
//! conversión (C1) y un gris elegido sale neutro. En 0.2 el único negativo es el B/N; medido sobre él con Lightcraft (DT033):
//! los 13 tonos cambian la conversión y la base elegida también, y el aspecto, el balance y el gris no (≤ 0,7 niveles de 8
//! bits; el gris pide que algo salga neutro, y un positivo B/N ya lo es). Esos tres llegan con el negativo color (0.3).
//!
//! Aquí: cada tono se ve y es distinto de los demás; el del preset se guarda vacío; en «Simple» no actúa (como en
//! Lightcraft) pero se guarda. Y el cuentagotas: lo que elige es el escaneo bajo el cursor (con recorte, orientación,
//! volteos y enderezado al azar, contra el propio render), elegir pasa a «Avanzada» y mide si falta, y elegir el borde de
//! la película da la base medida.

#[path = "comun/prueba.rs"]
#[allow(dead_code)] // de lo común sólo usa los TIFF
mod prueba;

use std::sync::atomic::AtomicBool;

use cedar_develop::{DEFAULT_BORDER, Develop, Document, Interpretation, Session, TONOS};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use lightcraft_pipeline::negative::film::Tone;
use lightcraft_pipeline::negative::scan_colour_mean;
use proptest::prelude::*;
use serde_json::json;

fn vista16(s: &Session, d: &Develop, max_side: u32) -> (u32, u32, Vec<u16>) {
    let no = AtomicBool::new(false);
    let r =
        s.render(&Document::from(d.clone()), RenderRequest { max_side, bits: 16, clip_overlay: false }, &no).unwrap();
    let RenderData::U16(v) = r.buffer.data else { panic!("16 bits") };
    (r.buffer.width, r.buffer.height, v)
}

fn dif(a: &[u16], b: &[u16]) -> u16 {
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)
}

/// El negativo B/N de prueba, medido y en «Avanzada».
fn negativo() -> (Session, Develop) {
    let s = Session::from_bytes(&prueba::tiff_negativo_bn()).unwrap();
    let d = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    let d = s.measure_negative(&d, DEFAULT_BORDER).unwrap().with_negative_advanced(true).unwrap();
    (s, d)
}

fn conversion(d: &Develop) -> &lightcraft_develop::Negative {
    d.interpretation.negative.as_ref().expect("un negativo")
}

#[test]
fn d7_la_lista_de_tonos_es_la_de_lightcraft() {
    let ids: Vec<&str> = TONOS.iter().map(|t| t.0).collect();
    let suyos: Vec<&str> = Tone::ALL.iter().map(|t| t.1).collect();
    assert_eq!(ids, suyos, "los tonos, en el orden del menú de Lightcraft");
    let mut nombres: Vec<&str> = TONOS.iter().map(|t| t.1).collect();
    nombres.sort();
    nombres.dedup();
    assert_eq!(nombres.len(), 13, "nombres en español repetidos: {TONOS:?}");
}

/// C1: cada tono mueve la vista al menos un nivel de 8 bits frente a cada uno de los otros 12, y el del preset (Lineal
/// en Monochrome) se guarda vacío, que es el mismo documento que no haber elegido.
#[test]
fn d7_cada_tono_se_ve_y_es_distinto() {
    let (s, d) = negativo();
    assert_eq!(d.negative_tone(), Some("linear"), "sin elegir, el tono es el del preset Monochrome");
    let vistas: Vec<(&str, Vec<u16>)> = TONOS
        .iter()
        .map(|(id, _)| {
            let t = d.with_negative_tone(id).unwrap();
            assert_eq!(t.negative_tone(), Some(*id));
            t.validate().unwrap();
            (*id, vista16(&s, &t, 256).2)
        })
        .collect();
    let mut iguales = vec![];
    for (i, (a, va)) in vistas.iter().enumerate() {
        for (b, vb) in &vistas[i + 1..] {
            if dif(va, vb) < 257 {
                iguales.push(format!("{a}/{b}"));
            }
        }
    }
    assert!(iguales.is_empty(), "tonos que no se distinguen: {iguales:?}");
    let lineal = d.with_negative_tone("lab_hard").unwrap().with_negative_tone("linear").unwrap();
    assert_eq!(conversion(&lineal).tone, "", "el tono del preset se guarda vacío");
    assert_eq!(lineal, d, "volver al tono del preset deja el documento como sin elegir");
}

/// En «Simple» el tono no actúa (Lightcraft lo ignora), pero se guarda: al volver a «Avanzada» está.
#[test]
fn d7_en_simple_el_tono_se_guarda_y_no_actua() {
    let (s, d) = negativo();
    let simple = d.with_negative_advanced(false).unwrap();
    let duro = simple.with_negative_tone("lab_hard").unwrap();
    assert_eq!(vista16(&s, &duro, 256).2, vista16(&s, &simple, 256).2, "en Simple el tono cambió la vista");
    let otra_vez = duro.with_negative_advanced(true).unwrap();
    assert_eq!(otra_vez.negative_tone(), Some("lab_hard"));
    assert!(dif(&vista16(&s, &otra_vez, 256).2, &vista16(&s, &d, 256).2) >= 257);
}

#[test]
fn d7_lo_que_no_es_un_tono_es_un_error() {
    let (s, d) = negativo();
    let e = d.with_negative_tone("lab_extra").unwrap_err().to_string();
    assert!(e.contains("lab_extra"), "{e}");
    assert!(Develop::neutral().with_negative_tone("lab_hard").is_err(), "un digital no tiene conversión");
    assert_eq!(Develop::neutral().negative_tone(), None);
    assert!(Develop::neutral().without_negative_base().is_err(), "un digital no tiene base que quitar");
    let pc = Develop::neutral().with_interpretation(Interpretation::positive_colour()).unwrap();
    assert!(pc.with_negative_tone("lab_hard").is_err(), "una diapositiva no tiene conversión de negativo");
    assert!(s.pick_negative_base(&Develop::neutral(), 0.5, 0.5).is_err(), "la base se elige en un negativo");
    assert!(s.pick_negative_base(&d, f64::NAN, 0.5).is_err());
}

/// El borde de la película es la base: elegirlo da la base medida (la misma película sin exponer). Elegir en la escena
/// cambia la conversión (C1), pasa a «Avanzada» y, sin medida, mide antes. Quitarla vuelve a la conversión de antes.
#[test]
fn d7_la_base_elegida_cambia_la_conversion() {
    let (s, d) = negativo();
    let medida = conversion(&d).measured.unwrap().base;
    let borde = s.pick_negative_base(&d, 0.02, 0.5).unwrap();
    let b = conversion(&borde).base.expect("base elegida");
    assert!((0..3).all(|c| (b[c] - medida[c]).abs() < 2e-3), "el borde dio {b:?}, la medida {medida:?}");

    let centro = s.pick_negative_base(&d, 0.5, 0.5).unwrap();
    assert!(
        dif(&vista16(&s, &centro, 256).2, &vista16(&s, &d, 256).2) >= 257,
        "la base elegida no cambió la conversión"
    );
    let quitada = centro.without_negative_base().unwrap();
    assert_eq!(quitada, d, "quitar la base no vuelve al documento de antes");

    let sin_medir = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    assert!(!sin_medir.negative_advanced() && conversion(&sin_medir).measured.is_none());
    let elegida = s.pick_negative_base(&sin_medir, 0.5, 0.5).unwrap();
    assert!(elegida.negative_advanced(), "elegir la base no pasó a Avanzada");
    assert_eq!(conversion(&elegida).measured, conversion(&d).measured, "sin medida, elegir no midió como «medir»");
    assert!(conversion(&elegida).base.is_some());
}

/// El cuentagotas promedia un vecindario como Lightcraft: radio de una doscientosava parte del lado largo, de 2 a 32
/// píxeles (aquí 384 / 200 = 1, así que 2: 5 × 5), sobre el escaneo con su ruido. Sin recorte ni orientación, el centro
/// del píxel (cx, cy) está en ((cx + 0,5) / ancho, (cy + 0,5) / alto).
#[test]
fn d7_el_cuentagotas_promedia_como_lightcraft() {
    let (s, d) = negativo();
    let wk = s.working();
    for (cx, cy) in [(200usize, 130usize), (60, 200), (300, 40)] {
        let vecinos: Vec<[f32; 3]> = (cy - 2..=cy + 2)
            .flat_map(|y| (cx - 2..=cx + 2).map(move |x| (x, y)))
            .map(|(x, y)| wk.data[y * wk.width + x])
            .collect();
        let esperado = scan_colour_mean(&vecinos);
        let (x, y) = ((cx as f64 + 0.5) / wk.width as f64, (cy as f64 + 0.5) / wk.height as f64);
        let b = conversion(&s.pick_negative_base(&d, x, y).unwrap()).base.unwrap();
        assert!(
            (0..3).all(|c| (b[c] - esperado[c]).abs() < 1e-12),
            "en ({cx}, {cy}) eligió {b:?}, el 5 × 5 da {esperado:?}"
        );
        let solo = scan_colour_mean(&[wk.data[cy * wk.width + cx]]);
        assert!(
            (0..3).any(|c| (solo[c] - esperado[c]).abs() > 1e-6),
            "en ({cx}, {cy}) el ruido no distingue el promedio del píxel"
        );
    }
}

/// El documento con la orientación y el recorte dados, sobre `base`.
fn encuadrado(base: &Develop, orientacion: &str, rect: [f64; 4], angulo: f64, volteo: (bool, bool)) -> Develop {
    let mut v = serde_json::to_value(&base.develop).unwrap();
    v["orientation"] = json!(orientacion);
    v["crop"] = json!({"aspect": null, "flip_h": volteo.0, "flip_v": volteo.1,
        "geometry": {"angle": angulo, "rect": {"x0": rect[0], "y0": rect[1], "x1": rect[2], "y1": rect[3]}}});
    Develop { develop: serde_json::from_value(v).unwrap(), ..base.clone() }
}

const ORIENTACIONES: [&str; 8] =
    ["Normal", "FlipH", "Rotate180", "FlipV", "Transpose", "Rotate90", "Transverse", "Rotate270"];

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// Lo que elige el cuentagotas es el escaneo bajo el cursor. Un escaneo gris (degradado) con una rejilla de 96
    /// marcas de 11 × 11 píxeles cada 32, cada una de un color saturado distinto; con orientación, recorte, volteos y enderezado
    /// al azar, el render de un digital enseña las marcas en algún sitio de la vista. Elegir la base en el centro de cada
    /// marca que se ve entera da exactamente el color de una marca del escaneo, y elegir en el fondo, un gris. (Por la
    /// posición y no por el color: la vista va en Display P3 y el cuentagotas da sRGB lineal.) Las marcas lejanas del centro del recorte son las que delatan un enderezado mal llevado: el giro las mueve más que su
    /// medio lado.
    #[test]
    fn d7_el_cuentagotas_elige_lo_que_hay_bajo_el_cursor(
        o in 0usize..8, x0 in 0.0..0.25f64, y0 in 0.0..0.25f64, x1 in 0.75..1.0f64, y1 in 0.75..1.0f64,
        angulo in -10.0..10.0f64, fh: bool, fv: bool,
    ) {
        let centros: Vec<(usize, usize)> = (0..12).flat_map(|i| (0..8).map(move |j| (16 + 32 * i, 16 + 32 * j))).collect();
        let marca = |i: usize| {
            let (x, y) = (i % prueba::ANCHO, i / prueba::ANCHO);
            centros.iter().position(|&(cx, cy)| x.abs_diff(cx) <= 5 && y.abs_diff(cy) <= 5)
        };
        let tiff = prueba::tiff_rgb(|i| match marca(i) {
            Some(k) => [0.85, 0.15 + 0.6 * k as f64 / 95.0, 0.1],
            None => {
                let (x, y) = ((i % prueba::ANCHO) as f64, (i / prueba::ANCHO) as f64);
                [0.1 + 0.3 * (x + y) / (prueba::ANCHO + prueba::ALTO) as f64; 3]
            }
        });
        let s = Session::from_bytes(&tiff).unwrap();
        let wk = s.working();
        let colores: Vec<[f64; 3]> = centros.iter().map(|&(cx, cy)| scan_colour_mean(&[wk.data[cy * wk.width + cx]])).collect();
        let rect = [x0, y0, x1, y1];
        let (w, h, v) = vista16(&s, &encuadrado(&Develop::neutral(), ORIENTACIONES[o], rect, angulo, (fh, fv)), 0);
        let (w, h) = (w as usize, h as usize);
        // Las marcas en la vista: píxeles saturados (el fondo y lo de fuera del escaneo son grises), por componentes.
        let saturado = |x: usize, y: usize| {
            let p = &v[(y * w + x) * 4..][..3];
            (*p.iter().max().unwrap() - *p.iter().min().unwrap()) as f64 > 0.25 * 65535.0
        };
        let mut visto = vec![false; w * h];
        let mut marcas = vec![];
        for y0 in 0..h {
            for x0 in 0..w {
                if visto[y0 * w + x0] || !saturado(x0, y0) {
                    continue;
                }
                let (mut pila, mut n, mut sx, mut sy, mut borde) = (vec![(x0, y0)], 0.0, 0.0, 0.0, false);
                visto[y0 * w + x0] = true;
                while let Some((x, y)) = pila.pop() {
                    n += 1.0;
                    sx += x as f64 + 0.5;
                    sy += y as f64 + 0.5;
                    borde |= x == 0 || y == 0 || x + 1 == w || y + 1 == h;
                    for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                        let (xx, yy) = (x as i64 + dx, y as i64 + dy);
                        if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                            let (xx, yy) = (xx as usize, yy as usize);
                            if !visto[yy * w + xx] && saturado(xx, yy) {
                                visto[yy * w + xx] = true;
                                pila.push((xx, yy));
                            }
                        }
                    }
                }
                if !borde {
                    marcas.push((sx / n / w as f64, sy / n / h as f64));
                }
            }
        }
        // El recorte más pequeño (la mitad de cada lado: 192 × 128 píxeles del escaneo) deja unas 24 enteras.
        prop_assert!(marcas.len() >= 8, "sólo {} marcas enteras en la vista", marcas.len());
        let bn = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
        let bn = encuadrado(&s.measure_negative(&bn, DEFAULT_BORDER).unwrap(), ORIENTACIONES[o], rect, angulo, (fh, fv));
        for &(u, t) in &marcas {
            let b = s.pick_negative_base(&bn, u, t).unwrap().interpretation.negative.unwrap().base.unwrap();
            let mas_cerca = colores.iter().map(|c| (0..3).map(|k| (b[k] - c[k]).abs()).fold(0.0, f64::max)).fold(f64::MAX, f64::min);
            prop_assert!(mas_cerca < 1e-9, "en la marca vista en ({u:.3}, {t:.3}) eligió {b:?}, que no es el color de ninguna");
        }
        // Y en el fondo, lejos de toda marca: un gris. El vecindario es de 5 × 5 píxeles del escaneo y la vista lo aumenta
        // hasta el doble (el recorte deja al menos la mitad de cada lado): ±8 píxeles de la vista sin marca lo cubren.
        let fondo = (8..h - 8).step_by(5).flat_map(|y| (8..w - 8).step_by(5).map(move |x| (x, y))).find(|&(x, y)| {
            (x - 8..=x + 8).all(|xx| (y - 8..=y + 8).all(|yy| !saturado(xx, yy)))
        });
        if let Some((x, y)) = fondo {
            let f = s.pick_negative_base(&bn, (x as f64 + 0.5) / w as f64, (y as f64 + 0.5) / h as f64).unwrap();
            let f = f.interpretation.negative.unwrap().base.unwrap();
            prop_assert!((f[0] - f[1]).abs() < 1e-6 && (f[1] - f[2]).abs() < 1e-6, "en el fondo eligió {f:?}");
        }
    }
}
