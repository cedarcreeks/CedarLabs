//! El detector de defectos de película de Lightcraft (`film_dust`) sobre un escaneo, para juzgarlo al lado del nuestro (T096): lo que
//! propone a cada sensibilidad, en píxeles de la imagen en que buscamos nosotros, y cuánto sobresale allí la densidad.
//! `cargo run --release -p cedar-develop --example defectos -- ESCANEO PPI SENSIBILIDAD…`

use std::sync::atomic::AtomicBool;

use cedar_develop::{Session, polvo};
use lightcraft_pipeline::film_dust::{Options, detect};
use lightcraft_raster::Rgb32f;

/// Cuánto sobresale la densidad en (x, y) sobre la mediana de una ventana de 25, en el canal en que menos.
fn sobresale(r: &Rgb32f, x: i64, y: i64) -> f32 {
    let (w, h) = (r.width as i64, r.height as i64);
    let d =
        |x: i64, y: i64, c: usize| -r.data[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize][c].max(1e-5).log10();
    (0..3)
        .map(|c| {
            let mut v: Vec<f32> =
                (-12..=12).flat_map(|j| (-12..=12).map(move |i| (i, j))).map(|(i, j)| d(x + i, y + j, c)).collect();
            let m = v.len() / 2;
            d(x, y, c) - *v.select_nth_unstable_by(m, f32::total_cmp).1
        })
        .fold(f32::MAX, f32::min)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let s = Session::open(std::path::Path::new(&a[0])).expect("no se abre");
    let w = s.working();
    let r = polvo::reducida(&w);
    let e = r.width as f32 / w.width as f32;
    let mm = a[1].parse::<f32>().unwrap() / 25.4;
    let todas: Vec<_> = a[2..]
        .iter()
        .map(|v| {
            let o = Options { sensitivity: v.parse().unwrap(), area: None, max_findings: usize::MAX, px_per_mm: mm };
            let t = std::time::Instant::now();
            let f = detect(&w, &o, &AtomicBool::new(false), &|_, _| {});
            let ms = t.elapsed().as_secs_f64() * 1e3;
            let halladas: Vec<_> = f
                .findings
                .iter()
                .map(|q| {
                    let trazo: Vec<[f32; 2]> = q.points.iter().map(|p| [p.0 * e, p.1 * e]).collect();
                    let radio = q.radius * e;
                    let n = radio.ceil() as i64 + 1;
                    let pico = trazo
                        .iter()
                        .flat_map(|p| {
                            let (x, y) = (p[0] as i64, p[1] as i64);
                            (-n..=n).flat_map(move |j| (-n..=n).map(move |i| (x + i, y + j)))
                        })
                        .map(|(x, y)| sobresale(&r, x, y))
                        .fold(0.0, f32::max);
                    serde_json::json!({"trazo": trazo, "radio": radio, "fuerza": q.strength, "clase": format!("{:?}", q.kind), "pico": pico})
                })
                .collect();
            serde_json::json!({"sensibilidad": o.sensitivity, "ms": ms, "halladas": halladas, "truncado": f.truncated})
        })
        .collect();
    println!("{}", serde_json::json!({"ancho": r.width, "alto": r.height, "escala": e, "vueltas": todas}));
}
