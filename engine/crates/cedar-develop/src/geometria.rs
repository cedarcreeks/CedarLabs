//! Enderezar y corregir la perspectiva solos (I13.5, G4, DT048): las órdenes `crop.autoStraighten` y `geometry.upright`
//! de Lightcraft (`engine::cmd::develop`, en el commit de [`crate::LIGHTCRAFT_REV`]), sobre su `pipeline::upright`, que se
//! usa tal cual: el análisis de la foto (segmentos, puntos de fuga, horizonte) es suyo. Lo de su `Session` lo pone aquí
//! quien llama: el documento, el tamaño del original y la imagen que se analiza, la de vista previa de Lightcraft
//! ([`fuente_de_analisis`]). Se juzgan con su oráculo (`tests/geometria.rs`, `fixtures/oraculo_geometria.json`).

use std::borrow::Cow;

use cedar_engine::{Error, Result};
use lightcraft_develop::Upright;
use lightcraft_geom::Homography;
use lightcraft_pipeline::SourceInfo;
use lightcraft_pipeline::upright;
use lightcraft_raster::Rgb32f;
use lightcraft_raster::resample::{Filter, fit};
use serde_json::{Value, json};

use crate::{Develop, recorte};

/// El lado mayor de la imagen que analiza Lightcraft: la de su vista previa (`SourceLevel::Preview`, ≤ 2560 px).
pub const LADO_DE_ANALISIS: usize = 2560;

/// El ángulo más grande que pone el «Auto» (`crop.autoStraighten` lo acota a ±45° antes de enderezar).
const MAX_ANGULO: f64 = 45.0;

/// La imagen que analizan el «Auto» y la perspectiva: la de trabajo, reducida a [`LADO_DE_ANALISIS`] en su lado mayor
/// si es más grande, con Lanczos3, como la vista previa de Lightcraft (`SourceRef::Fit`). Más pequeña, tal cual.
pub fn fuente_de_analisis(src: &Rgb32f) -> Cow<'_, Rgb32f> {
    if src.width.max(src.height) <= LADO_DE_ANALISIS {
        Cow::Borrowed(src)
    } else {
        Cow::Owned(fit(src, LADO_DE_ANALISIS, LADO_DE_ANALISIS, Filter::Lanczos3))
    }
}

/// `crop.autoStraighten`: el ángulo de recorte que nivela el horizonte o las verticales de la foto (`level_degrees`),
/// acotado a ±45°, puesto con `crop.straighten` redondeado a centésimas. Sin líneas en que fiarse, el documento no
/// cambia y el ángulo es `None` (su «no dominant horizontal or vertical lines»). `src`, la imagen de
/// [`fuente_de_analisis`]; `ancho` y `alto`, los del original sin orientar.
pub fn auto_enderezar(doc: &Develop, ancho: u32, alto: u32, src: &Rgb32f) -> Result<(Develop, Option<f64>)> {
    let Some(nivel) = upright::level_degrees(src, &SourceInfo::default(), &doc.effective()) else {
        return Ok((doc.clone(), None));
    };
    let angulo = nivel.clamp(-MAX_ANGULO, MAX_ANGULO);
    let d = recorte::aplicar(doc, ancho, alto, "crop.straighten", &json!({"angle": (angulo * 100.0).round() / 100.0}))?;
    Ok((d, Some(angulo)))
}

/// Por qué un modo de la perspectiva corrige menos de lo que dice, y qué hizo en su lugar: las piezas de la nota de
/// `geometry.upright`, en las palabras de Lightcraft (para compararla con su oráculo) y en español (para la app).
#[derive(Clone, Debug, PartialEq)]
pub struct Nota {
    /// El modo, para el «No … correction».
    pub modo: Upright,
    /// Por qué (`upright::shortfall`).
    pub por_que: &'static str,
    /// Qué hizo en su lugar, si hizo algo (`upright::fallback`).
    pub en_su_lugar: Option<&'static str>,
    /// Qué guías dibujar en el modo guiado (`upright::guided_hint`).
    pub guias: &'static str,
}

impl Nota {
    /// La nota tal como la escribe Lightcraft: «No full correction: too few straight lines. Levelled the photo instead.
    /// Try Guided: draw …».
    pub fn en_ingles(&self) -> String {
        let que = match self.modo {
            Upright::Level => "No level correction",
            Upright::Vertical => "No vertical correction",
            Upright::Full => "No full correction",
            _ => "No perspective correction",
        };
        let en_su_lugar = self.en_su_lugar.map(|i| format!(" {i}.")).unwrap_or_default();
        format!("{que}: {}.{en_su_lugar} Try Guided: draw {}.", self.por_que, self.guias)
    }

    /// La misma nota en español, frase a frase. El modo guiado no está en CedarLabs (va con las máscaras, 0.4): en vez de
    /// «prueba el guiado», se dice qué líneas faltan.
    pub fn en_espanol(&self) -> String {
        let que = match self.modo {
            Upright::Level => "Sin nivelar",
            Upright::Vertical => "Sin corrección vertical",
            Upright::Full => "Sin corrección completa",
            _ => "Sin corrección de perspectiva",
        };
        let en_su_lugar = self.en_su_lugar.map(|i| format!(" {}.", traducir(i))).unwrap_or_default();
        format!("{que}: {}.{en_su_lugar}", traducir(self.por_que))
    }
}

/// Las frases de Lightcraft que pueden salir en una nota, en español. Una frase que no esté aquí sale en inglés: el test
/// de la tabla recorre las de su código (`tests/geometria.rs`).
pub fn traducir(frase: &str) -> &str {
    match frase {
        "too few straight lines" => "hay pocas líneas rectas",
        "the straight lines are too short" => "las líneas rectas son demasiado cortas",
        "the straight lines are all on one object" => "las líneas rectas están todas en un mismo objeto",
        "the long lines lean different ways" => "las líneas largas se inclinan hacia lados distintos",
        "the lines meet inside the photo (a floor or a road, not a tilted camera)" => {
            "las líneas se cortan dentro de la foto (un suelo o una carretera, no una cámara inclinada)"
        }
        "the lines lean too far to be a tilted camera (Vertical corrects them anyway)" => {
            "las líneas se inclinan demasiado para ser una cámara inclinada (la vertical las corrige igualmente)"
        }
        "the lines are tilted too far to be a levelling fix (Level corrects them anyway)" => {
            "las líneas están demasiado torcidas para nivelarlas solo (nivelar las corrige igualmente)"
        }
        "Straightened the vertical lines instead" => "En su lugar, se enderezaron las verticales",
        "Levelled the photo instead" => "En su lugar, se niveló la foto",
        otra => otra,
    }
}

/// El resultado de [`perspectiva`]: el documento con la corrección guardada, la transformación hallada (ninguna en
/// «sin corrección» y en el modo guiado) y la nota, si el modo corrigió menos de lo que dice.
#[derive(Clone, Debug)]
pub struct Correccion {
    pub doc: Develop,
    pub modo: Upright,
    pub transformacion: Option<Homography>,
    pub nota: Option<Nota>,
}

impl Correccion {
    /// Lo que devuelve `geometry.upright` en Lightcraft (`{mode, transform, note}`), con la nota en español al lado.
    pub fn to_json(&self) -> Value {
        json!({
            "mode": self.modo,
            "transform": self.transformacion,
            "note": self.nota.as_ref().map(Nota::en_ingles),
            "nota": self.nota.as_ref().map(Nota::en_espanol),
        })
    }
}

/// `geometry.upright`: analiza la foto y guarda la corrección del modo (`off`, `auto`, `guided`, `level`, `vertical`,
/// `full`, sin modo `auto`), que se rehace si cambia el objetivo. El documento pasa por lo que Lightcraft hace con cada
/// edición ([`recorte::guardar`]: con «Restringir al recorte», el recorte se reencaja). `src`, la imagen de
/// [`fuente_de_analisis`].
pub fn perspectiva(doc: &Develop, ancho: u32, alto: u32, src: &Rgb32f, p: &Value) -> Result<Correccion> {
    let modo: Upright = serde_json::from_value(p.get("mode").cloned().unwrap_or(json!("auto")))
        .map_err(|e| Error::InvalidEdit(format!("geometry.upright: {e}")))?;
    let antes = &doc.develop;
    let (transformacion, nota) = match modo {
        Upright::Off | Upright::Guided => (None, None),
        m => {
            let a = upright::analyze_source(src, &SourceInfo::default(), &doc.effective());
            let nota = upright::shortfall(m, &a).map(|por_que| Nota {
                modo: m,
                por_que,
                en_su_lugar: upright::fallback(m, &a),
                guias: upright::guided_hint(m, &a),
            });
            (Some(upright::solve(m, &a)), nota)
        }
    };
    let mut d = antes.clone();
    d.geometry.upright = modo;
    d.geometry.upright_transform = transformacion;
    let doc = Develop { develop: recorte::guardar(ancho, alto, antes, d), ..doc.clone() };
    Ok(Correccion { doc, modo, transformacion, nota })
}
