//! Exportar con tamaño y enfoque de salida, de punta a punta (I13.4, X1 y X2): lo escrito en el disco se relee.
//! Criterios de `docs/ROADMAP.md`, escritos antes del código.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use cedar_develop::metadatos::Metadatos;
use cedar_develop::salida::{
    ExportOptions, MetadataPolicy, Resize, ResizeMode, SharpenAmount, SharpenFor, output_sharpen_u16,
};
use cedar_develop::{Develop, Document, Session};
use cedar_engine::codec::ExportFormat;
use cedar_engine::icc::ColorSource;
use cedar_engine::image::Pixels;
use cedar_engine::pipeline;
use serde_json::json;

fn ruta(n: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(n)
}

fn no() -> AtomicBool {
    AtomicBool::new(false)
}

fn destino(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cedar-exportar-opciones-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(n)
}

fn releer(p: &Path) -> (u32, u32, Pixels) {
    let s = pipeline::Session::open(p).unwrap();
    let i = s.image();
    (i.width, i.height, i.pixels.clone())
}

/// La p3 (240 × 160) con el lado largo a 100 sale de 100 × 67, en TIFF de 16 bits y en JPEG; con «no ampliar» y 1000,
/// se queda en 240 × 160, y sin él sale de 1000 × 667.
#[test]
fn el_tamaño_de_salida_llega_al_fichero() {
    let s = Session::open(&ruta("p3_16.tif")).unwrap();
    let doc = Document::from(Develop::neutral());
    let casos = [
        (Resize::long_edge(100), (100, 67)),
        (Resize { mode: ResizeMode::LongEdge, value: 1000.0, height: 0, dont_enlarge: true }, (240, 160)),
        (Resize { mode: ResizeMode::LongEdge, value: 1000.0, height: 0, dont_enlarge: false }, (1000, 667)),
        (Resize { mode: ResizeMode::Percent, value: 25.0, height: 0, dont_enlarge: true }, (60, 40)),
        (Resize { mode: ResizeMode::ShortEdge, value: 80.0, height: 0, dont_enlarge: true }, (120, 80)),
    ];
    for (i, (r, esperado)) in casos.into_iter().enumerate() {
        for (f, nombre) in [(ExportFormat::Tiff16, "tif"), (ExportFormat::Jpeg { quality: 90 }, "jpg")] {
            let dest = destino(&format!("tam{i}.{nombre}"));
            let o = ExportOptions { resize: Some(r), ..Default::default() };
            let rep = s.export_with_options(&doc, &dest, f, None, &o, &no()).unwrap();
            let (w, h, _) = releer(&dest);
            assert_eq!((w, h), esperado, "{r:?} en {nombre}");
            assert_eq!((rep.width, rep.height), esperado, "el informe dice otro tamaño");
        }
    }
}

/// El tamaño se calcula sobre la foto recortada, como en Lightcraft: con la mitad izquierda recortada y el 50 %, la mitad
/// de 120 × 160.
#[test]
fn el_tamaño_es_el_de_la_foto_recortada() {
    let s = Session::open(&ruta("p3_16.tif")).unwrap();
    let base = Develop::neutral();
    let mut v = serde_json::to_value(&base.develop).unwrap();
    v["crop"] = json!({"aspect": null, "flip_h": false, "flip_v": false,
        "geometry": {"angle": 0.0, "rect": {"x0": 0.5, "y0": 0.0, "x1": 1.0, "y1": 1.0}}});
    let d = Develop { develop: serde_json::from_value(v).unwrap(), ..base };
    let r = Resize { mode: ResizeMode::Percent, value: 50.0, height: 0, dont_enlarge: true };
    assert_eq!(s.export_size(&d, &r), (60, 80));
    let dest = destino("recortada.tif");
    let o = ExportOptions { resize: Some(r), ..Default::default() };
    s.export_with_options(&Document::from(d), &dest, ExportFormat::Tiff16, None, &o, &no()).unwrap();
    let (w, h, _) = releer(&dest);
    assert_eq!((w, h), (60, 80));
}

/// El enfoque va después del tamaño, sobre lo que se escribe: el TIFF de 16 bits enfocado es, píxel a píxel, el sin
/// enfocar al que se le aplica `output_sharpen_u16` (sin pérdidas, se puede comparar exacto). «Ninguno» deja los mismos
/// bytes que exportar sin opciones; cada destino mueve la imagen.
#[test]
fn el_enfoque_se_aplica_a_la_salida_ya_escalada() {
    let s = Session::open(&ruta("p3_16.tif")).unwrap();
    let doc = Document::from(Develop::neutral());
    let tam = Some(Resize::long_edge(120));
    let sin = destino("sin.tif");
    s.export_with_options(
        &doc,
        &sin,
        ExportFormat::Tiff16,
        None,
        &ExportOptions { resize: tam, ..Default::default() },
        &no(),
    )
    .unwrap();
    let (w, h, Pixels::U16(base)) = releer(&sin) else { panic!("16 bits") };
    for destino_enfoque in [SharpenFor::Screen, SharpenFor::Matte, SharpenFor::Glossy] {
        for cantidad in [SharpenAmount::Low, SharpenAmount::Standard, SharpenAmount::High] {
            let dest = destino("con.tif");
            let o =
                ExportOptions { resize: tam, sharpen: destino_enfoque, sharpen_amount: cantidad, ..Default::default() };
            s.export_with_options(&doc, &dest, ExportFormat::Tiff16, None, &o, &no()).unwrap();
            let (_, _, Pixels::U16(con)) = releer(&dest) else { panic!("16 bits") };
            let mut esperado: Vec<u16> =
                base.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], u16::MAX]).collect();
            output_sharpen_u16(&mut esperado, w as usize, h as usize, destino_enfoque, cantidad);
            let esperado: Vec<u16> = esperado.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
            assert!(con != base, "{destino_enfoque:?} {cantidad:?} no movió la imagen");
            assert_eq!(con, esperado, "{destino_enfoque:?} {cantidad:?}");
        }
    }
    let a = destino("a.jpg");
    let b = destino("b.jpg");
    s.export(&doc, &a, ExportFormat::Jpeg { quality: 90 }, &no()).unwrap();
    s.export_with_options(&doc, &b, ExportFormat::Jpeg { quality: 90 }, None, &ExportOptions::default(), &no())
        .unwrap();
    assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap(), "las opciones por defecto cambian el fichero");
}

/// Un documento de 0.1 no tiene tamaño ni enfoque de salida: se dice, no se ignora.
#[test]
fn el_proceso_1_no_tiene_tamaño_ni_enfoque() {
    let s = Session::open(&ruta("p3_16.tif")).unwrap();
    let v1 = Document::V1(cedar_engine::edit::EditDocument::default());
    for o in [
        ExportOptions { resize: Some(Resize::long_edge(100)), ..Default::default() },
        ExportOptions { sharpen: SharpenFor::Screen, ..Default::default() },
    ] {
        let e = s.export_with_options(&v1, &destino("v1.tif"), ExportFormat::Tiff16, None, &o, &no());
        assert!(matches!(e, Err(cedar_engine::Error::InvalidEdit(_))), "{o:?}: {e:?}");
    }
}

/// Las opciones en JSON llevan los nombres de Lightcraft; lo que falta, por defecto.
#[test]
fn las_opciones_en_json_son_las_de_lightcraft() {
    let o: ExportOptions = serde_json::from_value(json!({
        "resize": {"mode": "dimensions", "value": 1080, "height": 1350, "dontEnlarge": false},
        "sharpen": "glossy", "sharpenAmount": "high", "metadata": "allExceptCamera", "removeLocation": true
    }))
    .unwrap();
    assert_eq!(
        o,
        ExportOptions {
            resize: Some(Resize { mode: ResizeMode::Dimensions, value: 1080.0, height: 1350, dont_enlarge: false }),
            sharpen: SharpenFor::Glossy,
            sharpen_amount: SharpenAmount::High,
            metadata: MetadataPolicy::AllExceptCamera,
            remove_location: true,
            gray_if_neutral: false,
            rights: None,
        }
    );
    let vacio: ExportOptions = serde_json::from_value(json!({})).unwrap();
    assert_eq!(vacio, ExportOptions::default());
    assert!(serde_json::from_value::<ExportOptions>(json!({"sharpen": "fuerte"})).is_err());
    // Una clave mal escrita es un error, no un «por defecto» callado: sin esto, «removeLocaton» dejaría la ubicación.
    for mal in [json!({"removeLocaton": true}), json!({"resize": {"mode": "longEdge", "valor": 100}})] {
        assert!(serde_json::from_value::<ExportOptions>(mal.clone()).is_err(), "{mal} se aceptó");
    }
}

/// La política de metadatos de punta a punta (I13.4, X3): la foto con datos de cámara exportada con cada política, y lo
/// que se relee del fichero, campo a campo; el informe dice lo mismo. «Nada» no lleva metadatos y sí su perfil ICC. El
/// proceso 1 también la cumple.
#[test]
fn x3_la_politica_llega_al_fichero() {
    let s = Session::open(&ruta("meta_camara.jpg")).unwrap();
    let todo = [
        "make",
        "model",
        "lens_model",
        "capture_time",
        "exposure_time",
        "f_number",
        "iso",
        "focal_length",
        "gps",
        "artist",
        "copyright",
        "title",
        "caption",
        "keywords",
    ];
    let sin = |quitar: &[&str]| -> Vec<&str> { todo.iter().copied().filter(|c| !quitar.contains(c)).collect() };
    let camara = ["make", "model", "lens_model", "exposure_time", "f_number", "iso", "focal_length"];
    let casos: [(MetadataPolicy, bool, Vec<&str>); 6] = [
        (MetadataPolicy::All, false, todo.to_vec()),
        (MetadataPolicy::All, true, sin(&["gps"])),
        (MetadataPolicy::AllExceptCamera, false, sin(&camara)),
        (MetadataPolicy::AllExceptCamera, true, sin(&[&camara[..], &["gps"]].concat())),
        (MetadataPolicy::Copyright, false, vec!["artist", "copyright"]),
        (MetadataPolicy::None, false, vec![]),
    ];
    for doc in [Document::from(Develop::neutral()), Document::V1(cedar_engine::edit::EditDocument::default())] {
        for (p, quitar, esperado) in &casos {
            for (f, ext) in [(ExportFormat::Jpeg { quality: 90 }, "jpg"), (ExportFormat::Tiff16, "tif")] {
                let dest = destino(&format!("meta.{ext}"));
                let o = ExportOptions { metadata: *p, remove_location: *quitar, ..Default::default() };
                let rep = s.export_with_options(&doc, &dest, f, None, &o, &no()).unwrap();
                let releidos = Metadatos::leer(&std::fs::read(&dest).unwrap(), None).conservados();
                assert_eq!(releidos, *esperado, "{p:?} quitar {quitar}, {ext}: releído del fichero");
                let informe: Vec<&str> =
                    rep.metadata.iter().map(String::as_str).filter(|c| *c != "resolution").collect();
                assert_eq!(informe, *esperado, "{p:?} quitar {quitar}, {ext}: el informe");
                let vuelta = pipeline::Session::open(&dest).unwrap();
                let c = &vuelta.image().color;
                assert!(matches!(c.source, ColorSource::Embedded) && !c.icc.is_empty(), "{p:?} {ext}: sin perfil ICC");
            }
        }
    }
}

/// Los derechos de una receta sustituyen a los del original antes de la política (I13.4, X4), como en Lightcraft: un campo
/// dado manda, uno vacío lo quita y los demás quedan; con «sólo copyright» también van; con «nada», es un error.
#[test]
fn x4_los_derechos_de_la_receta_van_en_lugar_de_los_del_original() {
    use cedar_develop::salida::{CopyrightStatus, Rights};
    let s = Session::open(&ruta("meta_camara.jpg")).unwrap();
    let doc = Document::from(Develop::neutral());
    let original = Metadatos::leer(&std::fs::read(ruta("meta_camara.jpg")).unwrap(), None).para_exportar();
    assert!(
        original.artist.is_some() && original.copyright.is_some(),
        "el original de prueba ha de traer autor y copyright"
    );
    let derechos = Rights {
        creator: Some("Otra autora".into()),
        copyright: Some(" ".into()),
        copyright_status: Some(CopyrightStatus::PublicDomain),
        ..Default::default()
    };
    for p in [MetadataPolicy::All, MetadataPolicy::AllExceptCamera, MetadataPolicy::Copyright] {
        let dest = destino("x4_derechos.jpg");
        let o = ExportOptions { metadata: p, rights: Some(derechos.clone()), ..Default::default() };
        let rep = s.export_with_options(&doc, &dest, ExportFormat::Jpeg { quality: 90 }, None, &o, &no()).unwrap();
        let releidos = Metadatos::leer(&std::fs::read(&dest).unwrap(), None);
        // El informe dice lo que hay en el fichero: un campo que la receta quita no sale como conservado.
        let informe: Vec<&str> = rep.metadata.iter().map(String::as_str).filter(|c| *c != "resolution").collect();
        let en_el_fichero = releidos.conservados();
        assert_eq!(
            informe,
            en_el_fichero.iter().map(String::as_str).filter(|c| *c != "resolution").collect::<Vec<_>>(),
            "{p:?}"
        );
        let m = releidos.para_exportar();
        assert_eq!(m.artist.as_deref(), Some("Otra autora"), "{p:?}: el autor de la receta");
        assert_eq!(m.copyright, None, "{p:?}: un copyright vacío en la receta lo quita");
        assert_eq!(m.copyright_marked, Some(false), "{p:?}: dominio público");
        assert_eq!(m.usage_terms, original.usage_terms, "{p:?}: lo que la receta no trae queda como estaba");
    }
    let o = ExportOptions { metadata: MetadataPolicy::None, rights: Some(derechos), ..Default::default() };
    let dest = destino("x4_nada.jpg");
    let _ = std::fs::remove_file(&dest);
    let e = s.export_with_options(&doc, &dest, ExportFormat::Jpeg { quality: 90 }, None, &o, &no());
    assert!(e.is_err() && !dest.exists(), "derechos con «nada»: {e:?}");
}

/// Exportar con una receta da los mismos bytes que con sus campos a mano (I13.4, X4), para las 6 de fábrica y una propia
/// en TIFF con todo, en dos documentos; y una receta que no se entiende no deja fichero.
#[test]
fn x4_exportar_con_una_receta_es_exportar_con_sus_campos() {
    use cedar_develop::receta::{ExportSettings, builtin_export_recipes};
    let propia = serde_json::json!({
        "format": "tif", "bitDepth": 8, "colorSpace": "Adobe RGB (1998)", "width": 200, "height": 100, "fit": "widthHeight",
        "sharpen": "matte", "sharpenAmount": "low", "metadata": "allExceptCamera", "removeLocation": true,
        "rights": {"creator": "Ana", "copyrightStatus": "copyrighted"}
    });
    let mut recetas: Vec<serde_json::Value> = builtin_export_recipes().into_iter().map(|r| r.params).collect();
    recetas.push(propia);
    let mut editado = Develop::neutral();
    editado.set("light.exposure", 0.4).unwrap();
    for fx in ["meta_camara.jpg", "p3_16.tif"] {
        let s = Session::open(&ruta(fx)).unwrap();
        for doc in [Document::from(Develop::neutral()), Document::from(editado.clone())] {
            for (i, r) in recetas.iter().enumerate() {
                let (a, b) = (destino(&format!("x4_receta_{i}")), destino(&format!("x4_campos_{i}")));
                s.export_recipe(&doc, &a, r, &no()).unwrap();
                let c = ExportSettings::from_params(r).unwrap();
                s.export_with_options(&doc, &b, c.format, c.space, &c.options, &no()).unwrap();
                assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap(), "{fx}, receta {i}: {r}");
            }
        }
    }
    let s = Session::open(&ruta("p3_16.tif")).unwrap();
    let dest = destino("x4_mala");
    let _ = std::fs::remove_file(&dest);
    let e = s.export_recipe(&Document::from(Develop::neutral()), &dest, &serde_json::json!({"qualty": 90}), &no());
    assert!(matches!(&e, Err(cedar_engine::Error::InvalidEdit(m)) if m.contains("qualty")) && !dest.exists(), "{e:?}");
}
