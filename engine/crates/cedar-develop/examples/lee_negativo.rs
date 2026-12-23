//! Lo que el técnico (T060) lee y dice de cada escaneo: la base, las densidades y, con `--juicio`, qué le pasa a la foto. `--quita Q` recorta antes
//! esa parte de cada lado. Una línea JSON por fichero.
//!
//! Uso: cargo run --release -p cedar-develop --example lee_negativo -- [--quita 0.12] [--juicio] F1.tiff …

use std::path::PathBuf;

use cedar_develop::{DEFAULT_BORDER, Develop, Interpretation, Session};

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let q: f64 = match a.first().is_some_and(|x| x == "--quita") {
        true => a.drain(..2).nth(1).unwrap().parse().unwrap(),
        false => 0.0,
    };
    let juicio = a.iter().any(|x| x == "--juicio");
    a.retain(|x| x != "--juicio");
    let mut d = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    d.develop.crop.geometry.rect = lightcraft_geom::Rect::new(q, q, 1.0 - q, 1.0 - q);
    for f in a {
        let s = Session::open(&PathBuf::from(&f)).unwrap();
        let que = match juicio {
            true => {
                let antes = s.measure_negative(&d, DEFAULT_BORDER).unwrap();
                let t = std::time::Instant::now();
                let j = s.judge_negative(&antes).unwrap();
                eprintln!("juicio: {} ms", t.elapsed().as_millis());
                let despues = s.judge_negative(&s.with_lab_print(&antes).unwrap()).unwrap();
                serde_json::to_string(&[j, despues])
            }
            false => serde_json::to_string(&s.read_negative(&d).unwrap()),
        };
        println!("{}", que.unwrap());
    }
}
