//! Las máscaras (T069): las órdenes `mask.*` de Lightcraft (`engine::cmd::masks`, en el commit de [`crate::LIGHTCRAFT_REV`]),
//! portadas sobre sus tipos de `develop`; quien las dibuja es su `pipeline`, que ya las lee del documento. Lo de su `Session`
//! (la foto activa, el historial) lo pone quien llama: el documento, el tamaño del original y la máscara elegida. Mismas
//! órdenes y mismos parámetros que allí, para juzgarlas con su oráculo (`tests/mascaras.rs`, `fixtures/oraculo_mascaras.json`).
//!
//! Las selecciones por modelo (sujeto, cielo, fondo, objeto, descripción) se rechazan: sin su modelo, Lightcraft las hace con
//! un apaño provisional, y ofrecerlo sería prometer lo que no hace.

use cedar_engine::{Error, Result};
use lightcraft_develop::{
    BrushStroke, LocalAdjustments, MAX_COLOR_RANGE_SAMPLES, Mask, MaskComponent, MaskOp, MaskShape, presets::deep_merge,
};
use lightcraft_geom::Point;
use serde_json::{Value, json};

use crate::{Develop, Material, recorte};

/// Las órdenes que entiende [`aplicar`], con los nombres de Lightcraft.
pub const ORDENES: &[&str] = &[
    "mask.add",
    "mask.addComponent",
    "mask.brushStroke",
    "mask.update",
    "mask.refine",
    "mask.adjust",
    "mask.applyEffect",
    "mask.select",
    "mask.delete",
    "mask.deleteAll",
    "mask.rename",
    "mask.invert",
    "mask.visible",
    "mask.duplicate",
    "mask.component",
    "mask.move",
];

/// El color que un ajuste local necesita para mover algo (medido en `tests/mascaras_vista.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    /// Ninguno: actúa también sobre un gris (la temperatura y el matiz lo viran).
    Ninguno,
    /// El de la foto de partida, aunque luego vaya en blanco y negro: no actúa en un negativo B/N, que ya es gris.
    DePartida,
    /// El del resultado: tampoco actúa con el tratamiento en blanco y negro.
    DelResultado,
}

/// Un ajuste local que la app enseña: un campo de `LocalAdjustments`, con el rango que guarda [`aplicar`] y siempre a cero de
/// partida.
#[derive(Debug, Clone, Copy)]
pub struct Control {
    pub id: &'static str,
    pub nombre: &'static str,
    /// Se ve con la máscara abierta; el resto, en «Más».
    pub esencial: bool,
    pub min: f64,
    pub max: f64,
    pub paso: f64,
    pub decimales: u32,
    pub color: Color,
}

const fn c(id: &'static str, nombre: &'static str, esencial: bool, color: Color) -> Control {
    Control { id, nombre, esencial, min: -100.0, max: 100.0, paso: 1.0, decimales: 0, color }
}

/// Los de Lightcraft (`panels::masking::LOCAL`), con los nombres del inspector y en su orden. Fuera: el desenfoque, que no
/// entra en T069, y el muaré, que su `pipeline` guarda sin usarlo.
pub const CONTROLES: &[Control] = &[
    Control { min: -4.0, max: 4.0, paso: 0.01, decimales: 2, ..c("exposure", "Exposición", true, Color::Ninguno) },
    c("contrast", "Contraste", true, Color::Ninguno),
    c("highlights", "Altas luces", true, Color::Ninguno),
    c("shadows", "Sombras", true, Color::Ninguno),
    c("whites", "Blancos", true, Color::Ninguno),
    c("blacks", "Negros", true, Color::Ninguno),
    c("temp", "Temperatura", true, Color::Ninguno),
    c("tint", "Matiz", true, Color::Ninguno),
    c("saturation", "Saturación", true, Color::DelResultado),
    c("texture", "Textura", false, Color::Ninguno),
    c("clarity", "Claridad", false, Color::Ninguno),
    c("dehaze", "Neblina", false, Color::Ninguno),
    c("sharpness", "Nitidez", false, Color::Ninguno),
    c("noise", "Ruido", false, Color::Ninguno),
    c("hue", "Tono", false, Color::DelResultado),
    c("defringe", "Franjas de color", false, Color::DePartida),
    Control { min: 0.0, max: 360.0, ..c("color_hue", "Tinte: tono", false, Color::Ninguno) },
    Control { min: 0.0, ..c("color_sat", "Tinte: saturación", false, Color::Ninguno) },
];

/// Lo que llevan delante los `id` de los deslizadores de una máscara: `mascara.exposure` es el campo `exposure` de `values` en
/// `mask.adjust`, y no se confunde con el control de toda la foto.
pub const PREFIJO: &str = "mascara.";

/// Los deslizadores de una máscara en un material, para la app, con los campos de los controles del inspector
/// (`inspector::inspector_json`). En un negativo en blanco y negro no vienen los que no moverían nada.
pub fn controles_json(m: Material) -> String {
    let lista: Vec<Value> = CONTROLES
        .iter()
        .filter(|c| c.color == Color::Ninguno || m != Material::NegativeBw)
        .map(|c| {
            let depende = (c.id == "color_hue").then(|| {
                json!({"control": format!("{PREFIJO}color_sat"), "valor": 60.0,
                       "motivo": "el tono del tinte sólo se ve con su saturación"})
            });
            json!({"id": format!("{PREFIJO}{}", c.id), "nombre": c.nombre, "esencial": c.esencial, "min": c.min,
                   "max": c.max, "defecto": 0.0, "paso": c.paso, "decimales": c.decimales, "escala": "directa",
                   "depende": depende,
                   "soloColor": (c.color == Color::DelResultado).then_some(crate::inspector::MOTIVO_SOLO_COLOR)})
        })
        .collect();
    Value::from(lista).to_string()
}

/// Unos ajustes de máscara para guardarlos o ponerlos en otra (T071, DT141): los campos de [`CONTROLES`] que no están a cero, en su
/// rango. Un campo que no es de un deslizador, o un valor que no es un número, es un error: guardarlo a medias no se vería.
pub fn ajustes(v: &Value) -> Result<serde_json::Map<String, Value>> {
    let malos = |m: String| Error::InvalidEdit(format!("ajustes de máscara: {m}"));
    let o = v.as_object().ok_or_else(|| malos("no son un objeto".into()))?;
    for (k, x) in o {
        if !CONTROLES.iter().any(|c| c.id == k) {
            return Err(malos(format!("no hay ningún ajuste `{k}`")));
        }
        if !x.as_f64().is_some_and(f64::is_finite) {
            return Err(malos(format!("`{k}` no es un número")));
        }
    }
    Ok(CONTROLES
        .iter()
        .filter_map(|c| {
            let x = o.get(c.id)?.as_f64()?.clamp(c.min, c.max);
            (x != 0.0).then(|| (c.id.to_string(), json!(x)))
        })
        .collect())
}

/// Las máscaras de un documento, para la lista de la app: `id`, `nombre`, `visible`, `invertida`, `partes` (`clase`, la de
/// `MaskShape`; `operacion`; `invertida`; `nombre`; `rango`, los valores de uno de luminancia o de color) y `ajustes`, el valor de cada deslizador de [`CONTROLES`] por su `id`. Sin
/// los trazos de los pinceles, que pueden ser miles de puntos.
pub fn lista_json(d: &Develop) -> String {
    let lista: Vec<Value> = d
        .develop
        .masks
        .iter()
        .map(|m| {
            let ajuste = serde_json::to_value(m.adjust).unwrap_or_default();
            let ajustes: serde_json::Map<String, Value> = CONTROLES
                .iter()
                .map(|c| (format!("{PREFIJO}{}", c.id), ajuste.get(c.id).cloned().unwrap_or(json!(0.0))))
                .collect();
            let partes: Vec<Value> = m
                .components
                .iter()
                .map(|p| {
                    json!({"clase": clase(&p.shape), "operacion": p.op, "invertida": p.invert, "nombre": p.name,
                                 "rango": crate::rangos::valores(&p.shape)})
                })
                .collect();
            json!({"id": m.id, "nombre": m.name, "visible": m.visible, "invertida": m.invert, "partes": partes,
                   "ajustes": ajustes})
        })
        .collect();
    Value::from(lista).to_string()
}

/// El nombre de una forma, el de `kind` en `mask.add`; `modelo`, las que necesitan uno (vienen de un documento de fuera).
fn clase(s: &MaskShape) -> &'static str {
    match s {
        MaskShape::Brush { .. } => "brush",
        MaskShape::Linear { .. } => "linear",
        MaskShape::Radial { .. } => "radial",
        MaskShape::ColorRange { .. } => "colorRange",
        MaskShape::LuminanceRange { .. } => "luminanceRange",
        _ => "modelo",
    }
}

/// Los trozos en que se parte como mucho una recta que cambia de tamaño (`MAX_TAPER_STEPS`).
const TROZOS_MAX: usize = 64;

/// Aplica una orden de máscaras al documento de una foto de `ancho` × `alto` (el original, sin orientar), con `activa` la
/// máscara elegida. Devuelve el documento y la elegida después. Un error deja las dos cosas como estaban.
pub fn aplicar(
    doc: &Develop,
    ancho: u32,
    alto: u32,
    activa: Option<u32>,
    orden: &str,
    p: &Value,
) -> Result<(Develop, Option<u32>)> {
    doc.sobre_lo_visible(&[], |d| aplicar_a(d, ancho, alto, activa, orden, p), |r| &mut r.0)
}

fn aplicar_a(
    doc: &Develop,
    ancho: u32,
    alto: u32,
    activa: Option<u32>,
    orden: &str,
    p: &Value,
) -> Result<(Develop, Option<u32>)> {
    let antes = &doc.develop;
    let mut m = antes.masks.clone();
    let mut elegida = activa;
    let libre = antes.next_mask_id();
    match orden {
        "mask.add" => {
            let forma = forma(orden, texto(p, "kind").unwrap_or("radial"), p)?;
            m.push(Mask {
                id: libre,
                name: texto(p, "name").map_or_else(|| format!("Mask {libre}"), str::to_string),
                components: vec![MaskComponent { name: None, op: MaskOp::Add, invert: false, shape: forma }],
                ..Default::default()
            });
            elegida = Some(libre);
        }
        "mask.addComponent" => {
            let op = operacion(orden, p.get("op").cloned().unwrap_or(json!("add")))?;
            let i = cual(orden, &m, p, activa)?;
            let shape = forma(orden, texto(p, "kind").unwrap_or("brush"), p)?;
            m[i].components.push(MaskComponent { name: None, op, invert: si(p, "invert", false), shape });
        }
        "mask.brushStroke" => elegida = pincelada(&mut m, p, activa, libre)?,
        "mask.update" => {
            let mut shape: MaskShape =
                serde_json::from_value(p.get("shape").cloned().unwrap_or_default()).map_err(|e| mal(orden, e))?;
            if de_modelo(&shape) {
                return Err(mal(orden, "esa selección necesita un modelo que CedarLabs no trae"));
            }
            if let MaskShape::ColorRange { samples, .. } = &mut shape {
                samples.truncate(MAX_COLOR_RANGE_SAMPLES);
            }
            let c = indice(orden, p, "component")?.unwrap_or(0);
            let i = cual(orden, &m, p, activa)?;
            m[i].components.get_mut(c).ok_or_else(|| mal(orden, "no hay esa parte"))?.shape = shape;
        }
        "mask.refine" => {
            let v = num(p, "value", 0.0).clamp(0.0, 100.0);
            let i = cual(orden, &m, p, activa)?;
            m[i].refine = v;
        }
        "mask.adjust" => {
            let valores = p.get("values").ok_or_else(|| mal(orden, "falta `values`"))?;
            let i = cual(orden, &m, p, activa)?;
            let mut v = serde_json::to_value(m[i].adjust).unwrap_or_default();
            deep_merge(&mut v, valores);
            m[i].adjust = en_rango(serde_json::from_value(v).map_err(|e| mal(orden, e))?);
        }
        "mask.applyEffect" => {
            let nuevos = ajustes(p.get("values").ok_or_else(|| mal(orden, "falta `values`"))?)?;
            let i = cual(orden, &m, p, activa)?;
            let mut v = serde_json::to_value(m[i].adjust).unwrap_or_default();
            for c in CONTROLES {
                v[c.id] = nuevos.get(c.id).cloned().unwrap_or(json!(0.0));
            }
            m[i].adjust = serde_json::from_value(v).map_err(|e| mal(orden, e))?;
        }
        "mask.select" => return Ok((doc.clone(), id_dado(orden, p)?)),
        "mask.delete" => {
            let i = cual(orden, &m, p, activa)?;
            let id = m.remove(i).id;
            // borrar otra (por su número) no cambia la elegida
            if elegida == Some(id) {
                elegida = m.last().map(|m| m.id);
            }
        }
        "mask.deleteAll" => {
            m.clear();
            elegida = None;
        }
        "mask.rename" => {
            let nombre = texto(p, "name").ok_or_else(|| mal(orden, "falta `name`"))?;
            let i = cual(orden, &m, p, activa)?;
            m[i].name = nombre.to_string();
        }
        "mask.invert" => {
            let i = cual(orden, &m, p, activa)?;
            m[i].invert = !m[i].invert;
        }
        "mask.visible" => {
            let i = cual(orden, &m, p, activa)?;
            m[i].visible = si(p, "visible", !m[i].visible);
        }
        "mask.duplicate" => {
            let i = cual(orden, &m, p, activa)?;
            let mut copia = m[i].clone();
            copia.id = libre;
            copia.name = format!("{} copy", copia.name);
            copia.invert ^= si(p, "invert", false);
            m.insert(i + 1, copia);
            elegida = Some(libre);
        }
        "mask.component" => {
            let k = indice(orden, p, "component")?.ok_or_else(|| mal(orden, "falta `component`"))?;
            let accion = texto(p, "action").ok_or_else(|| mal(orden, "falta `action`"))?;
            let op = p.get("op").map(|v| operacion(orden, v.clone())).transpose()?;
            let i = cual(orden, &m, p, activa)?;
            let partes = &mut m[i].components;
            let parte = partes.get_mut(k).ok_or_else(|| mal(orden, "no hay esa parte"))?;
            match accion {
                "invert" => parte.invert = !parte.invert,
                "rename" => parte.name = texto(p, "name").map(str::trim).filter(|n| !n.is_empty()).map(str::to_string),
                "op" => parte.op = op.ok_or_else(|| mal(orden, "falta `op`"))?,
                "duplicate" => {
                    let copia = parte.clone();
                    partes.insert(k + 1, copia);
                }
                "delete" => {
                    partes.remove(k);
                    // una máscara sin partes no selecciona nada: se va con la última
                    if partes.is_empty() {
                        m.remove(i);
                        elegida = m.last().map(|m| m.id);
                    }
                }
                otra => return Err(mal(orden, format!("no conozco la acción «{otra}»"))),
            }
        }
        "mask.move" => {
            let i = cual(orden, &m, p, activa)?;
            let a = match (p.get("to").and_then(Value::as_i64), p.get("delta").and_then(Value::as_i64)) {
                (Some(a), _) => a,
                (None, Some(d)) => (i as i64).saturating_add(d),
                (None, None) => return Err(mal(orden, "falta `to` o `delta`")),
            }
            .clamp(0, m.len() as i64 - 1) as usize;
            if a == i {
                return Ok((doc.clone(), activa));
            }
            let una = m.remove(i);
            m.insert(a, una);
        }
        _ => return Err(mal(orden, "orden de máscaras desconocida")),
    }
    let mut d = antes.clone();
    // el foco del desenfoque sigue a su máscara: borrada, deja de serlo, y una nueva con su número no lo hereda
    let esta = |f: &u32, m: &[Mask]| m.iter().any(|m| m.id == *f);
    d.lens_blur.focus_mask = d.lens_blur.focus_mask.filter(|f| esta(f, &antes.masks) && esta(f, &m));
    d.masks = m;
    Ok((Develop { develop: recorte::guardar(ancho, alto, antes, d), ..doc.clone() }, elegida))
}

fn mal(orden: &str, msg: impl std::fmt::Display) -> Error {
    Error::InvalidEdit(format!("{orden}: {msg}"))
}

fn num(p: &Value, k: &str, si_no: f64) -> f64 {
    p.get(k).and_then(Value::as_f64).unwrap_or(si_no)
}

fn si(p: &Value, k: &str, si_no: bool) -> bool {
    p.get(k).and_then(Value::as_bool).unwrap_or(si_no)
}

fn texto<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(Value::as_str)
}

fn par(v: &Value) -> Option<Point> {
    Some(Point::new(v.get(0)?.as_f64()?, v.get(1)?.as_f64()?))
}

fn punto(p: &Value, k: &str, si_no: (f64, f64)) -> Point {
    p.get(k).filter(|v| v.is_array()).and_then(par).unwrap_or(Point::new(si_no.0, si_no.1))
}

fn operacion(orden: &str, v: Value) -> Result<MaskOp> {
    serde_json::from_value(v).map_err(|e| mal(orden, e))
}

/// El número de máscara dado; sin él (o `null`), `None`. Uno roto es un error, nunca la elegida.
fn id_dado(orden: &str, p: &Value) -> Result<Option<u32>> {
    let leer = |v: &Value| v.as_u64().and_then(|v| u32::try_from(v).ok());
    p.get("id")
        .filter(|v| !v.is_null())
        .map(|v| leer(v).ok_or_else(|| mal(orden, "`id` no es un número de máscara")))
        .transpose()
}

fn indice(orden: &str, p: &Value, k: &str) -> Result<Option<usize>> {
    let leer = |v: &Value| v.as_u64().and_then(|v| usize::try_from(v).ok());
    p.get(k)
        .filter(|v| !v.is_null())
        .map(|v| leer(v).ok_or_else(|| mal(orden, format!("`{k}` no es un número de parte"))))
        .transpose()
}

/// Qué máscara de la lista toca la orden: la de `id`, o la elegida.
fn cual(orden: &str, m: &[Mask], p: &Value, activa: Option<u32>) -> Result<usize> {
    let id = id_dado(orden, p)?.or(activa).ok_or_else(|| mal(orden, "no hay ninguna máscara elegida"))?;
    m.iter().position(|m| m.id == id).ok_or_else(|| mal(orden, format!("no hay máscara {id}")))
}

fn de_modelo(s: &MaskShape) -> bool {
    !matches!(
        s,
        MaskShape::Brush { .. }
            | MaskShape::Linear { .. }
            | MaskShape::Radial { .. }
            | MaskShape::ColorRange { .. }
            | MaskShape::LuminanceRange { .. }
    )
}

/// La forma de `mask.add`: lo que falte, el valor de Lightcraft (`shape_from`).
fn forma(orden: &str, clase: &str, p: &Value) -> Result<MaskShape> {
    Ok(match clase {
        "brush" => MaskShape::Brush { strokes: vec![] },
        "linear" => MaskShape::Linear { start: punto(p, "start", (0.5, 0.25)), end: punto(p, "end", (0.5, 0.6)) },
        "radial" => MaskShape::Radial {
            center: punto(p, "center", (0.5, 0.5)),
            rx: num(p, "rx", 0.22),
            ry: num(p, "ry", 0.16),
            angle: num(p, "angle", 0.0),
            feather: num(p, "feather", 50.0),
            invert: si(p, "invert", false),
        },
        "luminanceRange" => MaskShape::LuminanceRange {
            lo: num(p, "lo", 0.6),
            hi: num(p, "hi", 1.0),
            lo_feather: num(p, "loFeather", 0.1),
            hi_feather: num(p, "hiFeather", 0.1),
        },
        "colorRange" => {
            let muestra = |s: &Value| Some([s.get(0)?.as_f64()?, s.get(1)?.as_f64()?, s.get(2)?.as_f64()?]);
            let samples = p.get("samples").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
            MaskShape::ColorRange {
                samples: samples.iter().filter_map(muestra).take(MAX_COLOR_RANGE_SAMPLES).collect(),
                refine: num(p, "refine", 50.0),
            }
        }
        "sky" | "subject" | "background" | "object" | "prompt" => {
            return Err(mal(orden, format!("«{clase}» necesita un modelo que CedarLabs no trae")));
        }
        otra => return Err(mal(orden, format!("no conozco la máscara «{otra}»"))),
    })
}

/// `mask.brushStroke`: un trazo en el pincel de la máscara, o en una nueva si no hay ninguna elegida. Con `connect`, sigue
/// en recta desde el final del trazo anterior (⇧ clic); con `continue`, sustituye al último, que es el mismo trazo creciendo.
fn pincelada(m: &mut Vec<Mask>, p: &Value, activa: Option<u32>, libre: u32) -> Result<Option<u32>> {
    let orden = "mask.brushStroke";
    let puntos = p.get("points").and_then(Value::as_array).ok_or_else(|| mal(orden, "falta `points`"))?;
    let points: Vec<Point> = puntos.iter().filter_map(par).collect();
    let d = BrushStroke::default();
    let trazo = BrushStroke {
        size: num(p, "size", d.size),
        feather: num(p, "feather", d.feather),
        flow: num(p, "flow", d.flow),
        density: num(p, "density", d.density),
        erase: si(p, "erase", false),
        auto_mask: si(p, "autoMask", false),
        pressure: presiones(p.get("pressure"), points.len())?,
        points,
    };
    let quiere = id_dado(orden, p)?.or(activa);
    let mut elegida = activa;
    let i = quiere.and_then(|q| m.iter().position(|x| x.id == q)).unwrap_or_else(|| {
        m.push(Mask { id: libre, name: format!("Mask {libre}"), ..Default::default() });
        elegida = Some(libre);
        m.len() - 1
    });
    let pincel = m[i].components.iter_mut().rev().find_map(|c| match &mut c.shape {
        MaskShape::Brush { strokes } => Some(strokes),
        _ => None,
    });
    let Some(trazos) = pincel else {
        let shape = MaskShape::Brush { strokes: vec![trazo] };
        m[i].components.push(MaskComponent { name: None, op: MaskOp::Add, invert: false, shape });
        return Ok(elegida);
    };
    let final_anterior = trazos.last().filter(|_| si(p, "connect", false)).and_then(|u| {
        // la presión con que se dio el último toque, si el trazo la guardó
        let fin = u.pressure_at(u.points.len().saturating_sub(1));
        let pressure = if u.pressure.is_empty() { vec![] } else { vec![fin] };
        Some((*u.points.last()?, BrushStroke { size: u.size, feather: u.feather, flow: u.flow, pressure, ..d.clone() }))
    });
    match (final_anterior, trazos.last_mut()) {
        (Some((desde, u)), _) => trazos.extend(unidos(desde, &u, trazo)),
        (None, Some(u)) if si(p, "continue", false) => *u = trazo,
        _ => trazos.push(trazo),
    }
    Ok(elegida)
}

/// Los trazos que añade un ⇧ clic (`connected_strokes`): `a` dibujado desde `desde`, el final del trazo `u`. Si el tamaño, el
/// borde o el flujo han cambiado, la recta va en trozos que pasan de uno a otro.
fn unidos(desde: Point, u: &BrushStroke, a: BrushStroke) -> Vec<BrushStroke> {
    let Some(&primero) = a.points.first() else { return vec![a] };
    let igual = |x: f64, y: f64| (x - y).abs() <= 1e-9;
    let con_presion = !u.pressure.is_empty() || !a.pressure.is_empty();
    let (p0, p1) = (u.pressure_at(0), a.pressure_at(0));
    if igual(u.size, a.size) && igual(u.feather, a.feather) && igual(u.flow, a.flow) {
        let points = std::iter::once(desde).chain(a.points.iter().copied()).collect();
        let presion = || std::iter::once(p0).chain((0..a.points.len()).map(|i| a.pressure_at(i))).collect();
        let pressure = if con_presion { presion() } else { vec![] };
        return vec![BrushStroke { points, pressure, ..a }];
    }
    // cada trozo cambia un 5 % de tamaño, o 2 puntos de borde o de flujo
    let tamano = if u.size > 0.0 && a.size > 0.0 { (a.size / u.size).ln().abs() / 1.05f64.ln() } else { 0.0 };
    let pide = [tamano, (a.feather - u.feather).abs() / 2.0, (a.flow - u.flow).abs() / 2.0];
    let n = pide.into_iter().filter(|v| v.is_finite()).fold(1.0f64, f64::max).ceil() as usize;
    let n = n.clamp(1, TROZOS_MAX);
    let entre = |x: f64, y: f64, t: f64| x + (y - x) * t;
    let en = |t: f64| Point::new(entre(desde.x, primero.x, t), entre(desde.y, primero.y, t));
    let presion = |t: f64| (f64::from(p0) + (f64::from(p1) - f64::from(p0)) * t) as f32;
    let mut out: Vec<BrushStroke> = (0..n)
        .map(|i| {
            let (t0, t1) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
            BrushStroke {
                points: vec![en(t0), en(t1)],
                size: entre(u.size, a.size, t1),
                feather: entre(u.feather, a.feather, t1),
                flow: entre(u.flow, a.flow, t1),
                pressure: if con_presion { vec![presion(t0), presion(t1)] } else { vec![] },
                ..a.clone()
            }
        })
        .collect();
    if a.points.len() > 1 {
        out.push(a);
    }
    out
}

/// La presión del lápiz en cada punto, de 0 a 1 (`pressure_list`); sin ella, ninguna.
fn presiones(v: Option<&Value>, puntos: usize) -> Result<Vec<f32>> {
    let malas = || mal("mask.brushStroke", "`pressure` es una lista de números de 0 a 1, uno por punto como mucho");
    let Some(v) = v.filter(|v| !v.is_null()) else { return Ok(vec![]) };
    let lista = v.as_array().filter(|l| l.len() <= puntos).ok_or_else(malas)?;
    let una = |q: &Value| q.as_f64().filter(|f| f.is_finite()).map(|f| f.clamp(0.0, 1.0) as f32);
    lista.iter().map(una).collect::<Option<_>>().ok_or_else(malas)
}

/// Los ajustes locales dentro de su rango (`clamp_local`); uno que no es un número finito, a cero.
fn en_rango(mut a: LocalAdjustments) -> LocalAdjustments {
    let c = |v: &mut f64, lo: f64, hi: f64| *v = if v.is_finite() { v.clamp(lo, hi) } else { 0.0 };
    c(&mut a.exposure, -4.0, 4.0);
    for v in [
        &mut a.temp,
        &mut a.tint,
        &mut a.contrast,
        &mut a.highlights,
        &mut a.shadows,
        &mut a.whites,
        &mut a.blacks,
        &mut a.texture,
        &mut a.clarity,
        &mut a.dehaze,
        &mut a.hue,
        &mut a.saturation,
        &mut a.sharpness,
        &mut a.noise,
        &mut a.moire,
        &mut a.defringe,
    ] {
        c(v, -100.0, 100.0);
    }
    for v in [&mut a.lens_blur, &mut a.lens_blur_boost, &mut a.lens_blur_transition, &mut a.color_sat] {
        c(v, 0.0, 100.0);
    }
    c(&mut a.color_hue, 0.0, 360.0);
    c(&mut a.amount, 0.0, 200.0);
    a
}
