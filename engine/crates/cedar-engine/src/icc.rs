//! Perfiles ICC: lo justo para interpretar sin conversiones implícitas (DT004).
//!
//! Se leen perfiles **matriz/TRC** (RGB) y **gris/TRC** según ICC.1:2010 (§10.6 `curv`, §10.18 `para`, §10.31 `XYZ`).
//! El motor sólo usa la curva de tono para linealizar y volver a codificar con la **misma** curva, y los primarios para
//! la luminancia; nunca convierte entre espacios. Los perfiles basados en tablas (A2B0 sin matriz/TRC) se rechazan con un
//! error explícito en vez de interpretarse mal.

use std::sync::Arc;

use crate::{Error, Result};

/// Curva de tono de un canal: de valor codificado normalizado [0, 1] a valor lineal [0, 1].
#[derive(Debug, Clone, PartialEq)]
pub enum Trc {
    /// `curv` sin entradas: identidad.
    Identity,
    /// `curv` con una entrada: potencia pura.
    Gamma(f64),
    /// `curv` con tabla: interpolación lineal entre entradas (no decreciente; si no, el perfil se rechaza).
    Table(Vec<f64>),
    /// `para`, tipos 0–4, con sus siete parámetros (g, a, b, c, d, e, f; los que no usa el tipo, a 0).
    Parametric { kind: u16, p: [f64; 7] },
}

impl Trc {
    /// Valor lineal de un valor codificado normalizado. Se recorta a [0, 1] a la entrada.
    pub fn to_linear(&self, v: f64) -> f64 {
        let x = v.clamp(0.0, 1.0);
        let y = match self {
            Trc::Identity => x,
            Trc::Gamma(g) => x.powf(*g),
            Trc::Table(t) => {
                let n = t.len() - 1;
                let pos = x * n as f64;
                let i = (pos.floor() as usize).min(n.saturating_sub(1));
                let frac = pos - i as f64;
                t[i] + (t[(i + 1).min(n)] - t[i]) * frac
            }
            Trc::Parametric { kind, p } => {
                let [g, a, b, c, d, e, f] = *p;
                match kind {
                    0 => x.powf(g),
                    1 => {
                        if x >= -b / a {
                            (a * x + b).max(0.0).powf(g)
                        } else {
                            0.0
                        }
                    }
                    2 => {
                        if x >= -b / a {
                            (a * x + b).max(0.0).powf(g) + c
                        } else {
                            c
                        }
                    }
                    3 => {
                        if x >= d {
                            (a * x + b).max(0.0).powf(g)
                        } else {
                            c * x
                        }
                    }
                    _ => {
                        if x >= d {
                            (a * x + b).max(0.0).powf(g) + e
                        } else {
                            c * x + f
                        }
                    }
                }
            }
        };
        y.clamp(0.0, 1.0)
    }

    /// Describe la curva para la interfaz y los diagnósticos.
    pub fn describe(&self) -> String {
        match self {
            Trc::Identity => "lineal".into(),
            Trc::Gamma(g) => format!("potencia {g:.3}"),
            Trc::Table(t) => format!("tabla de {} puntos", t.len()),
            Trc::Parametric { kind, p } => format!("paramétrica tipo {kind} (γ {:.3})", p[0]),
        }
    }
}

/// Codificador exacto de una curva a una profundidad: `encode(lin)` = `round(inversa(lin) · máx)`.
///
/// Se construye con los puntos medios entre códigos, `mid[c] = to_linear((c + ½) / máx)`, y el código es cuántos puntos
/// medios hay por debajo del valor (búsqueda binaria). Sólo usa la curva directa: no hay inversa aproximada, y para una
/// curva estrictamente creciente `encode(to_linear(c / máx)) == c` para todo código (lo comprueba un test de propiedades).
#[derive(Debug, Clone)]
pub struct Encoder {
    mids: Vec<f64>,
}

impl Encoder {
    pub fn new(trc: &Trc, max: u32) -> Self {
        let mids = (0..max).map(|c| trc.to_linear((c as f64 + 0.5) / max as f64)).collect();
        Encoder { mids }
    }
    #[inline]
    pub fn encode(&self, lin: f64) -> u16 {
        self.mids.partition_point(|&m| m <= lin) as u16
    }
    pub fn max(&self) -> u32 {
        self.mids.len() as u32
    }
}

/// Modelo de color de la imagen.
#[derive(Debug, Clone, PartialEq)]
pub enum Model {
    Rgb {
        trc: [Trc; 3],
        /// Columnas rXYZ, gXYZ, bXYZ del perfil (PCS D50).
        primaries: [[f64; 3]; 3],
    },
    Gray {
        trc: Trc,
    },
}

/// De dónde sale la interpretación de color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSource {
    /// El perfil va incrustado en el fichero.
    Embedded,
    /// El fichero no trae perfil: se **asigna** sRGB (no se convierte) y se dice en la interfaz (DT004).
    AssumedSrgb,
    /// Gris sin perfil: se asigna la curva de sRGB al canal gris.
    AssumedGraySrgbTrc,
    /// El fichero no trae perfil pero **declara** sRGB (el trozo `sRGB` de un PNG): se usa el perfil sRGB del motor.
    DeclaredSrgb,
    /// Un RAW de cámara: no trae perfil, su color sale de los números del sensor (T067). El perfil es el de su copia.
    CameraRaw,
}

impl ColorSource {
    pub fn as_str(self) -> &'static str {
        match self {
            ColorSource::Embedded => "embedded",
            ColorSource::AssumedSrgb => "assumed-srgb",
            ColorSource::AssumedGraySrgbTrc => "assumed-gray-srgb-trc",
            ColorSource::DeclaredSrgb => "declared-srgb",
            ColorSource::CameraRaw => "camera-raw",
        }
    }
}

/// Interpretación de color de una imagen: el modelo, el perfil con el que se etiqueta la salida y su origen.
#[derive(Debug, Clone)]
pub struct ColorInfo {
    pub model: Model,
    /// Bytes del perfil con el que se etiqueta todo lo que sale (vista y exportación): el incrustado, o el asignado.
    pub icc: Arc<Vec<u8>>,
    pub description: String,
    pub source: ColorSource,
}

impl ColorInfo {
    /// Interpreta los bytes de un perfil incrustado.
    pub fn from_embedded(bytes: Vec<u8>, channels: u8) -> Result<Self> {
        let p = parse(&bytes)?;
        match (&p.model, channels) {
            (Model::Rgb { .. }, 3) | (Model::Gray { .. }, 1) => {}
            (Model::Rgb { .. }, n) => {
                return Err(Error::UnsupportedProfile(format!("perfil RGB en una imagen de {n} canal(es)")));
            }
            (Model::Gray { .. }, n) => {
                return Err(Error::UnsupportedProfile(format!("perfil gris en una imagen de {n} canales")));
            }
        }
        Ok(ColorInfo {
            model: p.model,
            icc: Arc::new(bytes),
            description: p.description,
            source: ColorSource::Embedded,
        })
    }

    /// Interpretación asignada a una imagen sin perfil (DT004).
    pub fn assumed(channels: u8) -> Self {
        if channels == 1 {
            let bytes = gray_srgb_trc_profile();
            let p = parse(&bytes).expect("el perfil gris generado se lee");
            ColorInfo {
                model: p.model,
                icc: Arc::new(bytes),
                description: p.description,
                source: ColorSource::AssumedGraySrgbTrc,
            }
        } else {
            let bytes = srgb_profile();
            let p = parse(&bytes).expect("el perfil sRGB generado se lee");
            ColorInfo {
                model: p.model,
                icc: Arc::new(bytes),
                description: p.description,
                source: ColorSource::AssumedSrgb,
            }
        }
    }

    /// Curva de un canal.
    pub fn trc(&self, channel: usize) -> &Trc {
        match &self.model {
            Model::Rgb { trc, .. } => &trc[channel],
            Model::Gray { trc } => trc,
        }
    }

    /// Pesos de la luminancia relativa (Y) de cada canal lineal, normalizados a suma 1.
    pub fn luminance_weights(&self) -> [f64; 3] {
        match &self.model {
            Model::Rgb { primaries, .. } => {
                let y = [primaries[0][1], primaries[1][1], primaries[2][1]];
                let s: f64 = y.iter().sum();
                [y[0] / s, y[1] / s, y[2] / s]
            }
            Model::Gray { .. } => [1.0, 0.0, 0.0],
        }
    }

    /// Clave estable de la interpretación, para la caché del grafo.
    pub fn cache_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.icc.hash(&mut h);
        self.source.as_str().hash(&mut h);
        h.finish()
    }
}

/// Perfil leído.
#[derive(Debug, Clone)]
pub struct Parsed {
    pub model: Model,
    pub description: String,
    pub version: (u8, u8),
}

fn be_u32(b: &[u8], o: usize) -> Result<u32> {
    b.get(o..o + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| Error::UnsupportedProfile("perfil truncado".into()))
}
fn be_u16(b: &[u8], o: usize) -> Result<u16> {
    b.get(o..o + 2)
        .map(|s| u16::from_be_bytes([s[0], s[1]]))
        .ok_or_else(|| Error::UnsupportedProfile("perfil truncado".into()))
}
/// `n` bytes desde `o`, si están: los tamaños de un perfil roto dicen cualquier cosa (T090).
fn trozo<'a>(b: &'a [u8], o: usize, n: usize, que: &str) -> Result<&'a [u8]> {
    o.checked_add(n).and_then(|fin| b.get(o..fin)).ok_or_else(|| Error::UnsupportedProfile(format!("{que}: truncada")))
}
/// El tipo de una etiqueta, sus cuatro primeros bytes.
fn tipo(b: &[u8]) -> Result<&[u8]> {
    trozo(b, 0, 4, "etiqueta")
}
fn s15f16(b: &[u8], o: usize) -> Result<f64> {
    Ok(be_u32(b, o)? as i32 as f64 / 65_536.0)
}

/// Lee un perfil matriz/TRC o gris/TRC.
pub fn parse(bytes: &[u8]) -> Result<Parsed> {
    if bytes.len() < 132 || &bytes[36..40] != b"acsp" {
        return Err(Error::UnsupportedProfile("no es un perfil ICC (falta «acsp»)".into()));
    }
    let declared = be_u32(bytes, 0)? as usize;
    if declared > bytes.len() {
        return Err(Error::UnsupportedProfile(format!(
            "perfil truncado: declara {declared} bytes y tiene {}",
            bytes.len()
        )));
    }
    let space = &bytes[16..20];
    let pcs = &bytes[20..24];
    if pcs != b"XYZ " && pcs != b"Lab " {
        return Err(Error::UnsupportedProfile("espacio de conexión desconocido".into()));
    }
    let n = be_u32(bytes, 128)? as usize;
    if n > 1000 {
        return Err(Error::UnsupportedProfile(format!("{n} etiquetas")));
    }
    let mut tags = Vec::with_capacity(n);
    for i in 0..n {
        let o = 132 + 12 * i;
        let sig = bytes.get(o..o + 4).ok_or_else(|| Error::UnsupportedProfile("tabla de etiquetas truncada".into()))?;
        let off = be_u32(bytes, o + 4)? as usize;
        let size = be_u32(bytes, o + 8)? as usize;
        if off.checked_add(size).is_none_or(|end| end > bytes.len()) {
            return Err(Error::UnsupportedProfile("etiqueta fuera del perfil".into()));
        }
        tags.push(([sig[0], sig[1], sig[2], sig[3]], off, size));
    }
    let tag = |s: &[u8; 4]| tags.iter().find(|t| &t.0 == s).map(|t| &bytes[t.1..t.1 + t.2]);
    let description = tag(b"desc").and_then(|d| read_text(d).ok()).unwrap_or_else(|| "perfil sin descripción".into());
    let version = (bytes[8], bytes[9] >> 4);
    let model = match space {
        b"RGB " => {
            let need = |s: &[u8; 4]| {
                tag(s).ok_or_else(|| {
                    Error::UnsupportedProfile(format!(
                        "perfil RGB sin «{}»: sólo se admiten perfiles matriz/TRC en esta versión",
                        String::from_utf8_lossy(s)
                    ))
                })
            };
            let xyz = |s: &[u8; 4]| -> Result<[f64; 3]> {
                let d = need(s)?;
                if tipo(d)? != b"XYZ " || d.len() < 20 {
                    return Err(Error::UnsupportedProfile("etiqueta XYZ mal formada".into()));
                }
                Ok([s15f16(d, 8)?, s15f16(d, 12)?, s15f16(d, 16)?])
            };
            Model::Rgb {
                trc: [read_trc(need(b"rTRC")?)?, read_trc(need(b"gTRC")?)?, read_trc(need(b"bTRC")?)?],
                primaries: [xyz(b"rXYZ")?, xyz(b"gXYZ")?, xyz(b"bXYZ")?],
            }
        }
        b"GRAY" => Model::Gray {
            trc: read_trc(tag(b"kTRC").ok_or_else(|| Error::UnsupportedProfile("perfil gris sin «kTRC»".into()))?)?,
        },
        other => {
            return Err(Error::UnsupportedProfile(format!("espacio «{}» no admitido", String::from_utf8_lossy(other))));
        }
    };
    Ok(Parsed { model, description, version })
}

fn read_trc(d: &[u8]) -> Result<Trc> {
    if d.len() < 12 {
        return Err(Error::UnsupportedProfile("curva truncada".into()));
    }
    match tipo(d)? {
        b"curv" => {
            let n = be_u32(d, 8)? as usize;
            match n {
                0 => Ok(Trc::Identity),
                1 => Ok(Trc::Gamma(be_u16(d, 12)? as f64 / 256.0)),
                _ => {
                    let puntos = trozo(d, 12, n.saturating_mul(2), "curva")?;
                    let t: Vec<f64> =
                        puntos.as_chunks::<2>().0.iter().map(|&c| u16::from_be_bytes(c) as f64 / 65_535.0).collect();
                    if t.windows(2).any(|w| w[1] < w[0]) {
                        return Err(Error::UnsupportedProfile("curva de tono decreciente".into()));
                    }
                    Ok(Trc::Table(t))
                }
            }
        }
        b"para" => {
            let kind = be_u16(d, 8)?;
            let count = match kind {
                0 => 1,
                1 => 3,
                2 => 4,
                3 => 5,
                4 => 7,
                k => return Err(Error::UnsupportedProfile(format!("curva paramétrica de tipo {k}"))),
            };
            let mut p = [0.0; 7];
            for (i, v) in p.iter_mut().enumerate().take(count) {
                *v = s15f16(d, 12 + 4 * i)?;
            }
            if kind != 0 && p[1] == 0.0 {
                return Err(Error::UnsupportedProfile("curva paramétrica con a = 0".into()));
            }
            Ok(Trc::Parametric { kind, p })
        }
        other => Err(Error::UnsupportedProfile(format!("curva de tipo «{}»", String::from_utf8_lossy(other)))),
    }
}

fn read_text(d: &[u8]) -> Result<String> {
    match tipo(d)? {
        b"desc" => {
            let n = be_u32(d, 8)? as usize;
            let s = trozo(d, 12, n, "descripción")?;
            Ok(String::from_utf8_lossy(s).trim_end_matches('\0').to_string())
        }
        b"mluc" => {
            let count = be_u32(d, 8)? as usize;
            if count == 0 {
                return Ok(String::new());
            }
            let len = be_u32(d, 16 + 4)? as usize;
            let off = be_u32(d, 16 + 8)? as usize;
            let s = trozo(d, off, len, "descripción")?;
            let u: Vec<u16> = s.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            Ok(String::from_utf16_lossy(&u).trim_end_matches('\0').to_string())
        }
        b"text" => Ok(String::from_utf8_lossy(d.get(8..).unwrap_or_default()).trim_end_matches('\0').to_string()),
        _ => Err(Error::UnsupportedProfile("descripción de tipo desconocido".into())),
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Perfiles generados: lo que se asigna a una imagen sin perfil (DT004). ICC v4.3, clase «mntr», PCS XYZ D50.

/// Curva de sRGB (IEC 61966-2-1) como `para` de tipo 3.
pub const SRGB_PARA: [f64; 7] = [2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045, 0.0, 0.0];

const D50: [f64; 3] = [0.9642, 1.0, 0.8249];
/// Primarios de sRGB adaptados a D50 con Bradford (los de los perfiles sRGB v4 habituales).
const SRGB_D50: [[f64; 3]; 3] =
    [[0.436065, 0.222493, 0.013924], [0.385154, 0.716888, 0.097093], [0.143066, 0.060608, 0.714172]];
/// Adaptación cromática D65 → D50 (Bradford), etiqueta `chad`.
const CHAD: [f64; 9] = [
    1.047_811_2,
    0.022_886_6,
    -0.050_127_0,
    0.029_542_4,
    0.990_484_4,
    -0.017_049_1,
    -0.009_234_5,
    0.015_043_6,
    0.752_131_6,
];

fn put_s15f16(out: &mut Vec<u8>, v: f64) {
    out.extend_from_slice(&((v * 65_536.0).round() as i32).to_be_bytes());
}

fn mluc(text: &str) -> Vec<u8> {
    let mut d = b"mluc\0\0\0\0".to_vec();
    d.extend_from_slice(&1u32.to_be_bytes());
    d.extend_from_slice(&12u32.to_be_bytes());
    d.extend_from_slice(b"esES");
    let u: Vec<u8> = text.encode_utf16().flat_map(|c| c.to_be_bytes()).collect();
    d.extend_from_slice(&(u.len() as u32).to_be_bytes());
    d.extend_from_slice(&28u32.to_be_bytes());
    d.extend_from_slice(&u);
    d
}

fn xyz_tag(v: [f64; 3]) -> Vec<u8> {
    let mut d = b"XYZ \0\0\0\0".to_vec();
    for x in v {
        put_s15f16(&mut d, x);
    }
    d
}

/// `para` de tipo 3 (γ, a, b, c, d: `Y = (aX + b)^γ` desde `d`, `cX` por debajo), el único que escribe el motor. Una γ
/// pura va como `(γ, 1, 0, 0, 0)`: ColorSync lee el tipo 0 y el `curv` de una entrada con una pendiente lineal cerca del
/// negro (medido el 15-dic, DT021: 1/255 en Adobe RGB, 48 veces más claro) y el tipo 3 exacto.
fn para3_tag(p: [f64; 5]) -> Vec<u8> {
    let mut d = b"para\0\0\0\0\0\x03\0\0".to_vec();
    for x in p {
        put_s15f16(&mut d, x);
    }
    d
}

/// Perfil matriz/TRC v4.3 de un espacio RGB: los primarios ya adaptados al PCS (columnas rXYZ, gXYZ, bXYZ), la
/// adaptación de su blanco a D50 (`chad`, por filas) y la misma curva `para` de tipo 3 en los tres canales. Determinista.
pub fn rgb_matrix_profile(description: &str, colorants_d50: [[f64; 3]; 3], chad: [f64; 9], curve: [f64; 5]) -> Vec<u8> {
    let mut chad_tag = b"sf32\0\0\0\0".to_vec();
    for x in chad {
        put_s15f16(&mut chad_tag, x);
    }
    let trc = para3_tag(curve);
    build_profile(
        b"RGB ",
        &[
            (*b"desc", mluc(description)),
            (*b"cprt", mluc("Sin restricciones (CC0)")),
            (*b"wtpt", xyz_tag(D50)),
            (*b"chad", chad_tag),
            (*b"rXYZ", xyz_tag(colorants_d50[0])),
            (*b"gXYZ", xyz_tag(colorants_d50[1])),
            (*b"bXYZ", xyz_tag(colorants_d50[2])),
            (*b"rTRC", trc.clone()),
            (*b"gTRC", trc.clone()),
            (*b"bTRC", trc),
        ],
    )
}

/// El blanco del PCS (D50, ICC.1:2010 §7.2.16).
pub const PCS_D50: [f64; 3] = D50;

/// Monta un perfil a partir de sus etiquetas (las que comparten contenido comparten bloque).
fn build_profile(space: &[u8; 4], tags: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut header = vec![0u8; 128];
    header[8..12].copy_from_slice(&[4, 0x30, 0, 0]);
    header[12..16].copy_from_slice(b"mntr");
    header[16..20].copy_from_slice(space);
    header[20..24].copy_from_slice(b"XYZ ");
    // Fecha fija: el perfil generado es siempre el mismo byte a byte (reproducibilidad, §3.7).
    for (i, v) in [2026u16, 12, 15, 0, 0, 0].iter().enumerate() {
        header[24 + 2 * i..26 + 2 * i].copy_from_slice(&v.to_be_bytes());
    }
    header[36..40].copy_from_slice(b"acsp");
    let mut ill = Vec::new();
    for x in D50 {
        put_s15f16(&mut ill, x);
    }
    header[68..80].copy_from_slice(&ill);
    header[80..84].copy_from_slice(b"cdrl");

    let mut table = Vec::new();
    let mut data: Vec<u8> = Vec::new();
    let mut seen: Vec<(Vec<u8>, u32, u32)> = Vec::new();
    let data_start = 128 + 4 + 12 * tags.len();
    for (sig, body) in tags {
        let (off, size) = if let Some((_, o, s)) = seen.iter().find(|(b, _, _)| b == body) {
            (*o, *s)
        } else {
            while !data.len().is_multiple_of(4) {
                data.push(0);
            }
            let o = (data_start + data.len()) as u32;
            data.extend_from_slice(body);
            seen.push((body.clone(), o, body.len() as u32));
            (o, body.len() as u32)
        };
        table.extend_from_slice(sig);
        table.extend_from_slice(&off.to_be_bytes());
        table.extend_from_slice(&size.to_be_bytes());
    }
    while !data.len().is_multiple_of(4) {
        data.push(0);
    }
    let mut out = header;
    out.extend_from_slice(&(tags.len() as u32).to_be_bytes());
    out.extend_from_slice(&table);
    out.extend_from_slice(&data);
    let size = out.len() as u32;
    out[0..4].copy_from_slice(&size.to_be_bytes());
    out
}

/// El perfil sRGB que CedarLabs asigna a las imágenes RGB sin perfil. Determinista.
pub fn srgb_profile() -> Vec<u8> {
    rgb_matrix_profile(
        "sRGB asignado por CedarLabs (IEC 61966-2-1)",
        SRGB_D50,
        CHAD,
        [SRGB_PARA[0], SRGB_PARA[1], SRGB_PARA[2], SRGB_PARA[3], SRGB_PARA[4]],
    )
}

/// Los primarios de sRGB con la curva lineal: el perfil de un escaneo RGB en luz lineal (los «raw» de algunos programas de
/// escaneo), para escribirlo con su perfil en las pruebas del negativo color (B1). Determinista.
pub fn srgb_linear_profile() -> Vec<u8> {
    rgb_matrix_profile("sRGB lineal (CedarLabs)", SRGB_D50, CHAD, [1.0, 1.0, 0.0, 0.0, 0.0])
}

/// Perfil gris con la curva de sRGB, para las imágenes de un canal sin perfil. Determinista.
pub fn gray_srgb_trc_profile() -> Vec<u8> {
    gray_profile(
        "Gris con curva sRGB asignado por CedarLabs",
        [SRGB_PARA[0], SRGB_PARA[1], SRGB_PARA[2], SRGB_PARA[3], SRGB_PARA[4]],
    )
}

/// Perfil gris v4.3 con una curva `para` de tipo 3: `(1, 1, 0, 0, 0)` es lineal; `(γ, 1, 0, 0, 0)`, una γ pura.
/// Determinista. Sirve para los escaneos de negativos B/N, que a menudo son grises lineales o de gamma 2,2 (I10).
pub fn gray_profile(description: &str, curve: [f64; 5]) -> Vec<u8> {
    build_profile(
        b"GRAY",
        &[
            (*b"desc", mluc(description)),
            (*b"cprt", mluc("Sin restricciones (CC0)")),
            (*b"wtpt", xyz_tag(D50)),
            (*b"kTRC", para3_tag(curve)),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_perfil_srgb_generado_se_lee_y_su_curva_es_la_de_srgb() {
        let p = parse(&srgb_profile()).unwrap();
        let Model::Rgb { trc, primaries } = p.model else { panic!("no es RGB") };
        // 0,5 codificado en sRGB = 0,214041 lineal (IEC 61966-2-1).
        assert!((trc[0].to_linear(0.5) - 0.214_041).abs() < 1e-4, "{}", trc[0].to_linear(0.5));
        // Tramo lineal: 0,04 / 12,92.
        assert!((trc[1].to_linear(0.04) - 0.04 / 12.92).abs() < 1e-6);
        // Los primarios suman el blanco D50 del PCS.
        for k in 0..3 {
            let s: f64 = primaries.iter().map(|c| c[k]).sum();
            assert!((s - D50[k]).abs() < 2e-3, "componente {k}: {s}");
        }
        assert!(p.description.contains("sRGB"));
        assert_eq!(p.version, (4, 3));
    }

    #[test]
    fn el_perfil_generado_es_siempre_el_mismo() {
        assert_eq!(srgb_profile(), srgb_profile());
        assert_eq!(srgb_profile().len() % 4, 0);
    }

    #[test]
    fn curv_de_una_entrada_es_potencia() {
        let mut d = b"curv\0\0\0\0".to_vec();
        d.extend_from_slice(&1u32.to_be_bytes());
        d.extend_from_slice(&((2.2f64 * 256.0).round() as u16).to_be_bytes());
        let t = read_trc(&d).unwrap();
        assert!((t.to_linear(0.5) - 0.5f64.powf(563.0 / 256.0)).abs() < 1e-12);
    }

    #[test]
    fn curv_vacia_es_identidad_y_tabla_interpola() {
        let mut d = b"curv\0\0\0\0".to_vec();
        d.extend_from_slice(&0u32.to_be_bytes());
        assert_eq!(read_trc(&d).unwrap(), Trc::Identity);
        let mut d = b"curv\0\0\0\0".to_vec();
        d.extend_from_slice(&3u32.to_be_bytes());
        for v in [0u16, 16_384, 65_535] {
            d.extend_from_slice(&v.to_be_bytes());
        }
        let t = read_trc(&d).unwrap();
        assert!((t.to_linear(0.25) - 0.125).abs() < 1e-4);
    }

    #[test]
    fn una_curva_decreciente_se_rechaza() {
        let mut d = b"curv\0\0\0\0".to_vec();
        d.extend_from_slice(&3u32.to_be_bytes());
        for v in [0u16, 40_000, 30_000] {
            d.extend_from_slice(&v.to_be_bytes());
        }
        assert!(matches!(read_trc(&d), Err(Error::UnsupportedProfile(_))));
    }

    #[test]
    fn un_perfil_sin_matriz_trc_se_rechaza_con_su_motivo() {
        let sin_trc = build_profile(b"RGB ", &[(*b"desc", mluc("solo tablas")), (*b"A2B0", b"mft2\0\0\0\0".to_vec())]);
        match parse(&sin_trc) {
            Err(Error::UnsupportedProfile(m)) => assert!(m.contains("matriz/TRC"), "{m}"),
            otro => panic!("{otro:?}"),
        }
    }

    #[test]
    fn basura_no_es_un_perfil() {
        assert!(parse(&[0u8; 200]).is_err());
        assert!(parse(b"corto").is_err());
    }

    #[test]
    fn un_perfil_rgb_no_vale_para_una_imagen_gris() {
        assert!(ColorInfo::from_embedded(srgb_profile(), 1).is_err());
        assert!(ColorInfo::from_embedded(gray_srgb_trc_profile(), 1).is_ok());
    }

    #[test]
    fn el_codificador_invierte_cada_codigo() {
        let srgb = Trc::Parametric { kind: 3, p: SRGB_PARA };
        for (trc, max) in [(srgb.clone(), 255), (srgb, 65_535), (Trc::Gamma(1.8), 65_535), (Trc::Identity, 255)] {
            let e = Encoder::new(&trc, max);
            for c in (0..=max).step_by(if max > 255 { 7 } else { 1 }) {
                assert_eq!(e.encode(trc.to_linear(c as f64 / max as f64)) as u32, c, "{trc:?} código {c}");
            }
        }
    }
}
