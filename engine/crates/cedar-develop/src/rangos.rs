//! Los rangos de luminancia y de color de una máscara (T069, M5): lo que enseñan sus deslizadores, y lo que hace el cuentagotas.
//! La forma y la cobertura son las de Lightcraft (`MaskShape::LuminanceRange` y `ColorRange`, `pipeline/src/masks.rs`), y el
//! cuentagotas del color, el suyo (`mask.sampleColor`); el de la luminancia no lo tiene.

use cedar_engine::{Error, Result};
use lightcraft_develop::MaskShape;
use serde_json::{Value, json};

use crate::documento::Develop;
use crate::mascaras;

/// La suavidad de un rango de luminancia va de 0 a 100, y 100 son estos tonos a cada lado (`Smoothness` de Lightcraft).
const SUAVIDAD_MAX: f64 = 0.5;
/// Lo que separa como poco los dos extremos de un rango de luminancia.
const HUECO: f64 = 0.01;
/// Lo que un clic del cuentagotas coge a cada lado de un tono: en total, 1,2 pasos de los 12 de la escala.
const MEDIO_RANGO: f64 = 0.05;
/// Los colores que junta el cuentagotas en un rango (los de `mask.sampleColor`; un documento puede traer más).
const COLORES_MAX: usize = 5;

fn mal(e: impl std::fmt::Display) -> Error {
    Error::InvalidEdit(format!("rango: {e}"))
}

/// Los valores de los deslizadores de una parte que sea un rango, de 0 a 100, y cuántos colores lleva.
pub fn valores(s: &MaskShape) -> Option<Value> {
    match s {
        MaskShape::LuminanceRange { lo, hi, lo_feather, hi_feather } => {
            let suavidad = ((lo_feather + hi_feather) / 2.0 / SUAVIDAD_MAX).clamp(0.0, 1.0);
            Some(json!({"desde": lo * 100.0, "hasta": hi * 100.0, "suavidad": suavidad * 100.0}))
        }
        MaskShape::ColorRange { samples, refine } => Some(json!({"amplitud": refine, "muestras": samples.len()})),
        _ => None,
    }
}

/// La forma de una parte de una máscara.
fn parte(d: &mut Develop, mascara: u32, k: usize) -> Result<&mut MaskShape> {
    let m =
        d.develop.masks.iter_mut().find(|m| m.id == mascara).ok_or_else(|| mal(format!("no hay máscara {mascara}")))?;
    m.components.get_mut(k).map(|c| &mut c.shape).ok_or_else(|| mal(format!("la máscara no tiene parte {k}")))
}

/// `doc` con un deslizador de un rango en `valor` (0–100): `desde`, `hasta` o `suavidad` en uno de luminancia, `amplitud` en uno
/// de color. Un extremo no pasa del otro: se queda a un punto.
pub fn ajustar(doc: &Develop, mascara: u32, k: usize, campo: &str, valor: f64) -> Result<Develop> {
    if !valor.is_finite() {
        return Err(mal(format!("{valor} no es un valor")));
    }
    let (mut d, v) = (doc.clone(), (valor / 100.0).clamp(0.0, 1.0));
    match (parte(&mut d, mascara, k)?, campo) {
        (MaskShape::LuminanceRange { lo, hi, .. }, "desde") => *lo = v.min((*hi - HUECO).max(0.0)),
        (MaskShape::LuminanceRange { lo, hi, .. }, "hasta") => *hi = v.max((*lo + HUECO).min(1.0)),
        (MaskShape::LuminanceRange { lo_feather, hi_feather, .. }, "suavidad") => {
            (*lo_feather, *hi_feather) = (v * SUAVIDAD_MAX, v * SUAVIDAD_MAX);
        }
        (MaskShape::ColorRange { refine, .. }, "amplitud") => *refine = v * 100.0,
        _ => return Err(mal(format!("esa parte no tiene «{campo}»"))),
    }
    Ok(d)
}

/// `doc` con el color `lab` (el OkLab de la escena con su exposición, de `color_range_sample`) en un rango. `p` dice en cuál:
/// `parte`, el de esa parte de la máscara elegida; `op`, uno nuevo que se junta con ella; ninguno, una máscara nueva que se llama
/// `name`. Uno nuevo es de `clase` (`luminanceRange` o `colorRange`). Con `suma` (⇧), el color se añade a los que hay, hasta
/// cinco, y un rango de luminancia se ensancha hasta ese tono; sin ella, los sustituye.
pub fn poner(
    doc: &Develop,
    ancho: u32,
    alto: u32,
    activa: Option<u32>,
    lab: [f64; 3],
    p: &Value,
) -> Result<(Develop, Option<u32>)> {
    let (mut d, elegida, k, nuevo) =
        match (p.get("parte").and_then(Value::as_u64), p.get("clase").and_then(Value::as_str)) {
            (Some(k), _) => (doc.clone(), activa, k as usize, false),
            (None, Some(clase @ ("luminanceRange" | "colorRange"))) => {
                let mut q = json!({"kind": clase});
                let orden = if p.get("op").is_some() { "mask.addComponent" } else { "mask.add" };
                for c in ["op", "name"] {
                    if let Some(v) = p.get(c) {
                        q[c] = v.clone();
                    }
                }
                let (d, id) = mascaras::aplicar(doc, ancho, alto, activa, orden, &q)?;
                let n = d.develop.masks.iter().find(|m| Some(m.id) == id).map_or(0, |m| m.components.len());
                (d, id, n.saturating_sub(1), true)
            }
            (None, c) => return Err(mal(format!("«{}» no es un rango", c.unwrap_or("")))),
        };
    let suma = p.get("suma").and_then(Value::as_bool).unwrap_or(false) && !nuevo;
    let id = elegida.ok_or_else(|| mal("no hay ninguna máscara elegida"))?;
    match parte(&mut d, id, k)? {
        MaskShape::ColorRange { samples, .. } => {
            if !suma {
                samples.clear();
            }
            if samples.len() >= COLORES_MAX {
                return Err(mal(format!("ya lleva {COLORES_MAX} colores, que es lo que cabe")));
            }
            samples.push(lab);
        }
        MaskShape::LuminanceRange { lo, hi, .. } => {
            let y = tono(lab);
            (*lo, *hi) =
                if suma { (lo.min(y), hi.max(y)) } else { ((y - MEDIO_RANGO).max(0.0), (y + MEDIO_RANGO).min(1.0)) };
        }
        _ => return Err(mal("esa parte no es un rango")),
    }
    Ok((d, elegida))
}

/// Dónde cae un color de `color_range_sample` en la escala de un rango de luminancia (de −8 a +4 pasos del gris medio, de 0 a 1):
/// se deshace su curva (`tonemap_for_select`, `v / (1 + v)`) y se mide como en `shape_alpha`.
fn tono(lab: [f64; 3]) -> f64 {
    let c = lightcraft_color::perceptual::oklab_to_2020(lab.map(|v| v as f32));
    let c = c.map(|v| v.clamp(0.0, 0.999_99)).map(|v| v / (1.0 - v));
    ((f64::from(lightcraft_pipeline::local::log_lum(c)) + 8.0) / 12.0).clamp(0.0, 1.0)
}
