//! Los ajustes de máscara guardados de Lightroom (`.lrtemplate` de tipo `LocalizedAdjustmentPreset`) y de Camera Raw (`.xmp` con
//! campos `crs:Local…`), para ponerlos en una máscara de aquí (T071, DT144).
//!
//! Sigue a Lightcraft (`crates/engine/src/cmd/mask_effect_files.rs` y `crs_masks.rs`, rev `3fce8cc`, MIT o Apache-2.0). Él guarda
//! con el preset lo que no tiene; aquí se dice, como en los de revelado.

use std::collections::{BTreeMap, BTreeSet};

use lightcraft_meta::{XmpData, XmpValue};
use serde_json::{Map, Value, json};

use super::lua::{self, Lua};

/// Campo de Lightroom → el nuestro, y por cuánto se multiplica lo guardado. Los del proceso de 2012 van antes: mandan ellos.
pub const LOCALES: &[(&str, &str, f64)] = &[
    ("LocalExposure2012", "exposure", 4.0),
    ("LocalContrast2012", "contrast", 100.0),
    ("LocalHighlights2012", "highlights", 100.0),
    ("LocalShadows2012", "shadows", 100.0),
    ("LocalWhites2012", "whites", 100.0),
    ("LocalBlacks2012", "blacks", 100.0),
    ("LocalClarity2012", "clarity", 100.0),
    ("LocalTexture", "texture", 100.0),
    ("LocalDehaze", "dehaze", 100.0),
    ("LocalTemperature", "temp", 100.0),
    ("LocalTint", "tint", 100.0),
    ("LocalSaturation", "saturation", 100.0),
    ("LocalHue", "hue", 100.0),
    ("LocalSharpness", "sharpness", 100.0),
    ("LocalLuminanceNoise", "noise", 100.0),
    ("LocalMoire", "moire", 100.0),
    ("LocalDefringe", "defringe", 100.0),
    ("LocalToningSaturation", "color_sat", 100.0),
    ("LocalToningHue", "color_hue", 1.0),
    ("LocalExposure", "exposure", 4.0),
    ("LocalContrast", "contrast", 100.0),
    ("LocalClarity", "clarity", 100.0),
];

/// Dónde guarda Camera Raw las correcciones locales de una foto.
const CORRECCIONES: [&str; 4] = [
    "crs:MaskGroupBasedCorrections",
    "crs:GradientBasedCorrections",
    "crs:CircularGradientBasedCorrections",
    "crs:PaintBasedCorrections",
];

/// Cómo se llama lo que lleva un preset y aquí no hay.
fn nombre(campo: &str) -> String {
    let k = campo.trim_start_matches("Local");
    match k.to_ascii_lowercase().as_str() {
        "moire" => "Muaré",
        "grain" => "Grano",
        "brightness" => "Brillo",
        "toningluminance" => "Tinte: luminosidad",
        "pointcolors" => "Color por punto",
        "refinesaturation" | "curverefinesaturation" => "Saturación de la curva",
        "maincurve" | "redcurve" | "greencurve" | "bluecurve" => "Curva",
        _ => k,
    }
    .into()
}

/// Lo que lleva un campo: un número, o algo que no lo es y sólo se puede decir.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Campo {
    Numero(f64),
    Otro,
}

/// Los ajustes de una máscara, como los guarda la biblioteca, y lo que no se trae.
fn traducir(campos: &BTreeMap<String, Campo>) -> (Map<String, Value>, Vec<String>) {
    let mut a = Map::new();
    let mut perdido = BTreeSet::new();
    let mut puestos = BTreeSet::new();
    for (suyo, nuestro, k) in LOCALES {
        match campos.get(*suyo) {
            Some(Campo::Numero(n)) if n.is_finite() => {
                if puestos.insert(*nuestro) {
                    a.insert((*nuestro).into(), json!(n * k));
                }
            }
            Some(_) => _ = perdido.insert(nombre(suyo)),
            None => {}
        }
    }
    for (campo, v) in campos {
        // 100 es «la saturación de la curva, sin cambiar»: va en todos.
        let nada =
            matches!(v, Campo::Numero(n) if n.abs() < 1e-9 || (campo == "LocalCurveRefineSaturation" && *n == 100.0));
        if !nada && !LOCALES.iter().any(|(k, ..)| k == campo) {
            perdido.insert(nombre(campo));
        }
    }
    // Un control que Lightroom tiene y las máscaras de aquí no, o un tinte sin saturación, que no se ve.
    if a.remove("moire").is_some_and(|x| x != 0.0) {
        perdido.insert(nombre("LocalMoire"));
    }
    if a.get("color_sat").and_then(Value::as_f64).is_none_or(|x| x <= 0.0) {
        a.remove("color_hue");
    }
    (a, perdido.into_iter().collect())
}

/// Los de un `.lrtemplate`: `None` si es otra cosa (un preset de revelado).
pub(super) fn de_lua(raiz: &Lua) -> Option<(Map<String, Value>, Vec<String>)> {
    if raiz.get("type").and_then(Lua::str) != Some("LocalizedAdjustmentPreset") {
        return None;
    }
    let Some(Lua::Table(_, campos)) = raiz.get("value") else { return Some(Default::default()) };
    let mut out = BTreeMap::new();
    for (k, v) in campos {
        let mut c = k.chars();
        // `exposure2012` aquí es `LocalExposure2012` en un `.xmp`.
        let campo = c.next().map(|f| format!("Local{}{}", f.to_ascii_uppercase(), c.as_str())).unwrap_or_default();
        let v = match v {
            Lua::Num(n) => Campo::Numero(*n),
            Lua::Nil | Lua::Bool(false) => continue,
            Lua::Str(s) if s.is_empty() => continue,
            Lua::Table(a, m) if a.is_empty() && m.is_empty() => continue,
            _ => Campo::Otro,
        };
        out.insert(campo, v);
    }
    Some(traducir(&out))
}

/// Los de un `.xmp`: `None` si es otra cosa. Manda el tipo que declara el fichero; sólo si no dice ninguno se mira qué lleva.
pub(super) fn de_xmp(d: &XmpData) -> Option<(Map<String, Value>, Vec<String>)> {
    let tipo = d.properties.get("crs:PresetType").and_then(|v| v.first()).map(|t| t.trim()).filter(|t| !t.is_empty());
    if tipo.is_some_and(|t| !t.eq_ignore_ascii_case("local")) {
        return None;
    }
    let mut out = BTreeMap::new();
    let poner = |out: &mut BTreeMap<String, Campo>, k: &str, v: Option<&str>| {
        let Some(campo) = k.strip_prefix("crs:").filter(|n| n.starts_with("Local") && !n.contains('/')) else { return };
        let v = v.map(str::trim).filter(|s| !s.is_empty());
        let v = v.map(|s| s.strip_prefix('+').unwrap_or(s).parse().map_or(Campo::Otro, Campo::Numero));
        if let Some(v) = v {
            out.insert(campo.to_string(), v);
        }
    };
    for (k, v) in &d.properties {
        poner(&mut out, k, v.first().map(String::as_str));
    }
    // Lo que no es un valor suelto (una curva, unos colores) sólo se puede decir.
    for (k, v) in &d.values {
        if !matches!(v, XmpValue::Text(_)) && !super::vacio(v) {
            poner(&mut out, k, Some("(estructura)"));
        }
    }
    if out.is_empty() {
        tipo?;
        let lista = CORRECCIONES.iter().find_map(|c| d.values.get(*c).and_then(|l| l.items().first()));
        if let Some(XmpValue::Struct(m)) = lista {
            for (k, v) in m {
                poner(&mut out, k, v.text().or((!super::vacio(v)).then_some("(estructura)")));
            }
        }
    }
    (tipo.is_some() || !out.is_empty()).then(|| traducir(&out))
}

/// El título de un `.lrtemplate`.
pub(super) fn titulo(raiz: &Lua) -> Option<String> {
    raiz.get("title").or_else(|| raiz.get("internalName")).and_then(Lua::str).map(lua::delocalize)
}
