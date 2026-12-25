//! Apagar, encender y restablecer una sección del inspector (T083, DT115).
//!
//! Lightcraft apaga siete bloques de su panel (`develop.sectionEnabled`); aquí se apagan las secciones de este inspector, con la
//! curva aparte de la luz y la mezcla aparte del balance. Una sección apagada conserva sus valores en el documento y no cuenta: la
//! foto es la de esa sección por defecto ([`Develop::visible`]), y lo que se copia, lo que se guarda y lo que se mide, también.
//!
//! Quien edita un documento con algo apagado sigue una de estas dos reglas:
//! - un gesto **de la sección** (un deslizador, la curva, un cuentagotas) la enciende, con los valores que tenía
//!   ([`Develop::con_encendida`]);
//! - uno **de la foto entera** (un preset, pegar, «Auto», el recorte) trabaja sobre lo que se ve, y sólo enciende las secciones que
//!   cambia ([`Develop::sobre_lo_visible`]).

use std::borrow::Cow;
use std::collections::BTreeSet;

use cedar_engine::{Error, Result};
use lightcraft_develop::DevelopSettings;
use serde_json::{Value, json};

use crate::copiar::copiar_clave;
use crate::{Develop, inspector, recorte};

/// Las secciones que se apagan, con los campos de Lightcraft que son suyos. La conversión del negativo y el perfil no: se eligen, no
/// se suman.
pub const APAGABLES: [(&str, &[&str]); 15] = [
    ("optica", &["optics"]),
    ("geometria", &["geometry"]),
    ("color", &["wb", "color"]),
    ("luz", &["light"]),
    ("presencia", &["effects"]),
    ("curva", &["curve"]),
    ("mezcla", &["mixer"]),
    (inspector::COLOR_PUNTO, &["point_colors"]),
    ("bn", &["bw_mix"]),
    ("calibracion", &["calibration"]),
    ("canales", &["channel_mixer"]),
    ("gradacion", &["grading"]),
    ("detalle", &["detail"]),
    ("vineta", &["vignette"]),
    ("grano", &["grain"]),
];

fn campos(id: &str) -> Result<&'static [&'static str]> {
    APAGABLES
        .iter()
        .find(|(s, _)| *s == id)
        .map(|(_, c)| *c)
        .ok_or_else(|| Error::InvalidEdit(format!("la sección «{id}» no se puede apagar")))
}

/// La sección de un control (`light.exposure`, `pointColor.0.range`…), si es de una que se apaga.
pub(crate) fn seccion_de(control: &str) -> Option<&'static str> {
    let campo = match control.split('.').next()? {
        "pointColor" => "point_colors",
        "bw" => "bw_mix",
        "channelMixer" => "channel_mixer",
        c => c,
    };
    APAGABLES.iter().find(|(_, c)| c.contains(&campo)).map(|(s, _)| *s)
}

/// Las secciones que estas claves de Lightcraft llevan enteras.
pub(crate) fn enteras_en(claves: &[&str]) -> Vec<&'static str> {
    APAGABLES.iter().filter(|(_, c)| c.iter().all(|k| claves.contains(k))).map(|(s, _)| *s).collect()
}

/// La sección `id` de `out`, como en `de`.
fn traer(out: &mut DevelopSettings, de: &DevelopSettings, id: &str) {
    for k in campos(id).expect("una sección de la lista") {
        copiar_clave(out, de, k).expect("cada campo de la lista se sabe copiar (lo comprueba un test)");
    }
}

/// La sección `id`, por defecto. Con la óptica se queda lo que no se enseña y trae el RAW: su perfil de objetivo y la corrección
/// automática de las franjas.
fn neutra(s: &mut DevelopSettings, id: &str) {
    let (perfil, franjas) = (s.optics.lens_profile, s.optics.remove_ca);
    traer(s, &crate::documento::por_defecto(), id);
    if id == "optica" {
        (s.optics.lens_profile, s.optics.remove_ca) = (perfil, franjas);
    }
}

/// Sólo esa sección de unos ajustes: compararla no ha de copiar las máscaras ni sus trazos.
fn suelta(de: &DevelopSettings, id: &str) -> DevelopSettings {
    let mut s = crate::documento::por_defecto();
    traer(&mut s, de, id);
    s
}

/// Que las secciones apagadas existan.
pub(crate) fn comprobar(apagadas: &BTreeSet<String>) -> Result<()> {
    apagadas.iter().try_for_each(|s| campos(s).map(|_| ()))
}

impl Develop {
    /// El documento que se ve: las secciones apagadas, por defecto, y ninguna apagada.
    pub fn visible(&self) -> Cow<'_, Develop> {
        if self.sections_off.is_empty() {
            return Cow::Borrowed(self);
        }
        let mut d = self.clone();
        for s in std::mem::take(&mut d.sections_off) {
            neutra(&mut d.develop, &s);
        }
        Cow::Owned(d)
    }

    /// Si la sección tiene algo distinto de lo de por defecto, esté apagada o no.
    pub fn seccion_tocada(&self, id: &str) -> bool {
        let s = suelta(&self.develop, id);
        let mut cero = s.clone();
        neutra(&mut cero, id);
        s != cero
    }

    /// Este documento con la sección encendida: donde empieza un gesto suyo.
    pub(crate) fn con_encendida(&self, id: &str) -> Cow<'_, Develop> {
        if !self.sections_off.contains(id) {
            return Cow::Borrowed(self);
        }
        let mut d = self.clone();
        d.sections_off.remove(id);
        Cow::Owned(d)
    }

    /// `hacer` sobre lo que se ve de este documento. Las secciones apagadas que no cambia (ni están en `suyas`, las que pone enteras
    /// aunque queden igual) siguen como estaban, apagadas y con lo suyo.
    pub(crate) fn sobre_lo_visible<T>(
        &self,
        suyas: &[&str],
        hacer: impl FnOnce(&Develop) -> Result<T>,
        documento: impl FnOnce(&mut T) -> &mut Develop,
    ) -> Result<T> {
        if self.sections_off.is_empty() {
            return hacer(self);
        }
        let visto = self.visible();
        let mut out = hacer(&visto)?;
        let d = documento(&mut out);
        for s in self.sections_off.iter().filter(|s| !suyas.contains(&s.as_str())) {
            if suelta(&d.develop, s) == suelta(&visto.develop, s) {
                traer(&mut d.develop, &self.develop, s);
                d.sections_off.insert(s.clone());
            }
        }
        Ok(out)
    }
}

/// `section.off`, `section.on` y `section.reset` (que también la enciende) en una foto de `ancho` × `alto`.
pub fn aplicar(doc: &Develop, ancho: u32, alto: u32, orden: &str, id: &str) -> Result<Develop> {
    campos(id)?;
    if !inspector::secciones(doc.interpretation.material).iter().any(|(s, _)| s.id == id) {
        return Err(Error::InvalidEdit(format!("la sección «{id}» no está con este material")));
    }
    let deforma = matches!(id, "geometria" | "optica");
    let antes = doc.visible();
    let mut out = doc.clone();
    if deforma {
        // las máscaras de antes, que viven en el marco deformado, pasan a la foto antes de que cambie
        out.develop.masks = recorte::reparaciones(ancho, alto, &antes.develop, antes.develop.clone()).masks;
    }
    match orden {
        "section.off" => {
            out.sections_off.insert(id.into());
        }
        "section.on" => {
            out.sections_off.remove(id);
        }
        "section.reset" => {
            out.sections_off.remove(id);
            neutra(&mut out.develop, id);
        }
        _ => return Err(Error::InvalidEdit(format!("orden de sección «{orden}» desconocida"))),
    }
    if deforma && orden != "section.off" {
        // con «Restringir al recorte», el recorte que se hiciera sin ella vuelve a caber; el que ya cabía no se mueve
        let r = recorte::encajar_restringido(ancho, alto, &antes.develop, out.visible().develop.clone());
        out.develop.crop.geometry.rect = r.crop.geometry.rect;
    }
    out.validate()?;
    Ok(out)
}

/// La geometría guardada de una sección apagada, girada con la foto: apagada no se ve, y al encenderla tiene que corregir lo mismo.
pub(crate) fn geometria_de(out: &mut Develop, girada: &Develop) {
    traer(&mut out.develop, &girada.develop, "geometria");
}

/// Las secciones que se pueden apagar con el material del documento: `{"luz": {"tocada": true, "apagada": false}…}`.
pub fn vista_json(d: &Develop) -> String {
    let v: serde_json::Map<String, Value> = inspector::secciones(d.interpretation.material)
        .iter()
        .filter(|(s, _)| campos(s.id).is_ok())
        .map(|(s, _)| {
            (s.id.into(), json!({"tocada": d.seccion_tocada(s.id), "apagada": d.sections_off.contains(s.id)}))
        })
        .collect();
    Value::Object(v).to_string()
}
