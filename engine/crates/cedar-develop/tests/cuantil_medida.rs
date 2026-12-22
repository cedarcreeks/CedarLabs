//! B1: la medida de un negativo (`lightcraft_film::measure::measure`) toma la base, el negro y el blanco de cada canal como
//! la muestra de su rango (`ceil(q·n)`-ésima), exacta. La de Lightcraft daba el borde inferior de su caja en un histograma
//! de 1024 cajas sobre lo codificado en sRGB: en la zona densa de un canal (transmitancia ~0,001, el tramo lineal de sRGB)
//! una caja es un 7 % del valor, y el blanco de un canal muy denso salía un 2 % más denso (`negativo_color.rs`, P1c).
//! Arreglado en la copia parcheada `vendor/lightcraft-film` (ORIGEN.md).

use lightcraft_pipeline::negative::film::{MeasureOptions, measure::measure};

/// El valor de rango `ceil(q·n)` (al menos el primero) de las muestras.
fn exacto(v: &[f32], q: f32) -> f32 {
    let mut v = v.to_vec();
    v.sort_by(f32::total_cmp);
    let k = ((q as f64 * v.len() as f64).ceil() as usize).clamp(1, v.len());
    v[k - 1]
}

#[test]
fn la_base_el_negro_y_el_blanco_son_las_muestras_de_su_rango() {
    // Tres canales en rampa logarítmica de transmitancias, de 1 a 1/2000 (el azul de un negativo color denso) con distinto
    // tramo cada uno, con la cuantización de un escaneo de 16 bits. Sin borde: se miden todas.
    let (w, h) = (500, 400);
    let caida = [2000f64, 300.0, 40.0];
    let px: Vec<[f32; 3]> = (0..w * h)
        .map(|i| {
            let s = ((i * 7919) % (w * h)) as f64 / (w * h - 1) as f64;
            std::array::from_fn(|c| (((-s * caida[c].ln()).exp() * 65535.0).round() / 65535.0) as f32)
        })
        .collect();
    let o = MeasureOptions { border: 0.0, neutral: false, ..MeasureOptions::default() };
    let m = measure(&px, w, h, &o).unwrap();
    let mut peor = (0.0f64, "", 0usize);
    for c in 0..3 {
        let canal: Vec<f32> = px.iter().map(|p| p[c]).collect();
        for (nombre, medido, q) in [
            ("base", m.base[c], 1.0 - o.base_clip),
            ("negro", m.black[c], 1.0 - o.black_clip),
            ("blanco", m.white[c], o.white_clip),
        ] {
            let e = exacto(&canal, q);
            let rel = ((medido - e) as f64 / e as f64).abs();
            eprintln!("canal {c} {nombre}: medido {medido:.7}, exacto {e:.7}, {:.4} %", rel * 100.0);
            if rel > peor.0 {
                peor = (rel, nombre, c);
            }
        }
    }
    // Lo único que separa la medida del valor exacto es la ida y vuelta por sRGB en f32 (~1e-7).
    assert!(peor.0 <= 1e-5, "el {} del canal {} se aparta un {:.3} % de su muestra", peor.1, peor.2, peor.0 * 100.0);
}
