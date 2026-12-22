//! I13.6, F4: el cierre de la GPU al salir (`cerrar_gpu`, el `shutdown` de la app de Lightcraft, su #620). Tras cerrar, nada
//! va a la GPU (la vista sale por la CPU, igual, y la sesión dice por qué), y una vista que cruza el cierre sale bien.
//! En un fichero aparte: el cierre es del proceso y no tiene vuelta atrás.

#[path = "comun/prueba.rs"]
#[allow(dead_code)] // de lo común sólo usa una imagen
mod prueba;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use cedar_develop::{Develop, Document, Session};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;

fn pixeles(r: &cedar_develop::Rendered) -> Vec<u8> {
    match &r.buffer.data {
        RenderData::U8(v) => v.clone(),
        RenderData::U16(_) => panic!("se pidió una vista de 8 bits"),
    }
}

#[test]
fn tras_cerrar_la_gpu_la_vista_va_por_la_cpu_y_la_que_cruza_el_cierre_sale_bien() {
    if std::env::var_os("CEDAR_SIN_GPU").is_some() {
        eprintln!("saltado a sabiendas: CEDAR_SIN_GPU");
        return;
    }
    let s = Arc::new(Session::from_bytes(&prueba::tiff()).unwrap());
    s.set_gpu(true);
    let mut d = Develop::neutral();
    d.set("light.exposure", 0.7).unwrap();
    let doc = Document::from(d);
    let req = RenderRequest { max_side: 0, bits: 8, clip_overlay: false };
    let antes = s.render(&doc, req, &AtomicBool::new(false)).unwrap();
    assert_eq!(s.stats().gpu_renders, 1, "la vista de antes no fue por la GPU: {:?}", s.stats().gpu_fallback);

    // una vista en otro hilo, y el cierre mientras tanto: sale bien, y el cierre no vence
    let (s2, doc2) = (s.clone(), doc.clone());
    let hilo = std::thread::spawn(move || s2.render(&doc2, req, &AtomicBool::new(false)).map(|r| pixeles(&r)));
    std::thread::sleep(Duration::from_millis(2));
    assert!(cedar_develop::cerrar_gpu(Duration::from_secs(10)), "el cierre venció con trabajo dentro del driver");
    let en_curso = hilo.join().expect("la vista del otro hilo").expect("la vista del otro hilo falló");
    assert_eq!(en_curso, pixeles(&antes), "la vista que cruzó el cierre no es la misma");

    // después, por la CPU, y la sesión lo dice
    let n = s.stats().gpu_renders;
    let despues = s.render(&doc, req, &AtomicBool::new(false)).unwrap();
    let st = s.stats();
    assert_eq!(st.gpu_renders, n, "después del cierre, la vista fue por la GPU");
    assert!(st.gpu_fallback.is_some(), "después del cierre la vista fue por la CPU sin decir por qué");
    let (a, b) = (pixeles(&antes), pixeles(&despues));
    let max = a.iter().zip(&b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0);
    assert!(max <= 3, "la vista por la CPU tras el cierre se aparta {max} niveles de la de la GPU");
}
