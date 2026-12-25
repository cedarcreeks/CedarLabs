//! Un color pinchado en un escaneo con grano (T072): cuánto queda moteado y con qué se quita. El criterio (G1–G4), en
//! `docs/PENDIENTES.md`, escrito antes de medir.
//!
//! Lo que «debería» coger un color es lo que coge la misma fórmula a 384 px, donde lee el cuentagotas y el grano ya está
//! promediado. Dentro es donde allí pasa de 0,99 (y sus vecinos también); fuera, donde no llega a 0,01.
//!
//! `cargo run --release -p cedar-develop --example rango_grano -- FOTO.tif [puntos] [neutro] [luminancia] [solo] [tiempo]`
//!
//! Las variantes se midieron con el motor de antes de DT101; con `solo`, únicamente lo que hace el de ahora.

use std::sync::Arc;

use cedar_develop::{DEFAULT_BORDER, Develop, Interpretation, Session};
use lightcraft_develop::MaskShape;
use lightcraft_pipeline::{MaskView, Overlay, RenderRequest, SourceInfo, StageCache};
use lightcraft_raster::Rgb32f;
use serde_json::json;

const CHICO: usize = 384;

struct Mapa {
    w: usize,
    h: usize,
    v: Vec<f32>,
}

fn cobertura(src: &Arc<Rgb32f>, d: &Develop, id: u32, lado: usize, cache: &StageCache) -> Mapa {
    let encima = Overlay::Mask { id: id as u16, view: MaskView::WhiteOnBlack, color: [255; 3], opacity: 100 };
    let req = RenderRequest { overlay: encima, ..RenderRequest::fit(lado, lado) };
    let (info, aj) = (SourceInfo::default(), d.effective());
    let r = lightcraft_gpu::try_render(src, &info, &aj, &req, Some(cache)).expect("sin GPU").image;
    Mapa { w: r.width, h: r.height, v: r.data.iter().map(|p| f32::from(p[0]) / 255.0).collect() }
}

/// Dónde está dentro (1), fuera (0) o en un borde (nada), mirando también los ocho vecinos.
fn debe(m: &Mapa) -> Vec<Option<bool>> {
    let mut o = vec![None; m.v.len()];
    for y in 1..m.h - 1 {
        for x in 1..m.w - 1 {
            let mut v = (0..9).map(|k| m.v[(y + k / 3 - 1) * m.w + x + k % 3 - 1]);
            o[y * m.w + x] = if v.clone().all(|v| v > 0.99) {
                Some(true)
            } else if v.all(|v| v < 0.01) {
                Some(false)
            } else {
                None
            };
        }
    }
    o
}

/// La cobertura media dentro y fuera.
fn medias(m: &Mapa, chico: &Mapa, debe: &[Option<bool>]) -> (f64, f64) {
    let (mut s, mut n) = ([0f64; 2], [0usize; 2]);
    for y in 0..m.h {
        let cy = y * chico.h / m.h;
        for x in 0..m.w {
            if let Some(b) = debe[cy * chico.w + x * chico.w / m.w] {
                s[usize::from(b)] += f64::from(m.v[y * m.w + x]);
                n[usize::from(b)] += 1;
            }
        }
    }
    (s[1] / n[1].max(1) as f64, s[0] / n[0].max(1) as f64)
}

fn amplitud(d: &Develop, v: f64) -> Develop {
    let mut d = d.clone();
    for m in &mut d.develop.masks {
        for c in &mut m.components {
            if let MaskShape::ColorRange { refine, .. } = &mut c.shape {
                *refine = v;
            }
        }
    }
    d
}

fn bordes(d: &Develop, v: f64) -> Develop {
    let mut d = d.clone();
    d.develop.masks.iter_mut().for_each(|m| m.refine = v);
    d
}

fn emborronada(src: &Rgb32f, s: f32) -> Arc<Rgb32f> {
    let mut o = src.clone();
    for c in 0..3 {
        let mut p = lightcraft_raster::Plane::new(src.width, src.height);
        p.data.iter_mut().zip(&src.data).for_each(|(a, b)| *a = b[c]);
        let q = lightcraft_raster::blur::gaussian(&p, s);
        o.data.iter_mut().zip(&q.data).for_each(|(a, b)| a[c] = *b);
    }
    Arc::new(o)
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let cuantos: usize = a.get(1).and_then(|v| v.parse().ok()).unwrap_or(24);
    let clase = if a.iter().any(|v| v == "luminancia") { "luminanceRange" } else { "colorRange" };
    let solo = a.iter().any(|v| v == "solo");
    let s = Session::open(std::path::Path::new(&a[0])).unwrap();
    let base = if a.iter().any(|v| v == "neutro") {
        Develop::neutral()
    } else {
        let c41 = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
        s.measure_negative(&c41, DEFAULT_BORDER).unwrap()
    };
    let src = s.working_for(&base);
    let largo = src.width.max(src.height);
    // el radio, en píxeles de una vista de 2.560
    let radios = [1.5f32, 3.0, 6.0];
    let borrosas: Vec<_> = radios.iter().map(|r| emborronada(&src, r * largo as f32 / 2560.0)).collect();
    let nombres: Vec<String> = ["ahora".into()]
        .into_iter()
        .chain([10, 25, 50, 100].map(|v| format!("bordes {v}")))
        .chain([65, 80, 100].map(|v| format!("amplitud {v}")))
        .chain(radios.map(|r| format!("borroso {r}")))
        .collect();
    let mut t = vec![[vec![], vec![], vec![], vec![]]; nombres.len()];
    let caches: Vec<StageCache> = (0..=2 * (1 + radios.len())).map(|_| StageCache::default()).collect();
    let mut usados = 0;
    // una rejilla dentro del fotograma, desordenada para que los primeros no sean todos de arriba
    for k in 0..200 {
        if usados == cuantos {
            break;
        }
        let (x, y) = (0.12 + 0.76 * (k as f64 * 0.618_034).fract(), 0.12 + 0.76 * (k as f64 * 0.754_878).fract());
        let (d, id) = s.pick_range(&base, None, x, y, &json!({"clase": clase, "name": "R"})).unwrap();
        let id = id.unwrap();
        let chico = cobertura(&src, &d, id, CHICO, &caches[0]);
        let debe = debe(&chico);
        let dentro = debe.iter().filter(|v| **v == Some(true)).count();
        // un color que apenas ocupa sitio no dice nada del moteado
        if dentro * 200 < debe.len() {
            continue;
        }
        usados += 1;
        let casos: Vec<(&Arc<Rgb32f>, Develop, usize)> = std::iter::once((&src, d.clone(), 1))
            .chain([10.0, 25.0, 50.0, 100.0].map(|v| (&src, bordes(&d, v), 1)))
            .chain([65.0, 80.0, 100.0].map(|v| (&src, amplitud(&d, v), 1)))
            .chain(borrosas.iter().enumerate().map(|(i, b)| (b, d.clone(), 2 + i)))
            .collect();
        for (i, (de, d, c)) in casos.iter().enumerate().take(if solo { 1 } else { usize::MAX }) {
            for (j, lado) in [2560, largo].into_iter().enumerate() {
                let m = cobertura(de, d, id, lado, &caches[c + j * (1 + radios.len())]);
                let (den, fue) = medias(&m, &chico, &debe);
                t[i][2 * j].push(den);
                t[i][2 * j + 1].push(fue);
            }
        }
    }
    if a.iter().any(|v| v == "tiempo") {
        // un deslizador que obliga a medir el rango otra vez (la exposición), con la máscara y sin ella, a 2.560 px
        let (d, _) = s.pick_range(&base, None, 0.5, 0.5, &json!({"clase": clase, "name": "R"})).unwrap();
        for (nombre, d) in [("con el rango", &d), ("sin máscara", &base)] {
            let c = StageCache::default();
            let mut ms = vec![];
            for i in 0..25 {
                let mut d = d.clone();
                d.develop.light.exposure = 0.02 * f64::from(i);
                let t = std::time::Instant::now();
                let req = RenderRequest::fit(2560, 2560);
                lightcraft_gpu::try_render(&src, &SourceInfo::default(), &d.effective(), &req, Some(&c))
                    .expect("sin GPU");
                ms.push(t.elapsed().as_secs_f64() * 1e3);
            }
            println!("{nombre}: {:.1} ms de mediana, p95 {:.1}", pct(&ms[5..], 0.5), pct(&ms[5..], 0.95));
        }
    }
    println!("{} · {}×{} · {clase} · {usados} puntos", a[0].rsplit('/').next().unwrap(), src.width, src.height);
    for (n, [d, f, dg, fg]) in nombres.iter().zip(&t).filter(|(_, t)| !t[0].is_empty()) {
        let cambio: Vec<f64> = d.iter().zip(dg).map(|(a, b)| (a - b).abs()).collect();
        println!(
            "{n:13} dentro {:.3} / p10 {:.3} · fuera {:.3} / p90 {:.3} · original: dentro {:.3} / {:.3}, fuera {:.3} / {:.3} · cambia {:.3} / p90 {:.3}",
            pct(d, 0.5),
            pct(d, 0.1),
            pct(f, 0.5),
            pct(f, 0.9),
            pct(dg, 0.5),
            pct(dg, 0.1),
            pct(fg, 0.5),
            pct(fg, 0.9),
            pct(&cambio, 0.5),
            pct(&cambio, 0.9)
        );
    }
}
