//! I11: la v2 del experimento del velo (ficha en `docs/RESEARCH.md`, escrita antes de medir), por la sesión entera.
//!
//! `cargo run --release -p cedar-develop --example diapositiva_densa_v2`
//!
//! L es lo que ya hay: el escaneo con el mejor `light.blacks` de Lightcraft. B resta antes el negro de cada canal medido en
//! la montura y elige igual su `light.blacks`. Los dos se juzgan contra el render de la diapositiva limpia.

#[path = "../tests/comun/diapositiva.rs"]
mod diapositiva;

use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Session};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_profile;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use diapositiva::{Diapositiva, Escaner, Zona, diapositiva, srgb_codificar, srgb_decodificar};

/// Un TIFF RGB de 16 bits con perfil sRGB a partir de valores lineales por píxel.
fn tiff(d: &Diapositiva, lineal: impl Fn(usize) -> [f64; 3]) -> Vec<u8> {
    let q = |x: f64| (srgb_codificar(x.clamp(0.0, 1.0)) * 65535.0).round() as u16;
    let v: Vec<u16> = (0..d.w * d.h)
        .flat_map(|i| {
            let l = lineal(i);
            [q(l[0]), q(l[1]), q(l[2]), u16::MAX]
        })
        .collect();
    let buf = RenderBuffer { width: d.w as u32, height: d.h as u32, channels: 4, data: RenderData::U16(v) };
    encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()
}

/// El revelado, decodificado a lineal (la vista P3 usa la curva sRGB).
fn revelar(s: &Session, exposicion: f64, negros: f64) -> Vec<[f64; 3]> {
    let mut dev = Develop::neutral();
    dev.set("light.exposure", exposicion).unwrap();
    dev.set("light.blacks", negros).unwrap();
    let no = AtomicBool::new(false);
    let r = s.render(&Document::from(dev), RenderRequest { max_side: 0, bits: 16, clip_overlay: false }, &no).unwrap();
    let RenderData::U16(v) = &r.buffer.data else { panic!("la vista de 16 bits") };
    v.as_chunks::<4>().0.iter().map(|p| std::array::from_fn(|c| srgb_decodificar(p[c] as f64 / 65535.0))).collect()
}

fn mediana(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

/// El error de la ficha: la conjunta [2⁻⁸, 2⁻⁴) y [2⁻², 1), por el G lineal de la referencia.
fn error(d: &Diapositiva, referencia: &[[f64; 3]], estimado: &[[f64; 3]], umbral: f64) -> [f64; 2] {
    let mut cajas: [Vec<f64>; 2] = Default::default();
    for i in 0..referencia.len() {
        if d.zona[i] == Zona::Montura {
            continue;
        }
        let g = referencia[i][1];
        let caja = if (2f64.powi(-8)..2f64.powi(-4)).contains(&g) {
            0
        } else if (0.25..1.0).contains(&g) {
            1
        } else {
            continue;
        };
        for c in 0..3 {
            if d.senal[i][c] <= umbral || referencia[i][c] <= 0.0 {
                continue;
            }
            let e = estimado[i][c];
            cajas[caja].push(if e <= 0.0 { 4.0 } else { (e / referencia[i][c]).log2().abs().min(4.0) });
        }
    }
    [mediana(std::mem::take(&mut cajas[0])), mediana(std::mem::take(&mut cajas[1]))]
}

fn main() {
    let semillas = [11u64, 23, 47];
    let rejilla: Vec<f64> = (0..=20).map(|k| -100.0 + 5.0 * k as f64).collect();
    // [exposición][variante L=0, B=1] = media de semillas de las dos cajas
    let mut media = [[[0.0f64; 2]; 2]; 2];
    for (ie, (subexp, exposicion)) in [(0.0, 0.0), (2.0, 3.5)].into_iter().enumerate() {
        println!("\n{}", if subexp > 0.0 { "DENSA (−2 EV), light.exposure 3,5" } else { "CORRECTA, light.exposure 0" });
        for &semilla in &semillas {
            let esc = Escaner::ficha(16);
            let d = diapositiva(subexp, &esc, semilla);
            let umbral = 3.0 * esc.sigma_lectura;
            let montura: Vec<usize> = (0..d.zona.len()).filter(|&i| d.zona[i] == Zona::Montura).collect();
            let negro: [f64; 3] =
                std::array::from_fn(|c| montura.iter().map(|&i| d.lineal[i][c]).sum::<f64>() / montura.len() as f64);
            let limpia = Session::from_bytes(&tiff(&d, |i| d.senal[i])).unwrap();
            let escaneo = Session::from_bytes(&tiff(&d, |i| d.lineal[i])).unwrap();
            let restada =
                Session::from_bytes(&tiff(&d, |i| std::array::from_fn(|c| (d.lineal[i][c] - negro[c]).max(0.0))))
                    .unwrap();
            let referencia = revelar(&limpia, exposicion, 0.0);
            let mejor = |s: &Session| {
                rejilla
                    .iter()
                    .map(|&b| (b, error(&d, &referencia, &revelar(s, exposicion, b), umbral)))
                    .min_by(|x, y| x.1[0].total_cmp(&y.1[0]))
                    .unwrap()
            };
            let (bl, el) = mejor(&escaneo);
            let (bb, eb) = mejor(&restada);
            println!(
                "  semilla {semilla}: negro medido {:.5} {:.5} {:.5} · L (blacks {bl:+.0}) {:.4} / {:.4} · B (blacks {bb:+.0}) {:.4} / {:.4}",
                negro[0], negro[1], negro[2], el[0], el[1], eb[0], eb[1]
            );
            for j in 0..2 {
                media[ie][0][j] += el[j] / semillas.len() as f64;
                media[ie][1][j] += eb[j] / semillas.len() as f64;
            }
        }
        println!(
            "  media: L {:.4} / {:.4} · B {:.4} / {:.4}",
            media[ie][0][0], media[ie][0][1], media[ie][1][0], media[ie][1][1]
        );
    }
    let (d, c) = (&media[1], &media[0]);
    let c1 = d[1][0] <= 0.75 * d[0][0];
    let c2 = d[1][1] <= d[0][1] + 0.02;
    let c3 = (0..2).all(|j| c[1][j] <= c[0][j] + 0.02);
    println!("\nCRITERIO v2");
    println!("  1. densa: B ≤ 0,75 × L en [2⁻⁸,2⁻⁴): {c1} (B/L {:.3})", d[1][0] / d[0][0]);
    println!("  2. densa: B ≤ L + 0,02 en [2⁻²,1): {c2} ({:+.4})", d[1][1] - d[0][1]);
    println!(
        "  3. correcta: ninguna caja empeora más de 0,02: {c3} ({:+.4}, {:+.4})",
        c[1][0] - c[0][0],
        c[1][1] - c[0][1]
    );
    println!("  → {}", if c1 && c2 && c3 { "SE ADOPTA B" } else { "NO se adopta B" });
}
