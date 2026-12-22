//! Los metadatos del original que pasan a la exportación (I12, spec §27): EXIF, XMP e IPTC leídos con el `meta` de
//! Lightcraft y escritos con él, con **su** lista de exportación (`engine::export::export_metadata`, política «todo»).
//!
//! No se copian los bloques del original: se leen campo a campo y se escriben de nuevo. Así no pasa nada que mentiría en
//! la exportación (la orientación, el tamaño, la miniatura del negativo, el `ColorSpace`, los ajustes de otro programa) y
//! sólo se escribe lo que se entiende. Lo que no está en la lista, tampoco pasa (los números de serie, el flash, el
//! programa de exposición), como en Lightcraft.

use cedar_engine::codec::{ExportFormat, SOFTWARE};
use cedar_engine::metadata::{ExportMeta, Resolution};
use lightcraft_meta::Metadata;
pub use lightcraft_meta::Orientation;

use crate::salida::{ExportOptions, MetadataPolicy, Rights};

/// Lo que cabe de XMP en un APP1 de JPEG (65.533 menos el identificador de 29 bytes).
const XMP_EN_JPEG: usize = 65_533 - 29;

/// El giro con que la cámara guardó la foto: la orientación del EXIF (o del primer directorio de un TIFF), como la mira
/// Lightcraft, que no hace caso de la que sólo dice el XMP. Sin ella, ninguno (T018).
pub fn giro(bytes: &[u8]) -> Orientation {
    lightcraft_meta::exif_orientation(bytes).unwrap_or_default()
}

/// Los metadatos del original, leídos una vez al abrirlo.
#[derive(Debug, Clone, Default)]
pub struct Metadatos {
    leidos: Metadata,
    resolucion: Option<Resolution>,
    notas: Vec<String>,
}

impl Metadatos {
    /// Lee los metadatos del fichero. Nunca falla: lo que no se entiende se queda fuera y lo dice una nota, que llega al
    /// informe de exportación.
    pub fn leer(bytes: &[u8], resolucion: Option<Resolution>) -> Self {
        let mut notas = Vec::new();
        let e = lightcraft_meta::embedded(bytes);
        if let Some(x) = &e.exif {
            let x = lightcraft_meta::strip_exif_header(x);
            // Lightcraft lee lo que puede de un bloque truncado sin decirlo: el daño lo cuenta el motor.
            match lightcraft_meta::try_read_exif(x) {
                Err(err) => notas.push(format!("El EXIF del original no se pudo leer ({err}): no se conserva.")),
                Ok(_) => {
                    if let Some(d) = cedar_engine::metadata::exif_damage(x) {
                        notas.push(format!(
                            "El EXIF del original no se pudo leer entero ({d}): se conserva lo legible."
                        ));
                    }
                }
            }
        }
        if let Some(x) = &e.xmp
            && let Err(err) = lightcraft_meta::parse_xmp(x)
        {
            notas.push(format!("El XMP del original no se pudo leer ({err:?}): no se conserva."));
        }
        Metadatos { leidos: lightcraft_meta::extract(bytes), resolucion, notas }
    }

    /// Los metadatos que se exportan: los de la lista de Lightcraft, con `Software` de CedarLabs y la orientación normal
    /// (los píxeles salen como los enseña CedarLabs).
    pub fn para_exportar(&self) -> Metadata {
        let m = &self.leidos;
        let texto = |s: &Option<String>| s.as_ref().filter(|v| !v.trim().is_empty()).cloned();
        Metadata {
            copyright: texto(&m.copyright),
            copyright_marked: m.copyright_marked,
            usage_terms: texto(&m.usage_terms),
            copyright_url: texto(&m.copyright_url),
            artist: texto(&m.artist),
            title: texto(&m.title),
            caption: texto(&m.caption),
            alt_text: texto(&m.alt_text),
            extended_description: texto(&m.extended_description),
            sublocation: texto(&m.sublocation),
            city: texto(&m.city),
            state: texto(&m.state),
            country: texto(&m.country),
            keywords: m.keywords.clone(),
            hierarchical_keywords: m.hierarchical_keywords.clone(),
            capture_time: m.capture_time,
            rating: m.rating.filter(|&r| r > 0),
            gps: m.gps,
            make: texto(&m.make),
            model: texto(&m.model),
            lens_make: texto(&m.lens_make),
            lens_model: texto(&m.lens_model),
            focal_length: m.focal_length,
            f_number: m.f_number,
            exposure_time: m.exposure_time,
            iso: m.iso,
            software: Some(SOFTWARE.to_string()),
            orientation: Some(Orientation::Normal),
            ..Metadata::default()
        }
    }

    /// Lo que llena las fichas del nombre de un fichero exportado (I13.4, X8, DT042), como lo lee la importación de
    /// Lightcraft (su `meta_of`): la cámara es la marca y el modelo, el objetivo su modelo o, si no lo dice, el rango que
    /// cubre (`lens_spec_name`), y la fecha la de la toma (`to_iso`). Lo que el original no trae se queda como estaba.
    pub fn para_nombres(&self, f: &mut crate::nombres::Facts) {
        let m = &self.leidos;
        f.camera =
            [m.make.clone().unwrap_or_default(), m.model.clone().unwrap_or_default()].join(" ").trim().to_string();
        f.lens =
            m.lens_model.clone().or_else(|| m.lens_spec.and_then(lightcraft_meta::lens_spec_name)).unwrap_or_default();
        f.iso = m.iso;
        f.title = m.title.clone().unwrap_or_default();
        f.creator = m.artist.clone().unwrap_or_default();
        if let Some(d) = &m.capture_time {
            f.date = d.to_iso();
        }
    }

    /// Los metadatos que se exportan con una política (I13.4, X3), como `export_metadata` de Lightcraft: los derechos (y
    /// `Software`) con cualquiera salvo «nada»; con «todo» y «todo menos la cámara», además el título, la descripción, la
    /// ubicación (salvo que se quite), las palabras clave, la fecha de la toma, la valoración y la orientación; y con
    /// «todo», la cámara, el objetivo y los datos de la toma. `None` es no escribir nada.
    pub fn para_exportar_con(&self, politica: MetadataPolicy, quitar_ubicacion: bool) -> Option<Metadata> {
        self.para_exportar_con_derechos(politica, quitar_ubicacion, None)
    }

    /// `para_exportar_con` con los derechos de una receta en lugar de los del original (I13.4, X4), puestos antes de mirar
    /// la política, como en `export_metadata` de Lightcraft.
    pub fn para_exportar_con_derechos(
        &self,
        politica: MetadataPolicy,
        quitar_ubicacion: bool,
        derechos: Option<&Rights>,
    ) -> Option<Metadata> {
        let t = self.para_exportar();
        let mut m = Metadata {
            copyright: t.copyright,
            copyright_marked: t.copyright_marked,
            usage_terms: t.usage_terms,
            copyright_url: t.copyright_url,
            artist: t.artist,
            software: t.software,
            ..Metadata::default()
        };
        if let Some(r) = derechos {
            r.apply(&mut m);
        }
        match politica {
            MetadataPolicy::None => return None,
            MetadataPolicy::Copyright => return Some(m),
            MetadataPolicy::All | MetadataPolicy::AllExceptCamera => {}
        }
        m.title = t.title;
        m.caption = t.caption;
        m.alt_text = t.alt_text;
        m.extended_description = t.extended_description;
        if !quitar_ubicacion {
            m.sublocation = t.sublocation;
            m.city = t.city;
            m.state = t.state;
            m.country = t.country;
            m.gps = t.gps;
        }
        m.keywords = t.keywords;
        m.hierarchical_keywords = t.hierarchical_keywords;
        m.capture_time = t.capture_time;
        m.rating = t.rating;
        m.orientation = t.orientation;
        if politica == MetadataPolicy::All {
            m.make = t.make;
            m.model = t.model;
            m.lens_make = t.lens_make;
            m.lens_model = t.lens_model;
            m.focal_length = t.focal_length;
            m.f_number = t.f_number;
            m.exposure_time = t.exposure_time;
            m.iso = t.iso;
        }
        Some(m)
    }

    /// Los campos que se conservan, por su nombre en Lightcraft, y `resolution` si el original la declara.
    pub fn conservados(&self) -> Vec<String> {
        self.conservados_de(Some(&self.para_exportar()))
    }

    /// Los campos de `m` (los que se escriben), por su nombre en Lightcraft, y `resolution` si el original la declara (la
    /// resolución va con cualquier política: es del tamaño de impresión, como el ppi de Lightcraft).
    fn conservados_de(&self, m: Option<&Metadata>) -> Vec<String> {
        let vacio = Metadata::default();
        let m = m.unwrap_or(&vacio);
        let mut v: Vec<&str> = Vec::new();
        let mut si = |c: bool, n: &'static str| {
            if c {
                v.push(n)
            }
        };
        si(m.make.is_some(), "make");
        si(m.model.is_some(), "model");
        si(m.lens_make.is_some(), "lens_make");
        si(m.lens_model.is_some(), "lens_model");
        si(m.capture_time.is_some(), "capture_time");
        si(m.exposure_time.is_some(), "exposure_time");
        si(m.f_number.is_some(), "f_number");
        si(m.iso.is_some(), "iso");
        si(m.focal_length.is_some(), "focal_length");
        si(m.gps.is_some(), "gps");
        si(m.artist.is_some(), "artist");
        si(m.copyright.is_some(), "copyright");
        si(m.copyright_marked.is_some(), "copyright_marked");
        si(m.usage_terms.is_some(), "usage_terms");
        si(m.copyright_url.is_some(), "copyright_url");
        si(m.title.is_some(), "title");
        si(m.caption.is_some(), "caption");
        si(m.alt_text.is_some(), "alt_text");
        si(m.extended_description.is_some(), "extended_description");
        si(m.sublocation.is_some(), "sublocation");
        si(m.city.is_some(), "city");
        si(m.state.is_some(), "state");
        si(m.country.is_some(), "country");
        si(!m.keywords.is_empty(), "keywords");
        si(!m.hierarchical_keywords.is_empty(), "hierarchical_keywords");
        si(m.rating.is_some(), "rating");
        let mut v: Vec<String> = v.into_iter().map(String::from).collect();
        if self.resolucion.is_some() {
            v.push("resolution".into());
        }
        v
    }

    /// Lo que se incrusta en una exportación de `format`. Sin ningún campo que conservar no se escribe ni EXIF ni XMP: la
    /// exportación es la de antes de I12 (M3 de `docs/TESTING.md`).
    pub fn para(&self, format: ExportFormat) -> ExportMeta {
        self.para_con(format, MetadataPolicy::All, false)
    }

    /// `para` con una política de metadatos y, si se pide, sin la ubicación (I13.4, X3).
    pub fn para_con(&self, format: ExportFormat, politica: MetadataPolicy, quitar_ubicacion: bool) -> ExportMeta {
        let o = ExportOptions { metadata: politica, remove_location: quitar_ubicacion, ..ExportOptions::default() };
        self.para_opciones(format, &o)
    }

    /// `para` con las opciones de salida: la política, quitar la ubicación y los derechos de la receta (I13.4, X3 y X4).
    pub fn para_opciones(&self, format: ExportFormat, o: &ExportOptions) -> ExportMeta {
        let filtrados = self.para_exportar_con_derechos(o.metadata, o.remove_location, o.rights.as_ref());
        let carried = self.conservados_de(filtrados.as_ref());
        let mut notes = self.notas.clone();
        let hay = carried.iter().any(|c| c != "resolution");
        let m = filtrados.unwrap_or_default();
        let mut xmp = hay.then(|| lightcraft_meta::write_xmp(&m, None));
        if matches!(format, ExportFormat::Jpeg { .. })
            && let Some(x) = xmp.take_if(|x| x.len() > XMP_EN_JPEG)
        {
            notes.push(format!(
                "El XMP ({} bytes) no cabe en un JPEG (hasta {XMP_EN_JPEG}): no se escribe; lo que también va en el EXIF, sí.",
                x.len()
            ));
        }
        ExportMeta {
            resolution: self.resolucion,
            exif: hay.then(|| lightcraft_meta::write_exif(&m)),
            xmp,
            carried,
            notes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sin_campos_no_se_escribe_ni_exif_ni_xmp() {
        let m = Metadatos::leer(&[], None);
        for f in [ExportFormat::Tiff16, ExportFormat::Jpeg { quality: 90 }] {
            let e = m.para(f);
            assert_eq!((e.exif.is_none(), e.xmp.is_none()), (true, true), "{f:?}");
            assert!(e.carried.is_empty() && e.notes.is_empty());
        }
    }

    /// Un XMP que no cabe en un APP1 no se escribe en el JPEG, y se dice; en el TIFF sí va.
    #[test]
    fn un_xmp_grande_no_va_en_el_jpeg_y_se_dice() {
        let leidos = Metadata { caption: Some("x".repeat(70_000)), ..Metadata::default() };
        let m = Metadatos { leidos, resolucion: None, notas: Vec::new() };
        let jpeg = m.para(ExportFormat::Jpeg { quality: 90 });
        assert!(jpeg.xmp.is_none());
        assert!(jpeg.notes.iter().any(|n| n.starts_with("El XMP (")), "{:?}", jpeg.notes);
        assert!(jpeg.exif.is_some(), "el EXIF sigue (la descripción también va en él)");
        let tiff = m.para(ExportFormat::Tiff16);
        assert!(tiff.xmp.as_ref().is_some_and(|x| x.len() > XMP_EN_JPEG) && tiff.notes.is_empty());
        // Por debajo del tope, va.
        let m = Metadatos { leidos: Metadata { caption: Some("x".repeat(1_000)), ..Metadata::default() }, ..m };
        assert!(m.para(ExportFormat::Jpeg { quality: 90 }).xmp.is_some());
    }

    /// Las cuatro políticas y quitar la ubicación (I13.4, X3), con un original que lo trae todo. La tabla es la de
    /// `export_metadata` de Lightcraft (`engine/src/export/encoding.rs`, rev 8bafed2), escrita antes de medir.
    #[test]
    fn x3_cada_politica_lleva_lo_de_lightcraft() {
        use lightcraft_meta::{DateTime, Gps};
        let leidos = Metadata {
            make: Some("Nikon".into()),
            model: Some("F3".into()),
            lens_make: Some("Nikon".into()),
            lens_model: Some("50mm f/1.4".into()),
            capture_time: DateTime::parse_iso("2026-12-18T07:00:00"),
            exposure_time: Some(0.008),
            f_number: Some(5.6),
            iso: Some(400),
            focal_length: Some(50.0),
            gps: Some(Gps { latitude: 40.4, longitude: -3.7, altitude: None }),
            artist: Some("Autor".into()),
            copyright: Some("© Autor".into()),
            copyright_marked: Some(true),
            usage_terms: Some("Uso personal".into()),
            copyright_url: Some("https://example.org".into()),
            title: Some("Título".into()),
            caption: Some("Descripción".into()),
            alt_text: Some("Texto alternativo".into()),
            extended_description: Some("Larga".into()),
            sublocation: Some("Retiro".into()),
            city: Some("Madrid".into()),
            state: Some("Madrid".into()),
            country: Some("España".into()),
            keywords: vec!["película".into()],
            hierarchical_keywords: vec!["Lugares|Madrid".into()],
            rating: Some(4),
            ..Metadata::default()
        };
        let m = Metadatos { leidos, resolucion: None, notas: Vec::new() };
        let derechos = ["artist", "copyright", "copyright_marked", "usage_terms", "copyright_url"];
        let camara = ["make", "model", "lens_make", "lens_model", "exposure_time", "f_number", "iso", "focal_length"];
        let ubicacion = ["gps", "sublocation", "city", "state", "country"];
        let todo = m.conservados();
        assert_eq!(todo.len(), 26, "el original de prueba no lo trae todo: {todo:?}");
        let sin = |quitar: &[&str]| -> Vec<String> {
            todo.iter().filter(|c| !quitar.contains(&c.as_str())).cloned().collect()
        };
        let casos: [(MetadataPolicy, bool, Vec<String>); 8] = [
            (MetadataPolicy::All, false, todo.clone()),
            (MetadataPolicy::All, true, sin(&ubicacion)),
            (MetadataPolicy::AllExceptCamera, false, sin(&camara)),
            (MetadataPolicy::AllExceptCamera, true, sin(&[&camara[..], &ubicacion[..]].concat())),
            (MetadataPolicy::Copyright, false, derechos.map(String::from).to_vec()),
            (MetadataPolicy::Copyright, true, derechos.map(String::from).to_vec()),
            (MetadataPolicy::None, false, vec![]),
            (MetadataPolicy::None, true, vec![]),
        ];
        for (p, quitar, esperado) in casos {
            for f in [ExportFormat::Tiff16, ExportFormat::Jpeg { quality: 90 }] {
                let e = m.para_con(f, p, quitar);
                assert_eq!(e.carried, esperado, "{p:?}, quitar la ubicación {quitar}");
                let escribe = !esperado.is_empty();
                assert_eq!((e.exif.is_some(), e.xmp.is_some()), (escribe, escribe), "{p:?} {quitar} {f:?}");
            }
        }
        // «Todo» sin quitar nada es lo de antes de X3, campo a campo.
        assert_eq!(m.para_exportar_con(MetadataPolicy::All, false), Some(m.para_exportar()));
        // La orientación va con lo de la foto, no con los derechos (como en Lightcraft).
        assert_eq!(m.para_exportar_con(MetadataPolicy::Copyright, false).unwrap().orientation, None);
    }

    /// La orientación sale normal y `Software` es CedarLabs, diga lo que diga el original.
    #[test]
    fn orientacion_normal_y_software_propio() {
        let leidos = Metadata {
            orientation: Some(Orientation::Rotate90),
            software: Some("Epson Scan 2".into()),
            make: Some("EPSON".into()),
            serial_number: Some("X123".into()),
            ..Metadata::default()
        };
        let m = Metadatos { leidos, resolucion: None, notas: Vec::new() }.para_exportar();
        assert_eq!(m.orientation, Some(Orientation::Normal));
        assert_eq!(m.software.as_deref(), Some(SOFTWARE));
        assert_eq!(m.make.as_deref(), Some("EPSON"));
        assert_eq!(m.serial_number, None, "los números de serie no pasan (lista de Lightcraft)");
    }
}
