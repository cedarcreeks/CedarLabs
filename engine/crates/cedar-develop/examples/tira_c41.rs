//! ¿Basta la medida de un fotograma para todo el carrete? (T010, T015). Los fotogramas de una tira real de C-41, revelados
//! con cinco medidas:
//!
//! - `solo`: cada uno, la suya (lo que hace la app al elegir el material).
//! - `noritsu`: la misma, con el preset «Noritsu» al 100 % (T042).
//! - `compartida`: la del fotograma `CUAL` para todos (lo que hace la app al compartir con el carrete, A4).
//! - `hueco`: una para todos; la base y el negro, los del hueco sin exponer entre fotogramas; el blanco, el más denso
//!   de los medidos; el equilibrio, la media geométrica de los medidos.
//! - `hueco_sin_equilibrio`: la misma, sin equilibrio.
//! - `hueco_blanco_mediano`: como `hueco`, con la mediana de los blancos medidos.
//!
//! El hueco se lee con el cuentagotas de la app, en el centro del ancho y a la altura que se da para cada fotograma.
//!
//! Uso: cargo run --release -p cedar-develop --example tira_c41 -- CARPETA CUAL F1.tif:0.97 F2.tif:0.03 …

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cedar_develop::{DEFAULT_BORDER, Develop, Document, Interpretation, Session};
use cedar_engine::codec::ExportFormat;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (dir, cual) = (PathBuf::from(&a[1]), a[2].parse::<usize>().unwrap() - 1);
    std::fs::create_dir_all(&dir).unwrap();
    let c41 = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    let f = |v: [f64; 3]| format!("{:.3}/{:.3}/{:.3}", v[0], v[1], v[2]);
    let mut fotos = Vec::new();
    for (i, x) in a[3..].iter().enumerate() {
        let (ruta, y) = x.rsplit_once(':').unwrap();
        let s = Session::open(&PathBuf::from(ruta)).unwrap();
        let solo = s.measure_negative(&c41, DEFAULT_BORDER).unwrap();
        let m = solo.interpretation.negative.as_ref().unwrap().measured.unwrap();
        let hueco = s
            .pick_negative_base(&solo, 0.5, y.parse().unwrap())
            .unwrap()
            .interpretation
            .negative
            .unwrap()
            .base
            .unwrap();
        println!(
            "{} negro {} · hueco {} · blanco {} · equilibrio {}",
            i + 1,
            f(m.black),
            f(hueco),
            f(m.white),
            f(m.balance)
        );
        fotos.push((s, solo, m, hueco));
    }
    let n = fotos.len();
    let mediana = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        (v[(n - 1) / 2] + v[n / 2]) / 2.0
    };
    let mut carrete = fotos[0].2;
    for c in 0..3 {
        carrete.base[c] = mediana(fotos.iter().map(|x| x.3[c]).collect());
        carrete.black[c] = carrete.base[c];
        carrete.white[c] = fotos.iter().map(|x| x.2.white[c]).fold(f64::INFINITY, f64::min);
        carrete.balance[c] = (fotos.iter().map(|x| x.2.balance[c].ln()).sum::<f64>() / n as f64).exp();
    }
    println!("carrete: base {} · blanco {} · equilibrio {}", f(carrete.base), f(carrete.white), f(carrete.balance));
    let mut mediano = carrete;
    mediano.white = [0, 1, 2].map(|c| mediana(fotos.iter().map(|x| x.2.white[c]).collect()));
    println!("blanco mediano: {}", f(mediano.white));
    let con = |m| {
        let mut d = c41.clone();
        d.interpretation.negative.as_mut().unwrap().measured = Some(m);
        d
    };
    let mut plano = carrete;
    plano.balance = [1.0; 3];
    let no = AtomicBool::new(false);
    for (i, (s, solo, ..)) in fotos.iter().enumerate() {
        for (nombre, d) in [
            ("solo", solo.clone()),
            ("noritsu", solo.with_preset("cl.noritsu", 100.0).unwrap()),
            ("compartida", con(fotos[cual].2)),
            ("hueco", con(carrete)),
            ("hueco_sin_equilibrio", con(plano)),
            ("hueco_blanco_mediano", con(mediano)),
        ] {
            let ruta = dir.join(format!("{nombre}_{}.jpg", i + 1));
            s.export(&Document::from(d), &ruta, ExportFormat::Jpeg { quality: 92 }, &no).unwrap();
        }
    }
}
