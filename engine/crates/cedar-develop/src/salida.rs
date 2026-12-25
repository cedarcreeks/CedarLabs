//! El tamaño y el enfoque de salida de la exportación (I13.4, X1 y X2; DT037), copiados de Lightcraft: viven en su crate
//! `engine` (`crates/engine/src/export/options.rs`, `Resize`, y `export/encoding.rs`, `output_sharpen`, rev `8bafed2`), que
//! CedarLabs no enlaza (es la app entera). Copyright (c) 2026 ArtCraft Team and the LightCraft contributors, MIT o
//! Apache-2.0 (`THIRD_PARTY.md`). La aritmética va tal cual; los juzga la tabla que escribe el propio Lightcraft
//! (`engine/herramientas/oraculo_lightcraft`, `tests/salida.rs`), con 0 diferencias.

use serde::{Deserialize, Serialize};

/// Cómo se elige el tamaño de salida (ver [`Resize`]). Los nombres en JSON, los de Lightcraft.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResizeMode {
    /// `value` = el lado largo, en píxeles.
    #[default]
    LongEdge,
    /// `value` = el lado corto.
    ShortEdge,
    /// `value` = el ancho.
    Width,
    /// `value` = el alto.
    Height,
    /// Dentro de `value` de ancho por `height` de alto, tal como está la foto.
    WidthHeight,
    /// Dentro de `value × height`, gire como gire la foto (el lado largo, en el mayor de los dos).
    Dimensions,
    /// `value` = megapíxeles.
    Megapixels,
    /// `value` = porcentaje del tamaño completo.
    Percent,
}

/// El tamaño de salida: un modo, su valor (o sus dos valores) y si una foto más pequeña se queda en el suyo.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Resize {
    pub mode: ResizeMode,
    pub value: f32,
    /// La segunda medida de [`ResizeMode::Dimensions`] y [`ResizeMode::WidthHeight`].
    pub height: u32,
    /// No pasar nunca del tamaño propio de la foto (recortada).
    pub dont_enlarge: bool,
}

impl Default for Resize {
    fn default() -> Self {
        Self { mode: ResizeMode::LongEdge, value: 2048.0, height: 2048, dont_enlarge: true }
    }
}

/// Lo más que puede tener una exportación ampliada por encima de su foto: 512 megapíxeles (también el tope de
/// Lightroom). Una a tamaño completo o menor no se mide con él.
pub const MAX_ENLARGED_PIXELS: f64 = 512e6;

impl Resize {
    pub fn long_edge(px: u32) -> Self {
        Self { value: px as f32, ..Default::default() }
    }

    /// La escala de una foto de `w × h` (recortada, a resolución completa) a la salida.
    pub fn scale(&self, w: f64, h: f64) -> f64 {
        let (w, h) = (w.max(1.0), h.max(1.0));
        let (long, short) = (w.max(h), w.min(h));
        let v = (self.value as f64).max(0.0);
        let k = match self.mode {
            ResizeMode::LongEdge => v / long,
            ResizeMode::ShortEdge => v / short,
            ResizeMode::Width => v / w,
            ResizeMode::Height => v / h,
            ResizeMode::WidthHeight => (v / w).min(self.height as f64 / h),
            ResizeMode::Dimensions => {
                let (a, b) = (v, self.height as f64);
                (a.max(b) / long).min(a.min(b) / short)
            }
            ResizeMode::Megapixels => (v * 1e6 / (w * h)).sqrt(),
            ResizeMode::Percent => v / 100.0,
        };
        let k = if self.dont_enlarge { k.min(1.0) } else { k };
        // ampliar se para en 512 megapíxeles: 20000 escrito por 2000 sin «no ampliar» pedía gigapíxeles
        let k = k.min((MAX_ENLARGED_PIXELS / (w * h)).sqrt().max(1.0));
        // al menos un píxel y como mucho los 65535 de los codificadores; gana el tope en una foto más de 65535 veces más
        // larga que ancha (donde `clamp` entraría en pánico: mínimo por encima del máximo)
        k.max(1.0 / short).min(65_535.0 / long)
    }

    /// El tamaño de salida de una foto de `w × h` (recortada, a resolución completa).
    pub fn apply(&self, w: f64, h: f64) -> (usize, usize) {
        let k = self.scale(w, h);
        (((w * k).round() as usize).max(1), ((h * k).round() as usize).max(1))
    }
}

/// Las opciones de salida de una exportación, además del formato y del espacio (I13.4). Las de por defecto, a resolución
/// completa y sin enfocar, son la exportación de antes. En JSON, los nombres de Lightcraft.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct ExportOptions {
    pub resize: Option<Resize>,
    pub sharpen: SharpenFor,
    pub sharpen_amount: SharpenAmount,
    /// Qué metadatos del original van (I13.4, X3).
    pub metadata: MetadataPolicy,
    /// Quitar la ubicación (GPS, sububicación, ciudad, provincia y país) con cualquier política.
    pub remove_location: bool,
    /// Una foto que sale sin color se escribe con un solo canal y un perfil gris (T012, DT104). Es de CedarLabs.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gray_if_neutral: bool,
    /// Los derechos que van en lugar de los del original (I13.4, X4); `None`, los del original.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rights: Option<Rights>,
}

/// Los derechos que una receta escribe en lugar de los del original (I13.4, X4): `RightsOverride` de Lightcraft, que los
/// pone antes de mirar la política (con «sólo copyright» también van; con «nada», nada). Un campo que no está deja el del
/// original; uno vacío lo quita.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Rights {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creator: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copyright: Option<String>,
    /// «Desconocido» quita la marca `xmpRights:Marked`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copyright_status: Option<CopyrightStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage_terms: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copyright_url: Option<String>,
}

impl MetadataPolicy {
    /// El `parse` de Lightcraft: sus nombres, sin distinguir mayúsculas.
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "all" => Some(Self::All),
            "allexceptcamera" => Some(Self::AllExceptCamera),
            "copyright" => Some(Self::Copyright),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

impl SharpenFor {
    /// El `parse` de Lightcraft: sus nombres, sin distinguir mayúsculas.
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "screen" => Some(Self::Screen),
            "matte" => Some(Self::Matte),
            "glossy" => Some(Self::Glossy),
            _ => None,
        }
    }
}

impl SharpenAmount {
    /// El `parse` de Lightcraft: sus nombres, sin distinguir mayúsculas.
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "low" => Some(Self::Low),
            "standard" => Some(Self::Standard),
            "high" => Some(Self::High),
            _ => None,
        }
    }
}

/// El estado de los derechos (`xmpRights:Marked`), como `CopyrightStatus` de Lightcraft.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CopyrightStatus {
    #[default]
    Unknown,
    Copyrighted,
    PublicDomain,
}

impl CopyrightStatus {
    /// `unknown` / `copyrighted` / `publicDomain`, también `public domain` o `public-domain` (el `parse` de Lightcraft).
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().replace([' ', '-', '_'], "").as_str() {
            "unknown" | "" => Some(Self::Unknown),
            "copyrighted" => Some(Self::Copyrighted),
            "publicdomain" => Some(Self::PublicDomain),
            _ => None,
        }
    }

    pub fn marked(self) -> Option<bool> {
        match self {
            Self::Unknown => None,
            Self::Copyrighted => Some(true),
            Self::PublicDomain => Some(false),
        }
    }
}

impl Rights {
    /// Si no cambia nada (Lightcraft lo toma entonces por ausente).
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Pone en `m` los campos que trae (el `apply` de Lightcraft).
    pub fn apply(&self, m: &mut lightcraft_meta::Metadata) {
        let text = |s: &String| (!s.trim().is_empty()).then(|| s.clone());
        if let Some(s) = &self.creator {
            m.artist = text(s);
        }
        if let Some(s) = &self.copyright {
            m.copyright = text(s);
        }
        if let Some(s) = &self.usage_terms {
            m.usage_terms = text(s);
        }
        if let Some(s) = &self.copyright_url {
            m.copyright_url = text(s);
        }
        if let Some(s) = self.copyright_status {
            m.copyright_marked = s.marked();
        }
    }
}

/// Qué metadatos van en la exportación (I13.4, X3): las cuatro políticas de Lightcraft (`MetadataPolicy`, con su
/// `export_metadata`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MetadataPolicy {
    /// Todo lo de su lista: cámara, toma, objetivo, ubicación, título, descripción, palabras clave y derechos.
    #[default]
    All,
    /// Todo menos la marca y el modelo de la cámara y del objetivo y los datos de la toma.
    AllExceptCamera,
    /// Sólo los derechos: copyright, autor, estado, condiciones de uso y enlace.
    Copyright,
    /// Nada (el perfil ICC va igual: es del color, no un metadato).
    None,
}

/// Para qué se enfoca la salida (después del cambio de tamaño, sobre los valores ya codificados).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SharpenFor {
    #[default]
    None,
    Screen,
    Matte,
    Glossy,
}

/// Cuánto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SharpenAmount {
    Low,
    #[default]
    Standard,
    High,
}

/// Si el enfoque `target` cambia una imagen de `w × h` ([`unsharp`] devuelve `None` si no).
pub fn sharpens(w: usize, h: usize, target: SharpenFor) -> bool {
    target != SharpenFor::None && w >= 3 && h >= 3
}

/// El enfoque de salida de una imagen RGBA de 8 bits (`data`, 4 valores por píxel; el alfa no se toca).
pub fn output_sharpen_u8(data: &mut [u8], w: usize, h: usize, target: SharpenFor, amount: SharpenAmount) {
    if !sharpens(w, h, target) || data.len() != w * h * 4 {
        return;
    }
    let src: Vec<[f32; 3]> = data.as_chunks::<4>().0.iter().map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    if let Some(out) = unsharp(w, h, &src, target, amount) {
        for (p, v) in data.as_chunks_mut::<4>().0.iter_mut().zip(out) {
            for c in 0..3 {
                p[c] = v[c].round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// El enfoque de salida de una imagen RGBA de 16 bits (`data`, 4 valores por píxel; el alfa no se toca).
pub fn output_sharpen_u16(data: &mut [u16], w: usize, h: usize, target: SharpenFor, amount: SharpenAmount) {
    if !sharpens(w, h, target) || data.len() != w * h * 4 {
        return;
    }
    let src: Vec<[f32; 3]> = data.as_chunks::<4>().0.iter().map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    if let Some(out) = unsharp(w, h, &src, target, amount) {
        for (p, v) in data.as_chunks_mut::<4>().0.iter_mut().zip(out) {
            for c in 0..3 {
                p[c] = v[c].round().clamp(0.0, 65535.0) as u16;
            }
        }
    }
}

/// Cuánto puede pasar un píxel enfocado del más oscuro y del más claro de sus 3×3 vecinos, en parte de su diferencia:
/// lo justo para bordes nítidos, poco para los halos claros y oscuros que dibuja una máscara de enfoque sin tope.
const SHARPEN_OVERSHOOT: f32 = 0.1;

/// Los valores enfocados de `src` (`w × h`), o `None` si no hay nada que hacer: una máscara de enfoque a la escala de la
/// salida (una gaussiana de radio `sigma` píxeles de salida), sólo en la luminancia (sin flecos de color) y con el exceso
/// sobre el rango local acotado ([`SHARPEN_OVERSHOOT`]). El papel emborrona más que una pantalla y lleva una máscara más
/// ancha y más fuerte. Los valores pueden ir en cualquier escala.
fn unsharp(w: usize, h: usize, src: &[[f32; 3]], target: SharpenFor, amount: SharpenAmount) -> Option<Vec<[f32; 3]>> {
    let (sigma, base) = match target {
        SharpenFor::None => return None,
        SharpenFor::Screen => (0.7f32, 0.65f32),
        SharpenFor::Glossy => (0.8, 0.85),
        SharpenFor::Matte => (1.0, 1.05),
    };
    let k = base
        * match amount {
            SharpenAmount::Low => 0.5,
            SharpenAmount::Standard => 1.0,
            SharpenAmount::High => 1.6,
        };
    if w < 3 || h < 3 {
        return None;
    }
    let luma: Vec<f32> = src.iter().map(|p| 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2]).collect();
    let r = (3.0 * sigma).ceil() as isize;
    let taps: Vec<f32> = (-r..=r).map(|d| (-((d * d) as f32) / (2.0 * sigma * sigma)).exp()).collect();
    let norm: f32 = taps.iter().sum();
    let taps: Vec<f32> = taps.iter().map(|t| t / norm).collect();
    let gauss = |acc: f32, d: isize, v: f32| acc + v * taps[(d + r) as usize];
    let blur = separable(&separable(&luma, w, h, r, true, 0.0, gauss), w, h, r, false, 0.0, gauss);
    let lo = |acc: f32, _: isize, v: f32| acc.min(v);
    let hi = |acc: f32, _: isize, v: f32| acc.max(v);
    let lo = separable(&separable(&luma, w, h, 1, true, f32::INFINITY, lo), w, h, 1, false, f32::INFINITY, lo);
    let hi = separable(&separable(&luma, w, h, 1, true, f32::NEG_INFINITY, hi), w, h, 1, false, f32::NEG_INFINITY, hi);
    Some(
        src.iter()
            .enumerate()
            .map(|(i, p)| {
                let (y, margin) = (luma[i], (hi[i] - lo[i]) * SHARPEN_OVERSHOOT);
                // max y min, no clamp: nunca entra en pánico, ni con límites invertidos o NaN por una entrada no finita
                let sharp = (y + (y - blur[i]) * k).max(lo[i] - margin).min(hi[i] + margin);
                p.map(|v| v + sharp - y)
            })
            .collect(),
    )
}

/// Una pasada de un filtro separable sobre un plano de `w × h`: cada valor pliega (`f(acc, desplazamiento, valor)`, desde
/// `init`) sus vecinos hasta `reach` a lo largo de una fila (`horizontal`) o de una columna, repitiendo los bordes.
fn separable(
    inp: &[f32],
    w: usize,
    h: usize,
    reach: isize,
    horizontal: bool,
    init: f32,
    f: impl Fn(f32, isize, f32) -> f32 + Sync,
) -> Vec<f32> {
    let mut out = vec![0.0; inp.len()];
    lightcraft_raster::par_rows(&mut out, w, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            *o = (-reach..=reach).fold(init, |acc, d| {
                let i = if horizontal {
                    y * w + (x as isize + d).clamp(0, w as isize - 1) as usize
                } else {
                    (y as isize + d).clamp(0, h as isize - 1) as usize * w + x
                };
                f(acc, d, inp[i])
            });
        }
    });
    out
}
