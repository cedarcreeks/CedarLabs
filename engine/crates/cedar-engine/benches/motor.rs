//! Benchmarks del motor (spec §28). Resultados y condiciones: `docs/PERFORMANCE.md`.
//!
//! Imagen sintética de 4.000 × 3.000 RGB de 16 bits (12 MP, el orden de un fotograma de 35 mm del V100 a 3.200 ppp).

use std::hint::black_box;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use cedar_engine::edit::{ToneOp, apply_ops};
use cedar_engine::histogram::source_counts;
use cedar_engine::icc::{ColorInfo, Encoder};
use cedar_engine::image::{Image, Pixels};
use cedar_engine::proxy;
use cedar_engine::tone::{ApplyOptions, apply, build_lut};
use criterion::{Criterion, Throughput, criterion_group, criterion_main};

fn imagen(w: u32, h: u32) -> Image {
    let n = (w * h * 3) as usize;
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let px = (0..n)
        .map(|i| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            // Degradado con ruido: ni constante (todo en caché) ni puro azar.
            (((i / 3 % w as usize) as u64 * 65_535 / w as u64) ^ (x & 0x3FF)) as u16
        })
        .collect();
    Image { width: w, height: h, channels: 3, pixels: Pixels::U16(px), color: ColorInfo::assumed(3), notes: vec![] }
}

fn ops() -> [ToneOp; 2] {
    [ToneOp::Exposure { gain: 2f64.powf(0.7) }, ToneOp::Contrast { k: 2f64.powf(0.3) }]
}

fn bench(c: &mut Criterion) {
    let grande = imagen(4000, 3000);
    let mp1 = imagen(1000, 1000);
    let no = AtomicBool::new(false);
    let o = ops();

    let mut g = c.benchmark_group("tono_1MP");
    g.throughput(Throughput::Elements(1_000_000));
    g.sample_size(10).measurement_time(Duration::from_secs(4));
    g.bench_function("referencia_f64_por_pixel", |b| {
        let enc = Encoder::new(mp1.color.trc(0), 65_535);
        let Pixels::U16(p) = &mp1.pixels else { unreachable!() };
        b.iter(|| {
            let out: Vec<u16> = p
                .iter()
                .map(|&v| enc.encode(apply_ops(&o, mp1.color.trc(0).to_linear(v as f64 / 65_535.0)).clamp(0.0, 1.0)))
                .collect();
            black_box(out)
        })
    });
    let lut = build_lut(&mp1.color, 3, &o, 65_535, 65_535);
    g.bench_function("tabla_secuencial", |b| {
        b.iter(|| black_box(apply(&mp1, &lut, ApplyOptions { parallel: false, clip_overlay: false }, &no).unwrap()))
    });
    g.finish();

    let mut g = c.benchmark_group("tono_12MP");
    g.throughput(Throughput::Elements(12_000_000));
    g.sample_size(10).measurement_time(Duration::from_secs(5));
    let lut16 = build_lut(&grande.color, 3, &o, 65_535, 65_535);
    let lut8 = build_lut(&grande.color, 3, &o, 65_535, 255);
    g.bench_function("tabla_secuencial_16", |b| {
        b.iter(|| {
            black_box(apply(&grande, &lut16, ApplyOptions { parallel: false, clip_overlay: false }, &no).unwrap())
        })
    });
    g.bench_function("tabla_paralela_16", |b| {
        b.iter(|| black_box(apply(&grande, &lut16, ApplyOptions { parallel: true, clip_overlay: false }, &no).unwrap()))
    });
    g.bench_function("tabla_paralela_8", |b| {
        b.iter(|| black_box(apply(&grande, &lut8, ApplyOptions { parallel: true, clip_overlay: false }, &no).unwrap()))
    });
    g.bench_function("tabla_paralela_8_con_recorte", |b| {
        b.iter(|| black_box(apply(&grande, &lut8, ApplyOptions { parallel: true, clip_overlay: true }, &no).unwrap()))
    });
    g.finish();

    let mut g = c.benchmark_group("nodos");
    g.sample_size(10).measurement_time(Duration::from_secs(4));
    g.bench_function("construir_tabla_16_a_16", |b| {
        b.iter(|| black_box(build_lut(&grande.color, 3, &o, 65_535, 65_535)))
    });
    g.bench_function("construir_tabla_16_a_8", |b| b.iter(|| black_box(build_lut(&grande.color, 3, &o, 65_535, 255))));
    g.bench_function("vista_reducida_12MP_a_2000", |b| b.iter(|| black_box(proxy::downsample(&grande, 2))));
    g.bench_function("cuenta_de_origen_12MP", |b| b.iter(|| black_box(source_counts(&grande))));
    let reducida = proxy::downsample(&grande, 2);
    g.bench_function("tabla_paralela_8_vista_2000x1500", |b| {
        let l = build_lut(&reducida.color, 3, &o, 65_535, 255);
        b.iter(|| black_box(apply(&reducida, &l, ApplyOptions::default(), &no).unwrap()))
    });
    g.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
