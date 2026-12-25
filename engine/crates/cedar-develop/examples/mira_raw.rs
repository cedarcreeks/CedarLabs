//! Abre un RAW y dice cuánto tarda y qué sale; con una segunda ruta, escribe la vista por defecto como TIFF de 8 bits.
//! `cargo run --release -p cedar-develop --example mira_raw -- FOTO.RAF [SALIDA.tif]`

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use cedar_develop::{Develop, Document, Session, metadatos};
use cedar_engine::codec::ExportFormat;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let de = a.first().expect("falta la foto");
    let t = Instant::now();
    let s = Session::open(Path::new(de)).unwrap_or_else(|e| panic!("{e}"));
    let i = s.info();
    println!("{} {} × {} en {:.2} s", i.format, i.width, i.height, t.elapsed().as_secs_f64());
    i.notes.iter().for_each(|n| println!("  {n}"));
    if let Some(a) = a.get(1) {
        let mut d = Develop::neutral();
        d.develop.orientation = metadatos::giro(&std::fs::read(de).unwrap());
        s.export(&Document::from(d), Path::new(a), ExportFormat::Tiff8, &AtomicBool::new(false)).unwrap();
    }
}
