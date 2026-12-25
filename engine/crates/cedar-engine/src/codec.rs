//! Decodificación y codificación (spec §27).
//!
//! Entrada: TIFF de 8 y 16 bits (sin comprimir, LZW, Deflate, PackBits), JPEG y PNG, con su perfil ICC si lo traen.
//! Salida: TIFF de 8 y 16 bits (Deflate) y JPEG, siempre con el perfil de la interpretación incrustado, y con los
//! metadatos que se le pidan (resolución, EXIF y XMP; I12).
//! El formato se reconoce por la firma del fichero, no por la extensión.

use std::io::Cursor;

use crate::icc::{ColorInfo, ColorSource};
use crate::image::{Image, Pixels};
use crate::metadata::{ExportMeta, JPEG_SEGMENT_MAX, ResolutionUnit, XMP_APP1};
use crate::tone::{RenderBuffer, RenderData};
use crate::{Error, Result};

/// Formato reconocido por la firma.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFormat {
    Tiff,
    Jpeg,
    Png,
    /// Un RAW de cámara, con su tipo (RAF, DNG…). No lo reconoce ni lo lee este motor: lo trae ya revelado quien lo abre
    /// (`cedar_develop::raw`, T067).
    Raw(&'static str),
}

impl SourceFormat {
    pub fn sniff(bytes: &[u8]) -> Result<Self> {
        match bytes {
            [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => Ok(SourceFormat::Tiff),
            [0xFF, 0xD8, 0xFF, ..] => Ok(SourceFormat::Jpeg),
            [0x89, b'P', b'N', b'G', ..] => Ok(SourceFormat::Png),
            [b'I', b'I', 43, 0, ..] | [b'M', b'M', 0, 43, ..] => Err(Error::UnsupportedFormat("BigTIFF".into())),
            _ => Err(Error::UnsupportedFormat("no es TIFF, JPEG ni PNG".into())),
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            SourceFormat::Tiff => "TIFF",
            SourceFormat::Jpeg => "JPEG",
            SourceFormat::Png => "PNG",
            SourceFormat::Raw(tipo) => tipo,
        }
    }
}

/// Decodifica una imagen y resuelve su interpretación de color (DT004).
pub fn decode(bytes: &[u8]) -> Result<(Image, SourceFormat)> {
    let fmt = SourceFormat::sniff(bytes)?;
    let (width, height, channels, pixels, icc, mut notes) = match fmt {
        SourceFormat::Tiff => decode_tiff(bytes)?,
        SourceFormat::Jpeg => decode_jpeg(bytes)?,
        SourceFormat::Png => decode_png(bytes)?,
        SourceFormat::Raw(tipo) => return Err(Error::UnsupportedFormat(format!("RAW ({tipo})"))),
    };
    let color = match icc {
        Tag::Icc(p) if !p.is_empty() => ColorInfo::from_embedded(p, channels)?,
        Tag::DeclaredSrgb if channels == 3 => {
            notes.push("El fichero declara sRGB sin incrustar el perfil: se usa el sRGB de CedarLabs.".into());
            ColorInfo { source: ColorSource::DeclaredSrgb, ..ColorInfo::assumed(3) }
        }
        _ => {
            notes.push(if channels == 1 {
                "Sin perfil de color: se asigna la curva de sRGB al gris (no se convierte nada).".into()
            } else {
                "Sin perfil de color: se asigna sRGB (no se convierte nada).".into()
            });
            ColorInfo::assumed(channels)
        }
    };
    let img = Image { width, height, channels, pixels, color, notes };
    img.validate()?;
    Ok((img, fmt))
}

/// Lo que el fichero dice de su color.
enum Tag {
    Icc(Vec<u8>),
    DeclaredSrgb,
    None,
}

impl From<Option<Vec<u8>>> for Tag {
    fn from(o: Option<Vec<u8>>) -> Self {
        o.map(Tag::Icc).unwrap_or(Tag::None)
    }
}

type Decoded = (u32, u32, u8, Pixels, Tag, Vec<String>);

/// Lo más que puede medir una imagen: a 6400 ppp, una hoja de 13 × 15 cm. Revelarla pide unos 6 GB de trabajo.
pub const MAX_PIXELS: u64 = 512_000_000;

/// Lo que ocupa abierta una imagen de `w` × `h` con `muestra` bytes por píxel, si puede ser verdad que sale de un fichero de `bytes`
/// (T090). Se mira antes de pedir la memoria: quedarse sin ella cierra la app, y no hay error que atrapar.
///
/// Lo que más comprime de lo que se lee aquí es Deflate, 1.032 veces; LZW y un JPEG liso rondan lo mismo. Con 4.096 no se rechaza
/// ninguno de verdad, y por debajo de 64 MB no se mira.
fn cabida(que: &str, w: u32, h: u32, muestra: usize, bytes: usize) -> Result<usize> {
    let pixeles = w as u64 * h as u64;
    let abierta = pixeles.saturating_mul(muestra as u64);
    if abierta > (bytes as u64).saturating_mul(4096).max(64 << 20) {
        return Err(Error::Decode(format!(
            "{que}: dice que mide {w} × {h} píxeles y el fichero sólo ocupa {bytes} bytes: está dañado"
        )));
    }
    if pixeles > MAX_PIXELS {
        return Err(Error::UnsupportedFormat(format!(
            "{que} de {w} × {h} píxeles: se abren hasta {} millones",
            MAX_PIXELS / 1_000_000
        )));
    }
    Ok(abierta as usize)
}

/// Un fichero que se acaba antes de tiempo, dicho así y no con las palabras de la librería.
fn cortado(que: &str) -> Error {
    Error::Decode(format!("{que}: el fichero está cortado, le falta el final"))
}

/// Quita el alfa (o lo que sobre) de un búfer entrelazado.
fn keep_channels<T: Copy>(v: Vec<T>, from: usize, to: usize) -> Vec<T> {
    if from == to {
        return v;
    }
    v.chunks_exact(from).flat_map(|px| px[..to].to_vec()).collect()
}

fn decode_tiff(bytes: &[u8]) -> Result<Decoded> {
    use tiff::ColorType;
    use tiff::decoder::{Decoder, DecodingResult, Limits};
    use tiff::tags::Tag;
    let err = |e: tiff::TiffError| match e {
        tiff::TiffError::IoError(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => cortado("TIFF"),
        e => Error::Decode(format!("TIFF: {e}")),
    };
    let mut d = Decoder::new(Cursor::new(bytes)).map_err(err)?;
    let (w, h) = d.dimensions().map_err(err)?;
    let ct = d.colortype().map_err(err)?;
    let bits = ct.bit_depth() as usize;
    let (from, to) = match ct {
        ColorType::Gray(8 | 16) => (1, 1),
        ColorType::GrayA(8 | 16) => (2, 1),
        ColorType::RGB(8 | 16) => (3, 3),
        ColorType::RGBA(8 | 16) => (4, 3),
        otro => return Err(Error::UnsupportedFormat(format!("TIFF {otro:?}: sólo gris o RGB de 8 o 16 bits"))),
    };
    // La librería se planta en 256 MB, y un fotograma de 35 mm a 6400 ppp en 48 bits son 329: el tope es lo que mide esta imagen. El de
    // las etiquetas, lo que ocupa el fichero. Sólo se suben: con el de la imagen mira también las etiquetas, y en una pequeña el
    // perfil no cabía.
    let mut tope = Limits::default();
    tope.decoding_buffer_size = tope.decoding_buffer_size.max(cabida("TIFF", w, h, from * bits / 8, bytes.len())?);
    tope.intermediate_buffer_size = tope.intermediate_buffer_size.max(tope.decoding_buffer_size);
    tope.ifd_value_size = tope.ifd_value_size.max(bytes.len());
    let mut d = d.with_limits(tope);
    let mut notes = Vec::new();
    if from != to {
        notes.push("El canal alfa del TIFF se descarta.".into());
    }
    if let Ok(v) = d.get_tag_u32(Tag::Unknown(274))
        && v != 1
    {
        notes.push(format!("El TIFF declara orientación {v}: el revelado empieza con ese giro."));
    }
    let icc = match d.find_tag(Tag::IccProfile).and_then(|v| v.map(tiff::decoder::ifd::Value::into_u8_vec).transpose())
    {
        Ok(p) => p,
        Err(e) => {
            notes.push(format!(
                "El TIFF lleva un perfil de color que no se puede leer ({e}): los colores pueden no ser los suyos."
            ));
            None
        }
    };
    let pixels = match d.read_image().map_err(err)? {
        DecodingResult::U8(v) => Pixels::U8(keep_channels(v, from, to)),
        DecodingResult::U16(v) => Pixels::U16(keep_channels(v, from, to)),
        _ => return Err(Error::UnsupportedFormat("TIFF de muestras que no son enteros de 8 o 16 bits".into())),
    };
    Ok((w, h, to as u8, pixels, icc.into(), notes))
}

fn decode_jpeg(bytes: &[u8]) -> Result<Decoded> {
    use zune_core::bytestream::ZCursor;
    use zune_core::colorspace::ColorSpace;
    use zune_core::options::DecoderOptions;
    use zune_jpeg::JpegDecoder;
    // Sin decir más, la librería no pasa de 16.384 píxeles por lado; un JPEG llega a 65.535.
    let grande = DecoderOptions::default().set_max_width(u16::MAX as usize).set_max_height(u16::MAX as usize);
    let entero = jpeg_entero(bytes);
    let err = |e: zune_jpeg::errors::DecodeErrors| {
        if entero { Error::Decode(format!("JPEG: {e:?}")) } else { cortado("JPEG") }
    };
    let mut probe = JpegDecoder::new_with_options(ZCursor::new(bytes), grande);
    probe.decode_headers().map_err(err)?;
    let info = probe.info().ok_or_else(|| Error::Decode("JPEG sin cabecera".into()))?;
    let (out, ch) = match info.components {
        1 => (ColorSpace::Luma, 1u8),
        3 => (ColorSpace::RGB, 3u8),
        n => {
            // CMYK e YCCK pedirían una conversión de color que este motor no hace a escondidas (§25.1).
            return Err(Error::UnsupportedFormat(format!("JPEG de {n} componentes (CMYK/YCCK)")));
        }
    };
    cabida("JPEG", info.width as u32, info.height as u32, ch as usize, bytes.len())?;
    let opts = grande.jpeg_set_out_colorspace(out);
    let mut d = JpegDecoder::new_with_options(ZCursor::new(bytes), opts);
    let pixels = d.decode().map_err(err)?;
    let mut notes = Vec::new();
    if !entero {
        notes.push("El JPEG está cortado: se enseña lo que hay, y lo que falta sale liso.".into());
    }
    let tag = match d.icc_profile() {
        Some(p) => Tag::Icc(p),
        None => match d.exif().and_then(|e| exif_color_space(e)) {
            Some(1) if ch == 3 => Tag::DeclaredSrgb,
            Some(0xFFFF) => {
                notes.push(
                    "El EXIF dice «sin calibrar» y no hay perfil: suele ser Adobe RGB. Se asigna sRGB; si la cámara \
                     estaba en Adobe RGB, los colores saldrán apagados."
                        .into(),
                );
                Tag::None
            }
            _ => Tag::None,
        },
    };
    Ok((info.width as u32, info.height as u32, ch, Pixels::U8(pixels), tag, notes))
}

/// Si un JPEG llega a su marca de final. Detrás puede haber más cosas (las ponen algunas cámaras y móviles), y dentro del EXIF hay otro
/// JPEG con la suya: por eso se va de marca en marca y no se busca en los últimos bytes. La librería, si falta, no dice nada.
fn jpeg_entero(v: &[u8]) -> bool {
    let mut i = 2;
    while let Some(&[a, b]) = v.get(i..i + 2) {
        match (a, b) {
            (0xFF, 0xD9) => return true,
            // Datos comprimidos (con sus 0xFF escapados y sus reinicios), o relleno.
            (0xFF, 0x00 | 0x01 | 0xD0..=0xD8) => i += 2,
            (0xFF, 0xFF) => i += 1,
            (0xFF, _) => match v.get(i + 2..i + 4) {
                Some(n) => i += 2 + u16::from_be_bytes([n[0], n[1]]).max(2) as usize,
                None => return false,
            },
            _ => i += 1,
        }
    }
    false
}

/// `ColorSpace` (0xA001) del IFD EXIF, a partir de los datos EXIF desde la cabecera TIFF. `None` si no está o los datos
/// no se entienden: es una pista, nunca un motivo para no abrir la imagen.
fn exif_color_space(e: &[u8]) -> Option<u16> {
    let le = match e.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |o: usize| -> Option<u16> {
        let b = e.get(o..o + 2)?;
        Some(if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    };
    let u32_at = |o: usize| -> Option<u32> {
        let b = e.get(o..o + 4)?;
        let a = [b[0], b[1], b[2], b[3]];
        Some(if le { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) })
    };
    let find = |ifd: usize, tag: u16| -> Option<usize> {
        let n = u16_at(ifd)? as usize;
        (0..n.min(512)).map(|i| ifd + 2 + i * 12).find(|&o| u16_at(o) == Some(tag))
    };
    let ifd0 = u32_at(4)? as usize;
    let exif_ifd = u32_at(find(ifd0, 0x8769)? + 8)? as usize;
    let entry = find(exif_ifd, 0xA001)?;
    u16_at(entry + 8)
}

fn decode_png(bytes: &[u8]) -> Result<Decoded> {
    use png::{BitDepth, ColorType, Transformations};
    let err = |e: png::DecodingError| match e {
        png::DecodingError::IoError(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => cortado("PNG"),
        e => Error::Decode(format!("PNG: {e}")),
    };
    let mut dec = png::Decoder::new(Cursor::new(bytes));
    // Paleta → RGB y gris de 1–4 bits → 8; los 16 bits se conservan.
    dec.set_transformations(Transformations::EXPAND);
    // El tamaño, de la cabecera y antes de nada: así el error dice cuánto dice medir. Una paleta sale en RGB.
    let c = dec.read_header_info().map_err(err)?;
    let muestras = if c.color_type == ColorType::Indexed { 3 } else { c.color_type.samples() };
    let muestra = muestras * if c.bit_depth == BitDepth::Sixteen { 2 } else { 1 };
    cabida("PNG", c.width, c.height, muestra, bytes.len())?;
    let mut r = dec.read_info().map_err(err)?;
    let mut notes = Vec::new();
    let icc = match (r.info().icc_profile.as_ref(), r.info().srgb) {
        (Some(c), _) => Tag::Icc(c.to_vec()),
        (None, Some(_)) => Tag::DeclaredSrgb,
        (None, None) => Tag::None,
    };
    if matches!(icc, Tag::None)
        && r.info().srgb.is_none()
        && (r.info().gama_chunk.is_some() || r.info().chrm_chunk.is_some())
    {
        notes.push("El PNG declara gAMA/cHRM sin perfil: no se usan y se asigna sRGB.".into());
    }
    let size = r.output_buffer_size().ok_or_else(|| Error::Decode("PNG demasiado grande".into()))?;
    let mut buf = vec![0u8; size];
    let o = r.next_frame(&mut buf).map_err(err)?;
    buf.truncate(o.buffer_size());
    let (from, to) = match o.color_type {
        ColorType::Grayscale => (1, 1),
        ColorType::GrayscaleAlpha => (2, 1),
        ColorType::Rgb => (3, 3),
        ColorType::Rgba => (4, 3),
        ColorType::Indexed => return Err(Error::Decode("PNG con paleta sin expandir".into())),
    };
    if from != to {
        notes.push("El canal alfa del PNG se descarta.".into());
    }
    let pixels = match o.bit_depth {
        BitDepth::Sixteen => {
            let v: Vec<u16> = buf.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            Pixels::U16(keep_channels(v, from, to))
        }
        BitDepth::Eight => Pixels::U8(keep_channels(buf, from, to)),
        otro => return Err(Error::Decode(format!("PNG de {otro:?} bits tras expandir"))),
    };
    Ok((o.width, o.height, to as u8, pixels, icc, notes))
}

/// Formato de exportación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Tiff8,
    Tiff16,
    Jpeg { quality: u8 },
}

impl ExportFormat {
    /// Valor máximo del código de salida para el formato.
    pub fn out_max(self) -> u32 {
        match self {
            ExportFormat::Tiff16 => 65_535,
            _ => 255,
        }
    }
}

/// Píxeles de un render sin el canal de relleno (RGBX → RGB).
fn strip_x<T: Copy>(v: &[T], channels: u8) -> Vec<T> {
    if channels == 4 { v.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect() } else { v.to_vec() }
}

/// Lo que el TIFF exportado dice en `Software`, y el EXIF cuando lo hay.
pub const SOFTWARE: &str = concat!("CedarLabs ", env!("CARGO_PKG_VERSION"));

/// Codifica un render con su perfil incrustado, sin más metadatos.
pub fn encode(buf: &RenderBuffer, icc: &[u8], format: ExportFormat) -> Result<Vec<u8>> {
    encode_with(buf, icc, format, &ExportMeta::default())
}

/// Codifica un render con su perfil incrustado y los metadatos de `meta` (I12).
pub fn encode_with(buf: &RenderBuffer, icc: &[u8], format: ExportFormat, meta: &ExportMeta) -> Result<Vec<u8>> {
    let rgb = buf.channels == 4;
    match (format, &buf.data) {
        (ExportFormat::Jpeg { quality }, RenderData::U8(v)) => {
            use jpeg_encoder::{ColorType, Encoder};
            if buf.width > u16::MAX as u32 || buf.height > u16::MAX as u32 {
                return Err(Error::Encode("JPEG admite hasta 65.535 píxeles por lado".into()));
            }
            let mut out = Vec::new();
            let mut e = Encoder::new(&mut out, quality.clamp(1, 100));
            let jerr = |e: jpeg_encoder::EncodingError| Error::Encode(format!("JPEG: {e}"));
            if let Some(r) = meta.resolution {
                use jpeg_encoder::{PixelDensity, PixelDensityUnit};
                let d = |v: f64| v.round().clamp(1.0, u16::MAX as f64) as u16;
                let unit = match r.unit {
                    ResolutionUnit::Inch => PixelDensityUnit::Inches,
                    ResolutionUnit::Centimeter => PixelDensityUnit::Centimeters,
                };
                e.set_density(PixelDensity { density: (d(r.x), d(r.y)), unit });
            }
            // El EXIF, primero de los APP1; después el XMP y el perfil (APP2).
            if let Some(x) = &meta.exif {
                e.add_app_segment(1, [b"Exif\0\0".as_slice(), x].concat()).map_err(jerr)?;
            }
            if let Some(x) = &meta.xmp {
                let seg = [XMP_APP1, x.as_bytes()].concat();
                if seg.len() > JPEG_SEGMENT_MAX {
                    return Err(Error::Internal(format!("XMP de {} bytes: no cabe en un segmento de JPEG", x.len())));
                }
                e.add_app_segment(1, seg).map_err(jerr)?;
            }
            e.add_icc_profile(icc).map_err(jerr)?;
            let data = strip_x(v, buf.channels);
            let ct = if rgb { ColorType::Rgb } else { ColorType::Luma };
            e.encode(&data, buf.width as u16, buf.height as u16, ct)
                .map_err(|e| Error::Encode(format!("JPEG: {e}")))?;
            Ok(out)
        }
        (ExportFormat::Tiff8, RenderData::U8(v)) => {
            let data = strip_x(v, buf.channels);
            if rgb {
                tiff_write::<tiff::encoder::colortype::RGB8>(buf, &data, icc, meta)
            } else {
                tiff_write::<tiff::encoder::colortype::Gray8>(buf, &data, icc, meta)
            }
        }
        (ExportFormat::Tiff16, RenderData::U16(v)) => {
            let data = strip_x(v, buf.channels);
            if rgb {
                tiff_write::<tiff::encoder::colortype::RGB16>(buf, &data, icc, meta)
            } else {
                tiff_write::<tiff::encoder::colortype::Gray16>(buf, &data, icc, meta)
            }
        }
        _ => Err(Error::Internal("profundidad del render distinta de la del formato".into())),
    }
}

fn tiff_write<C>(buf: &RenderBuffer, data: &[C::Inner], icc: &[u8], meta: &ExportMeta) -> Result<Vec<u8>>
where
    C: tiff::encoder::colortype::ColorType,
    [C::Inner]: tiff::encoder::TiffValue,
{
    use tiff::encoder::{Compression, TiffEncoder};
    use tiff::tags::Tag;
    let err = |e: tiff::TiffError| Error::Encode(format!("TIFF: {e}"));
    let mut out = Cursor::new(Vec::new());
    {
        let mut enc =
            TiffEncoder::new(&mut out).map_err(err)?.with_compression(Compression::Deflate(Default::default()));
        // Los directorios Exif y GPS van fuera de la cadena de páginas, antes de la imagen que los apunta.
        let dirs = match &meta.exif {
            Some(x) => Some(
                crate::metadata::exif_dirs(x).ok_or_else(|| Error::Internal("el bloque EXIF no es un TIFF".into()))?,
            ),
            None => None,
        };
        let mut sub = |fields: &[crate::metadata::Field], le: bool| -> Result<Option<u32>> {
            if fields.is_empty() {
                return Ok(None);
            }
            crate::metadata::write_directory(&mut enc, fields, le).map(Some).map_err(err)
        };
        let (exif_at, gps_at) = match &dirs {
            Some(d) => (sub(&d.exif, d.le)?, sub(&d.gps, d.le)?),
            None => (None, None),
        };
        let mut img = enc.new_image::<C>(buf.width, buf.height).map_err(err)?;
        img.encoder().write_tag(Tag::IccProfile, icc).map_err(err)?;
        img.encoder().write_tag(Tag::Software, SOFTWARE).map_err(err)?;
        if let Some(r) = meta.resolution {
            use tiff::tags::ResolutionUnit as U;
            img.resolution_unit(match r.unit {
                ResolutionUnit::Inch => U::Inch,
                ResolutionUnit::Centimeter => U::Centimeter,
            });
            img.x_resolution(crate::metadata::rational(r.x));
            img.y_resolution(crate::metadata::rational(r.y));
        }
        if let Some(d) = &dirs {
            crate::metadata::write_fields(img.encoder(), &d.ifd0, d.le).map_err(err)?;
        }
        if let Some(at) = exif_at {
            img.encoder().write_tag(Tag::Unknown(34665), at).map_err(err)?;
        }
        if let Some(at) = gps_at {
            img.encoder().write_tag(Tag::Unknown(34853), at).map_err(err)?;
        }
        if let Some(x) = &meta.xmp {
            img.encoder().write_tag(Tag::Unknown(700), x.as_bytes()).map_err(err)?;
        }
        img.write_data(data).map_err(err)?;
    }
    let mut bytes = out.into_inner();
    set_icc_type_undefined(&mut bytes)?;
    Ok(bytes)
}

/// El TIFF guarda el perfil ICC (etiqueta 34675) con tipo UNDEFINED (7); el codificador lo escribe como BYTE (1). Se corrige
/// en la primera IFD para seguir la especificación (TIFF/EP y el anexo B de ICC.1), que es lo que esperan otros lectores.
fn set_icc_type_undefined(b: &mut [u8]) -> Result<()> {
    let little = b.starts_with(b"II");
    let rd16 = |b: &[u8], o: usize| {
        if little { u16::from_le_bytes([b[o], b[o + 1]]) } else { u16::from_be_bytes([b[o], b[o + 1]]) }
    };
    let rd32 = |b: &[u8], o: usize| {
        let a = [b[o], b[o + 1], b[o + 2], b[o + 3]];
        if little { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) }
    };
    let ifd = rd32(b, 4) as usize;
    let n = rd16(b, ifd) as usize;
    for i in 0..n {
        let e = ifd + 2 + 12 * i;
        if rd16(b, e) == 34_675 {
            let t: u16 = 7;
            b[e + 2..e + 4].copy_from_slice(&if little { t.to_le_bytes() } else { t.to_be_bytes() });
            return Ok(());
        }
    }
    Err(Error::Encode("el TIFF salió sin perfil ICC".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icc;

    fn buffer_rgb16(w: u32, h: u32) -> RenderBuffer {
        let v: Vec<u16> = (0..w * h * 4).map(|i| if i % 4 == 3 { 65_535 } else { (i * 37 % 65_536) as u16 }).collect();
        RenderBuffer { width: w, height: h, channels: 4, data: RenderData::U16(v) }
    }

    #[test]
    fn tiff16_va_y_vuelve_con_su_perfil_y_bit_a_bit() {
        let buf = buffer_rgb16(33, 17);
        let perfil = icc::srgb_profile();
        let bytes = encode(&buf, &perfil, ExportFormat::Tiff16).unwrap();
        let (img, fmt) = decode(&bytes).unwrap();
        assert_eq!(fmt, SourceFormat::Tiff);
        assert_eq!(img.color.icc.as_slice(), perfil.as_slice());
        assert_eq!(img.color.source, icc::ColorSource::Embedded);
        let RenderData::U16(v) = &buf.data else { panic!() };
        assert_eq!(img.pixels, Pixels::U16(strip_x(v, 4)));
    }

    #[test]
    fn el_perfil_del_tiff_va_con_tipo_undefined() {
        let bytes = encode(&buffer_rgb16(4, 4), &icc::srgb_profile(), ExportFormat::Tiff16).unwrap();
        let ifd = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let n = u16::from_le_bytes(bytes[ifd..ifd + 2].try_into().unwrap()) as usize;
        let tipo = (0..n)
            .map(|i| ifd + 2 + 12 * i)
            .find(|&e| u16::from_le_bytes(bytes[e..e + 2].try_into().unwrap()) == 34_675)
            .map(|e| u16::from_le_bytes(bytes[e + 2..e + 4].try_into().unwrap()));
        assert_eq!(tipo, Some(7));
    }

    #[test]
    fn jpeg_conserva_el_perfil_y_se_parece() {
        let w = 64u32;
        let v: Vec<u8> = (0..w * w * 4).map(|i| if i % 4 == 3 { 255 } else { ((i / 4) % w * 4) as u8 }).collect();
        let buf = RenderBuffer { width: w, height: w, channels: 4, data: RenderData::U8(v.clone()) };
        let perfil = icc::srgb_profile();
        let (img, fmt) = decode(&encode(&buf, &perfil, ExportFormat::Jpeg { quality: 95 }).unwrap()).unwrap();
        assert_eq!(fmt, SourceFormat::Jpeg);
        assert_eq!(img.color.icc.as_slice(), perfil.as_slice());
        let Pixels::U8(p) = img.pixels else { panic!() };
        let orig = strip_x(&v, 4);
        let max = p.iter().zip(&orig).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
        assert!(max <= 6, "error máximo {max}");
    }

    /// EXIF mínimo: cabecera TIFF, IFD0 con el puntero al IFD EXIF y, en éste, `ColorSpace`.
    fn exif(le: bool, color_space: u16) -> Vec<u8> {
        let w16 = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        let w32 = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        let mut e = Vec::new();
        e.extend_from_slice(if le { b"II" } else { b"MM" });
        e.extend_from_slice(&w16(42));
        e.extend_from_slice(&w32(8));
        // IFD0 en 8: una entrada (0x8769, LONG, 1, → 26), siguiente 0.
        e.extend_from_slice(&w16(1));
        e.extend_from_slice(&w16(0x8769));
        e.extend_from_slice(&w16(4));
        e.extend_from_slice(&w32(1));
        e.extend_from_slice(&w32(26));
        e.extend_from_slice(&w32(0));
        // IFD EXIF en 26: una entrada (0xA001, SHORT, 1, valor).
        e.extend_from_slice(&w16(1));
        e.extend_from_slice(&w16(0xA001));
        e.extend_from_slice(&w16(3));
        e.extend_from_slice(&w32(1));
        e.extend_from_slice(&w16(color_space));
        e.extend_from_slice(&[0, 0]);
        e.extend_from_slice(&w32(0));
        e
    }

    #[test]
    fn exif_color_space_en_los_dos_ordenes_y_con_basura() {
        assert_eq!(exif_color_space(&exif(true, 1)), Some(1));
        assert_eq!(exif_color_space(&exif(false, 0xFFFF)), Some(0xFFFF));
        let mut corto = exif(true, 1);
        corto.truncate(30);
        assert_eq!(exif_color_space(&corto), None);
        assert_eq!(exif_color_space(b"XX\x00\x2a"), None);
        assert_eq!(exif_color_space(&[]), None);
    }

    #[test]
    fn png_con_trozo_srgb_es_srgb_declarado_no_asignado() {
        let mut bytes = Vec::new();
        {
            let mut e = png::Encoder::new(&mut bytes, 2, 1);
            e.set_color(png::ColorType::Rgb);
            e.set_depth(png::BitDepth::Eight);
            e.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
            e.write_header().unwrap().write_image_data(&[0, 128, 255, 10, 20, 30]).unwrap();
        }
        let (img, _) = decode(&bytes).unwrap();
        assert_eq!(img.color.source, icc::ColorSource::DeclaredSrgb);
        assert!(img.notes.iter().any(|n| n.contains("declara sRGB")), "{:?}", img.notes);
        assert!(!img.notes.iter().any(|n| n.contains("Sin perfil")), "{:?}", img.notes);
    }

    #[test]
    fn png_sin_perfil_se_interpreta_como_srgb_asignado_y_lo_dice() {
        let mut bytes = Vec::new();
        {
            let mut e = png::Encoder::new(&mut bytes, 3, 2);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Sixteen);
            let mut w = e.write_header().unwrap();
            let data: Vec<u8> = (0..3 * 2 * 4).flat_map(|i| (i as u16 * 1000).to_be_bytes()).collect();
            w.write_image_data(&data).unwrap();
        }
        let (img, _) = decode(&bytes).unwrap();
        assert_eq!(img.color.source, icc::ColorSource::AssumedSrgb);
        assert_eq!(img.channels, 3);
        assert_eq!(
            img.pixels,
            Pixels::U16(vec![
                0, 1000, 2000, 4000, 5000, 6000, 8000, 9000, 10_000, 12_000, 13_000, 14_000, 16_000, 17_000, 18_000,
                20_000, 21_000, 22_000
            ])
        );
        assert!(img.notes.iter().any(|n| n.contains("alfa")));
        assert!(img.notes.iter().any(|n| n.contains("se asigna sRGB")));
    }

    /// Los metadatos de una exportación: la resolución, el EXIF y el XMP llegan al fichero, y los píxeles no cambian.
    #[test]
    fn la_exportacion_lleva_resolucion_exif_y_xmp() {
        use crate::metadata::{Resolution, ResolutionUnit, exif_dirs, resolution, tests::bloque};
        let buf = buffer_rgb16(4, 4);
        let buf8 = RenderBuffer {
            width: 4,
            height: 4,
            channels: 4,
            data: RenderData::U8(match &buf.data {
                RenderData::U16(v) => v.iter().map(|&x| (x >> 8) as u8).collect(),
                RenderData::U8(_) => unreachable!(),
            }),
        };
        let r = Resolution::new(3200.0, 3200.0, ResolutionUnit::Inch);
        for le in [true, false] {
            let meta = ExportMeta {
                resolution: r,
                exif: Some(bloque(le)),
                xmp: Some("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>".into()),
                ..ExportMeta::default()
            };
            for (b, format) in [
                (&buf, ExportFormat::Tiff16),
                (&buf8, ExportFormat::Tiff8),
                (&buf8, ExportFormat::Jpeg { quality: 90 }),
            ] {
                let con = encode_with(b, &icc::srgb_profile(), format, &meta).unwrap();
                let sin = encode(b, &icc::srgb_profile(), format).unwrap();
                assert_eq!(
                    decode(&con).unwrap().0.pixels,
                    decode(&sin).unwrap().0.pixels,
                    "{format:?}: los píxeles cambiaron"
                );
                assert_eq!(resolution(&con), r, "{format:?}");
                assert_eq!(resolution(&sin), None, "{format:?}: sin pedirla no hay resolución");
                let exif = match format {
                    ExportFormat::Jpeg { .. } => {
                        let segs = crate::metadata::tests::segmentos(&con);
                        assert!(
                            segs.iter().any(|(m, p)| *m == 0xE1 && p.starts_with(crate::metadata::XMP_APP1)),
                            "sin XMP"
                        );
                        let e =
                            segs.iter().find_map(|(m, p)| (*m == 0xE1).then(|| p.strip_prefix(b"Exif\0\0")).flatten());
                        assert_eq!(e, Some(bloque(le).as_slice()), "el EXIF del JPEG no es el bloque");
                        exif_dirs(e.unwrap()).unwrap()
                    }
                    _ => {
                        let mut d = tiff::decoder::Decoder::new(Cursor::new(&con)).unwrap();
                        let tag = |d: &mut tiff::decoder::Decoder<_>, t| d.get_tag_ascii_string(t).unwrap();
                        assert_eq!(tag(&mut d, tiff::tags::Tag::Software), SOFTWARE, "Software lo pone CedarLabs");
                        assert_eq!(tag(&mut d, tiff::tags::Tag::Make), "Nikon");
                        assert!(d.find_tag(tiff::tags::Tag::Unknown(700)).unwrap().is_some(), "sin XMP");
                        exif_dirs(&con).unwrap()
                    }
                };
                let dto = exif.exif.iter().find(|f| f.tag == 36867).expect("sin fecha original");
                assert_eq!(dto.value, b"2026:06:21 19:05:30\0");
                let f = exif.exif.iter().find(|f| f.tag == 33437).expect("sin diafragma");
                let n = if exif.le {
                    u32::from_le_bytes(f.value[0..4].try_into().unwrap())
                } else {
                    u32::from_be_bytes(f.value[0..4].try_into().unwrap())
                };
                assert_eq!(
                    n,
                    8,
                    "{format:?}, bloque {}: el diafragma cambió de orden de bytes mal",
                    if le { "II" } else { "MM" }
                );
            }
        }
    }

    #[test]
    fn lo_que_no_es_imagen_se_rechaza_por_la_firma() {
        assert!(matches!(decode(b"GIF89a....."), Err(Error::UnsupportedFormat(_))));
        assert!(matches!(decode(b"II\x2b\x00rest"), Err(Error::UnsupportedFormat(_))));
        assert!(decode(b"II\x2a\x00\x08\x00\x00\x00corrupto").is_err());
    }
}
