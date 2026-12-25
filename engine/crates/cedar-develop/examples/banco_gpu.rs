//! La GPU de Lightcraft frente a su CPU en la vista de 0.2 (I13.6, F3): mismo original, mismo documento y la misma
//! petición (8 bits, Display P3, lado mayor `lado`), una vez por la CPU (`render_cached`, el camino de la sesión) y otra
//! por `lightcraft_gpu::try_render` (wgpu sobre Metal), cada una con su caché de etapas. Dice lo que tarda cada una por paso
//! de deslizador y cuánto difieren sus píxeles.
//!
//! El criterio de equivalencia es el del test de Lightcraft que compara las dos (`crates/engine/src/tests/xmp.rs`):
//! diferencia media < 0,5 y máxima ≤ 3 niveles de 8 bits por canal. Escrito antes de medir (I13.6, F3).
//!
//! `cargo run --release -p cedar-develop --example banco_gpu [lado] [control=ID:DESDE:PASO]`

use std::time::Instant;

use cedar_develop::{Develop, Session};
use lightcraft_pipeline::{OutputDepth, OutputSpace, RenderRequest, SourceInfo, StageCache, render_cached};

fn tiff16(w: u32, h: u32) -> Vec<u8> {
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut px = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for i in 0..w * 3 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let base = [i / 3 * 65_535 / w, y * 65_535 / h, (i / 3 + y) * 65_535 / (w + h)][(i % 3) as usize];
            px.push((base as u64 ^ (x & 0x3FF)) as u16);
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    let mut e = tiff::encoder::TiffEncoder::new(&mut out).unwrap();
    e.write_image::<tiff::encoder::colortype::RGB16>(w, h, &px).unwrap();
    out.into_inner()
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// Lo que cuesta un paso de pintar (T069, M4, criterio P4): un trazo que llega a 300 puntos sobre otros ya hechos, por el camino
/// de la app: el documento de antes en JSON, el trazo, el de después en JSON y la vista, en rojo o con los ajustes de la máscara.
fn pincel(s: &Session, lado: u32) {
    use cedar_develop::{Document, manos, mascaras};
    use serde_json::json;
    s.set_gpu(true);
    let no = std::sync::atomic::AtomicBool::new(false);
    // `sin_guardar`: como antes de T071, el pincel entero en cada vista
    let guardar = !std::env::args().any(|a| a == "sin_guardar");
    lightcraft_gpu::KEEP_PAINTED.store(guardar, std::sync::atomic::Ordering::Relaxed);
    let req = cedar_engine::pipeline::RenderRequest { max_side: lado, bits: 8, clip_overlay: false };
    let onda = |k: usize, n: usize| -> Vec<[f64; 2]> {
        let y = 0.1 + 0.07 * k as f64;
        (0..n)
            .map(|i| i as f64 / 299.0)
            .map(|t| [0.05 + 0.9 * t, y + 0.05 * (t * 25.0).sin()])
            // el ratón da píxeles enteros
            .map(|[x, y]| [(x * 1600.0).round() / 1600.0, (y * 1069.0).round() / 1069.0])
            .collect()
    };
    for (previos, tam) in [(0, 0.04), (10, 0.04), (10, 0.15), (30, 0.04), (30, 0.01)] {
        for ajustes in [false, true] {
            let p = json!({"size": tam, "feather": 50.0, "flow": 60.0, "name": "Pincel"});
            let (mut d, mut id) = (Develop::neutral(), None);
            for k in 0..previos {
                (d, id) = manos::pintar(&d, 4240, 2832, id, &onda(k, 300), &p).unwrap();
            }
            if ajustes && id.is_some() {
                let v = json!({"values": {"exposure": 1.0, "clarity": 30.0}});
                (d, id) = mascaras::aplicar(&d, 4240, 2832, id, "mask.adjust", &v).unwrap();
            }
            let antes = Document::from(d).to_json();
            let (mut pinta, mut json_, mut vista) = (vec![], vec![], vec![]);
            for n in (15..=300).step_by(5) {
                let t = Instant::now();
                let Document::V2(d) = Document::from_json(&antes).unwrap() else { unreachable!() };
                let leido = t.elapsed();
                let t = Instant::now();
                let (r, m) = manos::pintar(&d, 4240, 2832, id, &onda(previos, n), &p).unwrap();
                pinta.push(t.elapsed().as_secs_f64() * 1e3);
                let t = Instant::now();
                let j = Document::from(r).to_json();
                let doc = Document::from_json(&j).unwrap();
                json_.push((leido + t.elapsed()).as_secs_f64() * 1e3);
                let t = Instant::now();
                if ajustes {
                    s.render(&doc, req, &no).unwrap();
                } else {
                    s.render_mascara(&doc, m.unwrap(), 0, lado, &no).unwrap();
                }
                vista.push(t.elapsed().as_secs_f64() * 1e3);
            }
            // y lo que paga después cualquier otro deslizador, con la máscara quieta
            let Document::V2(mut otro) = Document::from_json(&antes).unwrap() else { unreachable!() };
            let mut despues = vec![];
            for i in 0..12 {
                otro.set("light.exposure", 0.05 * i as f64).unwrap();
                let doc = Document::V2(otro.clone());
                let t = Instant::now();
                s.render(&doc, req, &no).unwrap();
                despues.push(t.elapsed().as_secs_f64() * 1e3);
            }
            // la misma vista sin máscara, para restar (C2 de T071)
            let mut sin = vec![];
            for i in 0..12 {
                otro.develop.masks.clear();
                otro.set("light.exposure", 0.05 * i as f64).unwrap();
                let doc = Document::V2(otro.clone());
                let t = Instant::now();
                s.render(&doc, req, &no).unwrap();
                sin.push(t.elapsed().as_secs_f64() * 1e3);
            }
            print!("exposición después p50 {:.1} ms, sin máscara {:.1} · ", pct(&mut despues, 0.5), pct(&mut sin, 0.5));
            println!(
                "{previos} trazos, tamaño {tam}, {}: pintar p95 {:.1} · JSON p95 {:.1} · vista p50 {:.1}, p95 {:.1} ms · {} kB",
                if ajustes { "con ajustes" } else { "en rojo" },
                pct(&mut pinta, 0.95),
                pct(&mut json_, 0.95),
                pct(&mut vista, 0.5),
                pct(&mut vista, 0.95),
                antes.len() / 1000
            );
        }
    }
}

/// Lo que cuesta un paso de deslizador con su vista (⌥, T088, V1) frente al mismo sin ella, por el camino de la app; intercalados.
fn vistas(s: &Session, lado: u32) {
    use cedar_develop::Document;
    s.set_gpu(true);
    let no = std::sync::atomic::AtomicBool::new(false);
    let req = cedar_engine::pipeline::RenderRequest { max_side: lado, bits: 8, clip_overlay: false };
    for (id, desde, paso) in [
        ("light.exposure", -1.0, 0.02),
        ("light.blacks", -60.0, 1.0),
        ("detail.sharpenAmount", 10.0, 1.0),
        ("detail.sharpenRadius", 0.6, 0.02),
        ("detail.sharpenDetail", 5.0, 1.0),
        ("detail.sharpenMasking", 5.0, 1.0),
        ("detail.nrLuminance", 5.0, 1.0),
        ("detail.nrDetail", 5.0, 1.0),
    ] {
        let mut d = Develop::neutral();
        d.set("detail.sharpenAmount", 40.0).unwrap();
        d.set("detail.nrLuminance", 20.0).unwrap();
        let mut ms = [vec![], vec![]];
        for i in 0..90usize {
            d.set(id, desde + paso * i as f64).unwrap();
            let doc = Document::from(d.clone());
            let t = Instant::now();
            if i % 2 == 0 { s.render(&doc, req, &no) } else { s.render_control(&doc, id, lado, &no) }.unwrap();
            if i >= 10 {
                ms[i % 2].push(t.elapsed().as_secs_f64() * 1e3);
            }
        }
        let [sin, con] = &mut ms;
        let (a, b) = (pct(sin, 0.5), pct(con, 0.5));
        println!(
            "{id}: la foto p50 {a:.1} ms, p95 {:.1} · su vista p50 {b:.1} ms, p95 {:.1} · {:+.0} %",
            pct(sin, 0.95),
            pct(con, 0.95),
            (b / a - 1.0) * 100.0
        );
    }
}

fn main() {
    let lado: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(2560);
    let s = Session::from_bytes(&tiff16(4240, 2832)).unwrap();
    let req = RenderRequest { space: OutputSpace::DisplayP3, depth: OutputDepth::U8, ..RenderRequest::fit(lado, lado) };
    let info = SourceInfo::default();
    let (cc, gc) = (StageCache::default(), StageCache::default());
    let d0 = Develop::neutral();
    let src = s.working_for(&d0);
    let t = Instant::now();
    match lightcraft_gpu::try_render(&src, &info, &d0.effective(), &req, Some(&gc)) {
        Ok(_) => println!(
            "vista de {lado} px; primera por la GPU (crea el dispositivo): {:.0} ms",
            t.elapsed().as_secs_f64() * 1e3
        ),
        Err(lightcraft_gpu::Fallback::Failed(why)) => {
            println!("la GPU no renderizó: {why}");
            return;
        }
        Err(lightcraft_gpu::Fallback::NotTried) => {
            println!("la GPU no lo intentó: {:?}", lightcraft_gpu::unavailable_reason());
            return;
        }
    }
    render_cached(&src, &info, &d0.effective(), &req, &cc);
    if std::env::args().any(|a| a == "secuencia") {
        // La secuencia que en la app dejó lenta cada vista posterior (I13.6): exposición, reducción de ruido, exposición.
        let fase = |nombre: &str, id: &str, desde: f64, paso: f64| {
            let mut d = Develop::neutral();
            let mut ms = Vec::new();
            let subidas = lightcraft_gpu::source_uploads();
            for i in 0..10 {
                d.set(id, desde + paso * i as f64).unwrap();
                let src = s.working_for(&d);
                let t = Instant::now();
                lightcraft_gpu::try_render(&src, &info, &d.effective(), &req, Some(&gc))
                    .map_err(|_| "volvió a la CPU")
                    .unwrap();
                ms.push(t.elapsed().as_secs_f64() * 1e3);
            }
            let m = lightcraft_gpu::memory();
            println!(
                "{nombre}: GPU p50 {:.1} ms · memoria asignada {} MB, en reserva {} MB, retirada {} MB · subidas del original {}",
                pct(&mut ms, 0.5),
                m.allocated >> 20,
                m.pooled >> 20,
                m.retired >> 20,
                lightcraft_gpu::source_uploads() - subidas
            );
        };
        fase("exposición", "light.exposure", -1.0, 0.1);
        fase("ruido de luminancia", "detail.nrLuminance", 5.0, 5.0);
        fase("exposición otra vez", "light.exposure", -1.0, 0.1);
        lightcraft_gpu::trim_pool(0);
        fase("exposición tras trim_pool(0)", "light.exposure", -1.0, 0.1);
        return;
    }
    if std::env::args().any(|a| a == "vistas") {
        return vistas(&s, lado as u32);
    }
    if std::env::args().any(|a| a == "pincel") {
        return pincel(&s, lado as u32);
    }
    let solo: Option<(String, f64, f64)> = std::env::args().find_map(|a| {
        let c = a.strip_prefix("control=")?;
        let v: Vec<&str> = c.split(':').collect();
        Some((v[0].to_string(), v[1].parse().ok()?, v[2].parse().ok()?))
    });
    if let (Some((id, desde, paso)), true) = (&solo, std::env::args().any(|a| a == "solo_gpu")) {
        // Sólo la GPU, paso a paso, como la app (T036): sin el revelado por la CPU antes de cada paso, que podría dejar
        // calientes cosas que la app no tiene. Primero vuelve al documento neutro, como el guion antes de cada control.
        let mut d = Develop::neutral();
        let mut ms = Vec::new();
        for i in 0..10 {
            d.set(id, desde + paso * (i + 1) as f64).unwrap();
            let src = s.working_for(&d);
            let t = Instant::now();
            lightcraft_gpu::try_render(&src, &info, &d.effective(), &req, Some(&gc))
                .map_err(|_| "volvió a la CPU")
                .unwrap();
            ms.push(t.elapsed().as_secs_f64() * 1e3);
        }
        println!("{id}, sólo GPU, paso a paso: {}", ms.iter().map(|x| format!("{x:.1}")).collect::<Vec<_>>().join(" "));
        // Lo mismo por la sesión, el camino de la app (su caché, la conversión a RGBX de la vista), con la GPU encendida.
        s.set_gpu(true);
        let req8 = cedar_engine::pipeline::RenderRequest { max_side: lado as u32, bits: 8, clip_overlay: false };
        let no = std::sync::atomic::AtomicBool::new(false);
        s.render(&cedar_develop::Document::from(Develop::neutral()), req8, &no).unwrap();
        let mut d = Develop::neutral();
        let mut ms = Vec::new();
        for i in 0..10 {
            d.set(id, desde + paso * (i + 1) as f64).unwrap();
            let doc = cedar_develop::Document::from(d.clone());
            let t = Instant::now();
            s.render(&doc, req8, &no).unwrap();
            ms.push(t.elapsed().as_secs_f64() * 1e3);
        }
        println!(
            "{id}, por la sesión, paso a paso: {} (GPU: {})",
            ms.iter().map(|x| format!("{x:.1}")).collect::<Vec<_>>().join(" "),
            s.stats().gpu_renders
        );
        return;
    }
    let fijos: Vec<(String, f64, f64)> = [
        ("light.exposure", -1.0, 0.1),
        ("light.contrast", -50.0, 5.0),
        ("color.saturation", 0.0, 5.0),
        ("effects.clarity", 0.0, 5.0),
        ("mixer.red.sat", 0.0, 5.0),
        ("curve.shadows", 0.0, 5.0),
        ("detail.nrColor", 0.0, 5.0),
        ("grain.amount", 0.0, 5.0),
        ("optics.distortion", 0.0, 2.0),
        ("profile.amount", 100.0, -5.0),
    ]
    .iter()
    .map(|(a, b, c)| (a.to_string(), *b, *c))
    .collect();
    println!("control: CPU p50 (p95) · GPU p50 (p95) · diferencia media / máxima (niveles de 8 bits) · equivalente");
    for (id, desde, paso) in solo.map_or(fijos, |s| vec![s]) {
        let mut d = Develop::neutral();
        let (mut cpu, mut gpu) = (Vec::new(), Vec::new());
        let (mut suma, mut n, mut max) = (0u64, 0u64, 0u8);
        for i in 0..20 {
            if let Err(e) = d.set(&id, desde + paso * i as f64) {
                println!("{id}: {e}");
                break;
            }
            let e = d.effective();
            let src = s.working_for(&d);
            let t = Instant::now();
            let a = render_cached(&src, &info, &e, &req, &cc).image;
            cpu.push(t.elapsed().as_secs_f64() * 1e3);
            let t = Instant::now();
            let b = match lightcraft_gpu::try_render(&src, &info, &e, &req, Some(&gc)) {
                Ok(r) => r.image,
                Err(f) => {
                    println!(
                        "{id}: la GPU volvió a la CPU en el paso {i}: {}",
                        match f {
                            lightcraft_gpu::Fallback::Failed(w) => w,
                            lightcraft_gpu::Fallback::NotTried => "no lo intentó".into(),
                        }
                    );
                    break;
                }
            };
            gpu.push(t.elapsed().as_secs_f64() * 1e3);
            assert_eq!((a.width, a.height), (b.width, b.height), "{id}: tamaños distintos");
            for (p, q) in a.data.iter().zip(&b.data) {
                for c in 0..3 {
                    let dd = p[c].abs_diff(q[c]);
                    suma += u64::from(dd);
                    max = max.max(dd);
                    n += 1;
                }
            }
        }
        if gpu.len() < 2 {
            continue;
        }
        let media = suma as f64 / n.max(1) as f64;
        println!(
            "{id}: {:.1} ({:.1}) · {:.1} ({:.1}) · {media:.3} / {max} · {}",
            pct(&mut cpu.clone(), 0.5),
            pct(&mut cpu, 0.95),
            pct(&mut gpu.clone(), 0.5),
            pct(&mut gpu, 0.95),
            if media < 0.5 && max <= 3 { "sí" } else { "NO" }
        );
    }
}
