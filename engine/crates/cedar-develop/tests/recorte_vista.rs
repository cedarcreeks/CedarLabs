//! I13.5, G3 (DT046): lo que el motor da a la herramienta de recorte de la app. La vista es la foto entera sin el recorte
//! (`apply_crop` apagado, como Lightcraft con su herramienta abierta); sobre ella, el recorte es un cuadrilátero (sus
//! esquinas, de `Frame::crop_quad_norm` de Lightcraft) y el ratón vuelve a coordenadas del recorte con `to_straight` de
//! Lightcraft, portado. Criterio escrito antes: las esquinas del cuadro, llevadas de vuelta con el ángulo del recorte, son
//! las del recorte (orden de las asas incluido) con cualquier orientación, volteo y ángulo; la vista mide lo que la foto
//! orientada, y es la foto entera revelada (igual píxel a píxel a revelar el mismo documento sin recorte), también tras
//! haber revelado recortado en la misma sesión (la caché de etapas).

use std::sync::atomic::AtomicBool;

use cedar_develop::recorte::{self, al_recorte, cuadro};
use cedar_develop::{Develop, Document, Session};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use lightcraft_develop::DevelopSettings;
use lightcraft_geom::{CropGeometry, Orientation, Rect};
use proptest::prelude::*;
use serde_json::json;

fn ruta(n: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(n)
}

const ORIENTACIONES: [Orientation; 8] = [
    Orientation::Normal,
    Orientation::FlipH,
    Orientation::Rotate180,
    Orientation::FlipV,
    Orientation::Transpose,
    Orientation::Rotate90,
    Orientation::Transverse,
    Orientation::Rotate270,
];

fn ajustes(o: usize, fh: bool, fv: bool, angulo: f64, rect: [f64; 4]) -> DevelopSettings {
    let mut d = DevelopSettings { orientation: ORIENTACIONES[o], ..Default::default() };
    d.crop.flip_h = fh;
    d.crop.flip_v = fv;
    d.crop.geometry = CropGeometry { rect: Rect { x0: rect[0], y0: rect[1], x1: rect[2], y1: rect[3] }, angle: angulo };
    d
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, failure_persistence: None, ..ProptestConfig::default() })]

    /// Ida y vuelta: cada esquina del cuadro, de la vista al recorte, es la esquina del recorte con el mismo número de asa.
    #[test]
    fn g3_el_cuadro_vuelve_a_las_esquinas_del_recorte(
        o in 0usize..8, fh: bool, fv: bool, angulo in -45.0f64..45.0,
        x0 in 0.0f64..0.45, y0 in 0.0f64..0.45, x1 in 0.55f64..1.0, y1 in 0.55f64..1.0,
        w in 1u32..7000, h in 1u32..7000,
    ) {
        let d = ajustes(o, fh, fv, angulo, [x0, y0, x1, y1]);
        let esquinas = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        for (i, q) in cuadro(w, h, &d).iter().enumerate() {
            let p = al_recorte(w, h, &d, q[0], q[1], angulo);
            prop_assert!((p[0] - esquinas[i][0]).abs() < 1e-9 && (p[1] - esquinas[i][1]).abs() < 1e-9,
                "asa {i}: {p:?} frente a {:?}", esquinas[i]);
        }
    }
}

/// Sin ángulo, orientación ni volteo, el cuadro es el recorte tal cual; volteado a lo ancho, el asa 0 queda a la derecha
/// (la vista está volteada); girada un cuarto de vuelta, el cuadro va en la foto girada.
#[test]
fn g3_el_cuadro_sigue_al_volteo_y_a_la_orientacion() {
    let r = [0.1, 0.2, 0.6, 0.9];
    let c = cuadro(3000, 2000, &ajustes(0, false, false, 0.0, r));
    let cerca = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-12;
    assert!(cerca(c[0], [0.1, 0.2]) && cerca(c[2], [0.6, 0.9]), "{c:?}");
    let c = cuadro(3000, 2000, &ajustes(0, true, false, 0.0, r));
    assert!(cerca(c[0], [0.9, 0.2]) && cerca(c[2], [0.4, 0.9]), "volteada: {c:?}");
    // el rect va en coordenadas de la foto orientada: girada, la vista es la foto orientada y el cuadro el mismo
    let c = cuadro(3000, 2000, &ajustes(5, false, false, 0.0, r));
    assert!(cerca(c[0], [0.1, 0.2]) && cerca(c[2], [0.6, 0.9]), "girada: {c:?}");
    assert_eq!(recorte::tamano_sin_recorte(3000, 2000, &ajustes(5, false, false, 0.0, r)), (2000.0, 3000.0));
}

fn pixeles(s: &Session, doc: &Develop, sin_recorte: bool) -> (u32, u32, Vec<u8>) {
    let no = AtomicBool::new(false);
    let doc = Document::from(doc.clone());
    let r = if sin_recorte {
        s.render_sin_recorte(&doc, 0, &no).unwrap()
    } else {
        s.render(&doc, RenderRequest { max_side: 0, bits: 8, clip_overlay: false }, &no).unwrap()
    };
    let RenderData::U8(v) = r.buffer.data else { panic!("8 bits") };
    (r.buffer.width, r.buffer.height, v)
}

/// La vista sin recorte es la foto entera revelada: igual píxel a píxel a revelar el mismo documento con el recorte
/// quitado (sin corrección de lente ni perspectiva, `apply_crop` no cambia nada más), con la orientación y el volteo;
/// y revelar recortado antes, en la misma sesión, no la cambia (ni al revés).
#[test]
fn g3_la_vista_es_la_foto_entera_sin_recorte() {
    let s = Session::open(&ruta("p3_16.tif")).unwrap();
    let (w, h) = (s.engine().image().width, s.engine().image().height);
    let neutro = Develop::neutral();
    let mut doc = recorte::aplicar(&neutro, w, h, "crop.set", &json!({"rect": [0.25, 0.25, 0.75, 0.75]})).unwrap();
    doc = recorte::aplicar(&doc, w, h, "crop.straighten", &json!({"angle": 7.5})).unwrap();
    doc.develop.light.exposure = 0.4;
    let mut sin = doc.clone();
    sin.develop.crop.geometry = CropGeometry::default();

    let recortada_antes = pixeles(&s, &doc, false);
    let vista = pixeles(&s, &doc, true);
    assert_eq!((vista.0, vista.1), (240, 160), "la vista mide lo que la foto");
    let fresca = Session::open(&ruta("p3_16.tif")).unwrap();
    assert!(vista == pixeles(&fresca, &sin, false), "la vista no es la foto entera revelada");
    assert!(pixeles(&s, &doc, false) == recortada_antes, "revelar la vista cambió el revelado recortado");
    assert!(
        recortada_antes != vista && (recortada_antes.0, recortada_antes.1) != (240, 160),
        "el recorte no se notaba"
    );

    for (orden, tam) in [("photo.rotateRight", (160, 240)), ("photo.flipHorizontal", (240, 160))] {
        let d = recorte::aplicar(&doc, w, h, orden, &json!({})).unwrap();
        let mut d_sin = d.clone();
        d_sin.develop.crop.geometry = CropGeometry::default();
        let v = pixeles(&s, &d, true);
        assert_eq!((v.0, v.1), tam, "{orden}");
        assert!(v == pixeles(&fresca, &d_sin, false), "{orden}: la vista no es la foto entera");
    }
    // el revelado de 0.1 no tiene recorte
    let no = AtomicBool::new(false);
    assert!(s.render_sin_recorte(&Document::V1(cedar_engine::edit::EditDocument::default()), 0, &no).is_err());
}
