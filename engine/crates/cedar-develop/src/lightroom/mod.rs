//! Presets de Lightroom y de Camera Raw (Photoshop), en los dos sentidos (T047). Comparten formato: `.xmp` con campos `crs:`
//! y, antes de 2018, `.lrtemplate`. También se lee el revelado que lleva dentro una foto (los «DNG presets» del móvil).
//!
//! Leer sigue a Lightcraft (`crates/engine/src/crs.rs` y `preset_import.rs`, rev `8bafed2`, MIT o Apache-2.0), con la tabla de
//! [`tabla`] y estas diferencias: el balance de CedarLabs va siempre respecto al de la foto, también en un RAW (T067), así que uno
//! en kelvin no se aplica y se dice; y las máscaras, los retoques, el recorte y los perfiles no se traen, y también se dicen.
//! Escribir es de CedarLabs: Lightcraft no lo hace. La regla de los dos sentidos es que **nada se pierde en silencio**: lo que
//! no cabe sale en `perdido` o en `no_caben`. Los ajustes guardados de una máscara los lee [`locales`].

mod locales;
mod lua;
mod tabla;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use cedar_engine::{Error, Result};
use lightcraft_meta::XmpValue;
use serde_json::{Map, Value, json};

use crate::{Develop, Material};
pub use locales::LOCALES;
pub use tabla::TABLA;

type Campos = BTreeMap<String, Vec<String>>;

/// Lo más que se lee de un fichero: un preset pesa unos kB, y una foto con ajustes, lo que la foto.
pub const MAX_BYTES: u64 = 512 << 20;

/// Un preset leído: sus ajustes parciales (la forma de [`crate::presets::PresetFabrica::ajustes`]) y lo que no se pudo traer.
#[derive(Debug, Clone, PartialEq)]
pub struct PresetLeido {
    pub nombre: String,
    pub grupo: Option<String>,
    pub ajustes: Value,
    pub perdido: Vec<String>,
    /// Es de una máscara y no de toda la foto (T071): `ajustes` son los de [`crate::mascaras::ajustes`].
    pub de_mascara: bool,
}

/// Un preset escrito para Lightroom y Camera Raw, y lo que no cabe en él.
#[derive(Debug, Clone, PartialEq)]
pub struct PresetEscrito {
    pub xmp: String,
    pub no_caben: Vec<String>,
}

/// Campos que describen el fichero y no ajustan nada (los de Lightcraft).
const NO_AJUSTAN: &[&str] = &[
    "Version",
    "ProcessVersion",
    "Name",
    "ShortName",
    "Group",
    "UUID",
    "PresetType",
    "SupportsAmount",
    "SupportsAmount2",
    "SupportsColor",
    "SupportsMonochrome",
    "SupportsHighDynamicRange",
    "SupportsNormalDynamicRange",
    "SupportsSceneReferred",
    "SupportsOutputReferred",
    "CameraModelRestriction",
    "Copyright",
    "ContactInfo",
    "HasSettings",
    "AlreadyApplied",
    "RawFileName",
    "Cluster",
    "RequiresRGBTables",
    "SortName",
    "Description",
    "CropConstrainToWarp",
    "CropConstrainToUnitSquare",
    "OverrideLookVignette",
    "AsShotTemperature",
    "AsShotTint",
    "CompatibleVersion",
    "CameraProfileDigest",
    "LensProfileDigest",
    "LensProfileName",
    "LensProfileFilename",
    "LensProfileIsEmbedded",
    "LensProfileSetup",
];

/// Cómo se llama en la app lo que no se trae, por su campo; el resto sale con el nombre de Lightroom.
const PERDIDOS: &[(&str, &str)] = &[
    ("MaskGroupBasedCorrections", "Máscaras"),
    ("PaintBasedCorrections", "Máscaras"),
    ("GradientBasedCorrections", "Máscaras"),
    ("CircularGradientBasedCorrections", "Máscaras"),
    ("RetouchAreas", "Retoques"),
    ("RetouchInfo", "Retoques"),
    ("RedEyeInfo", "Ojos rojos"),
    ("PointColors", "Color puntual"),
    ("LensBlur", "Desenfoque de lente"),
];

/// Cómo se llama lo que no cabe en un preset de Lightroom, por su grupo en el revelado.
const NO_CABEN: &[(&str, &str)] = &[
    ("channel_mixer", "Mezclador de canales"),
    ("profile", "Perfil creativo"),
    ("negative", "Conversión del negativo"),
    ("masks", "Máscaras"),
    ("spots", "Retoques"),
    ("red_eye", "Ojos rojos"),
    ("crop", "Recorte"),
    ("orientation", "Giro"),
];

/// Los campos de un preset, y cuáles se han leído ya: lo que quede sin leer se dice.
struct Lector<'a> {
    campos: &'a Campos,
    leidos: BTreeSet<&'static str>,
    ajustes: Value,
    perdido: Vec<String>,
}

/// Un número de Lightroom: con signo, como fracción o decimal; `-999999` es «sin valor».
fn numero(s: &str) -> Option<f64> {
    let s = s.trim();
    let s = s.strip_prefix('+').unwrap_or(s);
    let v = match s.split_once('/') {
        Some((n, d)) => {
            let (n, d) = (n.trim().parse::<f64>().ok()?, d.trim().parse::<f64>().ok()?);
            (d != 0.0).then_some(n / d)?
        }
        None => s.parse::<f64>().ok()?,
    };
    (v.is_finite() && v != -999_999.0).then_some(v)
}

/// Pone `v` en la ruta con puntos de un objeto, creando los de en medio.
fn poner(out: &mut Value, ruta: &str, v: Value) {
    let mut cur = out;
    let mut partes = ruta.split('.').peekable();
    while let Some(p) = partes.next() {
        let Value::Object(m) = cur else { return };
        if partes.peek().is_none() {
            m.insert(p.to_string(), v);
            return;
        }
        cur = m.entry(p.to_string()).or_insert_with(|| Value::Object(Map::new()));
    }
}

/// La temperatura relativa de Lightroom (−100 a 100, la de un JPEG) en los kelvin de la escala relativa del revelado, donde
/// 6500 es «como se hizo». La cuenta es de Lightcraft (`rel_to_kelvin`).
fn relativa_a_kelvin(r: f64) -> f64 {
    1e6 / (1e6 / 6500.0 - r.clamp(-100.0, 100.0) * 0.8)
}

/// La inversa de [`relativa_a_kelvin`].
fn kelvin_a_relativa(k: f64) -> f64 {
    ((1e6 / 6500.0 - 1e6 / k) / 0.8).clamp(-100.0, 100.0)
}

impl<'a> Lector<'a> {
    fn texto(&mut self, campo: &'static str) -> Option<&'a str> {
        let v = self.campos.get(&format!("crs:{campo}"))?;
        self.leidos.insert(campo);
        v.first().map(|s| s.trim()).filter(|s| !s.is_empty())
    }

    /// El número de un campo. Uno que no se entiende no cuenta como leído: sale en lo perdido.
    fn num(&mut self, campo: &'static str) -> Option<f64> {
        let v = numero(self.campos.get(&format!("crs:{campo}"))?.first()?)?;
        self.leidos.insert(campo);
        Some(v)
    }

    fn si(&mut self, campo: &'static str) -> Option<bool> {
        self.texto(campo).map(|s| s.eq_ignore_ascii_case("true") || s == "1")
    }

    /// Una curva de puntos «x, y» de 0 a 255. La recta es «sin curva».
    fn curva(&mut self, campo: &'static str) -> Option<Value> {
        let puntos: Option<Vec<(f64, f64)>> = self
            .campos
            .get(&format!("crs:{campo}"))?
            .iter()
            .map(|p| p.split_once(',').and_then(|(x, y)| Some((numero(x)?, numero(y)?))))
            .collect();
        let puntos = puntos.filter(|p| p.len() >= 2)?;
        self.leidos.insert(campo);
        if puntos == [(0.0, 0.0), (255.0, 255.0)] {
            return Some(json!([]));
        }
        let de = |v: f64| (v / 255.0).clamp(0.0, 1.0);
        Some(puntos.iter().map(|(x, y)| json!({"x": de(*x), "y": de(*y)})).collect())
    }

    fn poner(&mut self, ruta: &str, v: Value) {
        poner(&mut self.ajustes, ruta, v);
    }

    fn leer(&mut self) {
        // Los deslizadores de luz, según la versión del proceso: Lightroom sólo usa un juego y a veces escribe los dos.
        let hay_2012 = self.campos.keys().any(|k| k.ends_with("2012"));
        let antiguo = self.num("ProcessVersion").map_or(!hay_2012, |v| v < 6.6);
        for (campo, ruta) in TABLA {
            if let Some(v) = self.num(campo)
                && !(antiguo && campo.ends_with("2012"))
            {
                self.poner(ruta, json!(v));
            }
        }
        type Paso = fn(f64) -> f64;
        let viejos: [(&'static str, &str, Paso); 7] = [
            ("Exposure", "light.exposure", |v| v),
            ("Contrast", "light.contrast", |v| v - 25.0),
            ("HighlightRecovery", "light.highlights", |v| -v),
            ("FillLight", "light.shadows", |v| v),
            ("Shadows", "light.blacks", |v| -(v - 5.0) * 4.0),
            ("Brightness", "light.whites", |v| (v - 50.0) * 0.6),
            ("Clarity", "effects.clarity", |v| v),
        ];
        for (campo, ruta, f) in viejos {
            if let Some(v) = self.num(campo)
                && antiguo
            {
                self.poner(ruta, json!(f(v).clamp(-100.0, 100.0)));
            }
        }
        if let Some(bn) = self.si("ConvertToGrayscale") {
            self.poner("treatment", json!(if bn { "bw" } else { "color" }));
        }
        self.leer_curvas();
        self.leer_balance();
        if let Some(st) = self.num("PostCropVignetteStyle") {
            let estilo = match st as i64 {
                2 => "colorPriority",
                3 => "paintOverlay",
                _ => "highlightPriority",
            };
            self.poner("vignette.style", json!(estilo));
        }
        if let Some(ca) = self.si("AutoLateralCA") {
            self.poner("optics.remove_ca", json!(ca));
        }
        // Lo que Lightroom sí hace y aquí no se trae: sólo se dice si estaba puesto.
        if self.si("HDREditMode") == Some(true) {
            self.perdido.push("Edición HDR".into());
        }
        if self.si("LensProfileEnable") == Some(true) {
            self.perdido.push("Corrección con el perfil del objetivo".into());
        }
        if self.num("PerspectiveUpright").is_some_and(|u| u != 0.0) {
            self.perdido.push("Enderezado automático (Upright)".into());
        }
        let recorte =
            [("CropLeft", 0.0), ("CropTop", 0.0), ("CropRight", 1.0), ("CropBottom", 1.0), ("CropAngle", 0.0)]
                .map(|(c, neutro)| self.num(c).is_some_and(|v| v != neutro));
        let dicho = self.si("HasCrop");
        if dicho != Some(false) && recorte.contains(&true) {
            self.perdido.push("Recorte".into());
        }
        if let Some(p) = self.texto("CameraProfile")
            && !["Adobe Standard", "Adobe Color", "Embedded", "Default"].contains(&p)
        {
            self.perdido.push(format!("Perfil de cámara «{p}»"));
        }
        if self.campos.keys().any(|k| k.starts_with("crs:Look/") || k == "crs:Look") {
            self.leidos.insert("Look");
            let nombre = self.campos.get("crs:Look/crs:Name").and_then(|v| v.first()).map(|s| s.trim()).unwrap_or("");
            // «Adobe Monochrome» es el blanco y negro de siempre: lo trae `ConvertToGrayscale`.
            if !["", "Adobe Color", "Adobe Standard", "Adobe Monochrome"].contains(&nombre) {
                self.perdido.push(format!("Perfil «{nombre}»"));
            }
        }
    }

    fn leer_curvas(&mut self) {
        let antigua = self.curva("ToneCurve");
        let nueva = self.curva("ToneCurvePV2012");
        let canales =
            [("ToneCurvePV2012Red", "red"), ("ToneCurvePV2012Green", "green"), ("ToneCurvePV2012Blue", "blue")]
                .map(|(c, canal)| (self.curva(c), canal));
        match nueva {
            Some(c) => {
                self.poner("curve.master", c);
                // Lightroom sólo hace caso de las de color si están la general y las tres (medido por Lightcraft).
                if canales.iter().all(|(c, _)| c.is_some()) {
                    for (c, canal) in canales {
                        self.poner(&format!("curve.{canal}"), c.unwrap_or_default());
                    }
                }
            }
            None => {
                if let Some(c) = antigua.filter(|c| c.as_array().is_some_and(|a| !a.is_empty())) {
                    self.poner("curve.master", c);
                }
            }
        }
    }

    /// El balance. Aquí va respecto al de la foto, también en un RAW: vale el relativo (el que Lightroom usa con un JPEG) o
    /// unos kelvin con la referencia de su foto; unos kelvin solos, o «Luz de día», puestos aquí teñirían la foto.
    fn leer_balance(&mut self) {
        let modo = self.texto("WhiteBalance").map(|m| m.to_ascii_lowercase().replace(' ', ""));
        let (abs, tinte_abs) = (self.num("Temperature"), self.num("Tint"));
        let (rel, tinte_rel) = (self.num("IncrementalTemperature"), self.num("IncrementalTint"));
        if modo.as_deref() == Some("asshot") {
            self.poner("wb.mode", json!("asShot"));
            return;
        }
        let referencia = self.num("AsShotTemperature").filter(|k| *k > 0.0);
        let balance = if rel.is_some() || tinte_rel.is_some() {
            Some((relativa_a_kelvin(rel.unwrap_or(0.0)), tinte_rel))
        } else if let (Some(t), Some(r)) = (abs.filter(|t| *t > 0.0), referencia) {
            let tinte_ref = self.num("AsShotTint").unwrap_or(0.0);
            Some((relativa_a_kelvin((1e6 / r - 1e6 / t) / 0.8), tinte_abs.map(|v| v - tinte_ref)))
        } else {
            None
        };
        match (balance, abs, modo.as_deref()) {
            (Some((t, tinte)), _, _) => {
                self.poner("wb.mode", json!("custom"));
                self.poner("wb.temp", json!(t));
                if let Some(v) = tinte {
                    self.poner("wb.tint", json!(v));
                }
            }
            (None, Some(k), _) => self.perdido.push(format!("Balance de {k:.0} K (es para fotos RAW)")),
            (None, None, Some("custom")) if tinte_abs.is_none() => {}
            (None, None, Some("auto")) => self.perdido.push("Balance automático".into()),
            (None, None, Some(_)) => self.perdido.push("Balance de blancos (es para fotos RAW)".into()),
            (None, None, None) if tinte_abs.is_some() => self.perdido.push("Tinte (es para fotos RAW)".into()),
            (None, None, None) => {}
        }
    }

    /// Lo que nadie ha leído, con su nombre: menos lo que describe el fichero y lo que no hace nada (paneles encendidos,
    /// nombres de curva, un color puntual vacío, la fuerza del perfil del objetivo al 100 %).
    fn sin_leer(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (k, v) in self.campos {
            let Some(base) = k.strip_prefix("crs:").map(|k| k.split('/').next().unwrap_or(k)) else { continue };
            let vacio = |nada: &dyn Fn(&str) -> bool| {
                v.iter().all(|s| s.split(',').all(|n| n.trim().is_empty() || nada(n.trim())))
            };
            let callado = NO_AJUSTAN.contains(&base)
                || self.leidos.contains(base)
                || base.starts_with("Enable")
                || base.starts_with("ToneCurveName")
                || matches!(base, "AutoTone" | "AutoGrayscaleMix")
                || (base == "PointColors" && vacio(&|n| n.parse::<f64>().is_ok_and(|x| x == -1.0)))
                || (matches!(base, "LensProfileDistortionScale" | "LensProfileVignettingScale")
                    && vacio(&|n| n == "100"))
                || (!k.contains('/') && vacio(&|_| false));
            if !callado {
                out.push(PERDIDOS.iter().find(|(c, _)| *c == base).map_or(base, |(_, n)| *n).to_string());
            }
        }
        out
    }
}

/// Los ajustes de unos campos `crs:`, y lo que no se pudo traer, sin repetir y en orden.
fn de_campos(campos: &Campos) -> (Value, Vec<String>) {
    let mut l = Lector { campos, leidos: BTreeSet::new(), ajustes: json!({}), perdido: Vec::new() };
    l.leer();
    let mut perdido = std::mem::take(&mut l.perdido);
    perdido.extend(l.sin_leer());
    let mut vistos = BTreeSet::new();
    perdido.retain(|p| vistos.insert(p.clone()));
    (l.ajustes, perdido)
}

/// Los campos `crs:` de un `.lrtemplate`, y su título. Las curvas son listas x1, y1, x2, y2…; lo que no es un valor suelto
/// (máscaras, retoques) queda como «(tabla)», para que se diga.
fn campos_de_lua(raiz: &lua::Lua) -> std::result::Result<Campos, String> {
    use lua::Lua;
    let ajustes = raiz.get("value").and_then(|v| v.get("settings")).ok_or("no lleva ajustes de revelado")?;
    let Lua::Table(_, campos) = ajustes else { return Err("no lleva ajustes de revelado".into()) };
    let suelto = |v: &Lua| match v {
        Lua::Num(n) => Some(format!("{n}")),
        Lua::Bool(b) => Some(if *b { "True" } else { "False" }.to_string()),
        Lua::Str(s) => Some(lua::delocalize(s)),
        _ => None,
    };
    let mut out = Campos::new();
    for (k, v) in campos {
        let clave = format!("crs:{k}");
        match v {
            Lua::Nil => {}
            Lua::Table(_, m) if k == "Look" => {
                for (f, fv) in m {
                    if let Some(s) = suelto(fv) {
                        out.insert(format!("crs:Look/crs:{f}"), vec![s]);
                    }
                }
            }
            Lua::Table(a, m) if a.is_empty() && m.is_empty() => {}
            Lua::Table(a, m) if m.is_empty() && a.iter().all(|x| matches!(x, Lua::Num(_))) => {
                let n: Vec<f64> = a.iter().filter_map(|x| if let Lua::Num(n) = x { Some(*n) } else { None }).collect();
                out.insert(
                    clave,
                    n.chunks(2).map(|c| c.iter().map(f64::to_string).collect::<Vec<_>>().join(", ")).collect(),
                );
            }
            Lua::Table(..) => {
                out.insert(clave, vec!["(tabla)".into()]);
            }
            otro => {
                out.extend(suelto(otro).map(|s| (clave, vec![s])));
            }
        }
    }
    Ok(out)
}

/// Si un valor de XMP no lleva nada dentro.
fn vacio(v: &XmpValue) -> bool {
    match v {
        XmpValue::Text(s) => s.trim().is_empty(),
        XmpValue::Array(l) => l.iter().all(vacio),
        XmpValue::Struct(m) => m.values().all(vacio),
    }
}

/// El paquete XMP que lleva dentro una foto (DNG, JPEG, TIFF).
fn xmp_de_una_foto(bytes: &[u8]) -> Option<String> {
    let i = bytes.windows(10).position(|w| w == b"<x:xmpmeta")?;
    let j = i + bytes[i..].windows(12).position(|w| w == b"</x:xmpmeta>")? + 12;
    Some(String::from_utf8_lossy(&bytes[i..j]).to_string())
}

/// Como [`leer`], de un fichero del disco. Uno de más de [`MAX_BYTES`] no se abre.
pub fn leer_fichero(ruta: &std::path::Path) -> Result<PresetLeido> {
    let mal = |e: std::io::Error| Error::Io(format!("{}: {e}", ruta.display()));
    let n = std::fs::metadata(ruta).map_err(mal)?.len();
    if n > MAX_BYTES {
        return Err(Error::Decode(format!("«{}» pesa {} MB: no es un preset", ruta.display(), n >> 20)));
    }
    leer(&ruta.file_name().unwrap_or_default().to_string_lossy(), &std::fs::read(ruta).map_err(mal)?)
}

/// Lee un preset de Lightroom o de Camera Raw: `.xmp`, `.lrtemplate`, o una foto con sus ajustes dentro (de ella no se traen
/// ni el balance ni la perspectiva, que son suyos). Sin ningún ajuste que se entienda, un error.
pub fn leer(fichero: &str, bytes: &[u8]) -> Result<PresetLeido> {
    let ruta = std::path::Path::new(fichero);
    let tallo = ruta.file_stem().map_or_else(|| "Preset".into(), |s| s.to_string_lossy().to_string());
    let ext = ruta.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let mal = |que: String| Error::Decode(format!("«{tallo}»: {que}"));
    let foto = matches!(ext.as_str(), "dng" | "jpg" | "jpeg" | "tif" | "tiff");
    let limpio = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let sin_nada = |que: &str, perdido: &[String]| {
        mal(if perdido.is_empty() {
            que.into()
        } else {
            format!("sólo lleva lo que CedarLabs no tiene: {}", perdido.join(", "))
        })
    };
    let de_mascara = |titulo: Option<String>, grupo, (a, perdido): (Map<String, Value>, Vec<String>)| {
        let a = crate::mascaras::ajustes(&Value::Object(a))?;
        if a.is_empty() {
            return Err(sin_nada("no ajusta nada", &perdido));
        }
        let nombre = limpio(titulo).unwrap_or_else(|| tallo.clone());
        Ok(PresetLeido { nombre, grupo: limpio(grupo), ajustes: Value::Object(a), perdido, de_mascara: true })
    };
    let (titulo, campos) = match ext.as_str() {
        "lrtemplate" => {
            let raiz = lua::parse_lua(String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}')).map_err(mal)?;
            let titulo = locales::titulo(&raiz);
            if let Some(l) = locales::de_lua(&raiz) {
                return de_mascara(titulo, None, l);
            }
            (titulo, campos_de_lua(&raiz).map_err(mal)?)
        }
        "xmp" | "dng" | "jpg" | "jpeg" | "tif" | "tiff" => {
            let texto = if foto {
                xmp_de_una_foto(bytes).ok_or_else(|| mal("la foto no lleva ajustes dentro".into()))?
            } else {
                String::from_utf8_lossy(bytes).to_string()
            };
            let d = lightcraft_meta::parse_xmp(texto.trim_start_matches('\u{feff}')).map_err(|e| mal(e.to_string()))?;
            let primero = |k: &str| d.properties.get(k).and_then(|v| v.first()).cloned();
            let nombre = primero("crs:Name");
            // Uno que no dice de qué es y lleva ajustes de los dos es de revelado: sus campos locales se dicen.
            if !foto
                && let Some(l) = locales::de_xmp(&d)
                && (primero("crs:PresetType").is_some() || de_campos(&d.properties).0 == json!({}))
            {
                return de_mascara(nombre, primero("crs:Group"), l);
            }
            let mut campos = d.properties;
            // De una lista de estructuras (máscaras, retoques) `properties` sólo dice «» y lo de dentro está en `values`: sin
            // esto se perdería sin decirlo.
            for (k, v) in &d.values {
                if k.starts_with("crs:")
                    && !vacio(v)
                    && campos.get(k).is_some_and(|c| c.iter().all(|s| s.trim().is_empty()))
                {
                    campos.insert(k.clone(), vec!["(estructura)".into()]);
                }
            }
            (nombre, campos)
        }
        _ => return Err(Error::UnsupportedFormat(format!("«{fichero}» no es un preset .xmp ni .lrtemplate"))),
    };
    let (mut ajustes, mut perdido) = de_campos(&campos);
    if foto && let Some(o) = ajustes.as_object_mut() {
        if o.remove("wb").is_some_and(|w| w["mode"] == "custom") {
            perdido.push("Balance de blancos (el de esa foto)".into());
        }
        if o.remove("geometry")
            .is_some_and(|g| g.as_object().is_some_and(|g| g.values().any(|v| v != 0.0 && v != 100.0)))
        {
            perdido.push("Perspectiva (la de esa foto)".into());
        }
    }
    if ajustes.as_object().is_none_or(Map::is_empty) {
        return Err(sin_nada("no lleva ajustes de revelado", &perdido));
    }
    Ok(PresetLeido {
        nombre: limpio(titulo).unwrap_or(tallo),
        grupo: limpio(campos.get("crs:Group").and_then(|v| v.first()).cloned()),
        ajustes,
        perdido,
        de_mascara: false,
    })
}

/// Cuántos decimales guarda Lightroom de un control: casi todos van de uno en uno.
fn decimales(ruta: &str) -> usize {
    match ruta {
        "light.exposure" => 2,
        "detail.sharpen_radius" | "geometry.rotate" => 1,
        _ => 0,
    }
}

/// Un número como lo escribe Lightroom: redondeado a su paso y, si el control va a los dos lados del cero, con su signo.
fn escrito(ruta: &str, v: f64) -> String {
    let d = decimales(ruta);
    let sin_signo = ruta.starts_with("grain.")
        || ruta.starts_with("detail.")
        || ruta.starts_with("curve.split_")
        || ruta.starts_with("optics.defringe_")
        || ruta.ends_with(".hue") && ruta.starts_with("grading.")
        || ruta.ends_with(".sat") && ruta.starts_with("grading.")
        || matches!(
            ruta,
            "grading.blending"
                | "vignette.midpoint"
                | "vignette.feather"
                | "vignette.highlights"
                | "optics.vignetting_midpoint"
                | "geometry.scale"
        );
    let s = format!("{v:.d$}");
    let s = if s.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') {
        s.trim_start_matches('-').to_string()
    } else {
        s
    };
    if !sin_signo && !s.starts_with('-') && s.chars().any(|c| ('1'..='9').contains(&c)) { format!("+{s}") } else { s }
}

fn xml(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            c => c.to_string(),
        })
        .collect()
}

/// Las hojas de un objeto, con su ruta. Una lista (una curva, unas máscaras) es una hoja.
fn hojas(v: &Value, ruta: &str, out: &mut Vec<(String, Value)>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                hojas(x, &if ruta.is_empty() { k.clone() } else { format!("{ruta}.{k}") }, out);
            }
        }
        _ => out.push((ruta.to_string(), v.clone())),
    }
}

/// Los puntos de una curva como los guarda Lightroom, de 0 a 255 y sin dos en la misma x.
fn puntos(v: &Value) -> Option<Vec<(i64, i64)>> {
    let mut out: Vec<(i64, i64)> = Vec::new();
    for p in v.as_array()? {
        let (x, y) = ((p["x"].as_f64()? * 255.0).round() as i64, (p["y"].as_f64()? * 255.0).round() as i64);
        if out.last().is_none_or(|u| u.0 < x) {
            out.push((x, y));
        }
    }
    Some(if out.len() < 2 { vec![(0, 0), (255, 255)] } else { out })
}

/// Escribe unos ajustes parciales como un preset `.xmp` de Lightroom y Camera Raw. Lo que allí no existe sale en `no_caben`.
pub fn escribir(nombre: &str, grupo: &str, ajustes: &Value) -> Result<PresetEscrito> {
    let mut lista = Vec::new();
    hojas(ajustes, "", &mut lista);
    let mut atributos: Vec<(&str, String)> = Vec::new();
    let mut curvas: BTreeMap<&str, Vec<(i64, i64)>> = BTreeMap::new();
    let mut no_caben: Vec<String> = Vec::new();
    let (mut temp, mut tinte, mut modo) = (None, None, None);
    for (ruta, v) in &lista {
        let campo = TABLA.iter().find(|(_, r)| r == ruta).map(|(c, _)| *c);
        match (ruta.as_str(), campo, v) {
            (_, Some(c), Value::Number(n)) => atributos.push((c, escrito(ruta, n.as_f64().unwrap_or(0.0)))),
            ("treatment", _, Value::String(t)) => {
                atributos.push(("ConvertToGrayscale", if t == "bw" { "True" } else { "False" }.into()));
            }
            ("curve.master" | "curve.red" | "curve.green" | "curve.blue", _, _) => {
                let canal =
                    ["master", "red", "green", "blue"].into_iter().find(|c| ruta.ends_with(c)).unwrap_or("master");
                curvas.insert(
                    canal,
                    puntos(v).ok_or_else(|| Error::InvalidEdit(format!("la curva «{ruta}» no son puntos")))?,
                );
            }
            ("wb.mode", _, Value::String(m)) => modo = Some(m.as_str()),
            ("wb.temp", _, Value::Number(n)) => temp = n.as_f64(),
            ("wb.tint", _, Value::Number(n)) => tinte = n.as_f64(),
            ("vignette.style", _, Value::String(s)) => {
                let n = match s.as_str() {
                    "colorPriority" => "2",
                    "paintOverlay" => "3",
                    _ => "1",
                };
                atributos.push(("PostCropVignetteStyle", n.into()));
            }
            ("optics.remove_ca", _, Value::Bool(b)) => {
                atributos.push(("AutoLateralCA", if *b { "1" } else { "0" }.into()))
            }
            _ => {
                let grupo = ruta.split('.').next().unwrap_or(ruta);
                let n = NO_CABEN.iter().find(|(g, _)| *g == grupo).map_or(ruta.as_str(), |(_, n)| *n);
                if !no_caben.iter().any(|x| x == n) {
                    no_caben.push(n.to_string());
                }
            }
        }
    }
    match (modo, temp, tinte) {
        (None, None, None) => {}
        (Some("asShot"), _, _) => atributos.push(("WhiteBalance", "As Shot".into())),
        (_, t, ti) if t.is_some() || ti.is_some() => {
            atributos.push(("WhiteBalance", "Custom".into()));
            atributos.push(("IncrementalTemperature", escrito("wb.temp", t.map_or(0.0, kelvin_a_relativa))));
            atributos.push(("IncrementalTint", escrito("wb.tint", ti.unwrap_or(0.0))));
            no_caben.push("Balance de blancos en fotos RAW (sólo vale para JPEG y TIFF)".into());
            if t.is_some_and(|k| (relativa_a_kelvin(kelvin_a_relativa(k)) - k).abs() > 1.0)
                || ti.is_some_and(|v| v.abs() > 100.0)
            {
                no_caben.push("Un balance de blancos tan extremo (sale el más cercano)".into());
            }
        }
        _ => no_caben.push("Balance de blancos".into()),
    }
    if atributos.is_empty() && curvas.is_empty() {
        return Err(Error::InvalidEdit(if no_caben.is_empty() {
            "no hay ningún ajuste que exportar".into()
        } else {
            format!("nada de esto existe en Lightroom: {}", no_caben.join(", "))
        }));
    }
    Ok(PresetEscrito { xmp: paquete(nombre, grupo, &atributos, &curvas), no_caben })
}

/// Un identificador de 32 cifras hexadecimales que sale del nombre y de lo que lleva (FNV-1a de 128 bits): el mismo preset
/// da siempre el mismo, y Lightroom no lo duplica al volver a importarlo.
fn uuid(partes: &[&str]) -> String {
    let mut h: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for b in partes.iter().flat_map(|p| p.bytes().chain([0])) {
        h = (h ^ b as u128).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
    format!("{h:032X}")
}

fn paquete(
    nombre: &str,
    grupo: &str,
    atributos: &[(&str, String)],
    curvas: &BTreeMap<&str, Vec<(i64, i64)>>,
) -> String {
    let mut cuerpo = String::new();
    for (c, v) in atributos {
        let _ = write!(cuerpo, "\n   crs:{c}=\"{}\"", xml(v));
    }
    let mut listas = String::new();
    if !curvas.is_empty() {
        // Las cuatro, siempre: con la general y sin alguna de color, Lightroom no lee ninguna de color.
        for (canal, campo) in [("master", ""), ("red", "Red"), ("green", "Green"), ("blue", "Blue")] {
            let recta = vec![(0, 0), (255, 255)];
            let _ = write!(listas, "   <crs:ToneCurvePV2012{campo}>\n    <rdf:Seq>\n");
            for (x, y) in curvas.get(canal).unwrap_or(&recta) {
                let _ = writeln!(listas, "     <rdf:li>{x}, {y}</rdf:li>");
            }
            let _ = write!(listas, "    </rdf:Seq>\n   </crs:ToneCurvePV2012{campo}>\n");
        }
        cuerpo.push_str("\n   crs:ToneCurveName2012=\"Custom\"");
    }
    let id = uuid(&[nombre, &cuerpo, &listas]);
    let alt = |campo: &str, texto: &str| {
        format!(
            "   <crs:{campo}>\n    <rdf:Alt>\n     <rdf:li xml:lang=\"x-default\">{}</rdf:li>\n    </rdf:Alt>\n   </crs:{campo}>\n",
            xml(texto)
        )
    };
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="CedarLabs">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   crs:PresetType="Normal"
   crs:Cluster=""
   crs:UUID="{id}"
   crs:SupportsAmount="True"
   crs:SupportsColor="True"
   crs:SupportsMonochrome="True"
   crs:SupportsHighDynamicRange="True"
   crs:SupportsNormalDynamicRange="True"
   crs:SupportsSceneReferred="True"
   crs:SupportsOutputReferred="True"
   crs:CameraModelRestriction=""
   crs:Copyright=""
   crs:ContactInfo=""
   crs:Version="15.0"
   crs:ProcessVersion="11.0"{cuerpo}
   crs:HasSettings="True">
{}{}{}</rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#,
        alt("Name", nombre),
        alt("Group", grupo),
        format_args!("{listas}  ")
    )
}

/// Lo que un revelado cambia frente al de partida, como ajustes parciales: lo que se exporta de una foto.
pub fn cambios(d: &Develop) -> Value {
    let (mut a, mut b) = (Vec::new(), Vec::new());
    hojas(&d.visible().develop.to_json_for_merge(), "", &mut a);
    // el proceso no es un ajuste: con el suyo, el de una foto de antes no sale como un cambio
    let de_partida =
        lightcraft_develop::DevelopSettings { process: d.develop.process, ..crate::documento::por_defecto() };
    hojas(&de_partida.to_json_for_merge(), "", &mut b);
    let neutro: BTreeMap<_, _> = b.into_iter().collect();
    let mut out = json!({});
    for (ruta, v) in a {
        if neutro.get(&ruta) != Some(&v) {
            poner(&mut out, &ruta, v);
        }
    }
    out
}

/// Exporta el revelado de una foto. La conversión de un negativo no existe en Lightroom: se dice.
pub fn escribir_revelado(nombre: &str, grupo: &str, d: &Develop) -> Result<PresetEscrito> {
    let mut e = escribir(nombre, grupo, &cambios(d))?;
    let negativo = NO_CABEN[2].1;
    if matches!(d.interpretation.material, Material::NegativeBw | Material::NegativeColour)
        && !e.no_caben.iter().any(|x| x == negativo)
    {
        e.no_caben.push(negativo.into());
    }
    Ok(e)
}
