//! I11: la R2 de la ficha, que no pasó: marcar como «bajo el ruido» lo que cae por debajo del negro + 3σ medidos en la
//! montura. Repite la medida que se hizo con ese código en el motor (16-dic) sobre la imagen de trabajo de la sesión.
//!
//! `cargo run --release -p cedar-develop --example diapositiva_suelo`
//!
//! Criterio de la ficha: marcar ≥ 95 % de los píxeles con `g·T < 3σ` en los tres canales y ≤ 5 % de los que tienen algún
//! canal con `g·T > 6σ`. Con el escáner de la ficha salió 83,25 % y 0,00 %, y el suelo no entró en el mapa. La misma
//! cuenta sin luz parásita (`parasita` 0) sale 80,40 % y 0,00 %: no es la luz parásita, como se creyó primero, sino el
//! propio criterio. Un umbral de 3σ marca el 54–83 % de lo que tiene entre 1 y 3σ de señal, y el 95 % no se alcanza.

#[path = "../tests/comun/diapositiva.rs"]
mod diapositiva;

use cedar_develop::{SLIDE_BORDER, Session};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_profile;
use cedar_engine::tone::{RenderBuffer, RenderData};
use diapositiva::{Escaner, Zona, diapositiva};

fn main() {
    for (nombre, esc) in [
        ("el escáner de la ficha", Escaner::ficha(16)),
        ("sin luz parásita", Escaner { parasita: 0.0, ..Escaner::ficha(16) }),
    ] {
        println!("{nombre}:");
        medir(&esc);
    }
}

fn medir(esc: &Escaner) {
    let d = diapositiva(2.0, esc, 7);
    let v: Vec<u16> = d.codigo.iter().flat_map(|q| [q[0], q[1], q[2], u16::MAX]).collect();
    let buf = RenderBuffer { width: d.w as u32, height: d.h as u32, channels: 4, data: RenderData::U16(v) };
    let s = Session::from_bytes(&encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap();
    let wk = s.working();
    let (w, h) = (wk.width, wk.height);
    let (bw, bh) = ((w as f64 * SLIDE_BORDER).round() as usize, (h as f64 * SLIDE_BORDER).round() as usize);
    let franja: Vec<[f32; 3]> = (0..w * h)
        .filter(|i| {
            let (x, y) = (i % w, i / w);
            x < bw || x >= w - bw || y < bh || y >= h - bh
        })
        .map(|i| wk.data[i])
        .collect();
    let n = franja.len() as f64;
    let negro: [f64; 3] = std::array::from_fn(|c| franja.iter().map(|p| p[c] as f64).sum::<f64>() / n);
    let sigma_m: [f64; 3] =
        std::array::from_fn(|c| (franja.iter().map(|p| (p[c] as f64 - negro[c]).powi(2)).sum::<f64>() / n).sqrt());
    let suelo: [f64; 3] = std::array::from_fn(|c| negro[c] + 3.0 * sigma_m[c]);
    println!("negro {negro:.5?}, σ medida {sigma_m:.5?}");
    let sigma = esc.sigma_lectura;
    let (mut cajas, mut zonas) = ([[0usize; 2]; 6], std::collections::BTreeMap::<String, [usize; 2]>::new());
    let (mut debajo, mut encima) = ([0usize; 2], [0usize; 2]);
    for i in 0..w * h {
        if d.zona[i] == Zona::Montura {
            continue;
        }
        let marcado = (0..3).all(|c| (wk.data[i][c] as f64) < suelo[c]) as usize;
        let k = d.senal[i].iter().fold(0f64, |a, &x| a.max(x)) / sigma;
        if k < 6.0 {
            cajas[k as usize][0] += 1;
            cajas[k as usize][1] += marcado;
        }
        if k < 1.0 {
            let z = zonas.entry(format!("{:?}", d.zona[i])).or_default();
            z[0] += 1;
            z[1] += marcado;
        }
        if d.senal[i].iter().all(|&x| x < 3.0 * sigma) {
            debajo[0] += 1;
            debajo[1] += marcado;
        } else if d.senal[i].iter().any(|&x| x > 6.0 * sigma) {
            encima[0] += 1;
            encima[1] += marcado;
        }
    }
    let pc = |c: [usize; 2]| 100.0 * c[1] as f64 / c[0].max(1) as f64;
    for (j, c) in cajas.iter().enumerate() {
        println!("señal {j}–{}σ: {} píxeles, marcados {:.1} %", j + 1, c[0], pc(*c));
    }
    for (z, c) in &zonas {
        println!("bajo 1σ en {z}: {} píxeles, marcados {:.1} %", c[0], pc(*c));
    }
    let (a, f) = (pc(debajo), pc(encima));
    println!(
        "bajo el ruido: {} píxeles, marcados {a:.2} % (≥ 95); con señal: {}, marcados {f:.2} % (≤ 5)",
        debajo[0], encima[0]
    );
    println!("→ {}", if a >= 95.0 && f <= 5.0 { "PASA" } else { "NO PASA" });
}
