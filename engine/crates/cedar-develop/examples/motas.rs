//! Lo que `polvo` mide en un escaneo, en JSON, para ajustar y juzgar sus pesos fuera (`docs/RESEARCH.md`, «Smart Dust»).
//! `cargo run --release -p cedar-develop --example motas -- ESCANEO`

use cedar_develop::{Session, polvo};

fn main() {
    let f = std::env::args().nth(1).expect("falta el escaneo");
    let s = Session::open(std::path::Path::new(&f)).expect("no se abre");
    let w = s.working();
    let t = std::time::Instant::now();
    let r = polvo::reducida(&w);
    let c = polvo::candidatas(&r);
    let ms = t.elapsed().as_secs_f64() * 1e3;
    println!(
        "{}",
        serde_json::json!({"ancho": r.width, "alto": r.height, "ms": ms, "candidatas": serde_json::to_value(&c).unwrap()})
    );
}
