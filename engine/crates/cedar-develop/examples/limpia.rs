//! El antes y el después de «Smart Dust»: revela un negativo color con el preset «Noritsu», tal cual y con las motas quitadas.
//! `cargo run --release -p cedar-develop --example limpia -- ESCANEO SALIDA [SENSIBILIDAD]` → `SALIDA_antes.jpg`,
//! `SALIDA_despues.jpg` y `SALIDA.json` (las motas).

use std::path::Path;
use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Interpretation, Material, Session};
use cedar_engine::codec::ExportFormat;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let sens = a.get(2).map_or(50.0, |v| v.parse().unwrap());
    let s = Session::open(Path::new(&a[0])).unwrap();
    let d = Develop { interpretation: Interpretation::of(Material::NegativeColour), ..Develop::neutral() };
    let d = s.measure_negative(&d, 0.05).unwrap();
    let d = d.with_preset("cl.noritsu", 100.0).unwrap();
    let motas = s.find_dust(&d, sens).unwrap();
    let limpio = s.remove_dust(&d, &motas).unwrap();
    for (n, doc) in [("antes", d), ("despues", limpio)] {
        let f = format!("{}_{n}.jpg", a[1]);
        s.export(&Document::from(doc), Path::new(&f), ExportFormat::Jpeg { quality: 95 }, &AtomicBool::new(false))
            .unwrap();
    }
    std::fs::write(format!("{}.json", a[1]), serde_json::to_string(&motas).unwrap()).unwrap();
    println!("{} motas", motas.len());
}
