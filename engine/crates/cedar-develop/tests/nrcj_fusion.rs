//! T038: la difusión de la reducción de ruido de color conjunta por la GPU con el núcleo fusionado `nrcj_dhv` (parche de
//! CedarLabs en `vendor/lightcraft-gpu`) frente a los dos pases de Lightcraft (`nrcj_dh` y `nrcj_dv`). Criterio, escrito antes
//! de medir: la salida en coma flotante (`OutputDepth::F32Hdr`, la de más precisión que da la GPU) y la de 8 bits, idénticas
//! bit a bit, en imágenes de una sola tesela y de varias (más de 144 teselas de 128 px), con ruido fuerte, zonas planas (la
//! distancia 0 de los pesos) y valores extremos, y con el ruido de color y su detalle en varios valores. Y que la reducción
//! haya hecho algo (sin ella, la salida es otra): si no, la comparación sería la de una etapa que no corrió.
//!
//! En su propio binario y en un solo test: el interruptor (`NRCJ_FUSED`) es del proceso.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use cedar_develop::Develop;
use lightcraft_pipeline::{DeepSamples, OutputDepth, RenderRequest, SourceInfo};
use lightcraft_raster::Rgb32f;

/// Ruido determinista (xorshift).
struct Azar(u64);
impl Azar {
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Una imagen lineal con un degradado, ruido de color fuerte en la mitad de arriba, una franja plana (sin ruido) y una
/// columna de valores extremos (0 y muy por encima de 1).
fn imagen(w: usize, h: usize, semilla: u64) -> Rgb32f {
    let mut a = Azar(semilla);
    let ruido: Vec<[f32; 3]> = (0..w * h).map(|_| [a.f(), a.f(), a.f()]).collect();
    Rgb32f::from_fn(w, h, |x, y| {
        let base = [x as f32 / w as f32, y as f32 / h as f32, 0.5 * (x + y) as f32 / (w + h) as f32];
        if x % 97 == 13 {
            return if y % 2 == 0 { [0.0; 3] } else { [6.0, 0.02, 3.0] };
        }
        if (h / 2..h / 2 + 24).contains(&y) {
            return [0.3, 0.3, 0.3];
        }
        let n = ruido[y * w + x];
        let k = if y < h / 2 { 0.12 } else { 0.02 };
        [base[0] + k * (n[0] - 0.5), base[1] + k * (n[1] - 0.5), base[2] + k * (n[2] - 0.5)]
    })
}

fn render(src: &Arc<Rgb32f>, d: &Develop, fused: bool) -> (Vec<u32>, Vec<u8>) {
    lightcraft_gpu::NRCJ_FUSED.store(fused, Ordering::Relaxed);
    let req = RenderRequest { depth: OutputDepth::F32Hdr, ..RenderRequest::exact(src.width, src.height) };
    let r = match lightcraft_gpu::try_render(src, &SourceInfo::default(), &d.effective(), &req, None) {
        Ok(r) => r,
        Err(e) => {
            panic!("la GPU no reveló ({e:?}). En una máquina sin GPU, CEDAR_SIN_GPU=1 salta este test a sabiendas")
        }
    };
    let Some(DeepSamples::F32(v)) = r.deep.map(|d| d.samples) else { panic!("sin salida en coma flotante") };
    (v.iter().map(|x| x.to_bits()).collect(), r.image.data.iter().flatten().copied().collect())
}

#[test]
fn t038_la_difusion_fusionada_da_los_mismos_bits_que_los_dos_pases() {
    if std::env::var("CEDAR_SIN_GPU").as_deref() == Ok("1") {
        eprintln!("SALTADO a sabiendas (CEDAR_SIN_GPU=1)");
        return;
    }
    let mut casos = 0;
    for (w, h, semilla) in [(640, 427, 1u64), (2048, 1365, 2)] {
        let src = Arc::new(imagen(w, h, semilla));
        let sin_nr = render(&src, &Develop::neutral(), true);
        for (nr, detalle, suavidad) in [(25.0, 50.0, 50.0), (100.0, 0.0, 100.0), (60.0, 100.0, 0.0)] {
            let mut d = Develop::neutral();
            d.set("detail.nrColor", nr).unwrap();
            d.set("detail.nrColorDetail", detalle).unwrap();
            d.set("detail.nrColorSmoothness", suavidad).unwrap();
            let fusionado = render(&src, &d, true);
            let dos_pases = render(&src, &d, false);
            let caso = format!("{w}×{h}, ruido de color {nr}, detalle {detalle}, suavidad {suavidad}");
            assert_ne!(fusionado.0, sin_nr.0, "{caso}: la reducción de ruido de color no cambió nada (¿no corrió?)");
            let distintos = fusionado.0.iter().zip(&dos_pases.0).filter(|(a, b)| a != b).count();
            assert_eq!(
                distintos,
                0,
                "{caso}: {distintos} de {} muestras en coma flotante distintas",
                fusionado.0.len()
            );
            assert!(fusionado.1 == dos_pases.1, "{caso}: la salida de 8 bits es distinta");
            casos += 1;
        }
    }
    lightcraft_gpu::NRCJ_FUSED.store(true, Ordering::Relaxed);
    assert_eq!(casos, 6);
}
