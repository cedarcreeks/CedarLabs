//! I13.6, T036: la sesión dice cuánto tardó cada etapa de la última vista del proceso 2 (`Stats.last_view_ms`), para que el
//! guion sepa de dónde sale un paso lento: el revelado, el paso al búfer de la vista, el histograma o la marca.

#[path = "comun/prueba.rs"]
#[allow(dead_code)] // de lo común sólo usa una imagen
mod prueba;

use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Session};
use cedar_engine::pipeline::RenderRequest;

#[test]
fn la_ultima_vista_deja_sus_etapas_y_suman_el_total() {
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    assert!(s.stats().last_view_ms.is_none(), "sin vistas no hay etapas");
    let no = AtomicBool::new(false);
    let doc = Document::from(Develop::neutral());
    for marca in [false, true] {
        let req = RenderRequest { max_side: 0, bits: 8, clip_overlay: marca };
        s.render(&doc, req, &no).unwrap();
        let t = s.stats().last_view_ms.expect("la vista no dejó sus etapas");
        for (nombre, v) in
            [("render", t.render), ("convert", t.convert), ("histogram", t.histogram), ("overlay", t.overlay)]
        {
            assert!(v.is_finite() && v >= 0.0, "{nombre} = {v}");
        }
        assert!(t.render > 0.0 && t.histogram > 0.0, "el revelado y el histograma no se midieron: {t:?}");
        let suma = t.render + t.convert + t.histogram + t.overlay;
        assert!(suma <= t.total + 1e-9, "las etapas ({suma}) pasan del total ({})", t.total);
    }
    // una de 16 bits también deja las suyas: el revelado no acaba en «la marca» (lo que sobra del total)
    let req = RenderRequest { max_side: 0, bits: 16, clip_overlay: false };
    s.render(&doc, req, &no).unwrap();
    let t = s.stats().last_view_ms.unwrap();
    assert!(t.render > 0.0, "una vista de 16 bits no midió su revelado: {t:?}");
    assert!(t.overlay < t.render, "sin marca, lo que sobra ({}) pasa del revelado ({}): {t:?}", t.overlay, t.render);
}
