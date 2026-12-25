//! Lo que se escribe a mano de una foto: título, autor, cuándo y con qué se hizo (T018, DT145). Vive en la biblioteca y va en lo que
//! se exporta, en lugar de lo que diga el fichero; el original no se toca. Lo que falta es lo que diga el fichero.

use cedar_engine::{Error, Result};
use lightcraft_meta::{DateTime, FilmNotes, Metadata};
use serde::{Deserialize, Serialize};

/// Los caracteres que caben en una línea (título, autor, cámara, objetivo) y en un párrafo (pie, derechos): de sobra para lo que se
/// escribe a mano, y lejos de lo que no cabría en un JPEG.
const LINEA: usize = 300;
const PARRAFO: usize = 4000;
/// Antes no hay fotografías.
const PRIMER_ANO: u16 = 1800;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Datos {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copyright: Option<String>,
    /// En ISO 8601, con lo que se sabe: «1987», «1987-06» o el día, con su hora o a las cero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub captured: Option<String>,
    /// La cámara y el objetivo con que se hizo la foto, que en un negativo no son los que hicieron el fichero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lens: Option<String>,
}

impl Datos {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Como se guardan: sin huecos de más ni campos vacíos, y la fecha en ISO 8601. Un texto que no cabe o una fecha que no existe,
    /// error: no se recorta ni se adivina.
    pub fn limpios(&self) -> Result<Datos> {
        let texto = |que: &str, s: &Option<String>, max: usize| -> Result<Option<String>> {
            let Some(s) = s else { return Ok(None) };
            let parrafo = max == PARRAFO;
            let s: String = s
                .replace("\r\n", "\n")
                .chars()
                .map(|c| if c.is_control() && !(parrafo && c == '\n') { ' ' } else { c })
                .collect();
            let s = s.trim();
            if s.chars().count() > max {
                return Err(Error::Library(format!("{que} pasa de {max} caracteres")));
            }
            Ok((!s.is_empty()).then(|| s.to_string()))
        };
        let captured = match texto("la fecha", &self.captured, LINEA)? {
            None => None,
            Some(s) => {
                let d = DateTime::parse_iso(&s)
                    .filter(|d| d.year >= PRIMER_ANO)
                    .ok_or_else(|| Error::Library(format!("«{s}» no es una fecha que pueda tener una foto")))?;
                Some(d.to_iso())
            }
        };
        Ok(Datos {
            title: texto("el título", &self.title, LINEA)?,
            caption: texto("el pie", &self.caption, PARRAFO)?,
            artist: texto("el autor", &self.artist, LINEA)?,
            copyright: texto("los derechos", &self.copyright, PARRAFO)?,
            captured,
            camera: texto("la cámara", &self.camera, LINEA)?,
            lens: texto("el objetivo", &self.lens, LINEA)?,
        })
    }

    /// Los pone en `m`, los del fichero. Con otra cámara que la suya, los datos de la toma que trae son de la que copió el negativo:
    /// se quitan, y queda apuntada como lo hace Lightcraft (`lc:scanCamera`), que así sabe leer las dos.
    pub(crate) fn poner(&self, m: &mut Metadata) -> FilmNotes {
        let mut film = FilmNotes::default();
        for (suyo, mio) in [
            (&mut m.title, &self.title),
            (&mut m.caption, &self.caption),
            (&mut m.artist, &self.artist),
            (&mut m.copyright, &self.copyright),
        ] {
            if mio.is_some() {
                suyo.clone_from(mio);
            }
        }
        if let Some(d) = self.captured.as_deref().and_then(DateTime::parse_iso) {
            m.capture_time = Some(d);
        }
        if let Some(c) = &self.camera {
            let del_fichero =
                [m.make.as_deref(), m.model.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ");
            if !del_fichero.trim().is_empty() && !misma_camara(&del_fichero, c) {
                film = FilmNotes {
                    camera: Some(c.clone()),
                    lens: self.lens.clone(),
                    scan_camera: Some(m.model.clone().unwrap_or_default()),
                    scan_make: m.make.clone(),
                    scan_lens: Some(m.lens_model.clone().unwrap_or_default()),
                    scan_lens_make: m.lens_make.clone(),
                    ..FilmNotes::default()
                };
                (m.lens_make, m.lens_model, m.lens_spec) = (None, None, None);
                (m.exposure_time, m.f_number, m.iso) = (None, None, None);
                (m.focal_length, m.focal_length_35mm) = (None, None);
                (m.exposure_bias, m.exposure_program, m.flash) = (None, None, None);
                m.gps = None;
                m.fuji_recipe = None;
            }
            (m.make, m.model) = (None, Some(c.clone()));
        }
        if let Some(l) = &self.lens {
            (m.lens_make, m.lens_model, m.lens_spec) = (None, Some(l.clone()), None);
        }
        film
    }
}

/// Si `a` y `b` nombran la misma cámara: todas las palabras de una están en la otra («X-T30 II» y «FUJIFILM X-T30 II»), y una marca
/// puede ir abreviada («Fuji»). «Canon EOS 5» y «Canon EOS 5D» son dos.
fn misma_camara(a: &str, b: &str) -> bool {
    let palabras = |s: &str| s.to_lowercase().split_whitespace().map(str::to_string).collect::<Vec<_>>();
    let casa = |x: &String, y: &String| {
        let letras = |s: &str| s.chars().count() >= 3 && s.chars().all(char::is_alphabetic);
        x == y || (letras(x) && letras(y) && (x.starts_with(y.as_str()) || y.starts_with(x.as_str())))
    };
    let dentro = |a: &[String], b: &[String]| a.iter().all(|x| b.iter().any(|y| casa(x, y)));
    let (a, b) = (palabras(a), palabras(b));
    dentro(&a, &b) || dentro(&b, &a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn un(campo: &str, v: &str) -> Datos {
        serde_json::from_value(serde_json::json!({ campo: v })).unwrap()
    }

    #[test]
    fn la_misma_camara_escrita_de_otra_forma() {
        for (a, b, igual) in [
            ("FUJIFILM X-T30 II", "X-T30 II", true),
            ("FUJIFILM X-T30 II", "Fuji x-t30 ii", true),
            ("NIKON CORPORATION NIKON D850", "Nikon D850", true),
            ("FUJIFILM X-T30 II", "FUJIFILM X-T30 II de Ana", true),
            ("FUJIFILM X-T30 II", "Nikon FM2", false),
            ("FUJIFILM X-T30 II", "Fuji X-T30", true),
            ("Canon EOS 5D Mark II", "Canon EOS 5", false),
            ("NIKON CORPORATION NIKON D850", "Nikon F", false),
            ("NIKON CORPORATION NIKON D850", "Nikon FM2", false),
        ] {
            assert_eq!(misma_camara(a, b), igual, "{a} / {b}");
            assert_eq!(misma_camara(b, a), igual, "{b} / {a}");
        }
    }

    #[test]
    fn se_guardan_limpios_y_guardarlos_dos_veces_es_lo_mismo() {
        for (campo, v, sale) in [
            ("title", "  Playa \n al alba\t", Some("Playa   al alba")),
            ("caption", " uno\r\ndos\u{0} ", Some("uno\ndos")),
            ("camera", " \u{0} ", None),
            ("captured", "1987", Some("1987")),
            ("captured", " 1987-06 ", Some("1987-06")),
            ("captured", "1987-06-21", Some("1987-06-21T00:00:00")),
            ("captured", "1987-06-21T19:05", Some("1987-06-21T19:05:00")),
        ] {
            let d = un(campo, v).limpios().unwrap();
            let suyo = serde_json::to_value(&d).unwrap().get(campo).and_then(|x| x.as_str().map(String::from));
            assert_eq!(suyo.as_deref(), sale, "{campo} {v:?}");
            assert_eq!(d.limpios().unwrap(), d, "{campo} {v:?}, otra vez");
            assert_eq!(d.is_empty(), sale.is_none());
        }
    }

    #[test]
    fn lo_que_no_cabe_o_no_existe_se_rechaza_y_lo_dice() {
        for (campo, v, dice) in [
            ("title", "x".repeat(LINEA + 1), "el título pasa de 300"),
            ("caption", "ñ".repeat(PARRAFO + 1), "el pie pasa de 4000"),
            ("captured", "1987-02-31".into(), "«1987-02-31»"),
            ("captured", "1987-13".into(), "«1987-13»"),
            ("captured", "junio".into(), "«junio»"),
            ("captured", "198".into(), "«198»"),
        ] {
            let e = un(campo, &v).limpios().unwrap_err().to_string();
            assert!(e.contains(dice), "{campo}: {e}");
        }
        assert!(un("caption", &"ñ".repeat(PARRAFO)).limpios().is_ok());
        assert!(
            serde_json::from_str::<Datos>(r#"{"lugar":"Cádiz"}"#).is_err(),
            "un campo que no se conoce no se calla"
        );
    }
}
