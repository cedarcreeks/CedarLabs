//! Documento de edición no destructivo (spec §24, DT005).
//!
//! Es un valor: la lista ordenada de operaciones con su identificador, tipo, versión del algoritmo, parámetros y si está
//! activa. Viaja entero en cada render (DT003) y se guarda en la biblioteca. Un documento con un tipo o una versión que
//! este motor no conoce se rechaza: nunca se ignora en silencio (regla 11).

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Versión del esquema del documento.
pub const SCHEMA: u32 = 1;

/// Rango admitido de la exposición, en pasos.
pub const EV_RANGE: (f64, f64) = (-5.0, 5.0);
/// Rango admitido del contraste.
pub const CONTRAST_RANGE: (f64, f64) = (-100.0, 100.0);
/// Gris medio lineal alrededor del que gira el contraste.
pub const MID_GRAY: f64 = 0.18;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditDocument {
    pub schema: u32,
    pub ops: Vec<Operation>,
}

/// Una operación del documento. En JSON: `{"id", "kind", "params", "version", "enabled"}` (`docs/FFI_CONTRACT.md`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawOp", into = "RawOp")]
pub struct Operation {
    pub id: String,
    pub kind: OpKind,
    pub version: u32,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OpKind {
    Exposure { ev: f64 },
    Contrast { amount: f64 },
}

/// Forma en JSON; se convierte a la tipada rechazando tipos y parámetros desconocidos.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOp {
    id: String,
    kind: String,
    params: serde_json::Map<String, serde_json::Value>,
    version: u32,
    enabled: bool,
}

fn param(params: &serde_json::Map<String, serde_json::Value>, kind: &str, name: &str) -> Result<f64> {
    if let Some(otro) = params.keys().find(|k| k.as_str() != name) {
        return Err(Error::InvalidEdit(format!("«{kind}» no tiene el parámetro «{otro}»")));
    }
    params
        .get(name)
        .and_then(|v| v.as_f64())
        .ok_or_else(|| Error::InvalidEdit(format!("«{kind}» necesita «{name}» numérico")))
}

impl TryFrom<RawOp> for Operation {
    type Error = Error;
    fn try_from(r: RawOp) -> Result<Self> {
        let kind = match r.kind.as_str() {
            "exposure" => OpKind::Exposure { ev: param(&r.params, "exposure", "ev")? },
            "contrast" => OpKind::Contrast { amount: param(&r.params, "contrast", "amount")? },
            otro => return Err(Error::InvalidEdit(format!("operación desconocida «{otro}»"))),
        };
        Ok(Operation { id: r.id, kind, version: r.version, enabled: r.enabled })
    }
}

impl From<Operation> for RawOp {
    fn from(o: Operation) -> Self {
        let mut params = serde_json::Map::new();
        let (name, value) = match o.kind {
            OpKind::Exposure { ev } => ("ev", ev),
            OpKind::Contrast { amount } => ("amount", amount),
        };
        params.insert(name.into(), serde_json::json!(value));
        RawOp { id: o.id, kind: o.kind.name().into(), params, version: o.version, enabled: o.enabled }
    }
}

impl OpKind {
    pub fn name(&self) -> &'static str {
        match self {
            OpKind::Exposure { .. } => "exposure",
            OpKind::Contrast { .. } => "contrast",
        }
    }
    /// La versión del algoritmo que implementa este motor para el tipo.
    pub fn current_version(&self) -> u32 {
        1
    }
}

impl Default for EditDocument {
    /// El documento neutro de 0.1: exposición y contraste a cero, en ese orden.
    fn default() -> Self {
        EditDocument {
            schema: SCHEMA,
            ops: vec![
                Operation { id: "exposure".into(), kind: OpKind::Exposure { ev: 0.0 }, version: 1, enabled: true },
                Operation { id: "contrast".into(), kind: OpKind::Contrast { amount: 0.0 }, version: 1, enabled: true },
            ],
        }
    }
}

impl EditDocument {
    pub fn from_json(s: &str) -> Result<Self> {
        let d: EditDocument = serde_json::from_str(s).map_err(|e| Error::InvalidEdit(e.to_string()))?;
        d.validate()?;
        Ok(d)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("un documento válido se serializa")
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema != SCHEMA {
            return Err(Error::InvalidEdit(format!("esquema {} (este motor lee el {SCHEMA})", self.schema)));
        }
        let mut ids = std::collections::HashSet::new();
        for op in &self.ops {
            if !ids.insert(op.id.as_str()) {
                return Err(Error::InvalidEdit(format!("identificador repetido «{}»", op.id)));
            }
            if op.version != op.kind.current_version() {
                return Err(Error::InvalidEdit(format!(
                    "«{}» versión {} (este motor implementa la {})",
                    op.kind.name(),
                    op.version,
                    op.kind.current_version()
                )));
            }
            match op.kind {
                OpKind::Exposure { ev } => check_range("exposure.ev", ev, EV_RANGE)?,
                OpKind::Contrast { amount } => check_range("contrast.amount", amount, CONTRAST_RANGE)?,
            }
        }
        Ok(())
    }

    /// Las operaciones activas que cambian algo. Vacío = el documento es neutro y la salida es el original tal cual.
    pub fn effective_ops(&self) -> Vec<ToneOp> {
        self.ops
            .iter()
            .filter(|o| o.enabled)
            .filter_map(|o| match o.kind {
                OpKind::Exposure { ev } if ev != 0.0 => Some(ToneOp::Exposure { gain: 2f64.powf(ev) }),
                OpKind::Contrast { amount } if amount != 0.0 => Some(ToneOp::Contrast { k: 2f64.powf(amount / 100.0) }),
                _ => None,
            })
            .collect()
    }
}

fn check_range(name: &str, v: f64, (lo, hi): (f64, f64)) -> Result<()> {
    if !v.is_finite() || v < lo || v > hi {
        return Err(Error::InvalidEdit(format!("{name} = {v} fuera de [{lo}, {hi}]")));
    }
    Ok(())
}

/// Una operación punto a punto ya resuelta, en luz lineal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ToneOp {
    /// `exposure@1`: y = x · 2^EV.
    Exposure { gain: f64 },
    /// `contrast@1`: y = 0,18 · (x / 0,18)^k.
    Contrast { k: f64 },
}

impl ToneOp {
    #[inline]
    pub fn apply(self, x: f64) -> f64 {
        match self {
            ToneOp::Exposure { gain } => x * gain,
            ToneOp::Contrast { k } => {
                if x <= 0.0 {
                    0.0
                } else {
                    MID_GRAY * (x / MID_GRAY).powf(k)
                }
            }
        }
    }
}

/// Aplica la cadena en orden. Es la referencia de todo lo que sale del motor (§23.1).
#[inline]
pub fn apply_ops(ops: &[ToneOp], x: f64) -> f64 {
    ops.iter().fold(x, |v, op| op.apply(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_documento_por_defecto_es_neutro_y_va_y_vuelve() {
        let d = EditDocument::default();
        assert!(d.effective_ops().is_empty());
        assert_eq!(EditDocument::from_json(&d.to_json()).unwrap(), d);
    }

    #[test]
    fn el_formato_json_es_el_del_contrato() {
        let j = r#"{"schema":1,"ops":[{"id":"e","kind":"exposure","params":{"ev":1.5},"version":1,"enabled":true}]}"#;
        let d = EditDocument::from_json(j).unwrap();
        assert_eq!(d.ops[0].kind, OpKind::Exposure { ev: 1.5 });
    }

    #[test]
    fn lo_desconocido_se_rechaza() {
        let casos = [
            r#"{"schema":2,"ops":[]}"#,
            r#"{"schema":1,"ops":[{"id":"e","kind":"vignette","params":{},"version":1,"enabled":true}]}"#,
            r#"{"schema":1,"ops":[{"id":"e","kind":"exposure","params":{"ev":1},"version":2,"enabled":true}]}"#,
            r#"{"schema":1,"ops":[{"id":"e","kind":"exposure","params":{"ev":9},"version":1,"enabled":true}]}"#,
            r#"{"schema":1,"ops":[],"extra":1}"#,
            r#"{"schema":1,"ops":[{"id":"a","kind":"exposure","params":{"ev":1},"version":1,"enabled":true},{"id":"a","kind":"contrast","params":{"amount":1},"version":1,"enabled":true}]}"#,
        ];
        for c in casos {
            assert!(matches!(EditDocument::from_json(c), Err(Error::InvalidEdit(_))), "aceptó {c}");
        }
    }

    #[test]
    fn el_contraste_deja_quieto_el_gris_medio() {
        for k in [0.5, 1.3, 2.0] {
            assert!((ToneOp::Contrast { k }.apply(MID_GRAY) - MID_GRAY).abs() < 1e-15);
        }
    }

    #[test]
    fn una_operacion_desactivada_no_cuenta() {
        let mut d = EditDocument::default();
        d.ops[0].kind = OpKind::Exposure { ev: 1.0 };
        d.ops[0].enabled = false;
        assert!(d.effective_ops().is_empty());
    }
}
