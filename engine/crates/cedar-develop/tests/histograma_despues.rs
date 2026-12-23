//! T043: el histograma de una vista por la GPU se cuenta cuando se pide, no antes de entregarla. En el guion, los pasos sueltos
//! de más de 33 ms eran casi todos la cuenta atascada (26–33 ms en vez de ~1), y la imagen esperaba por algo que no enseña.
//! Tiene que ser el mismo histograma, y no dejar los píxeles guardados después de contarlos.

#[path = "comun/prueba.rs"]
#[allow(dead_code)] // de lo común sólo usa una imagen
mod prueba;

use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Session};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;

fn documento(exposicion: f64) -> Document {
    let mut d = Develop::neutral();
    d.set("light.exposure", exposicion).unwrap();
    Document::from(d)
}

const VISTA: RenderRequest = RenderRequest { max_side: 0, bits: 8, clip_overlay: false };

fn por_gpu() -> Session {
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    s.set_gpu(true);
    s
}

/// Las cuentas de 8 bits de cada canal, contadas aquí de los píxeles que se entregaron.
fn cuentas(px: &RenderData) -> Vec<Vec<u64>> {
    let RenderData::U8(v) = px else { panic!("la vista es de 8 bits") };
    let mut h = vec![vec![0u64; 256]; 3];
    for p in v.as_chunks::<4>().0 {
        for c in 0..3 {
            h[c][p[c] as usize] += 1;
        }
    }
    h
}

#[test]
fn la_vista_por_la_gpu_no_espera_a_su_histograma_y_es_el_de_esos_pixeles() {
    let s = por_gpu();
    let no = AtomicBool::new(false);
    let docs: Vec<Document> = [-0.5, 0.3, 0.9, 1.6].map(documento).into();
    let mut pixeles = Vec::new();
    for d in &docs {
        let r = s.render_view(d, VISTA, &no).unwrap();
        pixeles.push(cuentas(&r.buffer.data));
        assert_eq!(s.stats().last_view_ms.unwrap().histogram, 0.0, "la vista esperó a contar su histograma");
    }
    assert_eq!(s.stats().pending_histograms, 4, "las cuatro últimas, por contar");
    let revelados = s.stats().develop_renders;
    // desordenados: cada uno es el de los píxeles de su vista
    for i in [2, 0, 3, 1] {
        assert_eq!(
            s.histogram(&docs[i]).unwrap().rgb,
            pixeles[i],
            "el histograma de la vista {i} no es el de sus píxeles"
        );
    }
    assert_eq!(s.stats().develop_renders, revelados, "contar el histograma reveló otra vista");
    assert_eq!(s.stats().pending_histograms, 0, "los píxeles siguen guardados después de contarlos");
    // y pedido otra vez, el mismo
    assert_eq!(s.histogram(&docs[1]).unwrap().rgb, pixeles[1]);
}

#[test]
fn entero_es_el_mismo_que_contado_al_revelar() {
    // con la marca se cuenta al revelar, de la vista sin marca: es el histograma de antes, entero (L*, recortes y totales)
    let no = AtomicBool::new(false);
    for e in [-1.0, 0.0, 2.5] {
        let (d, a, b) = (documento(e), por_gpu(), por_gpu());
        a.render_view(&d, VISTA, &no).unwrap();
        b.render_view(&d, RenderRequest { clip_overlay: true, ..VISTA }, &no).unwrap();
        assert!(b.stats().last_view_ms.unwrap().histogram > 0.0, "con la marca se cuenta antes de pintarla");
        assert_eq!(
            serde_json::to_string(&a.histogram(&d).unwrap()).unwrap(),
            serde_json::to_string(&b.histogram(&d).unwrap()).unwrap(),
            "exposición {e}"
        );
    }
}

#[test]
fn nunca_se_guardan_los_pixeles_de_mas_de_cuatro_vistas() {
    let s = por_gpu();
    let no = AtomicBool::new(false);
    for i in 0..9 {
        s.render_view(&documento(i as f64 / 10.0), VISTA, &no).unwrap();
        assert!(s.stats().pending_histograms <= 4, "guarda {}", s.stats().pending_histograms);
    }
}

#[test]
fn sin_la_gpu_se_cuenta_al_revelar() {
    let no = AtomicBool::new(false);
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    s.render_view(&documento(0.4), VISTA, &no).unwrap();
    assert_eq!(s.stats().pending_histograms, 0);
    // ni por `render`, el de quien no va a pedir el histograma
    let g = por_gpu();
    g.render(&documento(0.4), VISTA, &no).unwrap();
    assert_eq!(g.stats().pending_histograms, 0);
}
