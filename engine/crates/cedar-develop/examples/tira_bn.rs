//! La conversión del negativo B/N con película real (T010): los fotogramas de una tira, revelados con los ajustes por
//! defecto. Escribe de cada uno `solo_N.jpg` (su propia medida, lo que hace la app) y `carrete_N.jpg` (la del primero
//! para todos, lo que hace al compartirla, A4), y dice lo que midió, en densidad sobre la base.
//!
//! Uso: cargo run --release -p cedar-develop --example tira_bn -- CARPETA F1.tif F2.tif …

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cedar_develop::{DEFAULT_BORDER, Develop, Document, Interpretation, Session};
use cedar_engine::codec::ExportFormat;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = PathBuf::from(&a[1]);
    std::fs::create_dir_all(&dir).unwrap();
    let bn = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    let no = AtomicBool::new(false);
    let mut primero = None;
    for (i, ruta) in a[2..].iter().enumerate() {
        let s = Session::open(&PathBuf::from(ruta)).unwrap();
        let solo = s.measure_negative(&bn, DEFAULT_BORDER).unwrap();
        let m = solo.interpretation.negative.as_ref().unwrap().measured.unwrap();
        let d = |v: [f64; 3]| [0, 1, 2].map(|c| (m.base[c] / v[c]).log10());
        println!("{} base {:.3?} · negro D {:.2?} · blanco D {:.2?}", i + 1, m.base, d(m.black), d(m.white));
        let mut carrete = bn.clone();
        carrete.interpretation.negative.as_mut().unwrap().measured = Some(*primero.get_or_insert(m));
        for (nombre, dev) in [("solo", solo), ("carrete", carrete)] {
            let salida = dir.join(format!("{nombre}_{}.jpg", i + 1));
            s.export(&Document::from(dev), &salida, ExportFormat::Jpeg { quality: 92 }, &no).unwrap();
        }
    }
}
