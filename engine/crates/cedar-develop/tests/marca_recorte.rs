//! I13.2, D2: la marca de recorte sobre la vista (`J`), en los dos procesos. Lo marcado es exactamente lo de su regla, y se
//! cuenta: en 0.1, la de sus tablas (magenta lo recortado en el fichero, rojo y azul lo que el revelado lleva al límite y
//! el neutro no), recontada aquí desde el fichero y dos revelados sin marca; en 0.2, el mapa de lo no capturado (DT024),
//! con los mismos colores: magenta lo que no está en el original, rojo y azul lo que recorta el revelado.

#[path = "comun/prueba.rs"]
#[allow(dead_code)]
mod prueba;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cedar_develop::sesion::capture;
use cedar_develop::{DEFAULT_BORDER, Develop, Document, Interpretation, Session};
use cedar_engine::Error;
use cedar_engine::edit::{EditDocument, OpKind};
use cedar_engine::image::Pixels;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;

const MAGENTA: [u8; 3] = [255, 0, 255];
const ROJO: [u8; 3] = [255, 0, 0];
const AZUL: [u8; 3] = [0, 0, 255];

fn ruta(n: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(n)
}

/// La vista de 8 bits (RGBX), con o sin la marca.
fn vista(s: &Session, doc: &Document, lado: u32, marca: bool) -> (usize, usize, Vec<u8>) {
    let r =
        s.render(doc, RenderRequest { max_side: lado, bits: 8, clip_overlay: marca }, &AtomicBool::new(false)).unwrap();
    let (w, h) = (r.buffer.width as usize, r.buffer.height as usize);
    let RenderData::U8(v) = r.buffer.data else { panic!("la vista no es de 8 bits") };
    (w, h, v)
}

fn doc01(ev: f64) -> Document {
    let mut d = EditDocument::default();
    d.ops[0].kind = OpKind::Exposure { ev };
    Document::from(d)
}

fn doc02(base: &Develop, ev: f64) -> Document {
    let mut d = base.clone();
    d.set("light.exposure", ev).unwrap();
    Document::from(d)
}

/// 0.1: cada píxel marcado (y sólo ésos) es el de su regla, recontada desde el fichero a resolución completa y desde los
/// revelados sin marca, el editado y el neutro; y salen los tres colores.
#[test]
fn d2_en_0_1_la_marca_es_su_regla_contada() {
    let s = Session::open(&ruta("p3_16.tif")).unwrap();
    let img = s.engine().image();
    assert_eq!(img.channels, 3);
    let Pixels::U16(src) = &img.pixels else { panic!("p3_16.tif es de 16 bits") };
    let (_, _, neutro) = vista(&s, &doc01(0.0), 0, false);
    let mut cuenta = [0usize; 3];
    for ev in [1.5, -3.0] {
        let (w, h, con) = vista(&s, &doc01(ev), 0, true);
        let (_, _, sin) = vista(&s, &doc01(ev), 0, false);
        assert_eq!((w, h), (img.width as usize, img.height as usize));
        for p in 0..w * h {
            let o = &src[p * 3..p * 3 + 3];
            let (e, n) = (&sin[p * 4..p * 4 + 3], &neutro[p * 4..p * 4 + 3]);
            let esperado = if o.contains(&65535) || o.iter().all(|&c| c == 0) {
                cuenta[0] += 1;
                MAGENTA
            } else if (0..3).any(|c| e[c] == 255 && n[c] < 255) {
                cuenta[1] += 1;
                ROJO
            } else if (0..3).any(|c| e[c] == 0 && n[c] > 0) {
                cuenta[2] += 1;
                AZUL
            } else {
                [e[0], e[1], e[2]]
            };
            assert_eq!(con[p * 4..p * 4 + 3], esperado, "0.1, {ev} EV, píxel {p}");
        }
    }
    assert!(cuenta.iter().all(|&n| n > 0), "0.1: algún color no sale nunca (magenta, rojo, azul): {cuenta:?}");
}

/// 0.2: cada píxel marcado es el del mapa de lo no capturado al mismo tamaño, con su color, y las cuentas son las del
/// mapa; con un digital, un negativo B/N (gris: la marca de 0.1 no lo admite) y una diapositiva.
#[test]
fn d2_en_0_2_la_marca_es_el_mapa_de_lo_no_capturado() {
    let digital = Session::open(&ruta("p3_16.tif")).unwrap();
    let (neg, dia) = (
        Session::from_bytes(&prueba::tiff_negativo_bn()).unwrap(),
        Session::from_bytes(&prueba::tiff_diapositiva()).unwrap(),
    );
    let bn = neg
        .measure_negative(
            &Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap(),
            DEFAULT_BORDER,
        )
        .unwrap();
    let pc = dia
        .measure_slide(
            &Develop::neutral().with_interpretation(Interpretation::positive_colour()).unwrap(),
            DEFAULT_BORDER,
        )
        .unwrap();
    let mut cuenta = [0u64; 5];
    for (nombre, s, base) in
        [("digital", &digital, Develop::neutral()), ("negativo B/N", &neg, bn), ("diapositiva", &dia, pc)]
    {
        for ev in [1.5, -3.0] {
            let doc = doc02(&base, ev);
            let (w, h, con) = vista(s, &doc, 256, true);
            let (_, _, sin) = vista(s, &doc, 256, false);
            let mapa = s.capture_map(&doc, 256).unwrap();
            assert_eq!((w, h), (mapa.width as usize, mapa.height as usize), "{nombre}");
            let mut pintados = [0u64; 5];
            for p in 0..w * h {
                let c = mapa.codes[p];
                pintados[c as usize] += 1;
                let esperado = match c {
                    capture::SOURCE_HIGH | capture::SOURCE_LOW => MAGENTA,
                    capture::RENDER_HIGH => ROJO,
                    capture::RENDER_LOW => AZUL,
                    _ => [sin[p * 4], sin[p * 4 + 1], sin[p * 4 + 2]],
                };
                assert_eq!(con[p * 4..p * 4 + 3], esperado, "0.2, {nombre}, {ev} EV, píxel {p} (código {c})");
                assert_eq!(con[p * 4 + 3], 255, "la X del RGBX");
            }
            assert_eq!(pintados, mapa.counts, "{nombre}, {ev} EV: lo pintado, contado, no es lo del mapa");
            // El histograma que se queda de esa vista es el de la vista sin marca (la marca pinta encima).
            vista(s, &doc, 256, true);
            let h_marca = s.histogram(&doc).unwrap();
            vista(s, &doc, 256, false);
            assert_eq!(h_marca.rgb, s.histogram(&doc).unwrap().rgb, "{nombre}, {ev} EV: el histograma cuenta la marca");
            for (t, n) in cuenta.iter_mut().zip(pintados) {
                *t += n;
            }
        }
    }
    let (origen, alto, bajo) = (cuenta[1] + cuenta[2], cuenta[3], cuenta[4]);
    assert!(origen > 0 && alto > 0 && bajo > 0, "0.2: algún color no sale nunca: {cuenta:?}");
}

/// La marca de 0.2 es de la vista de 8 bits (el mapa se mide en ella): a 16 bits se dice, no se ignora. Con geometría
/// (recorte, giro, óptica que mueve píxeles) era un error hasta G5 (I13.5): ahora sale, y lo que pinta lo juzga
/// `marca_geometria.rs`.
#[test]
fn d2_en_0_2_la_marca_a_16_bits_es_un_error_y_con_geometria_sale() {
    let s = Session::open(&ruta("p3_16.tif")).unwrap();
    let pedir = |d: &Develop, bits: u8| {
        s.render(
            &Document::from(d.clone()),
            RenderRequest { max_side: 100, bits, clip_overlay: true },
            &AtomicBool::new(false),
        )
        .map(|_| ())
    };
    assert!(matches!(pedir(&Develop::neutral(), 16), Err(Error::InvalidEdit(_))), "16 bits");
    for (id, v) in [("geometry.rotate", 5.0), ("crop.angle", 3.0), ("optics.distortion", 20.0)] {
        let mut d = Develop::neutral();
        d.set(id, v).unwrap();
        assert!(pedir(&d, 8).is_ok(), "{id}: con geometría, la marca sale (G5)");
        assert!(matches!(pedir(&d, 16), Err(Error::InvalidEdit(_))), "{id} a 16 bits");
    }
}
