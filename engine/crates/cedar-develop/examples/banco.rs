//! Banco del revelado de 0.2 por la sesión de CedarLabs (criterio A8: p95 ≤ 33 ms por paso de deslizador en la vista).
//!
//! `cargo run --release -p cedar-develop --example banco [lado] [marca] [giro]` (`marca`: con la marca de recorte, D2;
//! `giro`: con la foto girada 3°, que lleva la marca por el camino con geometría, G5). `banco escribir RUTA` escribe la
//! imagen del banco y sale: es la foto de 12 MP con que el guion de la app mide A8 (I13.6, F1). `control=ID:DESDE:PASO`
//! arrastra sólo ese deslizador (20 pasos, en unidades del documento); con `LIGHTCRAFT_PROFILE=1`, Lightcraft dice lo que
//! cuesta cada etapa. `dospases`: la difusión del ruido de color con los dos pases de Lightcraft en vez del núcleo fusionado;
//! `precalentar`: el modelo de ruido calculado tras la primera vista, como la app (T038). Imagen sintética de 4.240 × 2.832 RGB de 16 bits (12 MP,
//! el tamaño del banco de Lightcraft), vista de 2.120 px como la de la app. Resultados: `docs/PERFORMANCE.md`.

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use cedar_develop::{Develop, Document, Session};
use cedar_engine::codec::ExportFormat;
use cedar_engine::pipeline::RenderRequest;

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

fn main() {
    if std::env::args().nth(1).as_deref() == Some("escribir") {
        let ruta = std::env::args().nth(2).expect("banco escribir RUTA");
        std::fs::write(&ruta, tiff16(4240, 2832)).unwrap();
        return;
    }
    // `utility`: el grupo de hilos de rayon nace en un hilo de QoS «utility», como en la app cuando lo primero que revela es
    // una miniatura (`Task.detached(priority: .utility)`): sus hilos heredan esa QoS (I13.6, F2).
    if std::env::args().any(|a| a == "utility") {
        std::thread::spawn(|| {
            unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0) };
            use rayon::prelude::*;
            let v: u64 = (0..1000u64).into_par_iter().sum();
            assert!(v > 0);
        })
        .join()
        .unwrap();
        println!("grupo de rayon creado desde un hilo «utility»");
    }
    let s = Session::from_bytes(&tiff16(4240, 2832)).unwrap();
    let no = AtomicBool::new(false);
    let lado: u32 = std::env::args().nth(1).map(|a| a.parse().unwrap()).unwrap_or(2560);
    let marca = std::env::args().any(|a| a == "marca");
    let giro = std::env::args().any(|a| a == "giro");
    // `gpu`: la vista por la GPU, como la pide la app (I13.6, F2); `sinhist`: sin el histograma de después de cada paso.
    let gpu = std::env::args().any(|a| a == "gpu");
    let sin_hist = std::env::args().any(|a| a == "sinhist");
    // `paralelo`: el histograma a la vez que la vista, en otro hilo, como lo pide la app (cada paso, una tarea aparte).
    let paralelo = std::env::args().any(|a| a == "paralelo");
    s.set_gpu(gpu);
    if std::env::args().any(|a| a == "dospases") {
        lightcraft_gpu::NRCJ_FUSED.store(false, std::sync::atomic::Ordering::Relaxed);
        println!("difusión del ruido de color: los dos pases de Lightcraft");
    }
    let vista = RenderRequest { max_side: lado, bits: 8, clip_overlay: marca };
    println!(
        "vista de {lado} px de lado mayor{}{}",
        if marca { ", con la marca de recorte" } else { "" },
        if giro { ", girada 3°" } else { "" }
    );
    let t = Instant::now();
    s.working();
    println!("al espacio de trabajo (una vez por sesión): {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
    let mut d = Develop::neutral();
    if giro {
        d.set("crop.angle", 3.0).unwrap();
    }
    let t = Instant::now();
    s.render(&Document::from(d.clone()), vista, &no).unwrap();
    println!("primera vista: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    if std::env::args().any(|a| a == "precalentar") {
        let t = Instant::now();
        let hecho = s.precalentar_ruido(&Document::from(d.clone()), lado, true).unwrap();
        println!("modelo de ruido precalentado ({hecho}): {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    }
    if std::env::args().any(|a| a == "maraton") {
        // Lo que hace el guion de A8 en la app, sin la app (I13.6): cada control del inspector, 10 pasos hasta medio camino
        // de su extremo y vuelta al neutro, con el histograma tras cada vista; el testigo (10 pasos de exposición) al
        // principio y al final dice si la máquina o el motor cambian de estado a lo largo de ~1.100 vistas.
        use cedar_develop::Material;
        use cedar_develop::inspector::{self, Escala};
        let paso = |d: &Develop, ms: &mut Vec<f64>, hist: &mut Vec<f64>| {
            let doc = Document::from(d.clone());
            let t = Instant::now();
            s.render(&doc, vista, &no).unwrap();
            ms.push(t.elapsed().as_secs_f64() * 1e3);
            let t = Instant::now();
            s.histogram(&doc).unwrap();
            hist.push(t.elapsed().as_secs_f64() * 1e3);
        };
        let testigo = |nombre: &str| {
            let (mut ms, mut h) = (Vec::new(), Vec::new());
            let mut d = Develop::neutral();
            for i in 1..=10 {
                d.set("light.exposure", 0.1 * i as f64).unwrap();
                paso(&d, &mut ms, &mut h);
            }
            println!("testigo {nombre}: p50 {:.1} ms", pct(&mut ms, 0.5));
        };
        testigo("al empezar");
        let t0 = Instant::now();
        let (mut vistas, mut todas) = (0, Vec::new());
        for (sec, fichas) in inspector::secciones(Material::Digital) {
            if fichas.is_empty() {
                continue; // la de los colores cogidos (T081): sin elegir uno, no tiene controles
            }
            let (mut ms, mut h) = (Vec::new(), Vec::new());
            let ts = Instant::now();
            for f in fichas {
                let spec = lightcraft_develop::controls::find(f.id).expect("cada ficha es un control");
                let (min, max, def) = match f.escala {
                    Escala::Directa => (spec.min, spec.max, spec.default),
                    Escala::TemperaturaRelativa | Escala::MatizRelativo => (-100.0, 100.0, 0.0),
                };
                let hasta = if max != def { max } else { min };
                let mut d = Develop::neutral();
                for i in 1..=10 {
                    d.set(f.id, inspector::del_documento(f.id, def + (hasta - def) * 0.05 * i as f64)).unwrap();
                    paso(&d, &mut ms, &mut h);
                }
                paso(&Develop::neutral(), &mut Vec::new(), &mut Vec::new());
                vistas += 11;
            }
            todas.extend_from_slice(&ms);
            println!(
                "{}: {} vistas en {:.1} s · vista p50 {:.1} ms (p95 {:.1}) · histograma p50 {:.1} ms · GPU {:?}",
                sec.id,
                ms.len(),
                ts.elapsed().as_secs_f64(),
                pct(&mut ms, 0.5),
                pct(&mut ms, 0.95),
                pct(&mut h, 0.5),
                lightcraft_gpu::memory()
            );
        }
        println!("{vistas} vistas en {:.1} s; GPU {} vistas", t0.elapsed().as_secs_f64(), s.stats().gpu_renders);
        let (p50, p95, p99) = (pct(&mut todas, 0.5), pct(&mut todas, 0.95), pct(&mut todas, 0.99));
        println!("todas: p50 {p50:.2} ms, p95 {p95:.2} ms, p99 {p99:.2} ms, la peor {:.2} ms", pct(&mut todas, 1.0));
        testigo("al acabar");
        return;
    }
    if std::env::args().any(|a| a == "secuencia") {
        // Exposición, reducción de ruido de luminancia y exposición otra vez, por la sesión (I13.6): en la app, tras el
        // ruido cada vista costaba ~50 ms más.
        for (nombre, id, desde, paso) in [
            ("exposición", "light.exposure", -1.0, 0.1),
            ("ruido de luminancia", "detail.nrLuminance", 5.0, 5.0),
            ("exposición otra vez", "light.exposure", -1.0, 0.1),
        ] {
            let mut ms = Vec::new();
            let mut e = Develop::neutral();
            for i in 0..10 {
                e.set(id, desde + paso * i as f64).unwrap();
                let doc = Document::from(e.clone());
                let t = Instant::now();
                s.render(&doc, vista, &no).unwrap();
                ms.push(t.elapsed().as_secs_f64() * 1e3);
                s.histogram(&doc).unwrap();
            }
            println!(
                "{nombre}: p50 {:.1} ms (GPU {} vistas, {:?})",
                pct(&mut ms, 0.5),
                s.stats().gpu_renders,
                s.stats().gpu_fallback
            );
        }
        return;
    }
    let solo: Option<(String, f64, f64)> = std::env::args().find_map(|a| {
        let c = a.strip_prefix("control=")?;
        let v: Vec<&str> = c.split(':').collect();
        Some((v[0].to_string(), v[1].parse().ok()?, v[2].parse().ok()?))
    });
    let fijos = [
        ("light.exposure".to_string(), -1.0, 0.1),
        ("light.contrast".to_string(), -50.0, 5.0),
        ("light.shadows".to_string(), 0.0, 5.0),
        ("light.highlights".to_string(), 0.0, -5.0),
        ("color.saturation".to_string(), 0.0, 5.0),
        ("effects.clarity".to_string(), 0.0, 5.0),
    ];
    let lista: Vec<(String, f64, f64)> = match solo {
        Some(s) => vec![s],
        None => fijos.to_vec(),
    };
    for (id, desde, paso) in lista {
        let id = id.as_str();
        let (mut ms, mut hs, mut marcas) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..20 {
            d.set(id, desde + paso * i as f64).unwrap();
            let doc = Document::from(d.clone());
            let t = Instant::now();
            if paralelo {
                std::thread::scope(|e| {
                    e.spawn(|| s.histogram(&doc).unwrap());
                    s.render(&doc, vista, &no).unwrap();
                    ms.push(t.elapsed().as_secs_f64() * 1e3);
                });
            } else {
                s.render(&doc, vista, &no).unwrap();
                ms.push(t.elapsed().as_secs_f64() * 1e3);
            }
            marcas.push(s.stats().last_view_ms.map_or(0.0, |v| v.overlay));
            if paralelo {
                hs.push(0.0);
            } else if !sin_hist {
                let t = Instant::now();
                s.histogram(&doc).unwrap();
                hs.push(t.elapsed().as_secs_f64() * 1e3);
            } else {
                hs.push(0.0);
            }
        }
        let primero = ms[0];
        println!(
            "{id}: primer paso {:.1} ms; render p50 {:.1} ms, p95 {:.1} ms (la marca, p50 {:.1}); histograma después, p95 {:.2} ms (20 pasos; GPU {} vistas, {:?})",
            primero,
            pct(&mut ms.clone(), 0.5),
            pct(&mut ms, 0.95),
            pct(&mut marcas, 0.5),
            pct(&mut hs, 0.95),
            s.stats().gpu_renders,
            s.stats().gpu_fallback
        );
        d.set(id, Develop::neutral().get(id).unwrap()).unwrap();
    }
    d.set("light.exposure", 0.33).unwrap();
    let t = Instant::now();
    s.histogram(&Document::from(d.clone())).unwrap();
    println!("histograma de un documento sin vista: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let dest = std::env::temp_dir().join(format!("cedar-banco-{}.tif", std::process::id()));
    let t = Instant::now();
    s.export(&Document::from(d), &dest, ExportFormat::Tiff16, &no).unwrap();
    println!("exportación TIFF 16 bits completa: {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
    std::fs::remove_file(&dest).ok();
}
