//! El color por punto (T081) en un escaneo con grano: cuánto pesa lo que coge a 384 px (donde se mide el color, con el grano ya
//! promediado), en la vista y a tamaño completo. El criterio (P9), en `docs/PENDIENTES.md`, escrito antes de medir.
//!
//! `cargo run --release -p cedar-develop --example color_punto_grano -- FOTO.tif [puntos] [neutro] [solo]`

use cedar_develop::color_punto::{self, Etapa};
use cedar_develop::{DEFAULT_BORDER, Develop, Interpretation, Session};
use lightcraft_pipeline::{RenderRequest, SourceInfo, colorops};
use lightcraft_raster::Plane;

const CHICO: usize = 384;
const VISTA: usize = 2560;

/// Dónde pesa más de 0,95 a 384 px, y sus ocho vecinos también.
fn dentro(m: &Plane) -> Vec<bool> {
    let mut o = vec![false; m.data.len()];
    for y in 1..m.height - 1 {
        for x in 1..m.width - 1 {
            o[y * m.width + x] = (0..9).all(|k| m.data[(y + k / 3 - 1) * m.width + x + k % 3 - 1] > 0.95);
        }
    }
    o
}

fn media(m: &Plane, chico: &Plane, dentro: &[bool]) -> f64 {
    let (mut s, mut n) = (0.0, 0usize);
    for y in 0..m.height {
        let cy = y * chico.height / m.height;
        for x in 0..m.width {
            if dentro[cy * chico.width + x * chico.width / m.width] {
                s += m.data[y * m.width + x] as f64;
                n += 1;
            }
        }
    }
    s / n.max(1) as f64
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let cuantos: usize = a.get(1).and_then(|v| v.parse().ok()).unwrap_or(16);
    let s = Session::open(std::path::Path::new(&a[0])).unwrap();
    let base = if a.iter().any(|v| v == "neutro") {
        Develop::neutral()
    } else {
        let c41 = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
        s.measure_negative(&c41, DEFAULT_BORDER).unwrap()
    };
    // `solo`: con cada píxel por su cuenta, como en Lightcraft
    let solo = a.iter().any(|v| v == "solo");
    let src = s.working_for(&base);
    let largo = src.width.max(src.height);
    println!("{} × {}", src.width, src.height);
    let mut v: Vec<[f64; 4]> = Vec::new();
    for k in 0..200 {
        if v.len() == cuantos {
            break;
        }
        let (x, y) = (0.12 + 0.76 * (k as f64 * 0.618_034).fract(), 0.12 + 0.76 * (k as f64 * 0.754_878).fract());
        let c = s.color_at(&base, x, y, Etapa::Punto).unwrap();
        let d = color_punto::aplicar(&base, "pointColor.pick", &c.json()).unwrap();
        let alcance = |lado: usize| {
            let req = RenderRequest::fit(lado, lado);
            let [con, sin] = colorops::point_range(&src, &SourceInfo::default(), &d.effective(), &req, 0).unwrap();
            if solo { sin } else { con }
        };
        let chico = alcance(CHICO);
        assert_eq!(chico.width.max(chico.height), CHICO);
        let en = dentro(&chico);
        let n = en.iter().filter(|v| **v).count();
        // un color que apenas ocupa sitio no dice nada del moteado
        if n < 400 {
            continue;
        }
        // lo que a 384 px no pesa: a tamaño completo tampoco debería
        let nada: Vec<bool> = chico.data.iter().map(|v| *v < 0.01).collect();
        let (vista, entera) = (alcance(VISTA), alcance(largo));
        let fuera = media(&entera, &chico, &nada);
        let (vista, entera) = (media(&vista, &chico, &en), media(&entera, &chico, &en));
        println!(
            "({x:.2}, {y:.2}) luz {:.2} croma {:.3} tono {:3.0}°: dentro {:4.1} % · vista {vista:.3} · entera {entera:.3} · {:.3} · fuera {fuera:.4}",
            c.luz,
            c.croma,
            c.tono,
            100.0 * n as f64 / en.len() as f64,
            entera / vista
        );
        v.push([vista, entera, entera / vista, -fuera]);
    }
    for (i, que) in ["vista", "entera", "entera / vista", "fuera (−)"].into_iter().enumerate() {
        let mut o: Vec<f64> = v.iter().map(|r| r[i]).collect();
        o.sort_by(f64::total_cmp);
        println!("{que}: el peor {:.4}, p10 {:.4}, mediana {:.4}", o[0], o[o.len() / 10], o[o.len() / 2]);
    }
}
