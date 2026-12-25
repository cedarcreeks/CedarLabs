//! Copiar y pegar por secciones (I13.2, D3): los grupos de Lightcraft (`SettingsGroup`), con su nombre en español.

use cedar_engine::{Error, Result};
use lightcraft_develop::{DevelopSettings, Preset, SettingsGroup};
use serde_json::Value;

use crate::{Develop, Interpretation};

/// Un grupo de ajustes de «Elegir ajustes para copiar».
#[derive(Debug, Clone, Copy)]
pub struct Grupo {
    pub group: SettingsGroup,
    pub nombre: &'static str,
}

const fn g(group: SettingsGroup, nombre: &'static str) -> Grupo {
    Grupo { group, nombre }
}

/// Los de Lightcraft, en su orden. Los dos últimos son de la interpretación de la foto (DT022): cómo se convierte el negativo y lo que
/// se midió en ese escaneo, que en una diapositiva es su velo (T095, DT136). Hasta entonces eran uno, `negative`: ver [`al_dia`].
pub const GRUPOS: [Grupo; 23] = [
    g(SettingsGroup::Profile, "Perfil"),
    g(SettingsGroup::Treatment, "Tratamiento"),
    g(SettingsGroup::WhiteBalance, "Balance de blancos"),
    g(SettingsGroup::Light, "Luz"),
    g(SettingsGroup::ToneCurve, "Curva de tonos"),
    g(SettingsGroup::Color, "Color"),
    g(SettingsGroup::ColorMixer, "Mezcla de color"),
    g(SettingsGroup::ColorGrading, "Gradación de color"),
    g(SettingsGroup::Effects, "Efectos"),
    g(SettingsGroup::Vignette, "Viñeta"),
    g(SettingsGroup::Grain, "Grano"),
    g(SettingsGroup::Detail, "Detalle"),
    g(SettingsGroup::Optics, "Óptica"),
    g(SettingsGroup::Geometry, "Geometría"),
    g(SettingsGroup::Crop, "Recorte"),
    g(SettingsGroup::Masks, "Máscaras"),
    g(SettingsGroup::Spots, "Eliminar"),
    g(SettingsGroup::RedEye, "Ojos rojos"),
    g(SettingsGroup::LensBlur, "Desenfoque de lente"),
    g(SettingsGroup::ChannelMixer, "Mezclador de canales"),
    g(SettingsGroup::Calibration, "Calibración"),
    g(SettingsGroup::ConvertNegative, "Conversión del negativo"),
    g(SettingsGroup::NegativeMeasurement, "Medida del escaneo"),
];

/// Los que se marcan por defecto: los de Lightcraft (como Lightroom, sin recorte, máscaras, eliminar, ojos rojos ni
/// desenfoque de lente, que son de la foto en la que se pusieron) menos la medida del escaneo, que también lo es: la común a un
/// carrete se midió y salía peor (T042).
pub fn por_defecto() -> Vec<SettingsGroup> {
    let suyos = SettingsGroup::default_copy();
    GRUPOS.iter().map(|g| g.group).filter(|g| suyos.contains(g) && *g != SettingsGroup::NegativeMeasurement).collect()
}

/// Los grupos de la interpretación, que no son campos del revelado: se pegan aparte.
fn del_negativo(g: &SettingsGroup) -> bool {
    matches!(g, SettingsGroup::ConvertNegative | SettingsGroup::NegativeMeasurement | SettingsGroup::Negative)
}

/// Los ids de una receta guardada, al día: `negative` llevaba la conversión con su medida, y eso sigue llevando. Lo demás, tal cual.
pub fn al_dia(ids: Vec<String>) -> Vec<String> {
    let viejo = id(SettingsGroup::Negative);
    let nuevos = SettingsGroup::expanded(&[SettingsGroup::Negative]);
    ids.into_iter().flat_map(|i| if i == viejo { nuevos.iter().map(|g| id(*g)).collect() } else { vec![i] }).collect()
}

/// El grupo por su id de Lightcraft (`colorMixer`…, el de su JSON).
pub fn grupo(id: &str) -> Result<SettingsGroup> {
    serde_json::from_value(serde_json::Value::String(id.into()))
        .map_err(|_| Error::InvalidEdit(format!("grupo de ajustes desconocido «{id}»")))
}

/// El id de Lightcraft de un grupo.
pub fn id(g: SettingsGroup) -> String {
    serde_json::to_value(g).ok().and_then(|v| v.as_str().map(String::from)).expect("un grupo se serializa como texto")
}

/// Los grupos para la app, en su orden: `[{"id", "nombre", "porDefecto"}]` (el id es el de Lightcraft).
pub fn grupos_json() -> String {
    let defecto = por_defecto();
    let v: Vec<serde_json::Value> = GRUPOS
        .iter()
        .map(|g| serde_json::json!({"id": id(g.group), "nombre": g.nombre, "porDefecto": defecto.contains(&g.group)}))
        .collect();
    serde_json::to_string(&v).expect("una lista de grupos se serializa")
}

/// Una lista de ids de grupo en JSON (`["light", "color"]`). Algo que no es una lista de textos, o un id desconocido, es
/// un error.
pub fn grupos_de_json(s: &str) -> Result<Vec<SettingsGroup>> {
    let ids: Vec<String> = serde_json::from_str(s)
        .map_err(|e| Error::InvalidEdit(format!("los grupos han de ser una lista de ids: {e}")))?;
    ids.iter().map(|i| grupo(i)).collect()
}

/// Lo pegado: el documento y si la conversión del negativo o la medida del escaneo se quedaron sin pegar (se pidieron y los
/// materiales son distintos).
#[derive(Debug, Clone, PartialEq)]
pub struct Pasted {
    pub develop: Develop,
    pub conversion_skipped: bool,
}

/// Pega en `dst` los grupos `groups` de `src`, con los grupos y las claves de Lightcraft (`SettingsGroup::keys`): lo de
/// los grupos, como en `src`; lo demás, como estaba.
///
/// No se fusiona el JSON como en Lightcraft (`extract_groups` y `merged`): su JSON omite `hdr` y
/// `profile.camera_local_tone` cuando están por defecto, y entonces pegar «Luz» o «Perfil» de una foto sin ellos dejaba los
/// de la foto (medido el 17-dic con `tests/copiar.rs`, DT031). Aquí cada clave del grupo se copia entera, campo a campo.
///
/// La conversión del negativo es de la interpretación (DT022): con el mismo material viaja, con «Conversión del negativo», cómo se
/// convierte `src` y, con «Medida del escaneo», lo que se midió en él (el velo en una diapositiva), cada una sin la otra (DT136).
/// El perfil asignado es siempre el de `dst`, que es de su fichero (DT025). Con
/// materiales distintos no viaja, y se dice en `conversion_skipped`, para que el resto se pegue igual (pegar a una
/// selección mezclada) y no se pierda en silencio (§33).
///
/// Con secciones apagadas (T083), lo que se copia y lo que se pega es lo que se ve; una sección que los grupos llevan entera queda
/// encendida.
pub fn paste(dst: &Develop, src: &Develop, groups: &[SettingsGroup]) -> Result<Pasted> {
    let src = src.visible();
    dst.sobre_lo_visible(&enteras(groups), |dst| pegar(dst, &src, groups), |p| &mut p.develop)
}

fn enteras(groups: &[SettingsGroup]) -> Vec<&'static str> {
    let claves: Vec<&str> = groups.iter().flat_map(|g| g.keys().iter().copied()).collect();
    crate::apagadas::enteras_en(&claves)
}

fn pegar(dst: &Develop, src: &Develop, groups: &[SettingsGroup]) -> Result<Pasted> {
    let mut develop = dst.develop.clone();
    for g in groups.iter().filter(|g| !del_negativo(g)) {
        for k in g.keys() {
            copiar_clave(&mut develop, &src.develop, k)?;
        }
    }
    let partes = SettingsGroup::expanded(groups);
    let conversion = partes.contains(&SettingsGroup::ConvertNegative);
    let medida = partes.contains(&SettingsGroup::NegativeMeasurement);
    let mismo = src.interpretation.material == dst.interpretation.material;
    let interpretation = if mismo {
        interpretada(&dst.interpretation, &src.interpretation, conversion, medida)
    } else {
        dst.interpretation.clone()
    };
    let d = Develop { interpretation, develop, ..dst.clone() };
    d.validate()?;
    Ok(Pasted { develop: d, conversion_skipped: (conversion || medida) && !mismo })
}

/// La interpretación de `dst` con la conversión de `src`, con su medida o con las dos (del mismo material).
fn interpretada(dst: &Interpretation, src: &Interpretation, conversion: bool, medida: bool) -> Interpretation {
    let (de_la_conversion, de_la_medida) = (if conversion { src } else { dst }, if medida { src } else { dst });
    let negative = de_la_conversion.negative.clone().map(|mut n| {
        if let Some(m) = &de_la_medida.negative {
            // las claves de `MEASUREMENT_KEYS` de Lightcraft
            n.measured = m.measured;
            n.measure_neutral = m.measure_neutral;
            n.measure_border = m.measure_border;
        }
        n
    });
    Interpretation { negative, slide: de_la_medida.slide, ..dst.clone() }
}

/// Pega en `dst` los grupos `groups` de `src` al `cantidad` por ciento (0–200, I13.4, X9, DT043): la receta de
/// revelado propia con su cantidad, como un preset de fábrica (D4).
///
/// Al 100 % es [`paste`] tal cual, y al 0 %, `dst` sin cambios. En medio (y por encima de 100), la composición de
/// Lightcraft, `Preset::apply_on` con `dst` como base (la de D4): cada ajuste de los grupos va del valor de `dst` al de lo
/// que dejaría pegar, las curvas se mezclan como curvas, lo que no es un número cambia desde el 50 % y cada deslizador se
/// recorta a su rango. Lo que se compone son los grupos de lo pegado al 100 %, escritos enteros (`hdr` y
/// `profile.camera_local_tone` también por defecto, que su JSON omite, DT031): así no hay salto al llegar a 100. Las
/// máscaras de `src` sustituyen a las de `dst`, como al pegar, con la intensidad por la cantidad; la conversión del
/// negativo y la medida del escaneo viajan desde el 50 %, entre materiales iguales.
pub fn paste_at(dst: &Develop, src: &Develop, groups: &[SettingsGroup], cantidad: f64) -> Result<Pasted> {
    if !(0.0..=200.0).contains(&cantidad) {
        return Err(Error::InvalidEdit(format!("la cantidad de una receta va de 0 a 200 (es {cantidad})")));
    }
    if cantidad == 100.0 {
        return paste(dst, src, groups);
    }
    if cantidad == 0.0 {
        return Ok(Pasted { develop: dst.clone(), conversion_skipped: false });
    }
    let t = cantidad / 100.0;
    let mezclar = |dst: &Develop| {
        let d = componer(dst, src, groups, t)?;
        // la conversión del negativo es una elección: la de `src` desde la mitad, como cualquier otra
        let suyos: Vec<SettingsGroup> = groups.iter().copied().filter(del_negativo).collect();
        if !suyos.is_empty() && t >= 0.5 {
            return pegar(&d.develop, src, &suyos);
        }
        Ok(d)
    };
    dst.sobre_lo_visible(&enteras(groups), mezclar, |p| &mut p.develop)
}

/// Los ajustes de los grupos (sin la conversión del negativo) de `src` compuestos sobre `dst` al `t` (1 = 100 %), con las
/// reglas de Lightcraft; la interpretación de `dst` no cambia. Con `t` = 1 da lo mismo que [`paste`] (lo comprueba
/// `tests/copiar.rs`).
pub fn componer(dst: &Develop, src: &Develop, groups: &[SettingsGroup], t: f64) -> Result<Pasted> {
    let ajustes: Vec<SettingsGroup> = groups.iter().copied().filter(|g| !del_negativo(g)).collect();
    let objetivo = paste(dst, src, &ajustes)?.develop.develop;
    let entero = escrito_entero(&objetivo);
    let claves: Vec<&str> = ajustes.iter().flat_map(|g| g.keys().iter().copied()).filter(|k| *k != "masks").collect();
    let parcial: serde_json::Map<String, Value> = entero
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, _)| claves.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let preset = Preset {
        id: String::new(),
        name: String::new(),
        group: String::new(),
        settings: Value::Object(parcial),
        favorite: false,
        builtin: false,
    };
    let mut develop = preset.apply_on(&dst.develop, &dst.develop, t);
    if ajustes.contains(&SettingsGroup::Masks) {
        develop.masks = objetivo.masks.clone();
        for m in &mut develop.masks {
            m.adjust.amount = (m.adjust.amount * t).clamp(0.0, 200.0);
        }
    }
    let d = Develop { develop, ..dst.clone() };
    d.validate()?;
    Ok(Pasted { develop: d, conversion_skipped: false })
}

/// Los ajustes en el JSON de Lightcraft para mezclar (`to_json_for_merge`), con lo que aún omite por defecto escrito: `hdr`
/// (como su `blend_base`) y `profile.camera_local_tone` (DT031).
fn escrito_entero(s: &DevelopSettings) -> Value {
    let mut v = s.to_json_for_merge();
    if let Some(o) = v.as_object_mut() {
        if let Ok(hdr) = serde_json::to_value(s.hdr) {
            o.insert("hdr".into(), hdr);
        }
        if let Some(p) = o.get_mut("profile").and_then(Value::as_object_mut) {
            p.insert("camera_local_tone".into(), Value::Bool(s.profile.camera_local_tone));
        }
    }
    v
}

/// Copia el campo de una clave de grupo de Lightcraft. Una clave que no está aquí (otra revisión de Lightcraft con un
/// grupo nuevo) es un error, no un pegar a medias.
pub(crate) fn copiar_clave(out: &mut DevelopSettings, src: &DevelopSettings, k: &str) -> Result<()> {
    match k {
        "profile" => out.profile = src.profile.clone(),
        "treatment" => out.treatment = src.treatment,
        "wb" => out.wb = src.wb,
        "light" => out.light = src.light,
        "hdr" => out.hdr = src.hdr,
        "curve" => out.curve = src.curve.clone(),
        "color" => out.color = src.color,
        "mixer" => out.mixer = src.mixer,
        "bw_mix" => out.bw_mix = src.bw_mix,
        "point_colors" => out.point_colors = src.point_colors.clone(),
        "grading" => out.grading = src.grading,
        "effects" => out.effects = src.effects,
        "vignette" => out.vignette = src.vignette,
        "grain" => out.grain = src.grain,
        "detail" => out.detail = src.detail,
        "enhance" => out.enhance = src.enhance.clone(),
        "optics" => out.optics = src.optics,
        "geometry" => out.geometry = src.geometry.clone(),
        "crop" => out.crop = src.crop,
        "orientation" => out.orientation = src.orientation,
        "masks" => out.masks = src.masks.clone(),
        "spots" => out.spots = src.spots.clone(),
        "red_eye" => out.red_eye = src.red_eye.clone(),
        "lens_blur" => out.lens_blur = src.lens_blur.clone(),
        "channel_mixer" => out.channel_mixer = src.channel_mixer,
        "calibration" => out.calibration = src.calibration,
        _ => return Err(Error::Internal(format!("la clave «{k}» de un grupo de Lightcraft no se sabe copiar"))),
    }
    Ok(())
}
