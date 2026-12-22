//! El revelado de 0.2 de punta a punta sobre los ficheros de prueba (escritos por ImageIO, no por el motor).
//!
//! Umbrales escritos antes de medir (DT021): el revelado neutro devuelve el original en su espacio con, como mucho,
//! 1 nivel de diferencia a 8 bits y 32 códigos a 16 bits (medido el 15-dic con la matriz exacta: 0 y 11).

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Session, VIEW_SPACE, perfiles};
use cedar_engine::codec::ExportFormat;
use cedar_engine::edit::EditDocument;
use cedar_engine::image::Pixels;
use cedar_engine::pipeline::{self, RenderRequest};
use cedar_engine::tone::RenderData;
use lightcraft_pipeline::OutputSpace;

fn ruta(n: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(n)
}

fn no() -> AtomicBool {
    AtomicBool::new(false)
}

fn muestras(p: &Pixels) -> Vec<u32> {
    match p {
        Pixels::U8(v) => v.iter().map(|&x| x as u32).collect(),
        Pixels::U16(v) => v.iter().map(|&x| x as u32).collect(),
    }
}

#[test]
fn el_revelado_neutro_devuelve_el_original_en_su_espacio() {
    for (f, espacio, tol) in [
        ("srgb_q90.jpg", OutputSpace::Srgb, 1u32),
        ("srgb_8.png", OutputSpace::Srgb, 1),
        ("adobe_8.tif", OutputSpace::AdobeRgb, 1),
        ("p3_16.tif", OutputSpace::DisplayP3, 32),
    ] {
        let s = Session::open(&ruta(f)).unwrap();
        assert_eq!(s.export_space(), espacio, "{f}");
        let img = s.engine().image();
        let bits = img.depth().bits();
        let dest = std::env::temp_dir().join(format!("cedar-develop-{}-{f}.tif", std::process::id()));
        let formato = if bits == 16 { ExportFormat::Tiff16 } else { ExportFormat::Tiff8 };
        let doc = Document::from(Develop::neutral());
        let rep = s.export(&doc, &dest, formato, &no()).unwrap();
        assert_eq!(rep.profile, espacio.label(), "{f}");
        let vuelta = pipeline::Session::open(&dest).unwrap();
        std::fs::remove_file(&dest).ok();
        assert_eq!(
            perfiles::standard_space(&vuelta.image().color),
            Some(espacio),
            "{f}: el perfil escrito se reconoce"
        );
        let (a, b) = (muestras(&img.pixels), muestras(&vuelta.image().pixels));
        assert_eq!(a.len(), b.len(), "{f}");
        let max = a.iter().zip(&b).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
        let distintos = a.iter().zip(&b).filter(|(x, y)| x != y).count();
        eprintln!("{f}: diferencia máxima {max}, {distintos} de {} muestras distintas", a.len());
        assert!(max <= tol, "{f}: diferencia máxima {max} > {tol}");
    }
}

#[test]
fn un_gris_sale_neutro_con_su_misma_luminancia() {
    let s = Session::open(&ruta("gris_16.png")).unwrap();
    assert_eq!(s.export_space(), VIEW_SPACE, "un gris no es ningún espacio estándar");
    let r = s
        .render(
            &Document::from(Develop::neutral()),
            RenderRequest { max_side: 0, bits: 16, clip_overlay: false },
            &no(),
        )
        .unwrap();
    let img = s.engine().image();
    let RenderData::U16(v) = &r.buffer.data else { panic!("16 bits") };
    let Pixels::U16(src) = &img.pixels else { panic!("gris de 16 bits") };
    let t = VIEW_SPACE.trc();
    let mut peor = 0f64;
    for (p, &g) in v.as_chunks::<4>().0.iter().zip(src) {
        assert!(p[0].abs_diff(p[1]) <= 1 && p[1].abs_diff(p[2]) <= 1, "un gris con color: {p:?}");
        let lin_out = t.decode(p[1] as f32 / 65_535.0) as f64;
        let lin_in = img.color.trc(0).to_linear(g as f64 / 65_535.0);
        peor = peor.max((lin_out - lin_in).abs());
    }
    eprintln!("gris: diferencia lineal máxima {peor:.2e}");
    assert!(peor < 1e-3, "{peor}");
}

#[test]
fn un_documento_de_0_1_se_revela_igual_que_con_el_motor_de_0_1() {
    for f in ["srgb_q90.jpg", "p3_16.tif", "gris_16.png"] {
        let viejo = pipeline::Session::open(&ruta(f)).unwrap();
        let nuevo = Session::open(&ruta(f)).unwrap();
        let mut d = EditDocument::default();
        d.ops[0].kind = cedar_engine::edit::OpKind::Exposure { ev: 0.7 };
        for req in [
            RenderRequest { max_side: 0, bits: 16, clip_overlay: false },
            RenderRequest { max_side: 100, bits: 8, clip_overlay: false },
        ] {
            let a = viejo.render(&d, req, &no()).unwrap();
            let b = nuevo.render(&Document::V1(d.clone()), req, &no()).unwrap();
            assert_eq!(a, b.buffer, "{f}");
            assert_eq!(b.icc, viejo.icc(), "{f}: el proceso 1 sigue etiquetado con el perfil del original");
        }
        assert_eq!(viejo.histogram(&d).unwrap(), nuevo.histogram(&Document::V1(d.clone())).unwrap(), "{f}");
    }
}

#[test]
fn la_exposicion_de_un_paso_dobla_la_luz_de_los_medios_tonos() {
    // Escrito antes de medir: un medio tono (lineal 0,05–0,2) con +1 EV sale entre 1,8 y 2,2 veces.
    let s = Session::open(&ruta("p3_16.tif")).unwrap();
    let mut d = Develop::neutral();
    let req = RenderRequest { max_side: 0, bits: 16, clip_overlay: false };
    let base = s.render(&Document::from(d.clone()), req, &no()).unwrap();
    d.set("light.exposure", 1.0).unwrap();
    let mas = s.render(&Document::from(d), req, &no()).unwrap();
    let (RenderData::U16(a), RenderData::U16(b)) = (&base.buffer.data, &mas.buffer.data) else { panic!() };
    let t = VIEW_SPACE.trc();
    let lin = |v: u16| t.decode(v as f32 / 65_535.0) as f64;
    let ratios: Vec<f64> = a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0.iter())
        .filter(|(p, _)| (0..3).all(|c| (0.05..0.2).contains(&lin(p[c]))))
        .flat_map(|(p, q)| (0..3).map(move |c| lin(q[c]) / lin(p[c])))
        .collect();
    assert!(ratios.len() > 1000, "pocos medios tonos: {}", ratios.len());
    let (lo, hi) = ratios.iter().fold((f64::MAX, f64::MIN), |(l, h), &r| (l.min(r), h.max(r)));
    let media = ratios.iter().sum::<f64>() / ratios.len() as f64;
    eprintln!("+1 EV en {} muestras: media {media:.3}, de {lo:.3} a {hi:.3}", ratios.len());
    assert!((1.8..=2.2).contains(&lo) && (1.8..=2.2).contains(&hi), "{lo} – {hi}");
}

#[test]
fn la_vista_va_en_display_p3_y_con_su_perfil() {
    let s = Session::open(&ruta("srgb_q90.jpg")).unwrap();
    let r = s
        .render(
            &Document::from(Develop::neutral()),
            RenderRequest { max_side: 100, bits: 8, clip_overlay: false },
            &no(),
        )
        .unwrap();
    assert_eq!(r.icc, perfiles::profile(OutputSpace::DisplayP3));
    assert_eq!(r.buffer.channels, 4);
    assert_eq!(r.buffer.width.max(r.buffer.height), 100);
    let RenderData::U8(v) = &r.buffer.data else { panic!() };
    assert!(v.as_chunks::<4>().0.iter().all(|p| p[3] == 255), "la X del RGBX va al máximo");
    assert_eq!(v.len(), r.buffer.width as usize * r.buffer.height as usize * 4);
    // La marca de recorte del proceso 2 existe desde I13.2 (D2): sale del mismo tamaño, en el mismo espacio. Qué marca, en
    // `tests/marca_recorte.rs`. (Hasta entonces este test exigía el error que lo decía.)
    let m = s
        .render(
            &Document::from(Develop::neutral()),
            RenderRequest { max_side: 100, bits: 8, clip_overlay: true },
            &no(),
        )
        .unwrap();
    assert_eq!((m.buffer.width, m.buffer.height), (r.buffer.width, r.buffer.height));
}

#[test]
fn el_histograma_del_revelado_cuenta_cada_pixel_y_el_recorte_del_original() {
    let s = Session::open(&ruta("p3_16.tif")).unwrap();
    let h = s.histogram(&Document::from(Develop::neutral())).unwrap();
    assert_eq!(h.channels, 3);
    for c in 0..3 {
        assert_eq!(h.rgb[c].iter().sum::<u64>(), h.pixels, "canal {c}");
    }
    assert_eq!(h.luma.iter().sum::<u64>(), h.luma_pixels);
    // El fichero tiene un cuadro de 16 × 16 al máximo y otro a 0 (más lo que el degradado lleve a los extremos).
    let img = s.engine().image();
    let Pixels::U16(v) = &img.pixels else { panic!() };
    for c in 0..3 {
        let altos = v.iter().skip(c).step_by(3).filter(|&&x| x == 65_535).count() as f64;
        let esperado = (altos / img.pixel_count() as f64 * h.pixels as f64).round() as u64;
        assert_eq!(h.clip[c].source_high, esperado, "canal {c}");
        assert!(h.clip[c].source_high > 0 && h.clip[c].source_low > 0, "canal {c}: {:?}", h.clip[c]);
    }
}

#[test]
fn el_histograma_de_la_ultima_vista_es_el_de_ese_documento() {
    let s = Session::open(&ruta("p3_16.tif")).unwrap();
    let mut d = Develop::neutral();
    let req = RenderRequest { max_side: 200, bits: 8, clip_overlay: false };
    s.render(&Document::from(d.clone()), req, &no()).unwrap();
    let antes = s.stats().develop_renders;
    let h = s.histogram(&Document::from(d.clone())).unwrap();
    assert_eq!(s.stats().develop_renders, antes, "el mismo documento no se vuelve a revelar");
    assert_eq!(h.pixels, 200 * 133);
    // Otro documento no puede llevarse el histograma del anterior.
    d.set("light.exposure", 2.0).unwrap();
    let otro = s.histogram(&Document::from(d.clone())).unwrap();
    assert_eq!(s.stats().develop_renders, antes + 1);
    assert_ne!(otro.rgb, h.rgb);
    assert!(otro.clip[0].process_high > h.clip[0].process_high, "+2 EV recorta más");
}

#[test]
fn la_exportacion_del_revelado_no_toca_el_original_ni_escribe_encima() {
    let dir = std::env::temp_dir().join(format!("cedar-develop-exp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let orig = dir.join("o.tif");
    std::fs::copy(ruta("p3_16.tif"), &orig).unwrap();
    let s = Session::open(&orig).unwrap();
    let doc = Document::from(Develop::neutral());
    let e = s.export(&doc, &orig, ExportFormat::Tiff16, &no());
    assert!(matches!(e, Err(cedar_engine::Error::WouldOverwriteOriginal(_))), "{e:?}");
    let rep = s.export(&doc, &dir.join("e.jpg"), ExportFormat::Jpeg { quality: 90 }, &no()).unwrap();
    assert!(rep.source_unchanged);
    assert_eq!(std::fs::read(&orig).unwrap(), std::fs::read(ruta("p3_16.tif")).unwrap());
    std::fs::remove_dir_all(&dir).ok();
}
