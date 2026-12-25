//! La curva de puntos (T080, §12.1): general y por canal. Las órdenes, las tres curvas hechas y la cuenta son las de Lightcraft
//! (`develop.curve`, `curve.*` y `lightcraft_pipeline::curve_stage`); lo de aquí es ponerla en el documento, dibujarla tal como el
//! revelado la aplica y decir a qué altura de ella cae un punto de la foto.

use cedar_engine::{Error, Result};
use lightcraft_color::spline::MonotoneCurve;
use lightcraft_develop::{DevelopSettings, ToneCurve};
use lightcraft_geom::Point;
use lightcraft_pipeline::curve_input::{self, CurveInput};
use lightcraft_pipeline::{ParametricGraph, RenderRequest, SourceInfo, curve_stage};
use lightcraft_raster::Rgb32f;
use serde_json::{Value, json};
use std::sync::Arc;

use crate::documento::{Develop, Material};

/// La general y las de cada color, en el orden en que actúan: la general, y encima la de cada canal.
pub const CANALES: [&str; 4] = ["master", "red", "green", "blue"];
/// Las órdenes de Lightcraft que toca este módulo.
pub const ORDENES: [&str; 3] = ["develop.curve", "curve.reset", "curve.applyPreset"];

/// Las curvas hechas de Lightcraft (`curves::builtin_presets`): la recta y dos en S, con el gris medio quieto.
pub const HECHAS: [(&str, &[[f64; 2]]); 3] = [
    ("Linear", &[]),
    ("Medium Contrast", &[[0.0, 0.0], [0.25, 0.2], [0.5, 0.5], [0.75, 0.8], [1.0, 1.0]]),
    ("Strong Contrast", &[[0.0, 0.0], [0.25, 0.14], [0.5, 0.5], [0.75, 0.86], [1.0, 1.0]]),
];

/// Por qué un negativo en blanco y negro sólo tiene la general.
pub const MOTIVO_CANAL_BN: &str =
    "el positivo de un negativo B/N es gris y la curva de un color lo teñiría: usa la general";

/// Lo que la línea dibujada se puede apartar de la tabla que aplica el revelado: una décima de código de 255. Con una rejilla fija de
/// 128 tramos se apartaba 7 códigos entre dos puntos casi juntos, y 3 en los negros con las zonas puestas.
const FINURA: f64 = 0.1 / 255.0;
/// Dos puntos con la entrada más junta que esto son el mismo.
const MISMO: f64 = 1e-6;

fn invalido<T>(que: impl Into<String>) -> Result<T> {
    Err(Error::InvalidEdit(que.into()))
}

fn canal<'a>(c: &'a ToneCurve, id: &str) -> Option<&'a Vec<Point>> {
    match id {
        "master" | "rgb" => Some(&c.master),
        "red" => Some(&c.red),
        "green" => Some(&c.green),
        "blue" => Some(&c.blue),
        _ => None,
    }
}

fn canal_mut<'a>(c: &'a mut ToneCurve, id: &str) -> Option<&'a mut Vec<Point>> {
    match id {
        "master" | "rgb" => Some(&mut c.master),
        "red" => Some(&mut c.red),
        "green" => Some(&mut c.green),
        "blue" => Some(&mut c.blue),
        _ => None,
    }
}

/// Los puntos en orden, dentro del cuadro y sin repetir entrada; una recta, sin puntos: la foto queda como si no se hubiera tocado.
fn ordenados(puntos: impl Iterator<Item = Point>) -> Vec<Point> {
    let mut v: Vec<Point> = puntos
        .filter(|p| p.x.is_finite() && p.y.is_finite())
        .map(|p| Point::new(p.x.clamp(0.0, 1.0), p.y.clamp(0.0, 1.0)))
        .collect();
    v.sort_by(|a, b| a.x.total_cmp(&b.x));
    v.dedup_by(|a, b| (a.x - b.x).abs() < MISMO);
    if v.len() < 2 || ToneCurve::point_curve_is_identity(&v) {
        v.clear();
    }
    v
}

/// Una de `ORDENES`, con los parámetros de Lightcraft: `{channel, points}`, `{channel}` (`all`, `point`, `parametric` o un canal; sin
/// él, `all`) y `{name}`.
pub fn aplicar(d: &Develop, orden: &str, p: &Value) -> Result<Develop> {
    let mut out = d.con_encendida("curva").into_owned();
    let texto = |k: &str| p.get(k).and_then(Value::as_str);
    match orden {
        "develop.curve" => {
            let id = texto("channel").unwrap_or("master");
            let Some(a) = p.get("points").and_then(Value::as_array) else {
                return invalido("faltan los puntos de la curva (`points`)");
            };
            let puntos = ordenados(a.iter().filter_map(|q| Some(Point::new(q.get(0)?.as_f64()?, q.get(1)?.as_f64()?))));
            let Some(c) = canal_mut(&mut out.develop.curve, id) else {
                return invalido(format!("canal «{id}» desconocido"));
            };
            // la que ya traiga (de un preset, o pegada) sí se puede cambiar
            if d.interpretation.material == Material::NegativeBw
                && !matches!(id, "master" | "rgb")
                && ToneCurve::point_curve_is_identity(c)
                && !puntos.is_empty()
            {
                return invalido(MOTIVO_CANAL_BN);
            }
            *c = puntos;
        }
        "curve.reset" => {
            let id = texto("channel").unwrap_or("all");
            let (c, de) = (&mut out.develop.curve, ToneCurve::default());
            match id {
                "all" => *c = de,
                "point" => (c.master, c.red, c.green, c.blue) = Default::default(),
                "parametric" => {
                    (c.highlights, c.lights, c.darks, c.shadows) = (de.highlights, de.lights, de.darks, de.shadows);
                    (c.split_shadows, c.split_mid, c.split_highlights) =
                        (de.split_shadows, de.split_mid, de.split_highlights);
                }
                _ => match canal_mut(c, if id == "luma" { "master" } else { id }) {
                    Some(x) => x.clear(),
                    None => return invalido(format!("canal «{id}» desconocido")),
                },
            }
        }
        "curve.applyPreset" => {
            let nombre = texto("name").unwrap_or_default().trim();
            let Some((_, puntos)) = HECHAS.iter().find(|(n, _)| n.eq_ignore_ascii_case(nombre)) else {
                return invalido(format!("no hay ninguna curva «{nombre}»"));
            };
            let c = &mut out.develop.curve;
            c.master = puntos.iter().map(|q| Point::new(q[0], q[1])).collect();
            (c.red, c.green, c.blue) = Default::default();
        }
        _ => return invalido(format!("orden de curva «{orden}» desconocida")),
    }
    out.validate()?;
    Ok(out)
}

/// La curva hecha que lleva puesta, si es una de ellas.
fn hecha(c: &ToneCurve) -> Option<&'static str> {
    if [&c.red, &c.green, &c.blue].iter().any(|p| !ToneCurve::point_curve_is_identity(p)) {
        return None;
    }
    let puesta = ordenados(c.master.iter().copied());
    HECHAS
        .iter()
        .find(|(_, h)| {
            h.len() == puesta.len()
                && h.iter().zip(&puesta).all(|(a, b)| (a[0] - b.x).abs() < MISMO && (a[1] - b.y).abs() < MISMO)
        })
        .map(|(n, _)| *n)
}

/// La tabla de una curva, en los puntos que hacen falta para dibujarla por rectas sin apartarse más de `FINURA`.
fn linea(tabla: &[f32]) -> Vec<[f64; 2]> {
    let x = |i: usize| i as f64 / (tabla.len() - 1) as f64;
    let y = |i: usize| tabla[i] as f64;
    let mut quedan = vec![false; tabla.len()];
    let mut tramos = vec![(0, tabla.len() - 1)];
    while let Some((a, b)) = tramos.pop() {
        (quedan[a], quedan[b]) = (true, true);
        let recta = |i: usize| y(a) + (y(b) - y(a)) * (i - a) as f64 / (b - a) as f64;
        let peor = (a + 1..b).map(|i| (i, (y(i) - recta(i)).abs())).max_by(|p, q| p.1.total_cmp(&q.1));
        if let Some((i, _)) = peor.filter(|p| p.1 > FINURA) {
            tramos.extend([(a, i), (i, b)]);
        }
    }
    let corto = |v: f64| (v * 1e5).round() / 1e5;
    (0..tabla.len()).filter(|i| quedan[*i]).map(|i| [corto(x(i)), corto(y(i).clamp(0.0, 1.0))]).collect()
}

/// Lo que dibuja el editor, en JSON: `canales` (los que se ofrecen: `id`, `puntos` y `linea`, la curva tal como la aplica el
/// revelado), `zonas` (la de los cuatro deslizadores, o `null` si están a cero) y `hecha` (el nombre de la curva hecha que lleva).
pub fn vista_json(d: &Develop) -> String {
    let c = &d.develop.curve;
    let bn = d.interpretation.material == Material::NegativeBw;
    let canales: Vec<Value> = CANALES
        .iter()
        .filter_map(|id| canal(c, id).map(|p| (*id, p)))
        .filter(|(id, p)| *id == "master" || !bn || !ToneCurve::point_curve_is_identity(p))
        .map(|(id, p)| {
            let mut puntos = ordenados(p.iter().copied());
            if puntos.is_empty() {
                puntos = vec![Point::new(0.0, 0.0), Point::new(1.0, 1.0)];
            }
            // la misma tabla que el revelado (`CurveStage::new`)
            let tabla =
                MonotoneCurve::new(&puntos.iter().map(|q| (q.x, q.y)).collect::<Vec<_>>()).to_lut(curve_stage::N);
            json!({
                "id": id,
                "puntos": puntos.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>(),
                "linea": linea(&tabla.v),
            })
        })
        .collect();
    let zonas = [c.highlights, c.lights, c.darks, c.shadows].iter().any(|v| *v != 0.0).then(|| {
        let g = ParametricGraph::new(&d.develop);
        let n = curve_stage::N;
        linea(&(0..n).map(|i| g.at(i as f64 / (n - 1) as f64) as f32).collect::<Vec<_>>())
    });
    json!({"canales": canales, "zonas": zonas, "hecha": hecha(c)}).to_string()
}

fn entrada(id: &str) -> Result<CurveInput> {
    Ok(match id {
        "master" => CurveInput::Master,
        "red" => CurveInput::Red,
        "green" => CurveInput::Green,
        "blue" => CurveInput::Blue,
        _ => return invalido(format!("canal «{id}» desconocido")),
    })
}

/// Lo que recibe la curva `id` de la foto, a 256 px: lo de dentro del recorte, ya revelado hasta ella.
fn lo_que_recibe(
    src: &Arc<Rgb32f>,
    info: &SourceInfo,
    ajustes: &DevelopSettings,
    id: &str,
) -> Result<lightcraft_pipeline::Rendered> {
    let req = RenderRequest::fit(curve_input::EDGE, curve_input::EDGE);
    curve_input::render(src, info, ajustes, &req, None, entrada(id)?).map_err(Error::InvalidEdit)
}

/// Cuántos píxeles entran en cada uno de los 256 niveles de la curva `id`. Apagada, como si no lo estuviera: es la que se dibuja, y
/// tocarla la enciende.
pub(crate) fn histograma(src: &Arc<Rgb32f>, info: &SourceInfo, d: &Develop, id: &str) -> Result<Vec<u32>> {
    let h = lo_que_recibe(src, info, &d.con_encendida("curva").effective(), id)?.histogram;
    Ok(match id {
        "red" => h.r,
        "green" => h.g,
        "blue" => h.b,
        _ => h.luma,
    })
}

/// Por qué sitio de la curva `id`, de 0 a 1, entra lo que hay en el punto (`x`, `y`) de la vista (`develop.targeted`): la media de
/// 3 × 3 píxeles de la foto a 256 de lado.
pub(crate) fn valor_en(src: &Arc<Rgb32f>, info: &SourceInfo, d: &Develop, id: &str, x: f64, y: f64) -> Result<f64> {
    if !((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)) {
        return invalido(format!("el punto ({x}, {y}) está fuera de la foto"));
    }
    let img = lo_que_recibe(src, info, &d.con_encendida("curva").effective(), id)?.image;
    let (w, h) = (img.width as isize, img.height as isize);
    let en = |v: f64, n: isize| ((v * n as f64).floor() as isize).min(n - 1);
    let (cx, cy) = (en(x, w), en(y, h));
    let (mut suma, mut n) = ([0.0; 3], 0.0);
    for y in (cy - 1).max(0)..=(cy + 1).min(h - 1) {
        for x in (cx - 1).max(0)..=(cx + 1).min(w - 1) {
            let p = img.data[(y * w + x) as usize];
            for (s, v) in suma.iter_mut().zip(p) {
                *s += v as f64 / 255.0;
            }
            n += 1.0;
        }
    }
    let [r, g, b] = suma.map(|s| s / n);
    let pesos = lightcraft_pipeline::light_v3::PRO_Y.map(f64::from);
    Ok(match id {
        "red" => r,
        "green" => g,
        "blue" => b,
        _ => pesos[0] * r + pesos[1] * g + pesos[2] * b,
    })
}
