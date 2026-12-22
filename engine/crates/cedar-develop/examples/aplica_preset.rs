//! Aplica un preset de fábrica a fotos digitales y las exporta como JPEG, a tamaño completo, por la sesión entera.
//!
//! Uso: cargo run --release -p cedar-develop --example aplica_preset -- CARPETA cl.wes-anderson 100,150 FOTO…
//! Escribe `CARPETA/NOMBRE_CANTIDAD.jpg`, en el espacio del original y derecha: el giro del EXIF se pone aquí, porque
//! sin biblioteca no hay documento inicial que lo traiga (T018).

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Session};
use cedar_engine::codec::ExportFormat;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (carpeta, id) = (Path::new(&a[0]), &a[1]);
    let cantidades: Vec<f64> = a[2].split(',').map(|c| c.parse().unwrap()).collect();
    for f in a[3..].iter().map(PathBuf::from) {
        let s = Session::open(&f).unwrap();
        let giro = lightcraft_meta::extract(&std::fs::read(&f).unwrap()).orientation.unwrap_or_default();
        for &c in &cantidades {
            let mut d = Develop::neutral().with_preset(id, c).unwrap();
            d.develop.orientation = giro;
            let salida = carpeta.join(format!("{}_{c}.jpg", f.file_stem().unwrap().to_string_lossy()));
            s.export(&Document::from(d), &salida, ExportFormat::Jpeg { quality: 93 }, &AtomicBool::new(false)).unwrap();
            println!("{}", salida.display());
        }
    }
}
