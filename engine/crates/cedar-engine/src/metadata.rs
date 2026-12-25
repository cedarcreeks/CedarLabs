//! Metadatos de la exportación (I12, spec §27): la resolución del original y los bloques EXIF y XMP que se incrustan.
//!
//! El motor no decide **qué** se conserva: eso lo hace quien prepara el [`ExportMeta`] (en el proceso 2, `cedar-develop`
//! con el `meta` de Lightcraft). Aquí sólo se lee la resolución del original y se escriben los bloques en el fichero.
//! Un bloque EXIF es un flujo TIFF clásico (sin el prefijo `Exif\0\0`): en un JPEG va tal cual en un APP1; en un TIFF, sus
//! etiquetas descriptivas van al IFD0 y sus directorios Exif y GPS, a directorios aparte que el IFD0 apunta, como hace
//! `craft-image-codecs` (Lightcraft).

use crate::codec::SourceFormat;

/// La unidad de una resolución de impresión.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionUnit {
    Inch,
    Centimeter,
}

/// Resolución de impresión: píxeles por unidad. En un escaneo dice el tamaño físico del fotograma (3200 ppp en 35 mm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resolution {
    pub x: f64,
    pub y: f64,
    pub unit: ResolutionUnit,
}

impl Resolution {
    /// Sólo valores con sentido: finitos, positivos y por debajo de un millón por unidad.
    pub fn new(x: f64, y: f64, unit: ResolutionUnit) -> Option<Self> {
        let ok = |v: f64| v.is_finite() && v > 0.0 && v < 1e6;
        (ok(x) && ok(y)).then_some(Resolution { x, y, unit })
    }

    /// Píxeles por pulgada.
    pub fn ppi(&self) -> (f64, f64) {
        match self.unit {
            ResolutionUnit::Inch => (self.x, self.y),
            ResolutionUnit::Centimeter => (self.x * 2.54, self.y * 2.54),
        }
    }
}

/// Lo que una exportación lleva además de los píxeles y el perfil.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExportMeta {
    pub resolution: Option<Resolution>,
    /// Bloque EXIF: flujo TIFF clásico con el IFD0 y, si los hay, sus directorios Exif y GPS.
    pub exif: Option<Vec<u8>>,
    /// Paquete XMP.
    pub xmp: Option<String>,
    /// Los campos que se conservan, para el informe (`make`, `capture_time`, `resolution`…).
    pub carried: Vec<String>,
    /// Lo que no se pudo conservar y por qué, para el informe.
    pub notes: Vec<String>,
}

impl ExportMeta {
    /// Sólo la resolución del original (el motor de 0.1, sin Lightcraft).
    pub fn resolution_only(resolution: Option<Resolution>) -> Self {
        ExportMeta {
            resolution,
            carried: resolution.iter().map(|_| "resolution".to_string()).collect(),
            ..ExportMeta::default()
        }
    }
}

/// La resolución que declara el original, o `None` si no declara ninguna con unidad. Nunca falla: es un dato que se
/// conserva si está, no un motivo para no abrir la imagen.
pub fn resolution(bytes: &[u8]) -> Option<Resolution> {
    match SourceFormat::sniff(bytes).ok()? {
        SourceFormat::Tiff => tiff_resolution(bytes),
        SourceFormat::Jpeg => jpeg_resolution(bytes),
        SourceFormat::Png => png_resolution(bytes),
        SourceFormat::Raw(_) => None,
    }
}

/// `XResolution`, `YResolution` y `ResolutionUnit` del primer IFD. Sin unidad, la del estándar (pulgadas); con unidad
/// «ninguna», no hay resolución.
fn tiff_resolution(bytes: &[u8]) -> Option<Resolution> {
    use tiff::decoder::{Decoder, ifd::Value};
    use tiff::tags::Tag;
    let mut d = Decoder::new(std::io::Cursor::new(bytes)).ok()?;
    let rational = |v: Option<Value>| match v? {
        Value::Rational(n, d) if d != 0 => Some(n as f64 / d as f64),
        _ => None,
    };
    let x = rational(d.find_tag(Tag::XResolution).ok()?)?;
    let y = rational(d.find_tag(Tag::YResolution).ok()?)?;
    let unit = match d.find_tag(Tag::ResolutionUnit).ok()? {
        None => ResolutionUnit::Inch,
        Some(Value::Short(2)) => ResolutionUnit::Inch,
        Some(Value::Short(3)) => ResolutionUnit::Centimeter,
        _ => return None,
    };
    Resolution::new(x, y, unit)
}

/// Los segmentos de la cabecera de un JPEG (marcador y contenido), hasta el primer SOS.
fn jpeg_segments(b: &[u8]) -> Vec<(u8, &[u8])> {
    let mut out = Vec::new();
    let mut i = 2;
    while i + 4 <= b.len() && b[i] == 0xFF {
        let marker = b[i + 1];
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        let Some(payload) = b.get(i + 4..i + 2 + len.max(2)) else { break };
        out.push((marker, payload));
        i += 2 + len.max(2);
    }
    out
}

/// La del EXIF (`XResolution` y su unidad en el IFD0), que es la que lee ImageIO; si no hay, la densidad JFIF con unidad.
/// ImageIO escribe la densidad JFIF sin unidad y los ppp en el EXIF (medido con `meta_camara.jpg`).
fn jpeg_resolution(b: &[u8]) -> Option<Resolution> {
    let segs = jpeg_segments(b);
    let exif = segs.iter().find_map(|&(m, p)| (m == 0xE1).then(|| p.strip_prefix(b"Exif\0\0")).flatten());
    if let Some(r) = exif.and_then(exif_ifd0_resolution) {
        return Some(r);
    }
    let jfif = segs.iter().find_map(|&(m, p)| (m == 0xE0).then(|| p.strip_prefix(b"JFIF\0")).flatten())?;
    let unit = match *jfif.get(2)? {
        1 => ResolutionUnit::Inch,
        2 => ResolutionUnit::Centimeter,
        _ => return None,
    };
    let x = u16::from_be_bytes([*jfif.get(3)?, *jfif.get(4)?]) as f64;
    let y = u16::from_be_bytes([*jfif.get(5)?, *jfif.get(6)?]) as f64;
    Resolution::new(x, y, unit)
}

/// `XResolution`, `YResolution` y `ResolutionUnit` del IFD0 de un bloque EXIF (sin unidad, pulgadas, como en TIFF).
fn exif_ifd0_resolution(b: &[u8]) -> Option<Resolution> {
    let (le, ifd0, _) = reader(b)?;
    let get = |tag: u16| ifd0.fields.iter().find(|f| f.tag == tag);
    let u32v = |v: &[u8]| {
        let a = [v[0], v[1], v[2], v[3]];
        if le { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) }
    };
    let rational = |tag: u16| -> Option<f64> {
        let f = get(tag).filter(|f| f.ty == 5 && f.value.len() == 8)?;
        let (n, d) = (u32v(&f.value[0..4]), u32v(&f.value[4..8]));
        (d != 0).then(|| n as f64 / d as f64)
    };
    let unit = match get(296).filter(|f| f.ty == 3 && f.value.len() == 2) {
        None => ResolutionUnit::Inch,
        Some(f) => match if le {
            u16::from_le_bytes([f.value[0], f.value[1]])
        } else {
            u16::from_be_bytes([f.value[0], f.value[1]])
        } {
            2 => ResolutionUnit::Inch,
            3 => ResolutionUnit::Centimeter,
            _ => return None,
        },
    };
    Resolution::new(rational(282)?, rational(283)?, unit)
}

/// `pHYs` en píxeles por metro, pasado a centímetros.
fn png_resolution(bytes: &[u8]) -> Option<Resolution> {
    let dec = png::Decoder::new(std::io::Cursor::new(bytes));
    let r = dec.read_info().ok()?;
    let d = r.info().pixel_dims?;
    match d.unit {
        png::Unit::Meter => Resolution::new(d.xppu as f64 / 100.0, d.yppu as f64 / 100.0, ResolutionUnit::Centimeter),
        png::Unit::Unspecified => None,
    }
}

/// Una entrada de un directorio, con su valor en el orden de bytes del flujo del que sale.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Field {
    pub tag: u16,
    pub ty: u16,
    pub count: u32,
    pub value: Vec<u8>,
}

/// Los directorios de un bloque EXIF.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ExifDirs {
    pub le: bool,
    pub ifd0: Vec<Field>,
    pub exif: Vec<Field>,
    pub gps: Vec<Field>,
}

const TAG_EXIF_IFD: u16 = 34665;
const TAG_GPS_IFD: u16 = 34853;
const TAG_INTEROP_IFD: u16 = 40965;
/// Las etiquetas del IFD0 de un bloque EXIF que pasan al IFD0 de un TIFF: descripción, marca, modelo, orientación, fecha,
/// autor, valoración y copyright. `Software` la escribe el codificador (es CedarLabs); la estructura y la resolución son
/// de la imagen.
const IFD0_TAGS: [u16; 9] = [270, 271, 272, 274, 306, 315, 18246, 18249, 33432];
/// Como mucho tantas entradas por directorio.
const MAX_FIELDS: usize = 1024;

/// Bytes por elemento de cada tipo TIFF (`None` para un tipo desconocido, que no se copia).
fn type_len(ty: u16) -> Option<usize> {
    match ty {
        1 | 2 | 6 | 7 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 | 13 => Some(4),
        5 | 10 | 12 => Some(8),
        _ => None,
    }
}

/// Lee un bloque EXIF. `None` si no es un flujo TIFF clásico con un IFD0 dentro. Las entradas cuyo valor no cabe en el
/// bloque se saltan.
pub(crate) fn exif_dirs(b: &[u8]) -> Option<ExifDirs> {
    let (le, ifd0, ifd) = reader(b)?;
    let sub = |tag: u16| -> Vec<Field> {
        pointer(&ifd0.fields, tag, le).and_then(&ifd).map(|d| d.fields).unwrap_or_default()
    };
    let mut exif = sub(TAG_EXIF_IFD);
    exif.retain(|f| f.tag != TAG_INTEROP_IFD);
    let gps = sub(TAG_GPS_IFD);
    let ifd0 = ifd0.fields.into_iter().filter(|f| IFD0_TAGS.contains(&f.tag)).collect();
    Some(ExifDirs { le, ifd0, exif, gps })
}

/// Qué le pasa a un bloque EXIF dañado: que no es un flujo TIFF, o qué partes de sus directorios IFD0, Exif y GPS no se
/// pueden leer (lo que pasa con un bloque truncado). `None` si se lee entero. El `meta` de Lightcraft lee lo que puede de
/// un bloque truncado sin decir nada (medido con `meta_camara.jpg` cortado: de 30 a 400 de sus 484 bytes, `try_read_exif`
/// da Ok y pierde la marca, el diafragma o el GPS); esto es lo que lo dice.
pub fn exif_damage(b: &[u8]) -> Option<String> {
    let Some((le, ifd0, ifd)) = reader(b) else {
        return Some("no es un flujo TIFF legible".into());
    };
    let mut partes = Vec::new();
    let mut lost = ifd0.lost;
    for (tag, nombre) in [(TAG_EXIF_IFD, "Exif"), (TAG_GPS_IFD, "GPS")] {
        if let Some(at) = pointer(&ifd0.fields, tag, le) {
            match ifd(at) {
                Some(d) => lost += d.lost,
                None => partes.push(format!("el directorio {nombre} está fuera del bloque")),
            }
        }
    }
    if lost > 0 {
        partes.insert(
            0,
            if lost == 1 { "1 entrada no se puede leer".into() } else { format!("{lost} entradas no se pueden leer") },
        );
    }
    (!partes.is_empty()).then(|| partes.join("; "))
}

/// La posición a la que apunta la etiqueta `tag` (un LONG) de un directorio.
fn pointer(fields: &[Field], tag: u16, le: bool) -> Option<usize> {
    let f = fields.iter().find(|f| f.tag == tag && f.value.len() == 4)?;
    let a = [f.value[0], f.value[1], f.value[2], f.value[3]];
    Some(if le { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) } as usize)
}

/// Un directorio leído: sus entradas legibles y cuántas no se pudieron leer (cabecera o valor fuera del bloque). Las de
/// un tipo desconocido no se leen ni cuentan como perdidas: no se sabe copiarlas.
struct Dir {
    fields: Vec<Field>,
    lost: usize,
}

/// El orden de bytes de un flujo TIFF clásico, su IFD0 y un lector de directorios por posición.
#[allow(clippy::type_complexity)]
fn reader(b: &[u8]) -> Option<(bool, Dir, impl Fn(usize) -> Option<Dir> + '_)> {
    let le = match b.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = move |o: usize| -> Option<u16> {
        let v = b.get(o..o + 2)?;
        Some(if le { u16::from_le_bytes([v[0], v[1]]) } else { u16::from_be_bytes([v[0], v[1]]) })
    };
    let u32_at = move |o: usize| -> Option<u32> {
        let v = b.get(o..o + 4)?;
        let a = [v[0], v[1], v[2], v[3]];
        Some(if le { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) })
    };
    if u16_at(2)? != 42 {
        return None;
    }
    let ifd = move |at: usize| -> Option<Dir> {
        let n = (u16_at(at)? as usize).min(MAX_FIELDS);
        let mut d = Dir { fields: Vec::new(), lost: 0 };
        for i in 0..n {
            let e = at + 2 + i * 12;
            let (Some(tag), Some(ty), Some(count)) = (u16_at(e), u16_at(e + 2), u32_at(e + 4)) else {
                d.lost += n - i;
                break;
            };
            let Some(size) = type_len(ty).and_then(|l| l.checked_mul(count as usize)) else { continue };
            let value = if size <= 4 {
                b.get(e + 8..e + 8 + size)
            } else {
                u32_at(e + 8).and_then(|o| b.get(o as usize..(o as usize).checked_add(size)?))
            };
            match value {
                Some(v) => d.fields.push(Field { tag, ty, count, value: v.to_vec() }),
                None => d.lost += 1,
            }
        }
        Some(d)
    };
    let ifd0 = ifd(u32_at(4)? as usize)?;
    Some((le, ifd0, ifd))
}

/// `value` de tipo `ty` en el orden `to_le`, desde `from_le`.
fn reorder(ty: u16, value: &[u8], from_le: bool, to_le: bool) -> Vec<u8> {
    let n = match ty {
        5 | 10 => 4, // un RATIONAL son dos LONG
        12 => 8,
        t => type_len(t).unwrap_or(1),
    };
    if from_le == to_le || n == 1 {
        return value.to_vec();
    }
    value.chunks(n).flat_map(|c| c.iter().rev().copied()).collect()
}

/// Escribe `fields` en un directorio fuera de la cadena de páginas y devuelve su posición para la etiqueta que lo apunta.
pub(crate) fn write_directory<W: std::io::Write + std::io::Seek, K: tiff::encoder::TiffKind>(
    enc: &mut tiff::encoder::TiffEncoder<W, K>,
    fields: &[Field],
    from_le: bool,
) -> tiff::TiffResult<K::OffsetType> {
    let mut sub = enc.extra_directory()?;
    write_fields(&mut sub, fields, from_le)?;
    Ok(sub.finish_with_offsets()?.offset)
}

/// Añade `fields` al directorio `d`, en el orden de bytes del fichero (el nativo).
pub(crate) fn write_fields<W: std::io::Write + std::io::Seek, K: tiff::encoder::TiffKind>(
    d: &mut tiff::encoder::DirectoryEncoder<'_, W, K>,
    fields: &[Field],
    from_le: bool,
) -> tiff::TiffResult<()> {
    use tiff::tags::{Tag, Type};
    let mut dir = tiff::Directory::empty();
    for f in fields {
        let Some(ty) = Type::from_u16(f.ty) else { continue };
        let entry = d.write_entry_bytes(ty, &reorder(f.ty, &f.value, from_le, cfg!(target_endian = "little")))?;
        dir.extend([(Tag::from_u16_exhaustive(f.tag), entry)]);
    }
    d.extend_from(&dir);
    Ok(())
}

/// Un racional que aproxima `v` con milésimas (exacto para los enteros).
pub(crate) fn rational(v: f64) -> tiff::encoder::Rational {
    let r = |n: u32, d: u32| tiff::encoder::Rational { n, d };
    if v.fract() == 0.0 {
        return r(v as u32, 1);
    }
    let (mut n, mut d) = ((v * 1000.0).round() as u32, 1000u32);
    let g = gcd(n, d);
    n /= g;
    d /= g;
    r(n, d)
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a.max(1) } else { gcd(b, a % b) }
}

/// El identificador de un paquete XMP en un APP1 de JPEG.
pub(crate) const XMP_APP1: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
/// Lo más que cabe en un segmento de JPEG (65.535 menos los dos bytes de la longitud).
pub(crate) const JPEG_SEGMENT_MAX: usize = 65_533;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Un bloque EXIF a mano: IFD0 con marca y la etiqueta que apunta al directorio Exif, que lleva la fecha original.
    pub(crate) fn bloque(le: bool) -> Vec<u8> {
        let u16b = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        let u32b = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        let mut b = Vec::new();
        b.extend_from_slice(if le { b"II" } else { b"MM" });
        b.extend_from_slice(&u16b(42));
        b.extend_from_slice(&u32b(8));
        // IFD0 en 8: 3 entradas (Make, Software, ExifIFD) → 2 + 36 + 4 = 42 → valores desde 50.
        b.extend_from_slice(&u16b(3));
        for (tag, ty, count, val) in [(271u16, 2u16, 6u32, 50u32), (305, 2, 4, 56), (TAG_EXIF_IFD, 4, 1, 60)] {
            b.extend_from_slice(&u16b(tag));
            b.extend_from_slice(&u16b(ty));
            b.extend_from_slice(&u32b(count));
            b.extend_from_slice(&u32b(val));
        }
        b.extend_from_slice(&u32b(0));
        b.extend_from_slice(b"Nikon\0");
        b.extend_from_slice(b"abc\0");
        assert_eq!(b.len(), 60);
        // Exif en 60: DateTimeOriginal (20 bytes) y FNumber (RATIONAL 8/1).
        b.extend_from_slice(&u16b(2));
        for (tag, ty, count, val) in [(36867u16, 2u16, 20u32, 90u32), (33437, 5, 1, 110)] {
            b.extend_from_slice(&u16b(tag));
            b.extend_from_slice(&u16b(ty));
            b.extend_from_slice(&u32b(count));
            b.extend_from_slice(&u32b(val));
        }
        b.extend_from_slice(&u32b(0));
        assert_eq!(b.len(), 90);
        b.extend_from_slice(b"2026:06:21 19:05:30\0");
        b.extend_from_slice(&u32b(8));
        b.extend_from_slice(&u32b(1));
        b
    }

    /// Los segmentos de la cabecera de un JPEG, con su contenido copiado.
    pub(crate) fn segmentos(b: &[u8]) -> Vec<(u8, Vec<u8>)> {
        jpeg_segments(b).into_iter().map(|(m, p)| (m, p.to_vec())).collect()
    }

    #[test]
    fn lee_un_bloque_exif_en_los_dos_ordenes() {
        for le in [true, false] {
            let d = exif_dirs(&bloque(le)).unwrap();
            assert_eq!(d.le, le);
            // Software no pasa (la escribe el codificador) ni el puntero.
            assert_eq!(d.ifd0.iter().map(|f| f.tag).collect::<Vec<_>>(), vec![271]);
            assert_eq!(d.ifd0[0].value, b"Nikon\0");
            assert_eq!(d.exif.iter().map(|f| f.tag).collect::<Vec<_>>(), vec![36867, 33437]);
            assert_eq!(d.exif[0].value, b"2026:06:21 19:05:30\0");
            assert!(d.gps.is_empty());
            let fnum = &d.exif[1].value;
            let n = if le {
                u32::from_le_bytes(fnum[0..4].try_into().unwrap())
            } else {
                u32::from_be_bytes(fnum[0..4].try_into().unwrap())
            };
            assert_eq!(n, 8);
        }
    }

    #[test]
    fn un_bloque_roto_no_revienta() {
        let b = bloque(true);
        for corte in [0, 3, 8, 20, 49, 61, 95] {
            let _ = exif_dirs(&b[..corte]);
        }
        assert!(exif_dirs(b"no es exif").is_none());
        // Un valor que apunta fuera se salta; el resto se lee.
        let mut malo = b.clone();
        malo[10 + 8..10 + 12].copy_from_slice(&9999u32.to_le_bytes());
        let d = exif_dirs(&malo).unwrap();
        assert!(d.ifd0.is_empty(), "la marca apuntaba fuera");
        assert_eq!(d.exif.len(), 2);
    }

    #[test]
    fn un_bloque_truncado_se_dice() {
        for le in [true, false] {
            let b = bloque(le);
            assert_eq!(exif_damage(&b), None, "el bloque entero no está dañado");
            // Sin la fecha ni el diafragma (los valores del directorio Exif, desde 90).
            assert_eq!(exif_damage(&b[..95]).as_deref(), Some("2 entradas no se pueden leer"));
            // Sin el directorio Exif entero (empieza en 60).
            assert_eq!(exif_damage(&b[..58]).as_deref(), Some("el directorio Exif está fuera del bloque"));
            // La marca apunta a 50: cortado ahí, falta su valor (el del Software, de 4 bytes, va en la propia entrada).
            assert_eq!(
                exif_damage(&b[..49]).as_deref(),
                Some("1 entrada no se puede leer; el directorio Exif está fuera del bloque")
            );
            // Cortado dentro de la tabla del IFD0: las tres entradas.
            assert!(exif_damage(&b[..12]).unwrap().starts_with("3 entradas"));
            assert_eq!(exif_damage(&b[..3]).as_deref(), Some("no es un flujo TIFF legible"));
        }
    }

    #[test]
    fn racionales() {
        let r = rational(3200.0);
        assert_eq!((r.n, r.d), (3200, 1));
        let r = rational(118.11);
        assert_eq!((r.n, r.d), (11811, 100));
        let r = rational(299.5);
        assert_eq!((r.n, r.d), (599, 2));
    }

    #[test]
    fn la_resolucion_tiene_sentido() {
        assert!(Resolution::new(0.0, 300.0, ResolutionUnit::Inch).is_none());
        assert!(Resolution::new(f64::NAN, 300.0, ResolutionUnit::Inch).is_none());
        assert!(Resolution::new(300.0, 1e7, ResolutionUnit::Inch).is_none());
        let r = Resolution::new(118.11, 118.11, ResolutionUnit::Centimeter).unwrap();
        assert!((r.ppi().0 - 299.9994).abs() < 1e-3);
    }

    #[test]
    fn jfif_sin_unidad_no_es_resolucion() {
        // SOI, APP0 JFIF con unidad 0 y densidad 300, EOI.
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        b.extend_from_slice(b"JFIF\0\x01\x01\x00\x01\x2C\x01\x2C\x00\x00");
        b.extend_from_slice(&[0xFF, 0xD9]);
        assert_eq!(jpeg_resolution(&b), None);
        b[13] = 1;
        assert_eq!(jpeg_resolution(&b), Resolution::new(300.0, 300.0, ResolutionUnit::Inch));
        b[13] = 2;
        assert_eq!(jpeg_resolution(&b), Resolution::new(300.0, 300.0, ResolutionUnit::Centimeter));
    }
}
