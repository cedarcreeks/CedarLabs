//! I11: el experimento de la ficha que decide si se resta el velo de una diapositiva (candidato B, `docs/RESEARCH.md`).
//!
//! `cargo run --release -p cedar-develop --example diapositiva_densa`
//!
//! Tres variantes sobre la misma diapositiva sintética: P0 sólo levanta la exposición, P1 resta un único negro gris (la
//! luminancia media de la montura) y P2 resta el negro de cada canal (su media en la montura). Se comparan con la referencia
//! `g·T·K` por cajas del valor de referencia, donde hay información (`g·T > 3σ`).

#[path = "../tests/comun/diapositiva.rs"]
mod diapositiva;

use diapositiva::{Escaner, Zona, diapositiva};

const CAJAS: [(f64, f64); 4] = [(-8.0, -6.0), (-6.0, -4.0), (-4.0, -2.0), (-2.0, 0.0)];
const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];

fn mediana(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

/// Errores (mediana de `|log2(est/ref)|`) por caja, la fracción de estimados ≤ 0 y la fracción bajo el ruido.
fn medir(subexp: f64, bits: u32, semilla: u64, variante: usize) -> ([f64; 4], [usize; 4], f64, f64, f64) {
    let esc = Escaner::ficha(bits);
    let d = diapositiva(subexp, &esc, semilla);
    let k = if subexp > 0.0 { 4f64.powf(1.75) } else { 1.0 };
    let montura: Vec<&[f64; 3]> =
        d.lineal.iter().zip(&d.zona).filter(|(_, z)| **z == Zona::Montura).map(|(l, _)| l).collect();
    let negro: [f64; 3] = std::array::from_fn(|c| montura.iter().map(|l| l[c]).sum::<f64>() / montura.len() as f64);
    let gris = (0..3).map(|c| LUMA[c] * negro[c]).sum::<f64>();
    let resta: [f64; 3] = match variante {
        0 => [0.0; 3],
        1 => [gris; 3],
        _ => negro,
    };
    let umbral = 3.0 * esc.sigma_lectura;
    let mut errores: [Vec<f64>; 4] = Default::default();
    let (mut no_positivos, mut total, mut bajo_ruido, mut imagen) = (0usize, 0usize, 0usize, 0usize);
    for i in 0..d.lineal.len() {
        if d.zona[i] == Zona::Montura {
            continue;
        }
        imagen += 1;
        if d.senal[i][1] < umbral {
            bajo_ruido += 1;
        }
        let referencia_g = d.senal[i][1] * k;
        let Some(caja) = CAJAS.iter().position(|(a, b)| referencia_g >= 2f64.powf(*a) && referencia_g < 2f64.powf(*b))
        else {
            continue;
        };
        for c in 0..3 {
            if d.senal[i][c] <= umbral {
                continue;
            }
            let referencia = d.senal[i][c] * k;
            let estimado = (d.lineal[i][c] - resta[c]) * k;
            total += 1;
            errores[caja].push(if estimado <= 0.0 {
                no_positivos += 1;
                4.0
            } else {
                (estimado / referencia).log2().abs().min(4.0)
            });
        }
    }
    let n = std::array::from_fn(|j| errores[j].len());
    // La otra lectura de «el error de [2⁻⁸, 2⁻⁴)»: la mediana de todos sus píxeles juntos, no la media de dos cajas.
    let juntas = mediana(errores[0].iter().chain(&errores[1]).copied().collect());
    let e = std::array::from_fn(|j| mediana(std::mem::take(&mut errores[j])));
    (e, n, no_positivos as f64 / total.max(1) as f64, bajo_ruido as f64 / imagen as f64, juntas)
}

fn main() {
    let semillas = [11u64, 23, 47];
    let nombres = ["P0 levantar", "P1 negro gris", "P2 negro por canal"];
    // resultado[exposición][bits][variante] = media de las tres semillas, por caja
    let mut resultado = [[[[0.0f64; 4]; 3]; 2]; 2];
    let mut juntas = [0.0f64; 3];
    for (ie, subexp) in [0.0, 2.0].into_iter().enumerate() {
        for (ib, bits) in [16u32, 8].into_iter().enumerate() {
            println!("\n{} a {bits} bits", if subexp > 0.0 { "DENSA (−2 EV)" } else { "CORRECTA" });
            println!(
                "{:20} {:>10} {:>10} {:>10} {:>10} {:>8}",
                "variante", "[2⁻⁸,2⁻⁶)", "[2⁻⁶,2⁻⁴)", "[2⁻⁴,2⁻²)", "[2⁻²,1)", "≤0 %"
            );
            for v in 0..3 {
                let mut suma = [0.0; 4];
                let mut np = 0.0;
                let mut ns = [0usize; 4];
                let mut bajo = 0.0;
                for &s in &semillas {
                    let (e, n, p, b, jj) = medir(subexp, bits, s, v);
                    if ie == 1 && ib == 0 {
                        juntas[v] += jj / semillas.len() as f64;
                    }
                    for j in 0..4 {
                        suma[j] += e[j] / semillas.len() as f64;
                    }
                    np += p / semillas.len() as f64;
                    ns = n;
                    bajo = b;
                }
                resultado[ie][ib][v] = suma;
                println!(
                    "{:20} {:>10.4} {:>10.4} {:>10.4} {:>10.4} {:>8.3}",
                    nombres[v],
                    suma[0],
                    suma[1],
                    suma[2],
                    suma[3],
                    100.0 * np
                );
                if v == 2 {
                    println!(
                        "  píxeles×canal por caja (una semilla): {ns:?}; bajo el ruido (canal G): {:.1} %",
                        100.0 * bajo
                    );
                }
            }
        }
    }
    // El criterio de la ficha, escrito antes de medir.
    let densa = &resultado[1][0];
    let sombras = |v: usize| (densa[v][0] + densa[v][1]) / 2.0;
    let c1 = sombras(2) <= 0.5 * sombras(0) && sombras(2) <= 0.75 * sombras(1);
    let c2 = densa[2][3] - densa[0][3] <= 0.02;
    let correcta = &resultado[0][0];
    let c3 = (0..4).all(|j| correcta[2][j] - correcta[0][j] <= 0.02 || correcta[0][j].is_nan());
    println!("\nCRITERIO (densa, 16 bits): sombras P0 {:.4}, P1 {:.4}, P2 {:.4}", sombras(0), sombras(1), sombras(2));
    println!("  1. P2 ≤ 50 % de P0 y ≤ 75 % de P1 en [2⁻⁸,2⁻⁴): {c1}");
    println!("  2. P2 no sube más de 0,02 en [2⁻²,1): {c2} ({:+.4})", densa[2][3] - densa[0][3]);
    println!("  3. en la correcta ninguna caja empeora más de 0,02: {c3}");
    let c1b = juntas[2] <= 0.5 * juntas[0] && juntas[2] <= 0.75 * juntas[1];
    println!(
        "  1 bis. con la mediana de [2⁻⁸,2⁻⁴) junta: P0 {:.4}, P1 {:.4}, P2 {:.4} → {c1b} (P2/P1 {:.3})",
        juntas[0],
        juntas[1],
        juntas[2],
        juntas[2] / juntas[1]
    );
    println!("  → {}", if c1 && c2 && c3 { "SE ADOPTA B (restar el velo por canal)" } else { "NO se adopta B" });
}
