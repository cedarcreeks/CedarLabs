//! Dónde está el fotograma de cada escaneo (T097), en JSON: el nuestro (`propio`) o el de Lightcraft (`auto`, `holder`, `picture`), llamado
//! como lo llama su orden. Con `VARIANTE`, el escaneo cambiado antes de mirarlo: `90`, `180`, `tuerce=1`, `ppi=1200`, `corta=0.02` (por la izquierda),
//! `caja=x0,y0,x1,y1` (de 0 a 1). `PPI`: los del escaneo, 3200 si no se dice. Un fichero con `bn_` en el nombre es blanco y negro.
//! `cargo run --release -p cedar-develop --example fotograma -- METODO MARGEN ESCANEO…`

use cedar_develop::{Session, fotograma};
use lightcraft_geom::Orientation;
use lightcraft_pipeline::negative::film::{Method, find_frame};
use lightcraft_pipeline::negative::scan_values;
use lightcraft_raster::Rgb32f;
use lightcraft_raster::resample::{Filter, fit};

/// `img` girada `g` grados sobre su centro, con lo de fuera repetido.
fn tuerce(img: &Rgb32f, g: f64) -> Rgb32f {
    let (w, h) = (img.width as f64, img.height as f64);
    let (s, c) = g.to_radians().sin_cos();
    let en = |x: f64, y: f64| {
        let (dx, dy) = (x + 0.5 - w / 2.0, y + 0.5 - h / 2.0);
        let (x, y) = (w / 2.0 + dx * c + dy * s, h / 2.0 - dx * s + dy * c);
        img.data[(y.clamp(0.0, h - 1.0) as usize) * img.width + x.clamp(0.0, w - 1.0) as usize]
    };
    let data = (0..img.height * img.width).map(|i| en((i % img.width) as f64, (i / img.width) as f64)).collect();
    Rgb32f { width: img.width, height: img.height, data }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let margen = a[1].parse::<f32>().unwrap();
    let v = std::env::var("VARIANTE").unwrap_or_default();
    let (que, cuanto) = v.split_once('=').unwrap_or((&v, ""));
    for f in &a[2..] {
        let s = Session::open(std::path::Path::new(f)).expect("no se abre");
        let mut img = (*s.working()).clone();
        let mut ppi = std::env::var("PPI").map_or(3200.0, |v| v.parse().unwrap());
        let corte = |img: &Rgb32f, q: [f64; 4]| {
            let en = |v: f64, n: usize| (v * n as f64).round() as usize;
            let (x0, y0) = (en(q[0], img.width), en(q[1], img.height));
            img.crop(x0, y0, en(q[2], img.width) - x0, en(q[3], img.height) - y0)
        };
        match que {
            "" => {}
            "90" => img = img.oriented(Orientation::Rotate90),
            "180" => img = img.oriented(Orientation::Rotate180),
            "tuerce" => img = tuerce(&img, cuanto.parse().unwrap()),
            "corta" => img = corte(&img, [cuanto.parse().unwrap(), 0.0, 1.0, 1.0]),
            "caja" => {
                let q: Vec<f64> = cuanto.split(',').map(|v| v.parse().unwrap()).collect();
                img = corte(&img, [q[0], q[1], q[2], q[3]]);
            }
            "ppi" => {
                ppi = cuanto.parse().unwrap();
                let lado = (img.width.max(img.height) as f64 * ppi / 3200.0).round() as usize;
                img = fit(&img, lado, lado, Filter::Box);
            }
            _ => panic!("VARIANTE={v}"),
        }
        let t = std::time::Instant::now();
        let mut o = serde_json::json!({"foto": f, "ancho": img.width, "alto": img.height});
        if a[0] == "propio" {
            match fotograma::halla(&img, Some(ppi), f.contains("bn_"), None) {
                Ok(q) => (o["caja"], o["angulo"]) = (serde_json::json!(q.caja), serde_json::json!(q.angulo)),
                Err(e) => o["error"] = serde_json::json!(e),
            }
        } else {
            let r = fit(&img, 2560, 2560, Filter::Mitchell);
            let metodo = Method::from_name(&a[0]).expect("propio, auto, holder o picture");
            match find_frame(&scan_values(&r), r.width, r.height, None, margen, None, metodo) {
                Ok(q) => (o["caja"], o["angulo"]) = (serde_json::json!(q.rect), serde_json::json!(q.angle)),
                Err(e) => o["error"] = serde_json::json!(e.to_string()),
            }
        }
        o["ms"] = serde_json::json!(t.elapsed().as_secs_f64() * 1e3);
        println!("{o}");
    }
}
