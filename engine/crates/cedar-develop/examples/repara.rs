//! El banco de «Smart Dust»: busca y quita motas plantadas en un escaneo real y mide lo que queda contra el escaneo sin plantar.
//! `cargo run --release -p cedar-develop --example repara -- LIMPIO PLANTADO MOTAS.json [SENSIBILIDAD]`

use std::path::Path;
use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Interpretation, Material, Session};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use lightcraft_develop::SpotMode;
use lightcraft_raster::Rgb32f;
use lightcraft_raster::blur::gaussian;

fn revela(s: &Session, d: &Develop) -> Rgb32f {
    let doc = Document::from(d.clone());
    let r =
        s.render(&doc, RenderRequest { max_side: 0, bits: 16, clip_overlay: false }, &AtomicBool::new(false)).unwrap();
    let RenderData::U16(v) = &r.buffer.data else { panic!("16 bits") };
    let c = r.buffer.channels as usize;
    Rgb32f {
        width: r.buffer.width as usize,
        height: r.buffer.height as usize,
        data: v.chunks_exact(c).map(|p| std::array::from_fn(|k| p[k] as f32 / 65535.0)).collect(),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let sens = a.get(3).map_or(50.0, |v| v.parse().unwrap());
    let limpio = Session::open(Path::new(&a[0])).unwrap();
    let sucio = Session::open(Path::new(&a[1])).unwrap();
    let puestas: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&a[2]).unwrap()).unwrap();
    let base = Develop { interpretation: Interpretation::of(Material::NegativeColour), ..Develop::neutral() };
    let base = limpio.measure_negative(&base, 0.05).unwrap();
    let t = std::time::Instant::now();
    let motas = sucio.find_dust(&base, sens).unwrap();
    let ms_buscar = t.elapsed().as_secs_f64() * 1e3;
    let antes = limpio.find_dust(&base, sens).unwrap().len();
    let (w, h) = (limpio.info().width as f64, limpio.info().height as f64);
    let largo = w.max(h);
    let en = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap();
    // cada plantada, con la propuesta que cae en ella
    let mia: Vec<Option<usize>> = puestas
        .iter()
        .map(|p| {
            motas.iter().position(|m| {
                m.puntos.iter().any(|q| (q[0] * w - en(p, "x")).hypot(q[1] * h - en(p, "y")) < m.radio * largo + 6.0)
            })
        })
        .collect();
    let trazos: Vec<_> = mia.iter().flatten().map(|&i| motas[i].clone()).collect();
    let t = std::time::Instant::now();
    let propio = sucio.remove_dust(&base, &trazos).unwrap();
    let ms_quitar = t.elapsed().as_secs_f64() * 1e3;
    let mut lightcraft = propio.clone();
    let mut relleno = propio.clone();
    for i in 0..propio.develop.spots.len() {
        let mut s = propio.develop.spots[i].clone();
        s.source_offset = None;
        s.mode = SpotMode::Remove;
        s.source_offset = lightcraft_pipeline::spots::pick_source(
            &sucio.working(),
            &lightcraft_pipeline::SourceInfo::default(),
            &base.effective(),
            &s,
            None,
        );
        lightcraft.develop.spots[i] = s.clone();
        s.source_offset = None;
        s.mode = SpotMode::Fill;
        relleno.develop.spots[i] = s;
    }
    let bueno = revela(&limpio, &base);
    let malo = revela(&sucio, &base);
    let mut filas = Vec::new();
    // «suelo»: el mismo retoque donde nunca hubo una mota. Es lo mejor que puede quedar copiando de al lado
    let suelo = limpio.remove_dust(&base, &trazos).unwrap();
    let modos = [
        ("propio", &sucio, &propio),
        ("lightcraft", &sucio, &lightcraft),
        ("relleno", &sucio, &relleno),
        ("suelo", &limpio, &suelo),
    ];
    for (modo, s, d) in modos {
        let t = std::time::Instant::now();
        let r = revela(s, d);
        let malo = if modo == "suelo" { &bueno } else { &malo };
        let ms = t.elapsed().as_secs_f64() * 1e3;
        // fuera de los retoques, ni un píxel cambia
        let mut fuera = 0usize;
        for (i, (p, q)) in r.data.iter().zip(&malo.data).enumerate() {
            if p != q {
                let (x, y) = ((i % r.width) as f64 + 0.5, (i / r.width) as f64 + 0.5);
                let dentro = trazos.iter().any(|m| {
                    let (ps, rad) = (&m.puntos, m.radio);
                    let rr = rad * largo + 1.0;
                    ps.windows(2).map(|s| (s[0], s[1])).chain([(ps[0], ps[0])]).any(|(a, b)| {
                        let (ax, ay, dx, dy) = (a[0] * w, a[1] * h, (b[0] - a[0]) * w, (b[1] - a[1]) * h);
                        let l = dx * dx + dy * dy;
                        let k = if l > 0.0 { (((x - ax) * dx + (y - ay) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
                        (x - ax - k * dx).hypot(y - ay - k * dy) <= rr
                    })
                });
                fuera += usize::from(!dentro);
            }
        }
        for (p, i) in puestas.iter().zip(&mia) {
            let (cx, cy) = (en(p, "x") as usize, en(p, "y") as usize);
            const R: usize = 80;
            let trozo = |img: &Rgb32f| img.crop(cx - R, cy - R, 2 * R, 2 * R);
            let (b, m, q) = (trozo(&bueno), trozo(malo), trozo(&r));
            let suave = gaussian(&b, 4.0);
            let grano = |f: &dyn Fn(usize) -> bool| {
                let v: Vec<f32> = (0..b.data.len())
                    .filter(|&i| f(i))
                    .flat_map(|i| (0..3).map(move |c| (i, c)))
                    .map(|(i, c)| b.data[i][c] - suave.data[i][c])
                    .collect();
                (v.iter().map(|v| v * v).sum::<f32>() / v.len().max(1) as f32).sqrt()
            };
            let resta = |x: &Rgb32f| x.zip_map(&b, |u, v| std::array::from_fn::<f32, 3, _>(|c| u[c] - v[c]));
            let (dm, dq) = (resta(&m), resta(&q));
            let toca = |i: usize| dm.data[i].iter().any(|v| v.abs() > 0.01) || dq.data[i].iter().any(|v| *v != 0.0);
            let rms = |d: &Rgb32f| {
                let v: Vec<f32> = (0..d.data.len()).filter(|&i| toca(i)).flat_map(|i| d.data[i]).collect();
                (v.iter().map(|v| v * v).sum::<f32>() / v.len().max(1) as f32).sqrt()
            };
            let mancha = |d: &Rgb32f| gaussian(d, 3.0).data.iter().flat_map(|p| p.map(f32::abs)).fold(0.0f32, f32::max);
            filas.push(serde_json::json!({"modo": modo, "x": cx, "y": cy, "p": p["p"], "area": p["area"], "hallada": i.is_some(),
                "nota": i.map(|i| motas[i].nota), "grano": grano(&|i| toca(i)), "antes": rms(&dm), "queda": rms(&dq),
                "mancha_antes": mancha(&dm), "mancha": mancha(&dq), "fuera": fuera, "ms": ms}));
        }
    }
    println!(
        "{}",
        serde_json::json!({"propuestas": motas.len(), "sin_plantar": antes, "ms_buscar": ms_buscar,
        "ms_quitar": ms_quitar, "filas": filas})
    );
}
