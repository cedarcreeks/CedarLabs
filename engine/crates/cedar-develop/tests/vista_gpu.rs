//! La vista por la GPU de Lightcraft (I13.6, F2, DT051): con `set_gpu(true)`, la vista de 8 bits del revelado de 0.2 se
//! revela con `lightcraft_gpu::try_render` (wgpu sobre Metal) y vuelve a la CPU si la GPU no puede; la exportación y lo de
//! 16 bits siguen en la CPU, que es la referencia.
//!
//! El criterio de equivalencia es el del test de Lightcraft que compara las dos (`crates/engine/src/tests/xmp.rs`):
//! diferencia media < 0,5 y máxima ≤ 3 niveles de 8 bits por canal, escrito antes de medir. Y cada vista que se compara
//! tiene que haberla hecho la GPU de verdad (su contador en `stats`): si no, la comparación sería la CPU consigo misma.

#[path = "comun/prueba.rs"]
#[allow(dead_code)] // de lo común sólo usa una imagen
mod prueba;

use std::sync::atomic::AtomicBool;

use cedar_develop::inspector::{self, Escala};
use cedar_develop::{Develop, Document, Material, Session};
use cedar_engine::codec::ExportFormat;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;

fn vista(s: &Session, d: &Develop, marca: bool) -> (Vec<u8>, usize) {
    let r = s
        .render(
            &Document::from(d.clone()),
            RenderRequest { max_side: 0, bits: 8, clip_overlay: marca },
            &AtomicBool::new(false),
        )
        .unwrap();
    let canales = r.buffer.channels as usize;
    let RenderData::U8(v) = r.buffer.data else { panic!("la vista no es de 8 bits") };
    (v, canales)
}

/// Media y máximo de la diferencia por canal de color (sin el alfa).
fn diferencia(a: &(Vec<u8>, usize), b: &(Vec<u8>, usize)) -> (f64, u8) {
    assert_eq!((a.0.len(), a.1), (b.0.len(), b.1), "tamaños distintos");
    let (mut suma, mut n, mut max) = (0u64, 0u64, 0u8);
    for (i, (p, q)) in a.0.iter().zip(&b.0).enumerate() {
        if a.1 == 4 && i % 4 == 3 {
            continue;
        }
        let d = p.abs_diff(*q);
        suma += u64::from(d);
        max = max.max(d);
        n += 1;
    }
    (suma as f64 / n.max(1) as f64, max)
}

/// Una sesión con la GPU encendida que ya ha revelado una vista por ella. Sin GPU, el test falla: en una máquina que no la
/// tenga se salta a sabiendas con `CEDAR_SIN_GPU=1`, y lo dice.
fn con_gpu() -> Option<Session> {
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    s.set_gpu(true);
    vista(&s, &Develop::neutral(), false);
    let st = s.stats();
    if st.gpu_renders == 1 {
        return Some(s);
    }
    let motivo = st.gpu_fallback.unwrap_or_else(|| "sin motivo".into());
    if std::env::var("CEDAR_SIN_GPU").as_deref() == Ok("1") {
        eprintln!("SALTADO a sabiendas (CEDAR_SIN_GPU=1): la vista no fue por la GPU: {motivo}");
        return None;
    }
    panic!("la vista no fue por la GPU: {motivo}. En una máquina sin GPU, CEDAR_SIN_GPU=1 lo salta a sabiendas");
}

/// Cada control del inspector de una foto digital, a medio camino de su extremo (como el guion de A8), con la GPU y sin
/// ella: equivalentes, y cada vista hecha por la GPU.
#[test]
fn f2_la_vista_por_la_gpu_es_la_de_la_cpu_en_cada_control() {
    let Some(g) = con_gpu() else { return };
    let c = Session::from_bytes(&prueba::tiff()).unwrap();
    let mut fuera = Vec::new();
    let mut medidos = 0;
    for (_, fichas) in inspector::secciones(Material::Digital) {
        for f in fichas {
            let spec = lightcraft_develop::controls::find(f.id).expect("cada ficha es un control");
            let (min, max, def) = match f.escala {
                Escala::Directa => (spec.min, spec.max, spec.default),
                Escala::TemperaturaRelativa | Escala::MatizRelativo => (-100.0, 100.0, 0.0),
            };
            let hasta = if max != def { max } else { min };
            let mut d = Develop::neutral();
            d.set(f.id, inspector::del_documento(f.id, def + (hasta - def) * 0.5)).unwrap();
            let antes = g.stats().gpu_renders;
            let (a, b) = (vista(&g, &d, false), vista(&c, &d, false));
            let st = g.stats();
            assert_eq!(st.gpu_renders, antes + 1, "{}: la vista no fue por la GPU ({:?})", f.id, st.gpu_fallback);
            let (media, m) = diferencia(&a, &b);
            if !(media < 0.5 && m <= 3) {
                fuera.push(format!("{} media {media:.3} máx {m}", f.id));
            }
            medidos += 1;
        }
    }
    assert!(medidos >= 100, "sólo {medidos} controles");
    assert_eq!(c.stats().gpu_renders, 0, "la sesión sin GPU la usó");
    assert!(fuera.is_empty(), "fuera del criterio de Lightcraft: {fuera:?}");
}

/// La marca de lo no capturado y la vista de la herramienta de recorte salen también por la GPU, equivalentes.
#[test]
fn f2_la_marca_y_la_vista_sin_recorte_tambien() {
    let Some(g) = con_gpu() else { return };
    let c = Session::from_bytes(&prueba::tiff()).unwrap();
    let mut d = Develop::neutral();
    d.set("light.exposure", 1.5).unwrap();
    d.set("crop.angle", 4.0).unwrap();
    let antes = g.stats().gpu_renders;
    let (media, m) = diferencia(&vista(&g, &d, true), &vista(&c, &d, true));
    assert!(media < 0.5 && m <= 3, "marca: media {media:.3} máx {m}");
    let doc = Document::from(d);
    let no = AtomicBool::new(false);
    let sin = |s: &Session| {
        let r = s.render_sin_recorte(&doc, 0, &no).unwrap();
        let canales = r.buffer.channels as usize;
        let RenderData::U8(v) = r.buffer.data else { panic!("8 bits") };
        (v, canales)
    };
    let (media, m) = diferencia(&sin(&g), &sin(&c));
    assert!(media < 0.5 && m <= 3, "sin recorte: media {media:.3} máx {m}");
    // la vista con marca, y la de la herramienta de recorte; el mapa de captura de la marca se hace sobre la misma vista
    assert!(g.stats().gpu_renders >= antes + 2, "no fueron por la GPU: {:?}", g.stats().gpu_fallback);
}

/// La exportación sigue en la CPU: con la GPU encendida sale igual al bit que sin ella, y la GPU no revela nada.
#[test]
fn f2_la_exportacion_sigue_en_la_cpu() {
    let Some(g) = con_gpu() else { return };
    let c = Session::from_bytes(&prueba::tiff()).unwrap();
    let mut d = Develop::neutral();
    d.set("light.exposure", 0.7).unwrap();
    d.set("grain.amount", 30.0).unwrap();
    let doc = Document::from(d);
    let no = AtomicBool::new(false);
    let dir = std::env::temp_dir().join(format!("cedar-f2-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (formato, ext) in [(ExportFormat::Jpeg { quality: 90 }, "jpg"), (ExportFormat::Tiff16, "tif")] {
        let antes = g.stats().gpu_renders;
        let (pg, pc) = (dir.join(format!("g.{ext}")), dir.join(format!("c.{ext}")));
        g.export(&doc, &pg, formato, &no).unwrap();
        c.export(&doc, &pc, formato, &no).unwrap();
        assert_eq!(g.stats().gpu_renders, antes, "la exportación {ext} fue por la GPU");
        assert_eq!(std::fs::read(&pg).unwrap(), std::fs::read(&pc).unwrap(), "la exportación {ext} cambió con la GPU");
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// Sin encenderla, una sesión no usa la GPU (los tests del motor siguen en la CPU, la referencia).
#[test]
fn f2_sin_encenderla_no_se_usa() {
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let mut d = Develop::neutral();
    d.set("light.exposure", 0.5).unwrap();
    vista(&s, &d, false);
    vista(&s, &d, true);
    assert_eq!(s.stats().gpu_renders, 0);
}
