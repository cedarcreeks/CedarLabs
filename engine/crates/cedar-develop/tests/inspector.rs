//! I13.1: el inspector del revelado contra sus criterios (C1–C3 de `docs/ROADMAP.md`, escritos antes de medir), sobre una
//! imagen de prueba por material (`comun/prueba.rs`): la escena digital, la misma en un negativo B/N medido y en una
//! diapositiva medida. I13.2: el perfil y el blanco y negro (D5 y D6).

#[path = "comun/lightcraft.rs"]
mod lightcraft;
#[path = "comun/prueba.rs"]
mod prueba;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

use cedar_develop::inspector::{self, Depende, Escala, OCULTOS, PERFILES, SECCIONES};
use cedar_develop::{DEFAULT_BORDER, Develop, Document, Interpretation, Material, Session};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use lightcraft_develop::controls::{self, ControlSpec};

/// La vista de 8 bits a 256 px: lo que se ve.
fn vista(s: &Session, d: &Develop) -> Vec<u8> {
    let no = AtomicBool::new(false);
    let r = s.render(&Document::from(d.clone()), RenderRequest { max_side: 256, bits: 8, clip_overlay: false }, &no);
    let RenderData::U8(v) = r.unwrap().buffer.data else { panic!("8 bits") };
    v
}

/// La misma vista en 16 bits, para medir cuánto se mueve.
fn vista16(s: &Session, d: &Develop) -> Vec<u16> {
    let no = AtomicBool::new(false);
    let r = s.render(&Document::from(d.clone()), RenderRequest { max_side: 256, bits: 16, clip_overlay: false }, &no);
    let RenderData::U16(v) = r.unwrap().buffer.data else { panic!("16 bits") };
    v
}

/// Un nivel de 8 bits, en 16 bits (65535 / 255).
const NIVEL: u16 = 257;

/// Si un cambio se ve: algún valor se mueve un nivel de 8 bits o más. Comparar la vista de 8 bits no vale: un cambio
/// de menos de un nivel cruza a veces el redondeo y cambia un byte (medido el 17-dic: el tratamiento B/N sobre un gris,
/// que es puro redondeo, cambia 2.753 bytes con 21/65535 de diferencia; y la suavidad del ruido de color pasaba C1 así
/// con 205/65535).
fn se_ve(s: &Session, a: &Develop, b: &Develop) -> bool {
    vista16(s, a).iter().zip(vista16(s, b)).any(|(x, y)| x.abs_diff(y) >= NIVEL)
}

/// El extremo más lejano de su valor por defecto, en las unidades del documento. Un tono da la vuelta (360 es 0): su
/// extremo es media vuelta.
fn extremo(c: &ControlSpec, e: Escala) -> f64 {
    if e != Escala::Directa {
        return inspector::del_documento(c.id, 100.0);
    }
    if c.min == 0.0 && c.max == 360.0 {
        return (c.default + 180.0) % 360.0;
    }
    if (c.max - c.default).abs() >= (c.min - c.default).abs() { c.max } else { c.min }
}

fn con_dependencia(base: &Develop, de: Depende) -> Develop {
    match de {
        Depende::Control(id, v) => {
            let mut d = base.clone();
            d.set(id, v).unwrap();
            d
        }
        Depende::Avanzado => base.with_negative_advanced(true).unwrap(),
        Depende::AvanzadoY(id, v) => {
            let mut d = base.with_negative_advanced(true).unwrap();
            d.set(id, v).unwrap();
            d
        }
        // Uno que mueve también un negativo B/N (gris): baja el contraste y abre las sombras.
        Depende::Perfil => base.with_profile("lc.neutral").unwrap(),
        Depende::BlancoYNegro => base.with_bw(true).unwrap(),
    }
}

/// Las cuatro imágenes de prueba con su documento de partida: el digital, el negativo B/N medido, el negativo color medido
/// (B1) y la diapositiva medida.
fn materiales() -> Vec<(Material, Session, Develop)> {
    let (sd, sn, sc, sp) = (
        Session::from_bytes(&prueba::tiff()).unwrap(),
        Session::from_bytes(&prueba::tiff_negativo_bn()).unwrap(),
        Session::from_bytes(&prueba::tiff_negativo_color()).unwrap(),
        Session::from_bytes(&prueba::tiff_diapositiva()).unwrap(),
    );
    let bn = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    let nc = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    let pc = Develop::neutral().with_interpretation(Interpretation::positive_colour()).unwrap();
    let (bn, nc, pc) = (
        sn.measure_negative(&bn, DEFAULT_BORDER).unwrap(),
        sc.measure_negative(&nc, DEFAULT_BORDER).unwrap(),
        sp.measure_slide(&pc, DEFAULT_BORDER).unwrap(),
    );
    vec![
        (Material::Digital, sd, Develop::neutral()),
        (Material::NegativeBw, sn, bn),
        (Material::NegativeColour, sc, nc),
        (Material::PositiveColour, sp, pc),
    ]
}

/// C1: con cada material, cada control que se enseña mueve la vista al llevarlo a un extremo (tras su dependencia), al
/// menos un nivel de 8 bits en algún píxel, y una dependencia escrita hace falta de verdad (sin ella, el control no mueve
/// ni un byte).
#[test]
fn c1_cada_control_que_se_enseña_mueve_la_imagen() {
    let mut fallos = vec![];
    let mut vistos: BTreeMap<&str, usize> = BTreeMap::new();
    for (m, s, base) in materiales() {
        let b = vista(&s, &base);
        for (_, fichas) in inspector::secciones(m) {
            for f in fichas {
                *vistos.entry(m.as_str()).or_default() += 1;
                let c = controls::find(f.id).unwrap();
                let x = extremo(c, f.escala);
                let a = match f.depende {
                    Some((de, _)) => con_dependencia(&base, de),
                    None => base.clone(),
                };
                let mut z = a.clone();
                if let Err(e) = z.set(f.id, x) {
                    fallos.push(format!("{}: {}: {x} no se acepta ({e})", m.as_str(), f.id));
                    continue;
                }
                if !se_ve(&s, &a, &z) {
                    fallos.push(format!("{}: {} a {x} no mueve la vista un nivel de 8 bits", m.as_str(), f.id));
                }
                if f.depende.is_some() {
                    let mut solo = base.clone();
                    solo.set(f.id, x).unwrap();
                    if vista(&s, &solo) != b {
                        fallos.push(format!("{}: {} mueve la vista sin su dependencia: sobra", m.as_str(), f.id));
                    }
                    // Una doble hace falta entera: en «Avanzado» y sin el otro control, tampoco se mueve nada.
                    if let Some((Depende::AvanzadoY(..), _)) = f.depende
                        && vista(&s, &solo.with_negative_advanced(true).unwrap()) != b
                    {
                        fallos.push(format!("{}: {} mueve la vista con sólo «Avanzado»", m.as_str(), f.id));
                    }
                }
            }
        }
    }
    assert!(fallos.is_empty(), "{} fallos:\n{}", fallos.len(), fallos.join("\n"));
    // Lo que se enseña con cada material, contado (si cambia, se mira por qué): de los 148 del motor, 28 ocultos en todo
    // (`OCULTOS` y los 13 de la conversión fuera del negativo); en B/N, además, los 62 que sólo mueven color (con las 8
    // bandas de la mezcla B/N), y entran los 10 de su conversión. (G4, DT048: +7, los de «Geometría», antes ocultos.) En
    // un negativo color (B1), los del digital y los 13 de su conversión (con temperatura, tinte y saturación). (T095: +11, las
    // caídas en los dos negativos y los nueve del virado de la copia en el de color.)
    let esperado = [("digital", 120), ("negative_bw", 70), ("negative_colour", 144), ("positive_colour", 120)];
    assert_eq!(vistos, esperado.into_iter().collect(), "{vistos:?}");
}

/// Lightcraft: «Avanzado» con los valores por defecto convierte igual que «Simple».
#[test]
fn c1_el_modo_avanzado_solo_no_cambia_la_conversion() {
    let (_, s, bn) = materiales().into_iter().find(|(m, _, _)| *m == Material::NegativeBw).unwrap();
    let av = bn.with_negative_advanced(true).unwrap();
    assert!(av.negative_advanced() && !bn.negative_advanced());
    assert!(vista(&s, &av) == vista(&s, &bn), "Avanzado sin tocar nada cambia la conversión");
    assert!(Develop::neutral().with_negative_advanced(true).is_err(), "un digital no tiene modo avanzado");
}

/// C2: cada control del motor, con cada material, o se enseña o tiene su motivo; nunca las dos cosas ni ninguna.
#[test]
fn c2_cada_control_del_motor_esta_decidido_con_cada_material() {
    let mut sin_decidir = vec![];
    for m in [Material::Digital, Material::NegativeBw, Material::NegativeColour, Material::PositiveColour] {
        let enseñados: Vec<&str> = inspector::secciones(m).iter().flat_map(|(_, v)| v.iter().map(|f| f.id)).collect();
        for c in controls::CONTROLS.iter() {
            let (se_ve, motivo) = (enseñados.contains(&c.id), inspector::oculto(c.id, m));
            if se_ve == motivo.is_some() {
                sin_decidir.push(format!("{}: {} (se enseña: {se_ve}, motivo: {motivo:?})", m.as_str(), c.id));
            }
        }
    }
    assert!(sin_decidir.is_empty(), "sin decidir:\n{}", sin_decidir.join("\n"));
}

/// C2: cada ficha es un control del motor y sale una sola vez; cada oculto casa con algún control y ninguno con una ficha.
#[test]
fn c2_la_tabla_es_coherente_con_el_motor() {
    let mut ids: Vec<&str> = SECCIONES.iter().flat_map(|s| s.fichas.iter().map(|f| f.id)).collect();
    for id in &ids {
        assert!(controls::find(id).is_some(), "{id}: no es un control del motor");
        if let Some((Depende::Control(dep, v) | Depende::AvanzadoY(dep, v), _)) = inspector::ficha(id).unwrap().depende
        {
            let c = controls::find(dep).unwrap_or_else(|| panic!("{id}: su dependencia {dep} no existe"));
            assert!(v != c.default && (c.min..=c.max).contains(&v), "{id}: {dep} = {v} no activa nada");
        }
    }
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), n, "una ficha repetida");
    for o in OCULTOS {
        let casan: Vec<&str> = controls::CONTROLS
            .iter()
            .map(|c| c.id)
            .filter(|id| o.patron.strip_suffix('*').map_or(*id == o.patron, |p| id.starts_with(p)))
            .collect();
        assert!(!casan.is_empty(), "{}: no casa con ningún control", o.patron);
        for id in casan {
            assert!(inspector::ficha(id).is_none(), "{id}: está en una sección y oculto por {}", o.patron);
        }
    }
}

/// C2: cada oculto con destino lo dice `docs/LIGHTCRAFT.md`, en una línea que nombra el patrón y su destino.
#[test]
fn c2_cada_oculto_tiene_su_destino_en_lightcraft_md() {
    let ruta = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/LIGHTCRAFT.md");
    let doc = std::fs::read_to_string(&ruta).unwrap();
    let mut faltan = vec![];
    for o in OCULTOS {
        let patron = format!("`{}`", o.patron);
        if !doc.lines().any(|l| l.contains(&patron) && l.contains(o.destino)) {
            faltan.push(format!("{} ({})", o.patron, o.destino));
        }
    }
    assert!(faltan.is_empty(), "sin su línea en LIGHTCRAFT.md: {}", faltan.join(", "));
}

/// C3: cada control que se enseña tiene su nombre en español, distinto del de Lightcraft y único en su sección.
#[test]
fn c3_cada_control_tiene_nombre_en_español() {
    for s in SECCIONES {
        let mut nombres: Vec<&str> = s.fichas.iter().map(|f| f.nombre).collect();
        for f in s.fichas {
            let c = controls::find(f.id).unwrap();
            assert!(!f.nombre.trim().is_empty() && f.nombre != c.label, "{}: «{}» es el de Lightcraft", f.id, f.nombre);
        }
        let n = nombres.len();
        nombres.sort();
        nombres.dedup();
        assert_eq!(nombres.len(), n, "{}: nombres repetidos", s.id);
    }
}

/// La app lo lee por la frontera: el JSON trae cada ficha con su rango tal como se enseña.
#[test]
fn el_inspector_en_json() {
    let v: serde_json::Value = serde_json::from_str(&inspector::inspector_json(Material::Digital)).unwrap();
    let secciones = v.as_array().unwrap();
    assert_eq!(
        secciones[0]["id"], "perfil",
        "en un digital no hay conversión: va primero el perfil, como en Lightroom"
    );
    assert_eq!(secciones[0]["perfiles"].as_array().unwrap().len(), PERFILES.len());
    assert_eq!(secciones[0]["tratamiento"], true);
    let control = |v: &serde_json::Value, id: &str| {
        v.as_array().unwrap().iter().flat_map(|s| s["controles"].as_array().unwrap().clone()).find(|c| c["id"] == id)
    };
    assert_eq!(control(&v, "profile.amount").unwrap()["depende"]["perfil"], true);
    assert_eq!(control(&v, "bw.red").unwrap()["depende"]["bn"], true);
    assert!(control(&v, "color.saturation").unwrap()["soloColor"].is_string());
    assert!(control(&v, "light.exposure").unwrap()["soloColor"].is_null());
    let temp =
        secciones.iter().flat_map(|s| s["controles"].as_array().unwrap()).find(|c| c["id"] == "wb.temp").unwrap();
    assert_eq!(
        (temp["min"].as_f64(), temp["max"].as_f64(), temp["defecto"].as_f64()),
        (Some(-100.0), Some(100.0), Some(0.0))
    );
    assert_eq!(temp["escala"], "temperatura_relativa");
    let bn: serde_json::Value = serde_json::from_str(&inspector::inspector_json(Material::NegativeBw)).unwrap();
    assert_eq!((bn[0]["id"].as_str(), bn[0]["interpretacion"].as_bool()), (Some("negativo"), Some(true)));
    assert_eq!((bn[1]["id"].as_str(), bn[1]["tratamiento"].as_bool()), (Some("perfil"), Some(false)));
    assert!(control(&bn, "bw.red").is_none(), "la mezcla B/N en un positivo gris");
    let rango = bn[0]["controles"].as_array().unwrap().iter().find(|c| c["id"] == "negative.range").unwrap();
    assert_eq!(rango["depende"]["avanzado"], true);
    assert!(control(&bn, "negative.temp").is_none(), "la temperatura de la conversión en un positivo gris");
    // B1: el negativo color, con su conversión entera y la mezcla B/N del tratamiento (su positivo tiene color).
    let nc: serde_json::Value = serde_json::from_str(&inspector::inspector_json(Material::NegativeColour)).unwrap();
    assert_eq!((nc[0]["id"].as_str(), nc[0]["interpretacion"].as_bool()), (Some("negativo"), Some(true)));
    // T095: el virado de la copia, con la conversión y sólo aquí.
    assert_eq!((nc[1]["id"].as_str(), nc[1]["interpretacion"].as_bool()), (Some("copia"), Some(true)));
    let tono = control(&nc, "negative.shadowHue").unwrap();
    assert_eq!(
        (&tono["depende"]["avanzado"], &tono["depende"]["control"]),
        (&serde_json::json!(true), &serde_json::json!("negative.shadowAmount"))
    );
    assert!(control(&bn, "negative.shadowHue").is_none() && control(&bn, "negative.shadowRolloff").is_some());
    assert_eq!((nc[2]["id"].as_str(), nc[2]["tratamiento"].as_bool()), (Some("perfil"), Some(true)));
    for id in ["negative.temp", "negative.tint", "negative.saturation", "negative.exposure", "bw.red"] {
        assert!(control(&nc, id).is_some(), "{id} en un negativo color");
    }
    assert!(control(&v, "negative.temp").is_none(), "la conversión en un digital");
}

/// «Restablecer» en 0.2: el revelado vuelve a cero y la interpretación (material, medida, modo) se queda.
#[test]
fn restablecer_el_revelado_conserva_la_interpretacion() {
    let (_, s, bn) = materiales().into_iter().find(|(m, _, _)| *m == Material::NegativeBw).unwrap();
    let mut d = bn.with_negative_advanced(true).unwrap();
    d.set("negative.range", 3.0).unwrap();
    let medido = d.clone();
    d.set("light.exposure", 1.0).unwrap();
    d.set("wb.temp", 5000.0).unwrap();
    let r = d.with_neutral_develop();
    assert_eq!(r.interpretation, medido.interpretation, "la interpretación cambió");
    assert!(vista(&s, &r) == vista(&s, &medido), "el revelado no volvió a cero");
    assert!(r.is_neutral_develop() && !d.is_neutral_develop());
}

/// El fichero guardado y el generado son la misma imagen: tamaño, canales, píxeles y perfil. No se comparan los bytes: el
/// TIFF lleva en `Software` la versión de CedarLabs, y cambiarla no cambia la imagen (22-dic, al pasar a 0.2.0-beta.1).
fn misma_imagen(guardado: &[u8], generado: &[u8], que: &str) {
    use cedar_engine::codec::decode;
    let (a, b) = (decode(guardado).unwrap_or_else(|e| panic!("{que}: {e}")).0, decode(generado).unwrap().0);
    assert_eq!((a.width, a.height, a.channels), (b.width, b.height, b.channels), "{que} no es el generado");
    assert!(a.pixels == b.pixels, "{que} no es el generado: otros píxeles");
    assert!(a.color.icc == b.color.icc, "{que} no es el generado: otro perfil");
}

/// El negativo de prueba de la app (`engine/fixtures/negativo_bn_16.tif`) es el que genera `prueba.rs`, se abre y se
/// mide. Para rehacerlo tras cambiar la escena: `CEDAR_REGENERAR_FIXTURES=1`.
#[test]
fn el_negativo_de_prueba_de_la_app_es_el_generado_y_se_mide() {
    let ruta = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/negativo_bn_16.tif");
    let generado = prueba::tiff_negativo_bn_gris();
    if std::env::var_os("CEDAR_REGENERAR_FIXTURES").is_some() {
        std::fs::write(&ruta, &generado).unwrap();
    }
    misma_imagen(&std::fs::read(&ruta).unwrap_or_default(), &generado, "fixtures/negativo_bn_16.tif");
    let s = Session::open(&ruta).unwrap();
    let bn = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    let medido = s.measure_negative(&bn, DEFAULT_BORDER).unwrap();
    let r = medido.with_negative_advanced(true).unwrap();
    let mut z = r.clone();
    z.set("negative.range", 4.0).unwrap();
    assert!(vista(&s, &z) != vista(&s, &r), "el rango no mueve el negativo de la app");
}

/// B1: el negativo color de prueba de la app (`engine/fixtures/negativo_color_16.tif`) es el que genera `prueba.rs`, se
/// abre, se mide como negativo color y su positivo tiene color. Para rehacerlo: `CEDAR_REGENERAR_FIXTURES=1`.
#[test]
fn el_negativo_color_de_prueba_de_la_app_es_el_generado_y_se_mide() {
    let ruta = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/negativo_color_16.tif");
    let generado = prueba::tiff_negativo_color();
    if std::env::var_os("CEDAR_REGENERAR_FIXTURES").is_some() {
        std::fs::write(&ruta, &generado).unwrap();
    }
    misma_imagen(&std::fs::read(&ruta).unwrap_or_default(), &generado, "fixtures/negativo_color_16.tif");
    let s = Session::open(&ruta).unwrap();
    let nc = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    let medido = s.measure_negative(&nc, DEFAULT_BORDER).unwrap();
    let v = vista(&s, &medido);
    let separacion = v.chunks(4).map(|p| p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2])).max().unwrap();
    assert!(separacion > 60, "el positivo del negativo color de la app no tiene color: {separacion}");
}

/// D5: los perfiles son los de Lightcraft (`PROFILES` de su crate `engine`, que no se enlaza: se lee en su código fijado):
/// los mismos ids, en el mismo orden y grupo, cada uno con su nombre en español.
#[test]
fn d5_los_perfiles_son_los_de_lightcraft() {
    let fuente = lightcraft::fuente("crates/engine/src/presets.rs");
    let suyos: Vec<(&str, &str, &str)> = fuente
        .lines()
        .filter(|l| l.contains("ProfileInfo { id:"))
        .map(|l| {
            (
                lightcraft::campo(l, "id").unwrap(),
                lightcraft::campo(l, "name").unwrap(),
                lightcraft::campo(l, "group").unwrap(),
            )
        })
        .collect();
    assert_eq!(suyos.len(), 22, "la lista de Lightcraft cambió: {suyos:?}");
    let grupo = |g: &str| match g {
        "Basic" => "Básicos",
        "Film" => "Película",
        "Cinematic" => "Cine",
        "Muted" => "Apagados",
        "B&W" => "Blanco y negro",
        otro => panic!("grupo nuevo en Lightcraft: {otro}"),
    };
    let nuestros: Vec<(&str, &str)> = PERFILES.iter().map(|p| (p.id, p.grupo)).collect();
    let esperados: Vec<(&str, &str)> = suyos.iter().map(|(id, _, g)| (*id, grupo(g))).collect();
    assert_eq!(nuestros, esperados);
    // En español, y distintos: «Color» se dice igual.
    for (p, (_, nombre, _)) in PERFILES.iter().zip(&suyos) {
        assert!(
            !p.nombre.trim().is_empty() && (p.nombre != *nombre || p.nombre == "Color"),
            "{}: «{}»",
            p.id,
            p.nombre
        );
    }
    let mut nombres: Vec<&str> = PERFILES.iter().map(|p| p.nombre).collect();
    nombres.sort();
    nombres.dedup();
    assert_eq!(nombres.len(), PERFILES.len(), "nombres repetidos");
    assert_eq!(PERFILES[0].id, "lc.color", "el de por defecto, primero");
}

/// D5: con cada material, cada perfil (salvo el de por defecto) cambia la imagen, y su intensidad con él; uno que no es de
/// la lista es un error al elegirlo y al leer un documento.
#[test]
fn d5_cada_perfil_cambia_la_imagen() {
    let mut fallos = vec![];
    for (m, s, base) in materiales() {
        for p in PERFILES.iter().skip(1) {
            let d = base.with_profile(p.id).unwrap();
            if !se_ve(&s, &base, &d) {
                fallos.push(format!("{}: {} no cambia la imagen", m.as_str(), p.id));
            }
            let mut doble = d.clone();
            doble.set("profile.amount", 200.0).unwrap();
            if !se_ve(&s, &d, &doble) {
                fallos.push(format!("{}: {} al 200 % es igual que al 100 %", m.as_str(), p.id));
            }
        }
    }
    assert!(fallos.is_empty(), "{}", fallos.join("\n"));
    assert!(Develop::neutral().with_profile("lc.inventado").is_err());
    let mut j: serde_json::Value = serde_json::from_str(&Develop::neutral().to_json()).unwrap();
    j["develop"]["profile"]["id"] = "lc.inventado".into();
    assert!(Develop::from_json(&j.to_string()).is_err(), "un perfil desconocido se revelaría como «Color» sin decirlo");
    assert_eq!(Develop::neutral().with_profile("lc.vivid").unwrap().profile_id(), "lc.vivid");
}

/// D6: qué es blanco y negro lo dice el motor (`renders_bw`): el tratamiento o un perfil B/N, medido en lo que lo hace
/// blanco y negro, que la mezcla B/N actúe. Y en un negativo B/N no se ofrece: el tratamiento no mueve nada.
#[test]
fn d6_que_es_blanco_y_negro() {
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    for p in PERFILES {
        for bn in [false, true] {
            let d = Develop::neutral().with_profile(p.id).unwrap().with_bw(bn).unwrap();
            let mut z = d.clone();
            z.set("bw.red", 100.0).unwrap();
            let actua = se_ve(&s, &d, &z);
            assert_eq!(d.renders_bw(), actua, "{} con tratamiento B/N {bn}", p.id);
            let a: serde_json::Value = serde_json::from_str(&d.look_json()).unwrap();
            assert_eq!((a["perfil"].as_str(), a["bn"].as_bool()), (Some(p.id), Some(actua)));
            assert_eq!(a["tratamientoBn"].as_bool(), Some(bn));
            assert_eq!(a["bnPorPerfil"].as_bool(), Some(Develop::neutral().with_profile(p.id).unwrap().renders_bw()));
            // La mezcla B/N efectiva, medida: en blanco y negro, la saturación sólo actúa si no está a cero (un perfil
            // B/N como «Filtro rojo» trae la suya).
            if actua {
                let mut sat = d.clone();
                sat.set("color.saturation", -100.0).unwrap();
                let sat_actua = se_ve(&s, &d, &sat);
                assert_eq!(
                    a["mezclaBnNeutra"].as_bool(),
                    Some(!sat_actua),
                    "{}: la saturación actúa {sat_actua}",
                    p.id
                );
            }
        }
    }
    // En un negativo B/N el positivo ya es gris y el tratamiento no se ofrece: recalcula la luminancia de un gris, y eso
    // sólo redondea (medido: 21/65535 como mucho, aunque cambie 2.753 bytes de la vista de 8 bits).
    let (_, s, bn) = materiales().into_iter().find(|(m, _, _)| *m == Material::NegativeBw).unwrap();
    assert!(bn.with_bw(true).is_err(), "el tratamiento en un negativo B/N");
    assert!(
        vista(&s, &bn).chunks(4).all(|p| p[0] == p[1] && p[1] == p[2]),
        "el positivo de un negativo B/N no es gris"
    );
    let mut forzado = bn.clone();
    forzado.develop.treatment = lightcraft_develop::Treatment::Bw;
    assert!(!se_ve(&s, &bn, &forzado), "el tratamiento B/N se ve en un negativo B/N: no se puede ocultar");
}

/// D6: en blanco y negro, lo marcado «sólo en color» no se ve con la mezcla B/N a cero y sí con una mezcla; lo no marcado
/// se ve con la mezcla a cero. «Se ve» en alguna de las dos imágenes con color: un control puede no verse en una sola. Con el proceso de
/// las fotos nuevas, además, lo marcado «nunca» no se ve ni con mezcla (T094).
#[test]
fn d6_en_blanco_y_negro_cada_control_esta_bien_marcado() {
    marcas_en_bn(lightcraft_develop::Process::V19.version());
    marcas_en_bn(cedar_develop::PROCESO);
}

fn marcas_en_bn(proceso: lightcraft_develop::ProcessVersion) {
    let mezcla = [60.0, -40.0, 30.0, -60.0, 50.0, -30.0, 40.0, -50.0];
    let bandas = ["bw.red", "bw.orange", "bw.yellow", "bw.green", "bw.aqua", "bw.blue", "bw.purple", "bw.magenta"];
    let mut mueve: BTreeMap<&str, [bool; 2]> = BTreeMap::new();
    let mut mezclador = BTreeSet::new();
    for (m, s, mut base) in materiales().into_iter().filter(|(m, _, _)| *m != Material::NegativeBw) {
        base.develop.process = proceso;
        let cero = base.with_bw(true).unwrap();
        let aspecto: serde_json::Value = serde_json::from_str(&cero.look_json()).unwrap();
        mezclador.insert(aspecto["mezcladorEnBn"].as_bool().unwrap());
        let mut con = cero.clone();
        for (id, v) in bandas.iter().zip(mezcla) {
            con.set(id, v).unwrap();
        }
        assert!(cero.bw_mix_neutral() && !con.bw_mix_neutral());
        for (_, fichas) in inspector::secciones(m) {
            for f in fichas {
                let c = controls::find(f.id).unwrap();
                for (i, b) in [&cero, &con].into_iter().enumerate() {
                    let a = match f.depende {
                        Some((de, _)) => con_dependencia(b, de),
                        None => b.clone(),
                    };
                    let mut z = a.clone();
                    z.set(f.id, extremo(c, f.escala)).unwrap();
                    mueve.entry(f.id).or_default()[i] |= se_ve(&s, &a, &z);
                }
            }
        }
    }
    let mut fallos = vec![];
    for (id, [a_cero, con_mezcla]) in &mueve {
        if inspector::nunca_en_bn(id).is_some() && !mezclador.contains(&true) {
            if *a_cero || *con_mezcla {
                fallos.push(format!("{id}: «nunca en B/N», y mueve {a_cero} a cero y {con_mezcla} con mezcla"));
            }
            continue;
        }
        let marcado = inspector::solo_color(id).is_some();
        if marcado && (*a_cero || !con_mezcla) {
            fallos.push(format!("{id}: «sólo en color», y en B/N mueve {a_cero} a cero y {con_mezcla} con mezcla"));
        }
        if !marcado && !a_cero {
            fallos.push(format!("{id}: en B/N con la mezcla a cero no mueve nada y no está marcado"));
        }
    }
    assert!(fallos.is_empty(), "{proceso:?}: {} fallos:\n{}", fallos.len(), fallos.join("\n"));
    assert_eq!(mezclador.len(), 1);
    assert_eq!(mueve.keys().filter(|id| inspector::nunca_en_bn(id).is_some()).count(), 24, "los del mezclador");
    assert_eq!(mueve.keys().filter(|id| inspector::solo_color(id).is_some()).count(), 27, "los marcados, contados");
}
