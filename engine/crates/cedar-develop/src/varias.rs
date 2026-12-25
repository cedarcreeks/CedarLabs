//! Cambiar varias fotos a la vez, cada una desde lo suyo (T085, DT116): sumar a un control (`develop.quickAdjust` de Lightcraft) e
//! igualar la exposición por los datos de la toma (`develop.matchExposure`). Aquí se cambia una; quien las recorre es la app.
//!
//! Se trabaja sobre lo que se ve: en una sección apagada, desde cero, y se enciende.

use cedar_engine::{Error, Result};
use lightcraft_develop::WbMode;
use lightcraft_develop::controls;
use serde_json::{Value, json};

use crate::{Develop, inspector};

/// Los controles que se suman, con su paso y su paso grande **en la escala del inspector**. Los pasos son los de Lightcraft (la
/// exposición, un tercio y uno), menos el de la temperatura, que allí va en kelvin: 100 K son mucho a 3.000 y nada a 9.000.
pub const SUMABLES: [(&str, f64, f64); 10] = [
    ("light.exposure", 1.0 / 3.0, 1.0),
    ("light.contrast", 5.0, 20.0),
    ("light.highlights", 5.0, 20.0),
    ("light.shadows", 5.0, 20.0),
    ("light.whites", 5.0, 20.0),
    ("light.blacks", 5.0, 20.0),
    ("wb.temp", 5.0, 20.0),
    ("wb.tint", 5.0, 20.0),
    ("color.vibrance", 5.0, 20.0),
    ("effects.clarity", 5.0, 20.0),
];

/// Una foto cambiada. `tope`: lo pedido no cabía entero en el rango del control, y se quedó en su límite.
#[derive(Debug, Clone, PartialEq)]
pub struct Cambiada {
    pub develop: Develop,
    pub tope: bool,
}

/// La lista de [`SUMABLES`] en JSON, con el nombre que tienen en el inspector.
pub fn sumables_json() -> String {
    let v: Vec<Value> = SUMABLES
        .iter()
        .map(|(id, paso, grande)| {
            let f = inspector::ficha(id).expect("todos están en el inspector (lo comprueba un test)");
            json!({"id": id, "nombre": f.nombre, "paso": paso, "grande": grande})
        })
        .collect();
    Value::Array(v).to_string()
}

/// `d` con `cuanto` sumado a un control, en la escala del inspector. Uno que no se enseña con ese material es un error que dice por
/// qué, y no cambia nada.
pub fn sumar(d: &Develop, id: &str, cuanto: f64) -> Result<Cambiada> {
    if !SUMABLES.iter().any(|(c, ..)| *c == id) {
        return Err(Error::InvalidEdit(format!("«{id}» no se suma a varias fotos")));
    }
    if !cuanto.is_finite() {
        return Err(Error::InvalidEdit(format!("{id}: no se puede sumar {cuanto}")));
    }
    if let Some(por) = inspector::oculto(id, d.interpretation.material) {
        return Err(Error::InvalidEdit(por.into()));
    }
    poner(d, id, |v| v + cuanto)
}

/// `d` con la exposición que iguala su luz total a la de `referencia`: lo que recogió cada toma (`luz`, [`crate::metadatos::Toma::luz`])
/// más lo que le pone su deslizador. Sólo en un positivo: en un negativo, más luz al copiarlo es una foto más oscura.
pub fn igualar_exposicion(d: &Develop, luz: f64, referencia: &Develop, su_luz: f64) -> Result<Cambiada> {
    if !(luz.is_finite() && su_luz.is_finite()) {
        return Err(Error::InvalidEdit("faltan los datos de la toma".into()));
    }
    for m in [d.interpretation.material, referencia.interpretation.material] {
        if m.is_negative() {
            return Err(Error::InvalidEdit(
                "es un negativo: los datos de la toma son los de copiar la película, no los de la foto".into(),
            ));
        }
    }
    let objetivo = referencia.visible().get("light.exposure")? + su_luz;
    poner(d, "light.exposure", |_| objetivo - luz)
}

/// `d` con el valor `nuevo` (de lo que se ve, en la escala del inspector) en un control, sin salir de su rango.
fn poner(d: &Develop, id: &str, nuevo: impl FnOnce(f64) -> f64) -> Result<Cambiada> {
    let c = controls::find(id).ok_or_else(|| Error::InvalidEdit(format!("control desconocido «{id}»")))?;
    let extremos = [c.min, c.max].map(|v| inspector::presentado(id, v));
    d.sobre_lo_visible(
        &[],
        |d| {
            // Con el balance «Tal cual» el motor no lee los valores guardados: lo que se ve es el de la toma, el cero de esta escala.
            let tal_cual = id.starts_with("wb.") && d.develop.wb.mode == WbMode::AsShot;
            let antes = if tal_cual { 0.0 } else { inspector::presentado(id, d.get(id)?) };
            // A la milmillonésima: sumar y restar lo mismo vuelve al sitio, y a cero es cero (la sección deja de estar tocada).
            let pedido = (nuevo(antes) * 1e9).round() / 1e9;
            let v = pedido.clamp(extremos[0], extremos[1]);
            let mut out = d.clone();
            if v != antes {
                out.set(id, inspector::del_documento(id, v).clamp(c.min, c.max))?;
            }
            Ok(Cambiada { develop: out, tope: v != pedido })
        },
        |c| &mut c.develop,
    )
}
