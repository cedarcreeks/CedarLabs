//! I13.6, F4: `preparar_gpu` (el `warm_up` de Lightcraft) crea el dispositivo de la GPU en otro hilo y vuelve al momento; la
//! primera vista por la GPU, después, no paga crearlo. En un fichero aparte y con un solo test: el dispositivo es del proceso,
//! y en otro binario de tests ya lo habría creado otro test. Criterio escrito antes (`docs/ROADMAP.md`, F4).

#[path = "comun/prueba.rs"]
#[allow(dead_code)] // de lo común sólo usa una imagen
mod prueba;

use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use cedar_develop::{Develop, Document, Session};
use cedar_engine::pipeline::RenderRequest;

#[test]
fn tras_preparar_la_gpu_la_primera_vista_no_espera_al_dispositivo() {
    if std::env::var_os("CEDAR_SIN_GPU").is_some() {
        eprintln!("saltado a sabiendas: CEDAR_SIN_GPU");
        return;
    }
    assert!(!cedar_develop::gpu_lista(), "el dispositivo ya existía al empezar: el test no mediría nada");
    let t0 = Instant::now();
    cedar_develop::preparar_gpu();
    let vuelta = t0.elapsed();
    assert!(vuelta < Duration::from_millis(50), "preparar_gpu tardó {vuelta:?} en volver: tiene que volver al momento");
    while !cedar_develop::gpu_lista() {
        assert!(t0.elapsed() < Duration::from_secs(10), "el dispositivo no se creó en 10 s tras preparar_gpu");
        std::thread::sleep(Duration::from_millis(2));
    }
    let crear = t0.elapsed();
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    s.set_gpu(true);
    let doc = Document::from(Develop::neutral());
    // El dispositivo es uno por proceso (un `OnceLock` de `lightcraft-gpu`): si ya está antes de la vista, ella no puede crearlo. Hasta
    // el 22-dic lo juzgaba el reloj (vista < crear), dos tiempos casi iguales, 18 y 20 ms, que se cruzaban con el Mac cargado.
    assert!(cedar_develop::gpu_lista(), "la primera vista tendría que crear el dispositivo");
    let t = Instant::now();
    s.render(&doc, RenderRequest { max_side: 0, bits: 8, clip_overlay: false }, &AtomicBool::new(false)).unwrap();
    let vista = t.elapsed();
    let st = s.stats();
    eprintln!("preparar_gpu volvió en {vuelta:?}; dispositivo listo en {crear:?}; primera vista en {vista:?}");
    assert_eq!(st.gpu_renders, 1, "la vista no fue por la GPU: {:?}", st.gpu_fallback);
    // si la vista hubiera creado el dispositivo, tardaría eso más lo suyo (medido, 12 corridas: crearlo 18–39 ms, la
    // primera vista tras preparar 4,0–6,0 ms)
}
