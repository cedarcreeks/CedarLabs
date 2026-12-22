//! I13.6, T036: el histograma de una vista que ya pasó no se vuelve a revelar. La app pide el histograma de cada vista al
//! llegar; si mientras tanto llegó la del paso siguiente, la sesión sólo guardaba el de la última, revelaba otra vista de
//! 16 bits por la CPU para contarlo, y esa vista competía con la siguiente por la GPU (en el guion, los pasos de 70–80 ms del
//! grano, cada uno con otro revelado a la vez).

#[path = "comun/prueba.rs"]
#[allow(dead_code)] // de lo común sólo usa una imagen
mod prueba;

use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Session};
use cedar_engine::pipeline::RenderRequest;

fn documento(exposicion: f64) -> Document {
    let mut d = Develop::neutral();
    d.set("light.exposure", exposicion).unwrap();
    Document::from(d)
}

#[test]
fn el_histograma_de_una_vista_reciente_sale_sin_revelar_otra() {
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let no = AtomicBool::new(false);
    let req = RenderRequest { max_side: 0, bits: 8, clip_overlay: false };
    let docs: Vec<Document> = [0.3, 0.6, 0.9, 1.2].map(documento).into();
    // cuatro vistas seguidas, como cuatro pasos de un arrastre; y el histograma de cada una, cuando ya llegaron las demás
    let mut esperados = Vec::new();
    for d in &docs {
        s.render(d, req, &no).unwrap();
        esperados.push(s.histogram(d).unwrap());
    }
    let antes = s.stats().develop_renders;
    for (i, d) in docs.iter().enumerate() {
        let h = s.histogram(d).unwrap();
        assert_eq!(h.luma, esperados[i].luma, "el histograma de la vista {i} no es el suyo");
        assert_eq!(h.rgb, esperados[i].rgb, "el histograma de la vista {i} no es el suyo");
    }
    assert_eq!(s.stats().develop_renders, antes, "pedir el histograma de una de las cuatro últimas vistas reveló otra");
    // uno sin vista sí se revela (por la CPU, a HISTOGRAM_SIDE), y es el de ese documento
    let otro = documento(-1.0);
    let h = s.histogram(&otro).unwrap();
    assert_eq!(s.stats().develop_renders, antes + 1, "el histograma de un documento sin vista no se reveló");
    assert_ne!(h.luma, esperados[0].luma, "el histograma de un documento sin vista salió de otra vista");
}
