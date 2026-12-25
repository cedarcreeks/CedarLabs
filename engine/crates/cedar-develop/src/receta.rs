//! Las recetas de exportación (I13.4, X4, DT038): los parámetros de `app.export` de Lightcraft que caben en §27.2, leídos
//! como los lee Lightcraft (su `ExportOptions::validate` y su `from_json`, `crates/engine/src/export/params.rs`, rev
//! `8bafed2`, MIT o Apache-2.0), con cuatro diferencias aprobadas antes de comparar (DT038): sólo JPEG y TIFF, sin las
//! claves que aún no son de una receta, `bitDepth` 8 o 16, y sin `colorSpace` el espacio del original; y una más desde X8
//! (DT042, 1): una plantilla de nombre o de subcarpeta con una ficha que CedarLabs no sabe llenar es un error. Lo juzga la
//! tabla del oráculo (`engine/fixtures/oraculo_recetas.json`).

use cedar_engine::codec::ExportFormat;
use lightcraft_pipeline::OutputSpace;
use serde_json::{Map, Value, json};

use crate::documento::StandardSpace;
use crate::nombres::{DestinationMode, Naming, clean_subfolder, template_error};
use crate::salida::{
    CopyrightStatus, ExportOptions, MetadataPolicy, Resize, ResizeMode, Rights, SharpenAmount, SharpenFor,
};

/// Las claves de una receta.
pub const RECIPE_PARAMS: &[&str] = &[
    "format",
    "quality",
    "bitDepth",
    "colorSpace",
    "resize",
    "longEdge",
    "shortEdge",
    "width",
    "height",
    "megapixels",
    "percent",
    "fit",
    "dontEnlarge",
    "sharpen",
    "sharpenAmount",
    "metadata",
    "removeLocation",
    "grayIfNeutral",
    "rights",
    "naming",
    "startNumber",
    "destinationMode",
    "subfolder",
];

/// Las claves de `rights` (`RIGHTS_PARAMS` de Lightcraft).
pub const RIGHTS_PARAMS: &[&str] = &["creator", "copyright", "copyrightStatus", "usageTerms", "copyrightUrl"];

/// Las claves de `app.export` de Lightcraft que una receta de CedarLabs aún no admite (diferencia 2 de DT038).
pub const LIGHTCRAFT_ONLY_PARAMS: &[&str] = &[
    "ppi",
    "limitKb",
    "conflict",
    "tiffCompression",
    "pngCompression",
    "dngCompression",
    "watermark",
    "hdr",
    "jxlLossless",
    "jxlEffort",
    "jxlProgressive",
    "addToPhotos",
    "photosAlbum",
    "hdrTransfer",
    "id",
    "ids",
    "path",
    "dir",
    "preset",
    "background",
];

/// Lo que dice una receta: el formato, el espacio (`None`, el del original), las opciones de salida y cómo se llaman los
/// ficheros y adónde van (X8).
#[derive(Clone, Debug, PartialEq)]
pub struct ExportSettings {
    pub format: ExportFormat,
    pub space: Option<StandardSpace>,
    pub options: ExportOptions,
    pub naming: Naming,
}

/// Una receta de fábrica: una de `builtin_presets()` de Lightcraft, con sus parámetros tal cual y el nombre en español.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltinExportRecipe {
    pub name: &'static str,
    /// Su nombre en Lightcraft.
    pub lightcraft: &'static str,
    pub params: Value,
}

/// Las 6 recetas de fábrica de Lightcraft que caben en §27.2 (fuera, «Original + Settings» y DNG), en su orden.
pub fn builtin_export_recipes() -> Vec<BuiltinExportRecipe> {
    let r = |name, lightcraft, params| BuiltinExportRecipe { name, lightcraft, params };
    vec![
        r(
            "JPEG pequeño",
            "JPEG (Small)",
            json!({"format": "jpeg", "quality": 85, "longEdge": 2048, "colorSpace": "srgb"}),
        ),
        r("JPEG grande", "JPEG (Large)", json!({"format": "jpeg", "quality": 92, "longEdge": 0, "colorSpace": "srgb"})),
        r(
            "Instagram: publicación",
            "Instagram Feed",
            json!({"format": "jpeg", "quality": 85, "longEdge": 1080, "colorSpace": "srgb", "sharpen": "screen"}),
        ),
        r(
            "Instagram: historia o reel",
            "Instagram Story / Reel",
            json!({"format": "jpeg", "quality": 85, "longEdge": 1920, "colorSpace": "srgb", "sharpen": "screen"}),
        ),
        r(
            "Web y portafolio",
            "Web / Portfolio",
            json!({"format": "jpeg", "quality": 85, "longEdge": 2048, "colorSpace": "srgb", "metadata": "copyright"}),
        ),
        r(
            "Máster a resolución completa",
            "Full Resolution Master",
            json!({"format": "jpeg", "quality": 95, "longEdge": 0, "colorSpace": "displayP3"}),
        ),
    ]
}

fn texto<'a>(k: &str, v: &'a Value) -> Result<&'a str, String> {
    v.as_str().ok_or_else(|| format!("«{k}» ha de ser un texto"))
}

fn booleano(k: &str, v: &Value) -> Result<bool, String> {
    v.as_bool().ok_or_else(|| format!("«{k}» ha de ser true o false"))
}

impl ExportSettings {
    /// Lee una receta. Lo que el `validate` de Lightcraft rechaza es un error, y lo demás da lo que su `from_json` (DT038).
    pub fn from_params(p: &Value) -> Result<Self, String> {
        let obj = p.as_object().ok_or("una receta es un objeto de parámetros")?;
        // `null` es «no está», como en Lightcraft.
        let get = |k: &str| obj.get(k).filter(|v| !v.is_null());
        for (k, v) in obj {
            if v.is_null() || RECIPE_PARAMS.contains(&k.as_str()) {
                continue;
            }
            return Err(if LIGHTCRAFT_ONLY_PARAMS.contains(&k.as_str()) {
                format!("«{k}» es de Lightcraft, pero aún no de una receta de CedarLabs")
            } else {
                format!("parámetro desconocido «{k}» (los de una receta: {})", RECIPE_PARAMS.join(", "))
            });
        }

        let tiff = match get("format")
            .map(|v| texto("format", v))
            .transpose()?
            .unwrap_or("jpeg")
            .to_ascii_lowercase()
            .as_str()
        {
            "jpeg" | "jpg" => false,
            "tiff" | "tif" => true,
            otro => return Err(format!("formato «{otro}»: CedarLabs exporta JPEG y TIFF (§27.2)")),
        };
        let quality = match get("quality") {
            None => 90,
            Some(v) => {
                v.as_i64().filter(|q| (1..=100).contains(q)).ok_or("«quality» ha de ser un entero de 1 a 100")? as u8
            }
        };
        let bits = match get("bitDepth") {
            None => None,
            Some(v) => Some(v.as_i64().ok_or("«bitDepth» ha de ser 8 o 16")?),
        };
        let format = match (tiff, bits) {
            (false, None | Some(8)) => ExportFormat::Jpeg { quality },
            (true, Some(8)) => ExportFormat::Tiff8,
            (true, None | Some(16)) => ExportFormat::Tiff16,
            (false, Some(b)) => return Err(format!("«bitDepth» {b}: un JPEG es de 8 bits")),
            (true, Some(b)) => return Err(format!("«bitDepth» {b}: un TIFF de CedarLabs es de 8 o 16 bits (§27.2)")),
        };

        let space = match get("colorSpace") {
            None => None,
            Some(v) => {
                let s = texto("colorSpace", v)?;
                if s.eq_ignore_ascii_case("original") {
                    None
                } else {
                    let o = OutputSpace::parse(s).ok_or_else(|| {
                        format!("espacio «{s}»: srgb, displayP3, adobeRgb, proPhoto, rec2020 u original")
                    })?;
                    Some(StandardSpace::ALL.into_iter().find(|e| e.output() == o).ok_or("espacio sin equivalente")?)
                }
            }
        };

        for k in ["longEdge", "shortEdge", "width", "height", "megapixels", "percent"] {
            if let Some(v) = get(k) {
                v.as_f64()
                    .filter(|f| f.is_finite() && (0.0..=1.0e9).contains(f))
                    .ok_or_else(|| format!("«{k}» ha de ser un número de 0 a 1e9"))?;
            }
        }
        if let Some(v) = get("fit") {
            let s = texto("fit", v)?;
            if !["dimensions", "widthHeight"].iter().any(|o| o.eq_ignore_ascii_case(s)) {
                return Err("«fit» ha de ser dimensions o widthHeight".into());
            }
        }
        if let Some(v) = get("dontEnlarge") {
            booleano("dontEnlarge", v)?;
        }
        if let Some(v) = get("resize") {
            let r = v.as_object().ok_or("«resize» ha de ser un objeto {mode, value, height?, dontEnlarge?}")?;
            if let Some(x) = r.keys().find(|x| !matches!(x.as_str(), "mode" | "value" | "height" | "dontEnlarge")) {
                return Err(format!("clave desconocida «{x}» en «resize»"));
            }
            serde_json::from_value::<Resize>(v.clone()).map_err(|e| format!("«resize»: {e}"))?;
        }

        let elegir = |k: &str, parse: fn(&str) -> bool| -> Result<(), String> {
            match get(k) {
                Some(v) if !parse(texto(k, v)?) => Err(format!("valor desconocido en «{k}»")),
                _ => Ok(()),
            }
        };
        elegir("sharpen", |s| SharpenFor::parse(s).is_some())?;
        elegir("sharpenAmount", |s| SharpenAmount::parse(s).is_some())?;
        elegir("metadata", |s| MetadataPolicy::parse(s).is_some())?;
        let remove_location =
            get("removeLocation").map(|v| booleano("removeLocation", v)).transpose()?.unwrap_or(false);
        let rights = get("rights").map(leer_derechos).transpose()?.flatten();
        let metadata = get("metadata").and_then(Value::as_str).and_then(MetadataPolicy::parse).unwrap_or_default();
        let con_derechos = get("rights").and_then(Value::as_object).is_some_and(|r| r.values().any(|v| !v.is_null()));
        if metadata == MetadataPolicy::None && con_derechos {
            return Err(
                "los derechos no se escriben con la política de metadatos «none» (Lightcraft lo rechaza igual)".into(),
            );
        }

        // Nombre, número de inicio, destino y subcarpeta (X8, DT042): su `validate` y su `from_json`, y las fichas.
        for k in ["naming", "subfolder"] {
            if let Some(v) = get(k) {
                texto(k, v)?;
            }
        }
        if let Some(v) = get("startNumber") {
            v.as_i64()
                .filter(|i| (0..=999_999).contains(i))
                .ok_or("«startNumber» ha de ser un entero de 0 a 999999")?;
        }
        if let Some(v) = get("destinationMode") {
            let s = texto("destinationMode", v)?;
            if !["specificFolder", "sameAsOriginal"].iter().any(|o| o.eq_ignore_ascii_case(s)) {
                return Err("«destinationMode» ha de ser specificFolder o sameAsOriginal".into());
            }
        }
        let d = Naming::default();
        let naming = Naming {
            naming: get("naming").and_then(Value::as_str).map_or(d.naming, str::to_string),
            start_number: get("startNumber").and_then(Value::as_u64).map_or(d.start_number, |v| v.min(999_999) as u32),
            destination_mode: get("destinationMode")
                .and_then(Value::as_str)
                .and_then(DestinationMode::parse)
                .unwrap_or(d.destination_mode),
            subfolder: get("subfolder").and_then(Value::as_str).map_or(d.subfolder, |s| {
                // Una plantilla se guarda como se escribió hasta llenar sus fichas (un `{date:%Y/%m}` lleva su `/`).
                if s.contains('{') { s.to_string() } else { clean_subfolder(s) }
            }),
        };
        if let Some(e) = template_error(&naming.naming, false) {
            return Err(format!("«naming»: {e}"));
        }
        if let Some(e) = template_error(&naming.subfolder, true) {
            return Err(format!("«subfolder»: {e}"));
        }

        let options = ExportOptions {
            resize: resize_from_params(obj),
            sharpen: get("sharpen").and_then(Value::as_str).and_then(SharpenFor::parse).unwrap_or_default(),
            sharpen_amount: get("sharpenAmount")
                .and_then(Value::as_str)
                .and_then(SharpenAmount::parse)
                .unwrap_or_default(),
            metadata,
            remove_location,
            gray_if_neutral: get("grayIfNeutral").map(|v| booleano("grayIfNeutral", v)).transpose()?.unwrap_or(false),
            rights,
        };
        Ok(Self { format, space, options, naming })
    }

    /// Los parámetros de la receta, con los nombres de Lightcraft y todo explícito: el formato y su calidad o profundidad,
    /// el espacio (`original` si es el del original), el tamaño (`longEdge: 0` a resolución completa, como el `to_json` de
    /// Lightcraft), el enfoque, los metadatos y los derechos; y el nombre, el número de inicio, el destino y la subcarpeta
    /// sólo si no son los de siempre, para que una receta de antes de X8 se escriba igual. `from_params` lo lee de vuelta
    /// igual.
    pub fn to_params(&self) -> Value {
        let mut o = Map::new();
        match self.format {
            ExportFormat::Jpeg { quality } => {
                o.insert("format".into(), "jpeg".into());
                o.insert("quality".into(), quality.into());
            }
            ExportFormat::Tiff8 | ExportFormat::Tiff16 => {
                o.insert("format".into(), "tiff".into());
                o.insert("bitDepth".into(), (if self.format == ExportFormat::Tiff8 { 8 } else { 16 }).into());
            }
        }
        let espacio = self.space.map_or(json!("original"), |s| serde_json::to_value(s.output()).unwrap_or_default());
        o.insert("colorSpace".into(), espacio);
        match &self.options.resize {
            None => {
                o.insert("longEdge".into(), 0.into());
            }
            Some(r) => {
                o.insert("resize".into(), serde_json::to_value(r).unwrap_or_default());
                o.insert("dontEnlarge".into(), r.dont_enlarge.into());
            }
        }
        o.insert("sharpen".into(), valor(&self.options.sharpen));
        o.insert("sharpenAmount".into(), valor(&self.options.sharpen_amount));
        o.insert("metadata".into(), valor(&self.options.metadata));
        o.insert("removeLocation".into(), self.options.remove_location.into());
        // Es de CedarLabs, y sólo va si está puesta: una receta de antes se escribe igual.
        if self.options.gray_if_neutral {
            o.insert("grayIfNeutral".into(), true.into());
        }
        if let Some(r) = &self.options.rights {
            o.insert("rights".into(), serde_json::to_value(r).unwrap_or_default());
        }
        let (n, d) = (&self.naming, Naming::default());
        if n.naming != d.naming {
            o.insert("naming".into(), n.naming.clone().into());
        }
        if n.start_number != d.start_number {
            o.insert("startNumber".into(), n.start_number.into());
        }
        if n.destination_mode != d.destination_mode {
            o.insert("destinationMode".into(), valor(&n.destination_mode));
        }
        if n.subfolder != d.subfolder {
            o.insert("subfolder".into(), n.subfolder.clone().into());
        }
        Value::Object(o)
    }
}

fn valor<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or_default()
}

/// `rights`, como lo validan y lo leen Lightcraft: sólo sus claves (una desconocida es un error aunque valga `null`),
/// textos sin NUL y un estado que entienda su `parse`; si no cambia nada, `None`.
fn leer_derechos(v: &Value) -> Result<Option<Rights>, String> {
    let obj = v
        .as_object()
        .ok_or("«rights» ha de ser un objeto {creator?, copyright?, copyrightStatus?, usageTerms?, copyrightUrl?}")?;
    for (k, x) in obj {
        if !RIGHTS_PARAMS.contains(&k.as_str()) {
            return Err(format!("clave desconocida «{k}» en «rights» ({})", RIGHTS_PARAMS.join(", ")));
        }
        if x.is_null() {
            continue;
        }
        if k == "copyrightStatus" {
            x.as_str()
                .and_then(CopyrightStatus::parse)
                .ok_or("«rights.copyrightStatus» ha de ser unknown, copyrighted o publicDomain")?;
        } else if texto(k, x).map_err(|_| format!("«rights.{k}» ha de ser un texto"))?.contains('\0') {
            return Err(format!("«rights.{k}» no puede llevar un carácter NUL"));
        }
    }
    let t = |k: &str| obj.get(k).and_then(Value::as_str).map(str::to_string);
    let r = Rights {
        creator: t("creator"),
        copyright: t("copyright"),
        copyright_status: obj.get("copyrightStatus").and_then(Value::as_str).and_then(CopyrightStatus::parse),
        usage_terms: t("usageTerms"),
        copyright_url: t("copyrightUrl"),
    };
    Ok((!r.is_empty()).then_some(r))
}

/// El tamaño de una receta: `resize_from_json` de Lightcraft, tal cual.
fn resize_from_params(p: &Map<String, Value>) -> Option<Resize> {
    let f = |k: &str| p.get(k).and_then(Value::as_f64).filter(|v| *v > 0.0);
    let dont_enlarge = p.get("dontEnlarge").and_then(Value::as_bool).unwrap_or(true);
    if let Some(r) = p.get("resize").filter(|v| v.is_object()) {
        let r: Resize = serde_json::from_value(r.clone()).ok()?;
        return (r.value > 0.0).then_some(Resize {
            dont_enlarge: p.get("dontEnlarge").and_then(Value::as_bool).unwrap_or(r.dont_enlarge),
            ..r
        });
    }
    let r = |mode, value: f64| Resize { mode, value: value.min(65_535.0) as f32, height: 0, dont_enlarge };
    // `fit: widthHeight` ata cada lado a su número; por defecto vale en cualquier orientación.
    let bound = p.get("fit").and_then(Value::as_str).is_some_and(|fit| fit.eq_ignore_ascii_case("widthHeight"));
    Some(match (f("width"), f("height")) {
        (Some(w), Some(h)) => Resize {
            height: h.min(65_535.0) as u32,
            ..r(if bound { ResizeMode::WidthHeight } else { ResizeMode::Dimensions }, w)
        },
        (Some(w), None) => r(ResizeMode::Width, w),
        (None, Some(h)) => r(ResizeMode::Height, h),
        (None, None) => {
            if let Some(v) = f("longEdge") {
                r(ResizeMode::LongEdge, v)
            } else if let Some(v) = f("shortEdge") {
                r(ResizeMode::ShortEdge, v)
            } else if let Some(v) = f("megapixels") {
                r(ResizeMode::Megapixels, v)
            } else {
                let v = f("percent")?;
                r(ResizeMode::Percent, v)
            }
        }
    })
}
