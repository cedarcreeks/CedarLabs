//! El histograma de la vista del revelado de 0.2, diferencial contra la versión de antes de I13.6 (el oráculo, copiado
//! aquí tal cual estaba en `Session::histogram_of`, commit 5d4207b). Es el juez de la reescritura que lo acelere (sin un
//! iterador dinámico por píxel ni un vector por fila, T036): tendrá que dar las mismas cuentas al bit, en 8 y en 16 bits,
//! con y sin recortes. Hoy compara el código con su propia copia, y sirve de guardia hasta entonces.

#[path = "comun/prueba.rs"]
#[allow(dead_code)] // de lo común sólo usa una imagen
mod prueba;

use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, HISTOGRAM_SIDE, Session, VIEW_SPACE};
use cedar_engine::histogram::lstar;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};

/// Las cuentas del búfer (rgb, L*, alto y bajo del proceso) como las hacía `histogram_of` antes de I13.6.
/// Las cuentas por canal, las de L* y las de alto y bajo del proceso.
type Cuentas = (Vec<Vec<u64>>, Vec<u64>, Vec<(u64, u64)>);

fn oraculo(buf: &RenderBuffer) -> Cuentas {
    let (max, decode): (usize, Vec<f64>) = match &buf.data {
        RenderData::U8(_) => (255, (0..=255).map(|i| VIEW_SPACE.trc().decode(i as f32 / 255.0) as f64).collect()),
        RenderData::U16(_) => {
            (65_535, (0..=65_535).map(|i| VIEW_SPACE.trc().decode(i as f32 / 65_535.0) as f64).collect())
        }
    };
    let y = VIEW_SPACE.rgb_space().luma();
    let shift = if max == 255 { 0 } else { 8 };
    let mut h = vec![0u64; 256 * 4 + 6];
    let px: Vec<[usize; 3]> = match &buf.data {
        RenderData::U8(v) => v.chunks(4).map(|p| [p[0] as usize, p[1] as usize, p[2] as usize]).collect(),
        RenderData::U16(v) => v.chunks(4).map(|p| [p[0] as usize, p[1] as usize, p[2] as usize]).collect(),
    };
    for p in px {
        let mut lin = 0f64;
        for c in 0..3 {
            h[c * 256 + (p[c] >> shift)] += 1;
            if p[c] == max {
                h[1024 + c] += 1;
            }
            if p[c] == 0 {
                h[1027 + c] += 1;
            }
            lin += y[c] * decode[p[c]];
        }
        let bin = (lstar(lin.clamp(0.0, 1.0)) / 100.0 * 255.0).round() as usize;
        h[768 + bin.min(255)] += 1;
    }
    (
        (0..3).map(|c| h[c * 256..(c + 1) * 256].to_vec()).collect(),
        h[768..1024].to_vec(),
        (0..3).map(|c| (h[1024 + c], h[1027 + c])).collect(),
    )
}

fn documentos() -> Vec<(&'static str, Develop)> {
    let mut v = vec![("neutro", Develop::neutral())];
    for (nombre, ajustes) in [
        ("sobreexpuesto", vec![("light.exposure", 2.5)]),
        ("subexpuesto", vec![("light.exposure", -3.0), ("light.contrast", 60.0)]),
        ("saturado", vec![("color.saturation", 80.0), ("color.vibrance", 50.0)]),
        ("blanco y negro", vec![("color.saturation", -100.0)]),
        ("girado", vec![("crop.angle", 7.0), ("light.highlights", -60.0)]),
    ] {
        let mut d = Develop::neutral();
        for (id, x) in ajustes {
            d.set(id, x).unwrap();
        }
        v.push((nombre, d));
    }
    v
}

fn comprobar(s: &Session, bits: u8, lado: u32) {
    let no = AtomicBool::new(false);
    for (nombre, d) in documentos() {
        let doc = Document::from(d);
        let r = s.render(&doc, RenderRequest { max_side: lado, bits, clip_overlay: false }, &no).unwrap();
        let (rgb, luma, proceso) = oraculo(&r.buffer);
        // tras la vista, el histograma es el de su búfer (el que se calculó al revelarla)
        let h = s.histogram(&doc).unwrap();
        assert_eq!(h.pixels, r.buffer.width as u64 * r.buffer.height as u64, "{nombre} ({bits} bits): píxeles");
        assert_eq!(h.rgb, rgb, "{nombre} ({bits} bits): rgb");
        assert_eq!(h.luma, luma, "{nombre} ({bits} bits): L*");
        let p: Vec<(u64, u64)> = h.clip.iter().map(|c| (c.process_high, c.process_low)).collect();
        assert_eq!(p, proceso, "{nombre} ({bits} bits): recortes del proceso");
        assert!(rgb[0].iter().sum::<u64>() == h.pixels, "{nombre}: las cuentas de un canal suman los píxeles");
    }
}

#[test]
fn el_histograma_de_la_vista_de_8_bits_es_el_de_antes() {
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    comprobar(&s, 8, 0);
}

#[test]
fn el_histograma_de_16_bits_es_el_de_antes() {
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    comprobar(&s, 16, HISTOGRAM_SIDE);
}

/// En una imagen grande, como la vista de 12 MP de la app (aquí 1200 × 800, para que el oráculo ingenuo no tarde).
#[test]
fn el_histograma_de_una_vista_grande_es_el_de_antes() {
    let s = Session::from_bytes(&prueba::tiff_rgb(|i| {
        let (x, y) = ((i % 1200) as f64 / 1200.0, (i / 1200) as f64 / 800.0);
        [x, y, (x * y * 7.0).fract()]
    }))
    .unwrap();
    comprobar(&s, 8, 0);
}
