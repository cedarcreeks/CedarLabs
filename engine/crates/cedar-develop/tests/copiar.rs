//! I13.2, D3: copiar y pegar por secciones, con los grupos de Lightcraft (`SettingsGroup`, la lista de «Elegir ajustes
//! para copiar» de Lightroom). Criterio escrito antes (`docs/ROADMAP.md`): con documentos y grupos al azar, lo de fuera
//! de los grupos queda como estaba y lo de dentro como el copiado; la interpretación, sólo con «Conversión del negativo» y
//! «Medida del escaneo» (T095), cada una lo suyo,
//! y entre materiales iguales.

use cedar_develop::copiar::{self, GRUPOS};
use cedar_develop::inspector::PERFILES;
use cedar_develop::{Develop, Interpretation, Material, SlideMeasure, StandardSpace};
use lightcraft_develop::controls::CONTROLS;
use lightcraft_develop::{SettingsGroup, extract_groups};
use proptest::prelude::*;
use serde_json::Value;

const MATERIALES: [Material; 3] = [Material::Digital, Material::NegativeBw, Material::PositiveColour];

/// Un documento al azar: material, controles del revelado y de la conversión, perfil, tratamiento, modo avanzado, velo
/// de la diapositiva y perfil asignado. Un control que no aplica al material no se fija (la llamada da error y se salta).
#[allow(clippy::too_many_arguments)] // un argumento por cada pieza al azar de la estrategia de proptest
fn documento(
    material: usize,
    controles: &[(usize, f64)],
    perfil: usize,
    bn: bool,
    avanzado: bool,
    velo: f64,
    asignado: bool,
    raros: u8,
    sin_control: u8,
) -> Develop {
    let m = MATERIALES[material % 3];
    let mut d = Develop::neutral().with_material(m).unwrap();
    for &(i, t) in controles {
        let c = &CONTROLS[i % CONTROLS.len()];
        let _ = d.set(c.id, c.min + t * (c.max - c.min));
    }
    d = d.with_profile(PERFILES[perfil % PERFILES.len()].id).unwrap();
    if m != Material::NegativeBw {
        d = d.with_bw(bn).unwrap();
    }
    if m == Material::NegativeBw && avanzado {
        d = d.with_negative_advanced(true).unwrap();
    }
    // Dos campos que el JSON de Lightcraft omite cuando están por defecto y que su pegar no devolvía al de la copiada
    // (medido el 17-dic: `hdr`, del grupo Luz, y `profile.camera_local_tone`, del grupo Perfil). No tienen control en
    // CedarLabs, pero un documento puede traerlos.
    d.develop.hdr.enabled = raros & 1 == 1;
    d.develop.profile.camera_local_tone = raros & 2 == 2;
    // Lo que ningún control fija, cada campo con su bit: sin esto el test no llegaba a esas claves (dos mutantes vivos,
    // `orientation` y `point_colors`, el 17-dic).
    let s = &mut d.develop;
    let bit = |i: u8| sin_control >> i & 1 == 1;
    if bit(0) {
        s.orientation = serde_json::from_value(Value::String("Rotate180".into())).unwrap();
    }
    if bit(1) {
        s.point_colors.push(Default::default());
    }
    if bit(2) {
        s.spots.push(Default::default());
    }
    if bit(3) {
        s.red_eye.push(Default::default());
    }
    if bit(4) {
        s.masks.push(Default::default());
    }
    if bit(5) {
        (s.lens_blur.enabled, s.lens_blur.amount) = (true, 40.0);
    }
    if bit(6) {
        s.enhance.raw_details = true;
    }
    if bit(7) {
        s.crop.flip_h = true;
    }
    let mut i = d.interpretation.clone();
    if m == Material::PositiveColour {
        i.slide = Some(SlideMeasure { black: [velo * 0.05, velo * 0.04, velo * 0.03] });
    }
    if asignado {
        i.assign = Some(StandardSpace::AdobeRgb);
    }
    d.with_interpretation(i).unwrap()
}

fn grupos(mascara: u32) -> Vec<SettingsGroup> {
    GRUPOS.iter().enumerate().filter(|(i, _)| mascara >> i & 1 == 1).map(|(_, g)| g.group).collect()
}

fn ajustes(d: &Develop) -> serde_json::Map<String, Value> {
    let Value::Object(m) = d.develop.to_json_for_merge() else { panic!("los ajustes son un objeto") };
    m
}

fn estrategia_documento() -> impl Strategy<Value = Develop> {
    (
        0usize..3,
        prop::collection::vec((0usize..10_000, 0.0f64..=1.0), 0..24),
        0usize..1000,
        any::<bool>(),
        any::<bool>(),
        0.0f64..=1.0,
        any::<bool>(),
        0u8..4,
        any::<u8>(),
    )
        .prop_map(|(m, c, p, bn, av, velo, asig, raros, sc)| documento(m, &c, p, bn, av, velo, asig, raros, sc))
}

/// Los tres grupos que son de la interpretación: los dos de la lista y el que eran antes de la 0.24 (el de las recetas viejas).
fn del_negativo(g: SettingsGroup) -> bool {
    matches!(g, SettingsGroup::ConvertNegative | SettingsGroup::NegativeMeasurement | SettingsGroup::Negative)
}

/// La interpretación que ha de quedar al pegar, escrita aparte del motor: por el JSON, campo a campo. De la medida son las tres
/// claves de Lightcraft y el velo de la diapositiva; del perfil asignado, la de la foto; de la conversión, todo lo demás.
fn interpretacion_esperada(dst: &Develop, src: &Develop, conversion: bool, medida: bool) -> Value {
    let (mut d, s) =
        (serde_json::to_value(&dst.interpretation).unwrap(), serde_json::to_value(&src.interpretation).unwrap());
    if d["material"] != s["material"] {
        return d;
    }
    // Un campo que el JSON omite (sin medir, por ejemplo) también se copia: quitándolo.
    let copiar = |d: &mut Value, s: &Value, k: &str| match s.get(k) {
        Some(v) => d[k] = v.clone(),
        None => drop(d.as_object_mut().unwrap().remove(k)),
    };
    if medida {
        copiar(&mut d, &s, "slide");
    }
    if let (Some(a), Some(b)) = (d.get("negative").cloned(), s.get("negative")) {
        let claves: std::collections::BTreeSet<&String> =
            a.as_object().unwrap().keys().chain(b.as_object().unwrap().keys()).collect();
        for k in claves {
            let de_la_medida = ["measured", "measure_neutral", "measure_border"].contains(&k.as_str());
            if if de_la_medida { medida } else { conversion } {
                copiar(&mut d["negative"], b, k);
            }
        }
    }
    d
}

proptest! {
    // Sin fichero de regresiones (en un test de integración proptest avisa en cada ejecución de que no encuentra lib.rs):
    // un caso que encuentre se copia como test fijo.
    #![proptest_config(ProptestConfig { cases: 512, failure_persistence: None, ..ProptestConfig::default() })]

    /// D3: lo de fuera de los grupos queda como estaba en la foto; lo de dentro, como en la copiada; la interpretación,
    /// la de la copiada (con el perfil asignado de la foto) sólo con el mismo material y, de ella, lo de cada grupo marcado; y
    /// pegar dos veces es pegar una.
    #[test]
    fn d3_pegar_cambia_solo_los_grupos_elegidos(
        origen in estrategia_documento(),
        destino in estrategia_documento(),
        mascara in any::<u32>(),
    ) {
        let g = grupos(mascara);
        let p = copiar::paste(&destino, &origen, &g).unwrap();
        p.develop.validate().unwrap();
        let (conversion, medida) =
            (g.contains(&SettingsGroup::ConvertNegative), g.contains(&SettingsGroup::NegativeMeasurement));
        let mismo = origen.interpretation.material == destino.interpretation.material;
        prop_assert_eq!(p.conversion_skipped, (conversion || medida) && !mismo);
        let (a, b, o) = (ajustes(&origen), ajustes(&destino), ajustes(&p.develop));
        let claves: std::collections::BTreeSet<&String> = b.keys().chain(o.keys()).chain(a.keys()).collect();
        for k in claves {
            let dentro = g.iter().any(|x| !del_negativo(*x) && x.keys().contains(&k.as_str()));
            let esperado = if dentro { a.get(k) } else { b.get(k) };
            prop_assert_eq!(o.get(k), esperado, "«{}» ({})", k, if dentro { "dentro" } else { "fuera" });
        }
        let interpretacion = interpretacion_esperada(&destino, &origen, conversion, medida);
        prop_assert_eq!(&serde_json::to_value(&p.develop.interpretation).unwrap(), &interpretacion);
        // El grupo de antes de la 0.24, el de las recetas ya guardadas, es los dos a la vez.
        let vieja: Vec<SettingsGroup> =
            g.iter().copied().filter(|x| !del_negativo(*x)).chain([SettingsGroup::Negative]).collect();
        let dos = [SettingsGroup::ConvertNegative, SettingsGroup::NegativeMeasurement];
        let nueva: Vec<SettingsGroup> = g.iter().copied().filter(|x| !del_negativo(*x)).chain(dos).collect();
        prop_assert_eq!(copiar::paste(&destino, &origen, &vieja).unwrap(), copiar::paste(&destino, &origen, &nueva).unwrap());
        prop_assert_eq!(&copiar::paste(&p.develop, &origen, &g).unwrap().develop, &p.develop);
        // Diferencial contra el pegar de Lightcraft (`extract_groups` y `merged`). Diferencias aprobadas, escritas antes de
        // comparar: `hdr` y `profile.camera_local_tone` (los dos campos que su JSON omite por defecto); nada más.
        let revelado: Vec<SettingsGroup> = g.iter().copied().filter(|x| !del_negativo(*x)).collect();
        let mut lc = destino.develop.merged(&extract_groups(&origen.develop, &revelado)).unwrap();
        lc.hdr = p.develop.develop.hdr;
        lc.profile.camera_local_tone = p.develop.develop.profile.camera_local_tone;
        prop_assert_eq!(lc, p.develop.develop);
    }
}

/// Los grupos en español: todos los de Lightcraft, en su orden, con un nombre cada uno y sin repetir, y por defecto los
/// suyos (sin recorte, máscaras, eliminar, ojos rojos ni desenfoque de lente) menos la medida del escaneo: cada foto, la suya.
#[test]
fn d3_los_grupos_son_los_de_lightcraft_en_español() {
    let nuestros: Vec<_> = GRUPOS.iter().map(|g| g.group).collect();
    assert_eq!(nuestros, SettingsGroup::ALL.to_vec());
    let nombres: std::collections::BTreeSet<_> = GRUPOS.iter().map(|g| g.nombre).collect();
    assert_eq!(nombres.len(), GRUPOS.len(), "nombres repetidos");
    // «Color» se escribe igual en los dos idiomas; los demás, no.
    let sin_traducir: Vec<_> =
        GRUPOS.iter().filter(|g| g.nombre.is_empty() || g.nombre == g.group.label()).map(|g| g.nombre).collect();
    assert_eq!(sin_traducir, ["Color"], "algún grupo sin traducir");
    let suyos = SettingsGroup::default_copy();
    assert!(suyos.contains(&SettingsGroup::NegativeMeasurement), "allí sí se marca");
    let sin_medida: Vec<_> = suyos.into_iter().filter(|g| *g != SettingsGroup::NegativeMeasurement).collect();
    assert_eq!(copiar::por_defecto(), sin_medida);
    let nombre = |g: SettingsGroup| GRUPOS.iter().find(|x| x.group == g).unwrap().nombre;
    assert_eq!(nombre(SettingsGroup::ConvertNegative), "Conversión del negativo");
    assert_eq!(nombre(SettingsGroup::NegativeMeasurement), "Medida del escaneo");
}

/// Un caso fijo de la conversión: de un negativo medido y en avanzado a otro negativo, con el grupo, viaja la conversión
/// entera (medida incluida) y se queda el perfil asignado de la foto; sin el grupo, no viaja nada de ella; y a un digital,
/// no viaja y se dice.
#[test]
fn d3_la_conversion_viaja_sólo_entre_negativos() {
    let mut origen = documento(1, &[], 0, false, true, 0.0, false, 0, 0);
    origen.set("light.exposure", 1.0).unwrap();
    let mut i = origen.interpretation.clone();
    i.negative.as_mut().unwrap().base = Some([0.8, 0.8, 0.8]);
    let origen = origen.with_interpretation(i).unwrap();
    let destino = documento(1, &[], 0, false, false, 0.0, true, 0, 0);
    let p = copiar::paste(&destino, &origen, &[SettingsGroup::Negative, SettingsGroup::Light]).unwrap();
    assert!(!p.conversion_skipped);
    assert_eq!(p.develop.interpretation.negative, origen.interpretation.negative);
    assert_eq!(p.develop.interpretation.assign, Some(StandardSpace::AdobeRgb));
    assert_eq!(p.develop.get("light.exposure").unwrap(), 1.0);
    let p = copiar::paste(&destino, &origen, &[SettingsGroup::Light]).unwrap();
    assert_eq!(p.develop.interpretation, destino.interpretation);
    let digital = documento(0, &[], 0, false, false, 0.0, false, 0, 0);
    let p = copiar::paste(&digital, &origen, &[SettingsGroup::Negative, SettingsGroup::Light]).unwrap();
    assert!(p.conversion_skipped);
    assert_eq!(p.develop.interpretation, digital.interpretation);
    assert_eq!(p.develop.get("light.exposure").unwrap(), 1.0);
}

/// T095: la conversión sin la medida del escaneo. De un negativo medido a otro medido, con «Conversión del negativo» viajan la
/// base elegida y los ajustes, y la foto conserva su medida; con «Medida del escaneo», al revés; en una diapositiva la medida es
/// el velo, y la conversión no la toca. Entre materiales distintos no viaja ninguna, y se dice.
#[test]
fn t095_la_conversion_viaja_sin_la_medida_del_escaneo() {
    let medido = |base: f64, exposicion: f64| {
        let mut i = documento(1, &[], 0, false, false, 0.0, false, 0, 0).interpretation;
        let n = i.negative.as_mut().unwrap();
        n.exposure = exposicion;
        n.base = Some([base; 3]);
        // con qué se midió: también es de la medida
        (n.measure_neutral, n.measure_border) = (exposicion == 0.0, base / 4.0);
        n.measured = Some(lightcraft_develop::NegativeMeasurement {
            base: [base; 3],
            black: [base * 0.9; 3],
            white: [base * 0.1; 3],
            balance: [1.0; 3],
        });
        documento(1, &[], 0, false, false, 0.0, false, 0, 0).with_interpretation(i).unwrap()
    };
    let (origen, destino) = (medido(0.8, 1.5), medido(0.6, 0.0));
    let negativo = |d: &Develop| d.interpretation.negative.clone().unwrap();
    let (o, d) = (negativo(&origen), negativo(&destino));
    let p = copiar::paste(&destino, &origen, &[SettingsGroup::ConvertNegative]).unwrap();
    assert!(!p.conversion_skipped);
    let n = negativo(&p.develop);
    let medida = |n: &lightcraft_develop::Negative| (n.measured, n.measure_neutral, n.measure_border);
    assert_eq!((n.exposure, n.base, medida(&n)), (1.5, o.base, medida(&d)), "la conversión se llevó la medida");
    let n = negativo(&copiar::paste(&destino, &origen, &[SettingsGroup::NegativeMeasurement]).unwrap().develop);
    assert_eq!((n.exposure, n.base, medida(&n)), (0.0, d.base, medida(&o)), "la medida se llevó la conversión");
    let (velada, limpia) =
        (documento(2, &[], 0, false, false, 1.0, false, 0, 0), documento(2, &[], 0, false, false, 0.1, false, 0, 0));
    let slide = |g| copiar::paste(&limpia, &velada, &[g]).unwrap().develop.interpretation.slide;
    assert_eq!(slide(SettingsGroup::ConvertNegative), limpia.interpretation.slide);
    assert_eq!(slide(SettingsGroup::NegativeMeasurement), velada.interpretation.slide);
    for g in [SettingsGroup::ConvertNegative, SettingsGroup::NegativeMeasurement] {
        let p = copiar::paste(&velada, &origen, &[g]).unwrap();
        assert!(p.conversion_skipped && p.develop.interpretation == velada.interpretation, "{g:?}");
        let mitad = |c| copiar::paste_at(&destino, &origen, &[g], c).unwrap().develop.interpretation;
        assert_eq!(mitad(49.0), destino.interpretation, "{g:?} antes de la mitad");
        assert_eq!(mitad(50.0), copiar::paste(&destino, &origen, &[g]).unwrap().develop.interpretation, "{g:?}");
    }
}

/// Los dos campos que el pegar de Lightcraft no devolvía (`hdr` y `profile.camera_local_tone`, medido el 17-dic con el
/// test de propiedades): con su grupo, se pegan como en la copiada aunque allí estén por defecto.
#[test]
fn d3_lo_que_el_json_omite_por_defecto_también_se_pega() {
    let origen = documento(0, &[], 0, false, false, 0.0, false, 0, 0);
    let destino = documento(0, &[], 0, false, false, 0.0, false, 3, 0);
    let p = copiar::paste(&destino, &origen, &[SettingsGroup::Light, SettingsGroup::Profile]).unwrap().develop;
    assert!(!p.develop.hdr.enabled, "el HDR de la foto se quedó encendido al pegar «Luz»");
    assert!(!p.develop.profile.camera_local_tone, "el tono local de la cámara se quedó al pegar «Perfil»");
    let p = copiar::paste(&destino, &origen, &[SettingsGroup::Color]).unwrap().develop;
    assert!(p.develop.hdr.enabled && p.develop.profile.camera_local_tone, "sin sus grupos, se quedan los de la foto");
}

// ── I13.4, X9 (DT043): la cantidad de una receta propia ─────────────────────────────────────────────────────────────
//
// Criterio escrito antes (`docs/ROADMAP.md`, X9): al 100 % da lo mismo que pegar (X7) y al 0 % deja la foto; en medio, el
// diferencial contra `Preset::from_settings(…).apply_on` de Lightcraft con esos grupos, con sus diferencias aprobadas en
// DT043 antes de comparar: `hdr` y `profile.camera_local_tone` que su JSON omite por defecto, y las máscaras (aquí
// sustituyen, allí se añaden).

/// Los grupos de una receta (al menos uno; sin la conversión del negativo, que tiene su propio test).
fn grupos_receta(mascara: u32) -> Vec<SettingsGroup> {
    let g: Vec<SettingsGroup> = grupos(mascara).into_iter().filter(|g| !del_negativo(*g)).collect();
    if g.is_empty() { vec![SettingsGroup::Light] } else { g }
}

fn estrategia_caso() -> impl Strategy<Value = (Develop, Develop, u32, f64)> {
    (estrategia_documento(), estrategia_documento(), any::<u32>(), 0.0f64..=200.0)
}

/// Los ajustes de un documento como se comparan: el JSON para mezclar de Lightcraft con `hdr` y el tono local de la cámara
/// escritos aunque estén por defecto (así una diferencia en ellos se ve).
fn comparables(s: &lightcraft_develop::DevelopSettings) -> Value {
    let mut v = s.to_json_for_merge();
    let o = v.as_object_mut().unwrap();
    o.insert("hdr".into(), serde_json::to_value(s.hdr).unwrap());
    o.get_mut("profile")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .insert("camera_local_tone".into(), s.profile.camera_local_tone.into());
    v
}

/// Las rutas de las hojas que difieren entre dos JSON (un objeto se recorre; lo demás, una hoja).
fn rutas_distintas(a: &Value, b: &Value, ruta: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let claves: std::collections::BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for k in claves {
                let sub = if ruta.is_empty() { k.clone() } else { format!("{ruta}.{k}") };
                rutas_distintas(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &sub, out);
            }
        }
        _ if a != b => out.push(ruta.to_string()),
        _ => {}
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Al 100 %, pegar tal cual; al 0 %, la foto sin tocar (y la composición al 1 da lo mismo que pegar: sin salto).
    #[test]
    fn x9_al_100_es_pegar_al_0_la_foto_y_sin_salto((dst, src, m, _t) in estrategia_caso()) {
        let g = grupos_receta(m);
        prop_assert_eq!(copiar::paste_at(&dst, &src, &g, 100.0).unwrap(), copiar::paste(&dst, &src, &g).unwrap());
        let cero = copiar::paste_at(&dst, &src, &g, 0.0).unwrap();
        prop_assert_eq!(&cero.develop, &dst);
        prop_assert!(!cero.conversion_skipped);
        let uno = copiar::componer(&dst, &src, &g, 1.0).unwrap().develop;
        let pegado = copiar::paste(&dst, &src, &g).unwrap().develop;
        let mut d = Vec::new();
        rutas_distintas(&comparables(&uno.develop), &comparables(&pegado.develop), "", &mut d);
        prop_assert!(d.is_empty(), "componer al 100 % no es pegar en {:?}", d);
        prop_assert_eq!(uno, pegado);
    }
}

/// El diferencial contra Lightcraft: 2.000 casos de una muestra fija (documentos, grupos y cantidades al azar con la
/// semilla de proptest), cada diferencia en una de las tres clases de DT043 o el test falla. Los recuentos van exactos:
/// si la muestra o Lightcraft cambian, el test lo dice. (Con la 0.24 cambió la muestra: hay once controles más de los que sortear;
/// sorteando sólo entre los 148 de antes salían los mismos recuentos que con `8bafed2`: 1144 y [265, 222, 563].)
#[test]
fn x9_en_medio_es_la_cantidad_de_lightcraft() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::deterministic();
    let estrategia = estrategia_caso();
    let (mut iguales, mut por_clase, mut fuera) = (0, [0usize; 3], Vec::new());
    for _ in 0..2000 {
        let (dst, src, m, cantidad) = estrategia.new_tree(&mut runner).unwrap().current();
        if cantidad == 100.0 || cantidad == 0.0 {
            continue;
        }
        let g = grupos_receta(m);
        let nuestra = copiar::paste_at(&dst, &src, &g, cantidad).unwrap().develop;
        let suya = lightcraft_develop::Preset::from_settings("", "", "", &src.develop, &g).apply_on(
            &dst.develop,
            &dst.develop,
            cantidad / 100.0,
        );
        prop_assert_eq_interp(&nuestra, &dst);
        let mut d = Vec::new();
        rutas_distintas(&comparables(&nuestra.develop), &comparables(&suya), "", &mut d);
        if d.is_empty() {
            iguales += 1;
            continue;
        }
        let hdr_omitido = g.contains(&SettingsGroup::Light)
            && src.develop.hdr == Default::default()
            && dst.develop.hdr != Default::default();
        let tono_omitido = g.contains(&SettingsGroup::Profile)
            && !src.develop.profile.camera_local_tone
            && dst.develop.profile.camera_local_tone;
        let mascaras = g.contains(&SettingsGroup::Masks);
        if mascaras {
            // las de la receta en lugar de las de la foto, con la intensidad por la cantidad (como pegar)
            let mut esperadas = src.develop.masks.clone();
            for q in &mut esperadas {
                q.adjust.amount = (q.adjust.amount * (cantidad / 100.0)).clamp(0.0, 200.0);
            }
            assert_eq!(nuestra.develop.masks, esperadas, "las máscaras al {cantidad} %");
        }
        for r in &d {
            if r.starts_with("hdr") && hdr_omitido {
                por_clase[0] += 1;
            } else if r == "profile.camera_local_tone" && tono_omitido {
                por_clase[1] += 1;
            } else if r.starts_with("masks") && mascaras {
                por_clase[2] += 1;
            } else {
                fuera.push(format!("{r} (cantidad {cantidad:.3}, grupos {g:?})"));
            }
        }
    }
    assert!(
        fuera.is_empty(),
        "{} diferencias fuera de DT043; las primeras: {:#?}",
        fuera.len(),
        &fuera[..fuera.len().min(12)]
    );
    assert_eq!(
        (iguales, por_clase),
        (1142, [237, 222, 563]),
        "recuentos (casos iguales, y diferencias de hdr, tono local, máscaras)"
    );
}

/// La interpretación no cambia sin «Conversión del negativo».
fn prop_assert_eq_interp(nuestra: &Develop, dst: &Develop) {
    assert_eq!(nuestra.interpretation, dst.interpretation, "la cantidad cambió la interpretación sin su grupo");
}

/// La conversión del negativo es una elección: viaja desde el 50 %, y entre materiales distintos lo dice desde ahí.
#[test]
fn x9_la_conversion_viaja_desde_la_mitad() {
    let dst = documento(1, &[], 0, false, false, 0.0, true, 0, 0);
    let src = documento(1, &[], 0, false, true, 0.0, false, 0, 0);
    assert_ne!(dst.interpretation, src.interpretation, "el montaje necesita dos conversiones distintas");
    let g = [SettingsGroup::Light, SettingsGroup::Negative];
    let menos = copiar::paste_at(&dst, &src, &g, 49.0).unwrap();
    assert_eq!((&menos.develop.interpretation, menos.conversion_skipped), (&dst.interpretation, false));
    let mitad = copiar::paste_at(&dst, &src, &g, 50.0).unwrap();
    let esperada = Interpretation { assign: dst.interpretation.assign, ..src.interpretation.clone() };
    assert_eq!((&mitad.develop.interpretation, mitad.conversion_skipped), (&esperada, false));
    let digital = documento(0, &[], 0, false, false, 0.0, false, 0, 0);
    assert!(!copiar::paste_at(&digital, &src, &g, 49.0).unwrap().conversion_skipped);
    let otra = copiar::paste_at(&digital, &src, &g, 150.0).unwrap();
    assert!(otra.conversion_skipped && otra.develop.interpretation == digital.interpretation);
}

/// Una cantidad fuera de 0–200 es un error que lo dice.
#[test]
fn x9_la_cantidad_va_de_0_a_200() {
    let d = documento(0, &[], 0, false, false, 0.0, false, 0, 0);
    for c in [-1.0, 200.5, f64::NAN] {
        let e = copiar::paste_at(&d, &d, &[SettingsGroup::Light], c).unwrap_err().to_string();
        assert!(e.contains("la cantidad de una receta va de 0 a 200"), "{e}");
    }
}
