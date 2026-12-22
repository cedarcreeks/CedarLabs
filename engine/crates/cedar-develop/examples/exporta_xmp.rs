//! Escribe presets de fábrica como `.xmp` de Lightroom (T047). Uso: exporta_xmp CARPETA cl.eggers cl.tri-x …
use cedar_develop::{lightroom, presets};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    for id in &a[1..] {
        let p = presets::preset(id).expect("un preset de fábrica");
        let e = lightroom::escribir(p.nombre, "CedarLabs", &presets::ajustes_de(p).unwrap()).unwrap();
        let f = std::path::Path::new(&a[0]).join(format!("{}.xmp", p.nombre));
        std::fs::write(&f, e.xmp).unwrap();
        println!("{} · no cabe: {:?}", f.display(), e.no_caben);
    }
}
