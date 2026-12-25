//! T083: apagar, encender y restablecer una sección del inspector. Criterio escrito antes del código (`docs/PENDIENTES.md`).

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use cedar_develop::apagadas::{self, APAGABLES};
use cedar_develop::color_punto::{self, Etapa};
use cedar_develop::copiar::{self, GRUPOS};
use cedar_develop::{
    Develop, Document, Material, Session, automatico, curva, inspector, lightroom, lineas, manos, mascaras, recorte,
};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use lightcraft_develop::controls::{self, CONTROLS};
use lightcraft_develop::{DevelopSettings, Section, SettingsGroup};
use proptest::prelude::*;
use serde_json::{Value, json};

#[path = "comun/prueba.rs"]
#[allow(dead_code)]
mod prueba;

const MATERIALES: [Material; 4] =
    [Material::Digital, Material::NegativeColour, Material::NegativeBw, Material::PositiveColour];
const LADO: (u32, u32) = (prueba::ANCHO as u32, prueba::ALTO as u32);

fn sesion() -> Session {
    Session::from_bytes(&prueba::tiff()).unwrap()
}

/// Un documento con algo en todas las secciones: cada control, a `t` de su rango desde el valor por defecto.
fn lleno(m: Material, t: f64) -> Develop {
    let mut d = Develop::neutral().with_material(m).unwrap();
    for c in CONTROLS.iter().filter(|c| inspector::oculto(c.id, m).is_none() && !c.id.starts_with("negative.")) {
        let hacia = if t < 0.0 { c.min } else { c.max };
        d.set(c.id, c.default + t.abs() * (hacia - c.default)).unwrap();
    }
    // sin quemarla ni ennegrecerla del todo: ahí no se vería ninguna otra
    for id in ["light.exposure", "light.contrast", "effects.dehaze", "geometry.vertical", "geometry.horizontal"] {
        d.set(id, d.get(id).unwrap() * 0.2).unwrap();
    }
    if m != Material::NegativeBw {
        let p = json!({"lum": 0.6, "chroma": 0.15, "hue": 30.0});
        d = color_punto::aplicar(&d, "pointColor.pick", &p).unwrap();
        d.set("pointColor.0.hueShift", 60.0 * t).unwrap();
    }
    curva::aplicar(&d, "develop.curve", &json!({"points": [[0.0, 0.05], [0.5, 0.5 + 0.2 * t], [1.0, 1.0]]})).unwrap()
}

fn orden(d: &Develop, orden: &str, s: &str) -> Develop {
    apagadas::aplicar(d, LADO.0, LADO.1, orden, s).unwrap()
}

/// Las secciones que se apagan con ese material.
fn de(m: Material) -> Vec<&'static str> {
    inspector::secciones(m).iter().map(|(s, _)| s.id).filter(|id| APAGABLES.iter().any(|(a, _)| a == id)).collect()
}

fn foto(s: &Session, d: &Develop) -> RenderData {
    let req = RenderRequest { max_side: 192, bits: 16, clip_overlay: false };
    s.render(&Document::from(d.clone()), req, &AtomicBool::new(false)).unwrap().buffer.data
}

/// Los valores de todos los controles.
fn controles(d: &DevelopSettings) -> BTreeMap<&'static str, f64> {
    CONTROLS.iter().map(|c| (c.id, controls::get(d, c.id).unwrap())).collect()
}

/// Cada sección se apaga con lo suyo y nada más: todos sus controles, y ninguno de otra.
#[test]
fn cada_seccion_tiene_sus_controles() {
    for m in MATERIALES {
        let d = lleno(m, 0.4);
        let antes = controles(&d.develop);
        for (s, fichas) in inspector::secciones(m) {
            if !APAGABLES.iter().any(|(id, _)| *id == s.id) {
                assert!(matches!(s.id, "negativo" | "copia" | "perfil"), "«{}» no se apaga", s.id);
                assert!(apagadas::aplicar(&d, LADO.0, LADO.1, "section.off", s.id).is_err());
                continue;
            }
            assert!(d.seccion_tocada(s.id), "«{}» no tiene nada: la prueba no dice nada de ella", s.id);
            let v = controles(&orden(&d, "section.off", s.id).visible().develop);
            for f in &fichas {
                assert_eq!(v[f.id], controls::find(f.id).unwrap().default, "{} sigue con «{}» apagada", f.id, s.id);
            }
            for (id, x) in &v {
                let suyo = inspector::SECCIONES.iter().any(|q| q.id == s.id && q.fichas.iter().any(|f| f.id == *id));
                assert!(suyo || *x == antes[id], "«{}» se lleva {id}", s.id);
            }
        }
    }
}

/// (S1) Apagada es como puesta a cero, y encendida, como antes. En la vista, lo exportado, el histograma y la marca de recorte.
#[test]
fn s1_apagada_es_a_cero_y_encendida_como_antes() {
    let s = sesion();
    for m in MATERIALES {
        for t in [0.35, -0.3] {
            let d = lleno(m, t);
            let antes = foto(&s, &d);
            for id in de(m) {
                let (off, cero) = (orden(&d, "section.off", id), orden(&d, "section.reset", id));
                assert!(off.sections_off.contains(id) && cero.sections_off.is_empty());
                assert_eq!(off.develop, d.develop, "{m:?}, {id}: apagar cambia los valores guardados");
                let (a, b) = (foto(&s, &off), foto(&s, &cero));
                assert!(a == b, "{m:?}, {id}: apagada no es como a cero");
                // hacia abajo, el ruido y el grano ya están a cero
                if t > 0.0 && id != "bn" {
                    assert!(a != antes, "{m:?}, {id}: apagarla no cambia la foto, y la prueba no dice nada");
                }
                let (off_doc, cero_doc) = (Document::from(off.clone()), Document::from(cero.clone()));
                assert_eq!(
                    s.histogram(&off_doc).unwrap(),
                    s.histogram(&cero_doc).unwrap(),
                    "{m:?}, {id}: el histograma"
                );
                let marca = |d| s.capture_map(d, 192).unwrap();
                let (a, b) = (marca(&off_doc), marca(&cero_doc));
                assert!(a.codes == b.codes, "{m:?}, {id}: lo que se marca como no capturado");
                assert_eq!(orden(&off, "section.reset", id), cero, "{m:?}, {id}: restablecerla apagada");
                let on = orden(&off, "section.on", id);
                assert_eq!(on.to_json(), d.to_json(), "{m:?}, {id}: encenderla no devuelve el documento");
            }
        }
    }
}

/// (S1) En blanco y negro la mezcla sí actúa: apagada, tampoco cuenta.
#[test]
fn s1_la_mezcla_del_blanco_y_negro() {
    let s = sesion();
    let d = lleno(Material::Digital, 0.35).with_bw(true).unwrap();
    let (off, cero) = (orden(&d, "section.off", "bn"), orden(&d, "section.reset", "bn"));
    assert!(foto(&s, &off) == foto(&s, &cero) && foto(&s, &off) != foto(&s, &d));
    assert!(off.bw_mix_neutral() && !d.bw_mix_neutral());
}

/// (S2) Donde el bloque de Lightcraft y nuestras secciones cubren lo mismo, la foto es la suya y se restablece lo mismo.
#[test]
fn s2_como_lightcraft_donde_se_puede() {
    let s = sesion();
    let casos: [(&str, &[Section], &[&str]); 5] = [
        ("light", &[Section::Light, Section::Curve], &["luz", "curva"]),
        (
            "color",
            &[Section::Color, Section::Mixer, Section::BwMix, Section::Grading, Section::PointColor],
            &["color", "mezcla", "puntos", "bn", "gradacion"],
        ),
        ("detail", &[Section::Detail], &["detalle"]),
        ("optics", &[Section::Optics], &["optica"]),
        ("geometry", &[Section::Geometry], &["geometria"]),
    ];
    let d = lleno(Material::Digital, 0.35);
    for (bloque, suyas, nuestras) in casos {
        let apagado = nuestras.iter().fold(d.clone(), |d, id| orden(&d, "section.off", id));
        let mut lc = d.effective();
        lc.set_section_enabled(bloque, false);
        let req = lightcraft_pipeline::RenderRequest::fit(192, 192);
        let revelar = |s_: &DevelopSettings| {
            lightcraft_pipeline::render(&s.working_for(&d), &Default::default(), s_, &req).image.data
        };
        assert!(revelar(&apagado.effective()) == revelar(&lc), "{bloque}: no es la foto de Lightcraft");
        assert!(revelar(&lc) != revelar(&d.effective()), "{bloque}: apagarlo no cambia la foto");

        let nuestro = nuestras.iter().fold(d.clone(), |d, id| orden(&d, "section.reset", id));
        let mut suyo = d.develop.clone();
        suyas.iter().for_each(|x| suyo.reset_section(*x));
        assert_eq!(controles(&nuestro.develop), controles(&suyo), "{bloque}: los deslizadores restablecidos");
    }
}

fn apagadas_de(d: &Develop) -> Vec<&str> {
    d.sections_off.iter().map(String::as_str).collect()
}

/// (S3) Cualquier control de una sección apagada la enciende, con lo que tuviera, y deja las demás como estaban.
#[test]
fn s3_mover_un_control_enciende_su_seccion() {
    for m in MATERIALES {
        let d = lleno(m, 0.35);
        let todas = de(m).iter().fold(d.clone(), |d, id| orden(&d, "section.off", id));
        assert_eq!(todas.sections_off.len(), de(m).len());
        for (s, fichas) in inspector::secciones(m) {
            for f in fichas.iter().filter(|_| todas.sections_off.contains(s.id)) {
                let c = controls::find(f.id).unwrap();
                let v = if todas.get(f.id).unwrap() == c.min { c.max } else { c.min };
                let mut out = todas.clone();
                out.set(f.id, v).unwrap();
                let mut espero = d.clone();
                espero.set(f.id, v).unwrap();
                assert_eq!(out.develop, espero.develop, "{}: cambia algo más", f.id);
                let quedan: Vec<_> = apagadas_de(&todas).into_iter().filter(|x| *x != s.id).collect();
                assert_eq!(apagadas_de(&out), quedan, "{}", f.id);
                // y por la frontera del recorte, los que deforman la foto
                if matches!(s.id, "geometria" | "optica") {
                    let p = json!({"control": f.id, "value": v});
                    let r = recorte::aplicar(&todas, LADO.0, LADO.1, "develop.set", &p).unwrap();
                    assert_eq!(apagadas_de(&r), quedan, "{} por el recorte", f.id);
                    assert_eq!(controles(&r.develop), controles(&espero.develop), "{} por el recorte", f.id);
                }
            }
        }
    }
}

/// (S3) Las demás herramientas de una sección, también; y las que no son suyas la dejan apagada.
#[test]
fn s3_las_herramientas_encienden_la_suya() {
    let s = sesion();
    let d = lleno(Material::Digital, 0.35);
    let todas = de(Material::Digital).iter().fold(d.clone(), |d, id| orden(&d, "section.off", id));
    let quedan = |d: &Develop| {
        let v: Vec<_> = todas.sections_off.difference(&d.sections_off).cloned().collect();
        assert!(d.sections_off.is_subset(&todas.sections_off));
        v
    };
    let color = s.color_at(&todas, 0.3, 0.3, Etapa::Punto).unwrap().json();
    let mut mover = color.clone();
    (mover["target"], mover["delta"]) = (json!("sat"), json!(7.0));
    let bn = d.with_bw(true).unwrap();
    let bn = de(Material::Digital).iter().fold(bn, |d, id| orden(&d, "section.off", id));
    let mut gris = s.color_at(&bn, 0.3, 0.3, Etapa::Mezclador).unwrap().json();
    (gris["target"], gris["delta"]) = (json!("lum"), json!(7.0));
    let encendidas = |x: cedar_engine::Result<Develop>| quedan(&x.unwrap());
    let curva_ = |o: &str, p: Value| encendidas(curva::aplicar(&todas, o, &p));
    assert_eq!(curva_("develop.curve", json!({"points": [[0.0, 0.0], [0.4, 0.7], [1.0, 1.0]]})), ["curva"]);
    assert_eq!(curva_("curve.reset", json!({})), ["curva"]);
    assert_eq!(encendidas(color_punto::aplicar(&todas, "pointColor.pick", &color)), ["puntos"]);
    assert_eq!(encendidas(color_punto::aplicar(&todas, "pointColor.delete", &json!({"index": 0}))), ["puntos"]);
    assert_eq!(encendidas(color_punto::aplicar(&todas, "develop.targeted", &mover)), ["mezcla"]);
    assert_eq!(encendidas(color_punto::aplicar(&bn, "develop.targeted", &gris)), ["bn"]);
    assert_eq!(encendidas(s.pick_balance(&todas, 0.3, 0.3).map(|b| b.documento)), ["color"]);
    assert_eq!(encendidas(automatico::balance_original(&todas)), ["color"]);
    assert_eq!(encendidas(s.auto_balance(&todas)), ["color"]);
    assert_eq!(encendidas(s.auto_bw_mix(&todas)), ["bn"]);
    let vertical = json!({"mode": "vertical"});
    assert_eq!(encendidas(s.perspectiva(&todas, &vertical).map(|c| c.doc)), ["geometria"]);
    let restringir = json!({"settings": {"geometry": {"constrain_crop": true}}});
    assert_eq!(encendidas(recorte::aplicar(&todas, LADO.0, LADO.1, "develop.merge", &restringir)), ["geometria"]);
    // de la foto entera, no de una sección
    for (o, p) in
        [("crop.aspect", json!({"aspect": "1x1"})), ("photo.rotateLeft", json!({})), ("crop.reset", json!({}))]
    {
        let r = recorte::aplicar(&todas, LADO.0, LADO.1, o, &p).unwrap();
        assert_eq!(quedan(&r), [""; 0], "{o}");
        // girarla gira también la geometría, que al encenderse tiene que corregir lo mismo
        let como = recorte::aplicar(&d, LADO.0, LADO.1, o, &p).unwrap();
        let (tiene, espero) =
            if o.starts_with("photo") { (&r.develop, &como.develop) } else { (&r.develop, &d.develop) };
        assert_eq!(controles(tiene), controles(espero), "{o} cambia lo de una sección apagada");
        assert_eq!(tiene.geometry, espero.geometry, "{o}");
    }
    assert_eq!(quedan(&todas.with_bw(true).unwrap()), [""; 0]);
    assert_eq!(todas.with_neutral_develop(), Develop::neutral(), "restablecer la foto también enciende");
}

/// (S3) Un preset se pone sobre lo que se ve: sale lo mismo que con las secciones apagadas a cero, y lo que no toca sigue apagado.
#[test]
fn s3_un_preset_va_sobre_lo_que_se_ve() {
    let d = lleno(Material::Digital, 0.35);
    let todas = de(Material::Digital).iter().fold(d.clone(), |d, id| orden(&d, "section.off", id));
    let presets: Value = serde_json::from_str(&cedar_develop::presets::presets_json()).unwrap();
    let ids: Vec<&str> = presets["presets"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert!(ids.len() > 20);
    let mut alguna = 0;
    for id in ids {
        let (a, b) = (todas.with_preset(id, 100.0).unwrap(), todas.visible().with_preset(id, 100.0).unwrap());
        assert_eq!(*a.visible(), b, "{id}");
        alguna += a.sections_off.len();
        for s in &a.sections_off {
            assert!(a.seccion_tocada(s), "{id}: «{s}» sigue apagada y ha perdido lo suyo");
        }
    }
    assert!(alguna > 100, "los presets encienden casi todo ({alguna}): la prueba no dice nada");
}

/// (S3) «Auto» parte de lo que se ve, y enciende la luz.
#[test]
fn s3_auto_enciende_la_luz() {
    let s = sesion();
    let d = lleno(Material::Digital, 0.35);
    let sin = orden(&orden(&orden(&d, "section.off", "luz"), "section.off", "color"), "section.off", "grano");
    let a = s.auto_light(&sin).unwrap();
    assert_eq!(*a.visible(), s.auto_light(&sin.visible()).unwrap());
    assert!(!a.sections_off.contains("luz") && a.sections_off.contains("grano"), "{:?}", a.sections_off);
}

fn pegado(de: &Develop, en: &Develop, g: &[SettingsGroup]) -> Develop {
    copiar::paste(en, de, g).unwrap().develop
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// (S4) Pegar de, y en, una foto con secciones apagadas se ve igual que con ellas a cero; y lo que no se pega sigue como estaba.
    #[test]
    fn s4_lo_que_se_copia_es_lo_que_se_ve(a in any::<u16>(), b in any::<u16>(), g in any::<u32>(), t in 0.0f64..200.0) {
        let apagar = |d: Develop, k: u16| de(Material::Digital).iter().enumerate().filter(|(i, _)| k >> i & 1 == 1)
            .fold(d, |d, (_, id)| orden(&d, "section.off", id));
        let (src, dst) = (apagar(lleno(Material::Digital, 0.4), a), apagar(lleno(Material::Digital, -0.25), b));
        let grupos: Vec<_> = GRUPOS.iter().enumerate().filter(|(i, _)| g >> i & 1 == 1).map(|(_, g)| g.group).collect();
        let p = pegado(&src, &dst, &grupos);
        prop_assert_eq!(&*p.visible(), &pegado(&src.visible(), &dst.visible(), &grupos));
        for s in &p.sections_off {
            let (campos, x) = (APAGABLES.iter().find(|(id, _)| id == s).unwrap().1, serde_json::to_value(&p.develop).unwrap());
            let y = serde_json::to_value(&dst.develop).unwrap();
            prop_assert!(dst.sections_off.contains(s) && campos.iter().all(|k| x[k] == y[k]), "«{}» apagada y cambiada", s);
        }
        let q = copiar::paste_at(&dst, &src, &grupos, t).unwrap().develop;
        prop_assert_eq!(&*q.visible(), &copiar::paste_at(&dst.visible(), &src.visible(), &grupos, t).unwrap().develop);
    }
}

/// (S4) Pegar una sección entera la deja encendida aunque lo pegado sea lo de por defecto.
#[test]
fn s4_pegar_una_seccion_la_enciende() {
    let dst = orden(&lleno(Material::Digital, 0.4), "section.off", "luz");
    let p = pegado(&Develop::neutral(), &dst, &[SettingsGroup::Light]);
    assert!(p.sections_off.is_empty() && !p.seccion_tocada("luz"));
    for t in [50.0, 100.0, 150.0] {
        let q = copiar::paste_at(&dst, &Develop::neutral(), &[SettingsGroup::Light], t).unwrap().develop;
        assert_eq!(q, p, "al {t} %");
    }
    // sólo el balance, de una sección con el balance y el color: el color sigue como estaba
    let dst = orden(&lleno(Material::Digital, 0.4), "section.off", "color");
    let p = pegado(&Develop::neutral(), &dst, &[SettingsGroup::WhiteBalance]);
    assert_eq!(p, dst);
}

/// (S4) El `.xmp`, y lo que se compara con el encuadre de otro.
#[test]
fn s4_el_xmp_y_el_antes() {
    let d = lleno(Material::Digital, 0.4);
    for id in de(Material::Digital) {
        let (off, cero) = (orden(&d, "section.off", id), orden(&d, "section.reset", id));
        assert_eq!(lightroom::cambios(&off), lightroom::cambios(&cero), "{id}: el .xmp");
        let base = orden(&lleno(Material::Digital, -0.2), "section.off", "geometria");
        assert_eq!(
            *recorte::con_geometria_de(&base, &off).visible(),
            recorte::con_geometria_de(&base.visible(), &cero),
            "{id}: el antes"
        );
    }
}

/// (S5) Un documento de antes se escribe como hasta hoy; uno con algo apagado va y vuelve; una sección que no existe, no.
#[test]
fn s5_los_documentos() {
    for m in MATERIALES {
        let d = lleno(m, 0.4);
        assert!(!d.to_json().contains("sections_off"));
        for id in de(m) {
            let off = orden(&d, "section.off", id);
            assert_eq!(Develop::from_json(&off.to_json()).unwrap(), off);
        }
        // el orden en que se apagan no cambia el documento
        let (a, b) = (de(m), de(m).into_iter().rev());
        let todas = a.iter().fold(d.clone(), |d, id| orden(&d, "section.off", id));
        assert_eq!(b.fold(d.clone(), |d, id| orden(&d, "section.off", id)).to_json(), todas.to_json());
    }
    let mut v: Value = serde_json::from_str(&Develop::neutral().to_json()).unwrap();
    for mala in ["luces", "perfil", "negativo", ""] {
        v["sections_off"] = json!([mala]);
        let e = Develop::from_json(&v.to_string()).unwrap_err().to_string();
        assert!(e.contains(&format!("«{mala}»")), "{e}");
    }
}

/// Con «Restringir al recorte», un recorte hecho con la geometría apagada vuelve a caber al encenderla; el que ya cabía no se mueve.
#[test]
fn encender_la_geometria_deja_el_recorte_dentro() {
    let mut d = Develop::neutral();
    for (id, v) in [("geometry.vertical", 60.0), ("geometry.rotate", 5.0)] {
        d = recorte::aplicar(&d, LADO.0, LADO.1, "develop.set", &json!({"control": id, "value": v})).unwrap();
    }
    let restringir = json!({"settings": {"geometry": {"constrain_crop": true}}});
    d = recorte::aplicar(&d, LADO.0, LADO.1, "develop.merge", &restringir).unwrap();
    let recortado = d.develop.crop.geometry.rect;
    assert!(recortado != lightcraft_geom::Rect::UNIT, "la geometría no recorta: la prueba no dice nada");
    let off = orden(&d, "section.off", "geometria");
    for rect in [[0.31, 0.27, 0.63, 0.71], [0.4, 0.3, 0.7, 0.55], [0.333, 0.41, 0.52, 0.777]] {
        let suyo = recorte::aplicar(&d, LADO.0, LADO.1, "crop.set", &json!({"rect": rect})).unwrap();
        for x in [&d, &suyo] {
            let ida = orden(&orden(x, "section.off", "geometria"), "section.on", "geometria");
            assert_eq!(ida.to_json(), x.to_json(), "mueve un recorte que ya cabía");
        }
    }
    let entera = recorte::aplicar(&off, LADO.0, LADO.1, "crop.reset", &json!({})).unwrap();
    assert!(
        entera.sections_off.contains("geometria") && entera.develop.crop.geometry.rect == lightcraft_geom::Rect::UNIT
    );
    let r = orden(&entera, "section.on", "geometria").develop.crop.geometry.rect;
    for (a, b) in [(r.x0, recortado.x0), (r.y0, recortado.y0), (r.x1, recortado.x1), (r.y1, recortado.y1)] {
        assert!((a - b).abs() < 1e-6, "{r:?} no es {recortado:?}");
    }
}

/// Lo que ve la app: las que se pueden apagar con ese material, si tienen algo y si están apagadas.
#[test]
fn la_vista_dice_cuales() {
    let mut d = Develop::neutral().with_material(Material::NegativeBw).unwrap();
    d.set("grain.amount", 30.0).unwrap();
    let v: Value = serde_json::from_str(&apagadas::vista_json(&orden(&d, "section.off", "grano"))).unwrap();
    let v = v.as_object().unwrap();
    assert_eq!(v["grano"], json!({"tocada": true, "apagada": true}));
    assert_eq!(v["luz"], json!({"tocada": false, "apagada": false}));
    assert!(!v.contains_key("mezcla") && !v.contains_key("negativo") && !v.contains_key("perfil"), "{v:?}");
}

/// (S1) Restablecer la óptica deja lo que trae el RAW y no se enseña; y con cada material, sólo sus secciones.
#[test]
fn s1_lo_que_no_se_ensena_y_lo_que_no_esta() {
    let mut d = lleno(Material::Digital, 0.35);
    let o = cedar_develop::por_defecto().optics;
    (d.develop.optics.lens_profile, d.develop.optics.remove_ca) = (!o.lens_profile, !o.remove_ca);
    for x in [orden(&d, "section.reset", "optica"), orden(&d, "section.off", "optica").visible().into_owned()] {
        let x = x.develop.optics;
        assert_eq!((x.lens_profile, x.remove_ca), (!o.lens_profile, !o.remove_ca));
        assert_eq!(x.distortion, o.distortion);
    }
    let bn = lleno(Material::NegativeBw, 0.35);
    for id in ["mezcla", "puntos", "canales"] {
        assert!(!de(Material::NegativeBw).contains(&id));
        let e = apagadas::aplicar(&bn, LADO.0, LADO.1, "section.off", id).unwrap_err().to_string();
        assert!(e.contains(id) && e.contains("material"), "{e}");
    }
}

/// (S3) Encender una sección con una herramienta suya conserva lo demás que tenía: queda como si no se hubiera apagado.
#[test]
fn s3_encenderla_conserva_lo_que_tenia() {
    let s = sesion();
    let d = lleno(Material::Digital, 0.35);
    let off = orden(&d, "section.off", "geometria");
    let recortar = |x: &Develop, o: &str, p: Value| recorte::aplicar(x, LADO.0, LADO.1, o, &p).unwrap();
    for (o, p) in [
        ("develop.merge", json!({"settings": {"geometry": {"constrain_crop": true}}})),
        ("geometry.guides", json!({"guides": [[0.2, 0.1, 0.25, 0.9]]})),
        ("develop.set", json!({"control": "geometry.scale", "value": 90.0})),
    ] {
        assert_eq!(recortar(&off, o, p.clone()).develop.geometry, recortar(&d, o, p).develop.geometry, "{o}");
    }
    for modo in ["vertical", "off"] {
        let p = json!({"mode": modo});
        let (a, b) = (s.perspectiva(&off, &p).unwrap().doc, s.perspectiva(&d, &p).unwrap().doc);
        assert_eq!(a.develop.geometry, b.develop.geometry, "perspectiva, {modo}");
        assert!(a.develop.geometry.scale != cedar_develop::por_defecto().geometry.scale, "la prueba no dice nada");
    }
    // y las demás apagadas siguen sin contar: el recorte se reencaja sin la óptica
    let p = json!({"settings": {"geometry": {"constrain_crop": true}}});
    let sin = orden(&recortar(&d, "develop.merge", p), "section.off", "optica");
    let vertical = |d: &Develop| s.perspectiva(d, &json!({"mode": "vertical"})).unwrap().doc;
    assert_eq!(*vertical(&sin).visible(), vertical(&sin.visible()));
    assert!(vertical(&sin).develop.crop != vertical(&orden(&sin, "section.on", "optica")).develop.crop);
    // Una línea más se suma a las que hubiera; una demasiado corta no hace nada, ni encenderla.
    let guiada = recortar(&d, "geometry.guides", json!({"guides": [[0.2, 0.1, 0.25, 0.9], [0.8, 0.1, 0.75, 0.9]]}));
    let off = orden(&guiada, "section.off", "geometria");
    let gesto = |a: [f64; 2]| lineas::gesto(&off, LADO.0, LADO.1, &json!({"dibujar": [[0.5, 0.1], a]})).unwrap();
    let (tres, corta) = (gesto([0.5, 0.9]), gesto([0.5, 0.101]));
    let antes = &guiada.develop.geometry.guides;
    assert!(tres.sections_off.is_empty() && antes.len() == 2);
    assert_eq!((tres.develop.geometry.guides.len(), &tres.develop.geometry.guides[..2]), (3, &antes[..]));
    assert_eq!(corta, off);
}

/// (S3) Recortar y las máscaras van sobre la foto que se ve: con las secciones apagadas, como con ellas a cero.
#[test]
fn s3_el_recorte_y_las_mascaras_van_sobre_lo_que_se_ve() {
    let mut d = lleno(Material::Digital, 0.35);
    let restringir = json!({"settings": {"geometry": {"constrain_crop": true}}});
    d = recorte::aplicar(&d, LADO.0, LADO.1, "develop.merge", &restringir).unwrap();
    d = mascaras::aplicar(&d, LADO.0, LADO.1, None, "mask.add", &json!({"kind": "radial"})).unwrap().0;
    let todas = de(Material::Digital).iter().fold(d.clone(), |d, id| orden(&d, "section.off", id));
    let igual = |que: &str, f: &dyn Fn(&Develop) -> Develop| {
        let (a, b) = (f(&todas), f(&todas.visible()));
        assert_eq!(*a.visible(), b, "{que}");
        assert_eq!(a.sections_off, todas.sections_off, "{que}: enciende algo");
        assert!(b != *todas.visible(), "{que}: no hace nada");
        // y que la prueba lo vea: con las secciones encendidas sale otra cosa
        f(&d).develop.crop != b.develop.crop || f(&d).develop.masks != b.develop.masks
    };
    for (o, p) in [
        ("crop.aspect", json!({"aspect": "1x1"})),
        ("crop.straighten", json!({"angle": 4.0})),
        ("crop.set", json!({"rect": [0.2, 0.2, 0.7, 0.8]})),
        ("photo.rotateLeft", json!({})),
    ] {
        igual(o, &|d| recorte::aplicar(d, LADO.0, LADO.1, o, &p).unwrap());
    }
    let a = manos::Arrastre { desde: [0.5, 0.5], hasta: [0.62, 0.41], alt: false, mayusculas: false, fino: false };
    let id = todas.develop.masks[0].id;
    let asa = manos::Agarre { mascara: id, parte: 0, asa: 0 };
    let (w, h) = LADO;
    // una de las antiguas, en el marco corregido, pasa a la foto con cualquier gesto
    let vieja = |d: &Develop| {
        let mut d = d.clone();
        d.develop.masks[0].on_photo = false;
        d
    };
    for (que, x) in [
        (
            "mask.add",
            igual("mask.add", &|d| {
                mascaras::aplicar(&vieja(d), w, h, None, "mask.add", &json!({"kind": "linear"})).unwrap().0
            }),
        ),
        ("arrastrar", igual("arrastrar", &|d| manos::arrastrar(&vieja(d), w, h, asa, a).unwrap())),
        (
            "dibujar",
            igual("dibujar", &|d| {
                manos::dibujar(&vieja(d), w, h, Some(id), "linear", &json!({"op": "add"}), a).unwrap().0
            }),
        ),
        (
            "pintar",
            igual("pintar", &|d| {
                manos::pintar(&vieja(d), w, h, None, &[[0.3, 0.3], [0.6, 0.7]], &json!({"size": 0.05})).unwrap().0
            }),
        ),
    ] {
        assert!(x, "{que}: la geometría no cambia el gesto, y la prueba no dice nada");
    }
    // «Restringir» es de la geometría: apagada, corregir la óptica no reencaja el recorte
    let entero = |d: &Develop| recorte::aplicar(d, w, h, "crop.reset", &json!({})).unwrap();
    let optica = |d: &Develop| {
        let p = json!({"control": "optics.distortion", "value": -60.0});
        recorte::aplicar(d, w, h, "develop.set", &p).unwrap().develop.crop.geometry.rect
    };
    assert!(optica(&entero(&orden(&d, "section.off", "geometria"))) == lightcraft_geom::Rect::UNIT);
    assert!(optica(&entero(&d)) != lightcraft_geom::Rect::UNIT, "no reencaja nunca: la prueba no dice nada");
}

/// (S3) Una máscara de las que iban en el marco corregido se queda donde estaba en la foto al apagar la geometría.
#[test]
fn s3_una_mascara_antigua_no_se_mueve() {
    let d = lleno(Material::Digital, 0.35);
    let mut d = mascaras::aplicar(&d, LADO.0, LADO.1, None, "mask.add", &json!({"kind": "radial"})).unwrap().0;
    d.develop.masks[0].on_photo = false;
    let en_la_foto = recorte::reparaciones(LADO.0, LADO.1, &d.develop, d.develop.clone()).masks;
    for id in ["geometria", "optica"] {
        let off = orden(&d, "section.off", id);
        assert!(off.develop.masks[0].on_photo, "{id}: sigue en el marco de antes");
        assert_eq!(off.develop.masks, en_la_foto, "{id}");
    }
    assert!(d.develop.masks != en_la_foto);
}

/// (S3) Medir para una sección apagada, como si no lo estuviera: es la que el gesto va a encender.
#[test]
fn s3_medir_con_la_seccion_apagada() {
    let s = sesion();
    let en = |d: &Develop| s.color_at(d, 0.3, 0.3, Etapa::Punto).unwrap().json();
    // el color de ahí, ya cogido y movido: el siguiente que se coja mide lo que queda
    let mut d = Develop::neutral();
    d = color_punto::aplicar(&d, "pointColor.pick", &en(&d)).unwrap();
    d.set("pointColor.0.hueShift", 60.0).unwrap();
    let (off, cero) = (orden(&d, "section.off", "puntos"), orden(&d, "section.reset", "puntos"));
    assert_eq!(en(&off), en(&d));
    assert_ne!(en(&d), en(&cero), "los colores cogidos no cambian lo que mide el siguiente: la prueba no dice nada");
    let alcance =
        |d: &Develop| s.render_alcance(&Document::from(d.clone()), 0, 96, &AtomicBool::new(false)).unwrap().buffer.data;
    assert!(alcance(&off) == alcance(&d), "lo que alcanza un color apagado");

    let d = lleno(Material::Digital, 0.35);
    let (off, cero) = (orden(&d, "section.off", "curva"), orden(&d, "section.reset", "curva"));
    let mut alguno = false;
    for c in curva::CANALES {
        assert_eq!(s.curve_histogram(&off, c).unwrap(), s.curve_histogram(&d, c).unwrap(), "{c}");
        let entra = |d| s.curve_input(d, c, 0.3, 0.3).unwrap();
        assert_eq!(entra(&off), entra(&d), "{c}");
        alguno |=
            entra(&d) != entra(&cero) && s.curve_histogram(&d, c).unwrap() != s.curve_histogram(&cero, c).unwrap();
    }
    assert!(alguno, "la curva no cambia lo que recibe ningún canal: la prueba no dice nada");
}

/// (S3) A medias entre el balance de antes y el nuevo, el de antes es el que se veía.
#[test]
fn s3_un_balance_a_medias() {
    let s = sesion();
    let mut d = Develop::neutral();
    d.set("wb.temp", 3200.0).unwrap();
    let off = orden(&d, "section.off", "color");
    let nuevo = s.pick_balance(&off, 0.3, 0.3).unwrap().documento;
    for q in [0.0, 0.4, 1.0] {
        let x = automatico::balance_parcial(&off, &nuevo, q).unwrap();
        assert_eq!(x, automatico::balance_parcial(&off.visible(), &nuevo, q).unwrap(), "{q}");
        assert!(q == 1.0 || x != automatico::balance_parcial(&d, &nuevo, q).unwrap(), "{q}: la prueba no dice nada");
    }
}

/// Un aspecto apagado no es un aspecto: a la foto se le puede proponer otro.
#[test]
fn s4_apagado_no_es_un_aspecto() {
    let mut d = Develop::neutral();
    d.set("light.contrast", 40.0).unwrap();
    assert!(!d.sin_aspecto() && orden(&d, "section.off", "luz").sin_aspecto());
}
