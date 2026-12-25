//! T094: las fotos nuevas nacen con el proceso 28 de Lightcraft y las guardadas con el 19 siguen en el 19. Que una foto de antes salga
//! idéntica lo juzga `proceso_de_antes.rs`, contra las referencias del motor anterior.
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cedar_develop::copiar::{GRUPOS, paste, paste_at};
use cedar_develop::{DEFAULT_BORDER, Develop, Document, Material, PROCESO, Session, lightroom};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use lightcraft_develop::{Process, ProcessVersion};

const DE_ANTES: ProcessVersion = Process::V19.version();

fn foto(f: &str) -> Session {
    Session::open(&PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures")).join(f)).unwrap()
}

fn de_antes(mut d: Develop) -> Develop {
    d.develop.process = DE_ANTES;
    d
}

fn revelar(s: &Session, d: &Develop) -> Vec<u16> {
    let req = RenderRequest { max_side: 0, bits: 16, clip_overlay: false };
    let r = s.render(&Document::from(d.clone()), req, &AtomicBool::new(false)).unwrap().buffer;
    let RenderData::U16(v) = r.data else { panic!("16 bits") };
    v
}

fn con(d: &Develop, ajustes: &[(&str, f64)]) -> Develop {
    let mut d = d.clone();
    for (id, v) in ajustes {
        d.set(id, *v).unwrap();
    }
    d
}

/// Restablecer pasa al proceso nuevo, y una foto importada y sin tocar está en el que esté: sólo vale si sale igual con los dos.
#[test]
fn n1_una_foto_sin_tocar_sale_igual_con_los_dos_procesos() {
    for (f, m) in [
        ("srgb_q90.jpg", Material::Digital),
        ("p3_16.tif", Material::Digital),
        ("p3_16.tif", Material::PositiveColour),
        ("negativo_color_16.tif", Material::NegativeColour),
        ("negativo_bn_16.tif", Material::NegativeBw),
    ] {
        let s = foto(f);
        let d = Develop::neutral().with_material(m).unwrap();
        let nueva = match m {
            Material::Digital | Material::PositiveColour => d, // la de prueba no tiene una montura que medir
            _ => s.measure_negative(&d, DEFAULT_BORDER).unwrap(),
        };
        assert_eq!(nueva.develop.process, PROCESO);
        assert!(revelar(&s, &nueva) == revelar(&s, &de_antes(nueva.clone())), "{f} como {m:?}");
    }
}

/// Con la exposición subida, lo que se quema de más baja a la mitad o menos en un JPEG y en un TIFF; en uno de antes, sigue.
#[test]
fn n3_subir_la_exposicion_quema_menos() {
    let quemados = |v: &[u16]| v.chunks(4).filter(|p| p[..3].iter().any(|&c| c >= 65_000)).count();
    for f in ["srgb_q90.jpg", "p3_16.tif"] {
        let s = foto(f);
        let ya = quemados(&revelar(&s, &Develop::neutral()));
        for ev in [1.0, 2.0] {
            let d = con(&Develop::neutral(), &[("light.exposure", ev)]);
            let (nuevo, antes) = (quemados(&revelar(&s, &d)) - ya, quemados(&revelar(&s, &de_antes(d))) - ya);
            assert!(antes > 1000 && 2 * nuevo <= antes, "{f} a {ev:+}: de {antes} a {nuevo}");
        }
    }
}

/// El número que queda escrito en cada foto nueva: cambiarlo es otra decisión, no una subida de versión.
#[test]
fn n5_una_foto_nueva_nace_con_el_28() {
    let d: serde_json::Value = serde_json::from_str(&Document::from(Develop::neutral()).to_json()).unwrap();
    assert_eq!(d["develop"]["process"], 28);
}

/// Nada de lo que se le hace a una foto le cambia el proceso, salvo restablecerla y actualizarla.
#[test]
fn n5_el_proceso_es_de_la_foto() {
    let otra =
        con(&Develop::neutral(), &[("light.exposure", 0.7), ("mixer.blue.sat", -30.0), ("grading.shadows.sat", 20.0)]);
    let todos = GRUPOS.map(|g| g.group);
    for proceso in [DE_ANTES, PROCESO] {
        let mut d = con(&Develop::neutral(), &[("light.contrast", 12.0)]);
        d.develop.process = proceso;
        let mut de_otro = otra.clone();
        de_otro.develop.process = if proceso == PROCESO { DE_ANTES } else { PROCESO };
        let pasos = [
            ("mover un control", con(&d, &[("mixer.red.hue", 20.0)])),
            ("un perfil", d.with_profile("lc.vivid").unwrap()),
            ("blanco y negro", d.with_bw(true).unwrap()),
            ("un preset de Lightcraft", d.with_preset("lc.warm-glow", 100.0).unwrap()),
            ("un preset de CedarLabs", d.with_preset("cl.wes-anderson", 60.0).unwrap()),
            (
                "unos ajustes importados",
                d.with_settings(&serde_json::json!({"light": {"exposure": 0.5}}), 100.0).unwrap(),
            ),
            ("pegar de una del otro proceso", paste(&d, &de_otro, &todos).unwrap().develop),
            ("una receta a medias", paste_at(&d, &de_otro, &todos, 40.0).unwrap().develop),
        ];
        for (que, r) in pasos {
            assert_eq!(r.develop.process, proceso, "{que}");
            assert_eq!(Develop::from_json(&Document::from(r.clone()).to_json()).unwrap(), r, "{que}: guardar y abrir");
        }
        assert_eq!(d.with_neutral_develop().develop.process, PROCESO, "restablecer es empezar de nuevo");
    }
}

/// «Actualizar» cambia el proceso y nada más; una vez hecho, no hace nada.
#[test]
fn n5_actualizar_cambia_solo_el_proceso() {
    let d = de_antes(con(&Develop::neutral(), &[("light.exposure", 0.7), ("mixer.blue.sat", -30.0)]));
    assert!(d.has_old_process());
    let r = d.with_current_process();
    assert!(!r.has_old_process() && r.develop.process == PROCESO);
    assert_eq!(de_antes(r.clone()), d);
    assert_eq!(r.with_current_process(), r);
}

/// Una foto de antes sin tocar sigue contando como sin tocar, y su proceso no sale como un ajuste al exportarla a Lightroom.
#[test]
fn n5_el_proceso_no_es_un_ajuste() {
    for d in [Develop::neutral(), de_antes(Develop::neutral())] {
        assert!(d.is_neutral_develop() && d.sin_aspecto());
        assert_eq!(lightroom::cambios(&d), serde_json::json!({}));
        let luz = con(&d, &[("light.exposure", 0.5)]);
        assert!(!luz.is_neutral_develop());
        assert_eq!(lightroom::cambios(&luz), serde_json::json!({"light": {"exposure": 0.5}}));
    }
}

/// Los tres presets de CedarLabs que mueven el mezclador o la gradación ponen en una foto de antes lo que ponían antes, y en una nueva,
/// lo ajustado para que se vea igual.
#[test]
fn n2_cada_foto_recibe_el_preset_de_su_proceso() {
    for (id, control, antes, ahora) in [
        ("cl.noritsu", "mixer.yellow.hue", 32.0, 14.0),
        ("cl.wes-anderson", "mixer.blue.lum", 29.0, -3.0),
        ("cl.eggers-color", "mixer.yellow.lum", -68.0, -44.0),
    ] {
        let v = |d: Develop| d.with_preset(id, 100.0).unwrap().get(control).unwrap();
        assert_eq!((v(de_antes(Develop::neutral())), v(Develop::neutral())), (antes, ahora), "{id}");
    }
}
