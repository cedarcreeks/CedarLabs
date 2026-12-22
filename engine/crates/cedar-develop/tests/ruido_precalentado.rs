//! T038: el modelo de ruido del primer borrador de un arrastre del ruido de color, calculado antes
//! (`Session::precalentar_ruido`, con `lightcraft_gpu::prewarm_noise` del parche de CedarLabs). Criterio, escrito antes de
//! medir: (1) el primer borrador tras precalentar no calcula el modelo (el contador de la GPU no sube) y sin precalentar sí
//! (sube uno: el contador ve lo que mide); (2) ese borrador es idéntico byte a byte al de una sesión que no precalentó, con el
//! ruido de color en cualquier valor (el modelo no depende de él); (3) si cambia algo de antes de la reducción de ruido (el
//! balance de blancos), el modelo precalentado no vale y el revelado calcula el suyo, también idéntico.
//!
//! En su propio binario y en un solo test: el contador es del proceso.

use std::sync::atomic::{AtomicBool, Ordering};

use cedar_develop::{Develop, Document, Session};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;

/// Una imagen sintética de 16 bits con ruido (la del banco, más pequeña): 3000 × 2000, así que el borrador de 2048 px
/// (2048 × 1365, más de las 144 teselas de 128 px) mide su ruido en teselas, el caso que cuesta.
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

fn vista(s: &Session, d: &Develop, lado: u32) -> Vec<u8> {
    let r = s
        .render(
            &Document::from(d.clone()),
            RenderRequest { max_side: lado, bits: 8, clip_overlay: false },
            &AtomicBool::new(false),
        )
        .unwrap();
    let RenderData::U8(v) = r.buffer.data else { panic!("la vista no es de 8 bits") };
    v
}

fn calculados() -> usize {
    lightcraft_gpu::NOISE_MODELS_COMPUTED.load(Ordering::Relaxed)
}

/// Una sesión con la GPU que ya enseña la foto en reposo (2560 px, sin ruido de color). Sin GPU el test falla; en una
/// máquina que no la tenga se salta a sabiendas con `CEDAR_SIN_GPU=1`, y lo dice.
fn en_reposo(bytes: &[u8], base: &Develop) -> Option<Session> {
    let s = Session::from_bytes(bytes).unwrap();
    s.set_gpu(true);
    vista(&s, base, 2560);
    if s.stats().gpu_renders == 1 {
        return Some(s);
    }
    let motivo = s.stats().gpu_fallback.unwrap_or_else(|| "sin motivo".into());
    if std::env::var("CEDAR_SIN_GPU").as_deref() == Ok("1") {
        eprintln!("SALTADO a sabiendas (CEDAR_SIN_GPU=1): la vista no fue por la GPU: {motivo}");
        return None;
    }
    panic!("la vista no fue por la GPU: {motivo}. En una máquina sin GPU, CEDAR_SIN_GPU=1 lo salta a sabiendas");
}

#[test]
fn t038_el_primer_borrador_toma_el_modelo_precalentado_con_los_mismos_bits() {
    let bytes = tiff16(3000, 2000);
    let base = Develop::neutral();
    let doc = Document::from(base.clone());
    for nr in [25.0, 5.0, 80.0] {
        let mut d = base.clone();
        d.set("detail.nrColor", nr).unwrap();
        // Precalentado: el primer borrador a 2048 no calcula el modelo.
        let Some(a) = en_reposo(&bytes, &base) else { return };
        assert!(a.precalentar_ruido(&doc, 2048, true).unwrap(), "nr {nr}: no calculó nada");
        assert!(!a.precalentar_ruido(&doc, 2048, true).unwrap(), "nr {nr}: otra vez lo mismo, y lo calculó otra vez");
        let antes = calculados();
        let con = vista(&a, &d, 2048);
        assert_eq!(a.stats().gpu_renders, 2, "nr {nr}: el borrador no fue por la GPU ({:?})", a.stats().gpu_fallback);
        assert_eq!(calculados(), antes, "nr {nr}: el borrador calculó el modelo aunque estaba precalentado");
        // Sin precalentar: lo calcula (el contador ve lo que mide), y sale lo mismo byte a byte.
        let b = en_reposo(&bytes, &base).unwrap();
        let antes = calculados();
        let sin = vista(&b, &d, 2048);
        assert_eq!(calculados(), antes + 1, "nr {nr}: sin precalentar, el borrador no calculó su modelo");
        assert!(con == sin, "nr {nr}: el borrador con el modelo precalentado no es el de sin él");
    }
    // Lo de antes de la reducción de ruido cambia (el balance de blancos): el precalentado no vale y se calcula el suyo.
    let Some(a) = en_reposo(&bytes, &base) else { return };
    assert!(a.precalentar_ruido(&doc, 2048, true).unwrap());
    let mut d = base.clone();
    d.set("detail.nrColor", 30.0).unwrap();
    // (6500 es su valor por defecto en una imagen sin balance de cámara: no cambiaría nada)
    d.set("wb.temp", 4000.0).unwrap();
    let antes = calculados();
    let con = vista(&a, &d, 2048);
    assert_eq!(calculados(), antes + 1, "con otro balance de blancos, el borrador tomó el modelo de antes");
    let b = en_reposo(&bytes, &base).unwrap();
    assert!(con == vista(&b, &d, 2048), "con otro balance de blancos, el borrador no es el de sin precalentar");
    // Sin la GPU, no hay nada que precalentar.
    let c = Session::from_bytes(&bytes).unwrap();
    assert!(!c.precalentar_ruido(&doc, 2048, true).unwrap());
}
