//! Las manos sobre las máscaras de degradado (T069, M3): qué se dibuja de ellas sobre la foto, qué coge un clic y qué forma deja
//! un arrastre. Es la geometría de Lightcraft (`ui-egui/src/panels/detail/masks.rs`: `component_outline`, `grip_gestures`,
//! `moved_shape`, `drawn_linear`, `drawn_radial`), con los puntos en la vista del revelado recortado: de 0 a 1 desde arriba a
//! la izquierda. Entre la vista y la máscara, el mismo mapa con el que el revelado calcula su cobertura (`Frame::out_to_mask`).

use cedar_engine::{Error, Result};
use lightcraft_develop::{BrushStroke, DevelopSettings, MaskShape};
use lightcraft_geom::Point;
use lightcraft_pipeline::geometry::{Frame, MaskMap};
use serde_json::{Value, json};

use crate::documento::Develop;
use crate::{mascaras, recorte};

/// Lo que sobresale el asa de girar de una elipse, en lados largos de la foto.
const SALIENTE: f64 = 0.08;

/// Un agarre de una máscara: 0 es su centro (o el interior de una elipse); en un degradado lineal, 1 y 2 son su principio y su
/// final; en uno radial, 1 a 4 son los lados derecho, inferior, izquierdo y superior, y 5, el giro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Agarre {
    pub mascara: u32,
    pub parte: usize,
    pub asa: u8,
}

/// Un arrastre sobre la vista: de dónde a dónde, y las teclas que lo cambian (⌥ y ⇧, las de Lightcraft).
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
pub struct Arrastre {
    pub desde: [f64; 2],
    pub hasta: [f64; 2],
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub mayusculas: bool,
    /// Un paso de las flechas: sale de donde está el asa, y no del puntero (`vista` la da redondeada), y una elipse casi redonda no
    /// se hace un círculo, que a pasos cortos no se saldría nunca de él.
    #[serde(default)]
    pub fino: bool,
}

/// Entre la vista y las coordenadas de una máscara.
struct Mapa {
    a_mascara: MaskMap,
    a_vista: Box<dyn Fn(Point) -> Option<Point>>,
    /// Lo que mide el lado largo de la foto en cada eje de la máscara (`frame_long_norm`).
    largo: (f64, f64),
}

impl Mapa {
    fn nuevo(ancho: u32, alto: u32, s: &DevelopSettings, en_la_foto: bool) -> Mapa {
        let f = Frame::new(ancho.max(1) as usize, alto.max(1) as usize, s, true);
        let f = f.for_mask(en_la_foto);
        let l = f.ow.max(f.oh);
        Mapa {
            a_mascara: f.out_to_mask(1, 1),
            a_vista: Box::new(f.mask_to_out(1, 1)),
            largo: (l / f.ow.max(1e-9), l / f.oh.max(1e-9)),
        }
    }
    fn mascara(&self, p: [f64; 2]) -> Point {
        self.a_mascara.apply(Point::new(p[0], p[1]))
    }
    fn vista(&self, n: Point) -> Option<[f64; 2]> {
        (self.a_vista)(n).filter(|p| p.x.is_finite() && p.y.is_finite()).map(|p| [p.x, p.y])
    }
    /// De `c` a `p`, en lados largos.
    fn desde(&self, c: Point, p: Point) -> (f64, f64) {
        ((p.x - c.x) / self.largo.0, (p.y - c.y) / self.largo.1)
    }
    fn a_lados(&self, c: Point, x: f64, y: f64) -> Point {
        Point::new(c.x + x * self.largo.0, c.y + y * self.largo.1)
    }
}

/// El punto de una elipse a `a` radianes; `r` son sus radios en lados largos.
fn de_elipse(m: &Mapa, c: Point, r: (f64, f64), angulo: f64, a: f64) -> Point {
    let (s, co) = angulo.to_radians().sin_cos();
    let (x, y) = (r.0 * a.cos(), r.1 * a.sin());
    m.a_lados(c, x * co - y * s, x * s + y * co)
}

/// Los agarres de una forma con su sitio en las coordenadas de la máscara; el primero es el centro.
fn agarres(m: &Mapa, forma: &MaskShape) -> Vec<(u8, Point)> {
    match forma {
        MaskShape::Linear { start, end } => {
            vec![(0, Point::new((start.x + end.x) / 2.0, (start.y + end.y) / 2.0)), (1, *start), (2, *end)]
        }
        MaskShape::Radial { center, rx, ry, angle, .. } => {
            let mut v = vec![(0, *center)];
            v.extend((0..4u8).map(|i| {
                (i + 1, de_elipse(m, *center, (*rx, *ry), *angle, f64::from(i) * std::f64::consts::FRAC_PI_2))
            }));
            v.push((5, de_elipse(m, *center, (*rx + SALIENTE, *ry), *angle, 0.0)));
            v
        }
        MaskShape::Brush { strokes } => {
            strokes.iter().find(|s| !s.erase).and_then(|s| s.points.first()).map(|p| (0, *p)).into_iter().collect()
        }
        _ => vec![],
    }
}

/// Los tramos seguidos de una línea a la que le faltan puntos. La inversa de una perspectiva fuerte no llega a todas partes, y
/// un paso mucho más largo que los demás es un salto de un lado a otro del pliegue, no parte de la línea.
fn tramos(puntos: impl IntoIterator<Item = Option<[f64; 2]>>) -> Vec<Vec<[f64; 2]>> {
    let paso = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let mut salida = Vec::new();
    let puntos: Vec<_> = puntos.into_iter().collect();
    for tramo in puntos.split(Option::is_none) {
        let tramo: Vec<[f64; 2]> = tramo.iter().flatten().copied().collect();
        let mut pasos: Vec<f64> = tramo.windows(2).map(|w| paso(&w[0], &w[1])).collect();
        pasos.sort_by(f64::total_cmp);
        let tope = (8.0 * pasos.get(pasos.len() / 2).copied().unwrap_or(0.0)).max(2e-3);
        salida.extend(tramo.chunk_by(|a, b| paso(a, b) <= tope).filter(|t| t.len() >= 2).map(<[_]>::to_vec));
    }
    salida
}

/// La línea que pasa por `en` en ángulo recto con el degradado, de lado a lado de la foto (`linear_guide`): en lados largos el
/// ángulo recto lo es también en la vista; con perspectiva, se tuerce con ella.
fn perpendicular(m: &Mapa, start: Point, end: Point, en: Point) -> Vec<Vec<[f64; 2]>> {
    let (dx, dy) = m.desde(start, end);
    let n = dx.hypot(dy);
    if !(n.is_finite() && n > 1e-12) {
        return vec![];
    }
    let (x, y) = (-dy / n, dx / n);
    // lo que hay que andar desde `en` para llegar a cada esquina de la foto, a lo largo de la línea
    let ts = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(u, v)| {
        let (ex, ey) = m.desde(en, Point::new(u, v));
        ex * x + ey * y
    });
    let (de, a) = ts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(d, a), t| (d.min(*t), a.max(*t)));
    let margen = 0.1 * (a - de);
    let (de, a) = (de - margen, a + margen);
    const PASOS: usize = 64;
    tramos((0..=PASOS).map(|i| {
        let t = de + (a - de) * i as f64 / PASOS as f64;
        m.vista(m.a_lados(en, x * t, y * t))
    }))
}

fn redondeo(p: [f64; 2]) -> [f64; 2] {
    p.map(|v| (v * 1e7).round() / 1e7)
}

/// Lo que se dibuja de cada máscara: por parte, sus agarres (`asa`, y `en`, o `null` si la perspectiva no lo coloca) y sus líneas
/// (`final`, la del final de un degradado lineal, que va más tenue).
pub fn vista(ancho: u32, alto: u32, s: &DevelopSettings) -> Value {
    let mapas = [Mapa::nuevo(ancho, alto, s, false), Mapa::nuevo(ancho, alto, s, true)];
    let partes = |m: &lightcraft_develop::Mask| -> Vec<Value> {
        let mapa = &mapas[usize::from(m.on_photo)];
        let linea = |t: Vec<Vec<[f64; 2]>>, fin: bool| -> Vec<Value> {
            t.into_iter()
                .map(|t| json!({"puntos": t.into_iter().map(redondeo).collect::<Vec<_>>(), "final": fin}))
                .collect()
        };
        m.components
            .iter()
            .map(|c| {
                let lineas = match &c.shape {
                    MaskShape::Linear { start, end } => {
                        let mut l = linea(perpendicular(mapa, *start, *end, *start), false);
                        l.extend(linea(perpendicular(mapa, *start, *end, *end), true));
                        l
                    }
                    MaskShape::Radial { center, rx, ry, angle, .. } => linea(
                        tramos((0..=96).map(|i| {
                            let a = f64::from(i) / 96.0 * std::f64::consts::TAU;
                            mapa.vista(de_elipse(mapa, *center, (*rx, *ry), *angle, a))
                        })),
                        false,
                    ),
                    _ => vec![],
                };
                let asas: Vec<Value> = agarres(mapa, &c.shape)
                    .into_iter()
                    .map(|(asa, p)| json!({"asa": asa, "en": mapa.vista(p).map(redondeo)}))
                    .collect();
                json!({"asas": asas, "lineas": lineas})
            })
            .collect()
    };
    s.masks.iter().map(|m| json!({"id": m.id, "partes": partes(m)})).collect()
}

/// Lo que coge un clic en `p`, con la vista a `tam` puntos de pantalla: un agarre a menos de `tolerancia` puntos (de la máscara
/// elegida, cualquiera, y antes que los demás; de otra, su centro); si no, el interior de una elipse de la elegida; y si su
/// primera parte es un degradado lineal, él desde cualquier sitio.
pub fn tocar(
    ancho: u32,
    alto: u32,
    s: &DevelopSettings,
    activa: Option<u32>,
    p: [f64; 2],
    tam: [f64; 2],
    tolerancia: f64,
) -> Option<Agarre> {
    let mapas = [Mapa::nuevo(ancho, alto, s, false), Mapa::nuevo(ancho, alto, s, true)];
    let mut cerca: Option<(bool, f64, Agarre)> = None;
    for m in &s.masks {
        let (mapa, otra) = (&mapas[usize::from(m.on_photo)], Some(m.id) != activa);
        for (parte, c) in m.components.iter().enumerate() {
            for (asa, n) in agarres(mapa, &c.shape).into_iter().filter(|(asa, _)| *asa == 0 || !otra) {
                let Some(q) = mapa.vista(n).filter(|q| q.iter().all(|v| (0.0..=1.0).contains(v))) else { continue };
                let d = ((q[0] - p[0]) * tam[0]).hypot((q[1] - p[1]) * tam[1]);
                if d < tolerancia && cerca.is_none_or(|(o, e, _)| (otra, d) < (o, e)) {
                    cerca = Some((otra, d, Agarre { mascara: m.id, parte, asa }));
                }
            }
        }
    }
    if let Some((.., a)) = cerca {
        return Some(a);
    }
    let m = s.masks.iter().find(|m| Some(m.id) == activa)?;
    let mapa = &mapas[usize::from(m.on_photo)];
    let n = mapa.mascara(p);
    let dentro = |f: &MaskShape| {
        let MaskShape::Radial { center, rx, ry, angle, .. } = f else { return false };
        let (dx, dy) = mapa.desde(*center, n);
        let (se, co) = angle.to_radians().sin_cos();
        *rx > 0.0 && *ry > 0.0 && ((dx * co + dy * se) / rx).powi(2) + ((dy * co - dx * se) / ry).powi(2) <= 1.0
    };
    let parte = m
        .components
        .iter()
        .position(|c| dentro(&c.shape))
        .or_else(|| matches!(m.components.first()?.shape, MaskShape::Linear { .. }).then_some(0))?;
    Some(Agarre { mascara: m.id, parte, asa: 0 })
}

/// Un radio nuevo y el otro: con ⌥ guardan su proporción, y a menos de un 5 % de ser iguales se hace un círculo, salvo a pasos
/// finos.
fn radios(nuevo: f64, viejo: f64, otro: f64, a: Arrastre) -> (f64, f64) {
    let nuevo = nuevo.abs().max(0.01);
    let otro = if a.alt { otro * (nuevo / viejo.max(0.01)) } else { otro };
    (nuevo, if !a.fino && (nuevo - otro).abs() / nuevo.max(otro) < 0.05 { nuevo } else { otro })
}

/// Si dos formas son la misma salvo el redondeo.
fn iguales(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            x.as_f64().zip(y.as_f64()).is_some_and(|(x, y)| (x - y).abs() <= 1e-12 * x.abs().max(1.0))
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| iguales(x, y)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| iguales(v, w)))
        }
        _ => a == b,
    }
}

/// `doc` con la forma de un agarre después de arrastrarlo. `doc` es el de antes del gesto: cada paso se calcula desde él.
pub fn arrastrar(doc: &Develop, ancho: u32, alto: u32, g: Agarre, a: Arrastre) -> Result<Develop> {
    doc.sobre_lo_visible(&[], |d| arrastrar_en(d, ancho, alto, g, a), |d| d)
}

fn arrastrar_en(doc: &Develop, ancho: u32, alto: u32, g: Agarre, a: Arrastre) -> Result<Develop> {
    let mal = |m: &str| Error::InvalidEdit(format!("arrastrar una máscara: {m}"));
    // Una de antes, en el marco corregido, pasa a la foto antes de tocarla, como hará la orden al guardarla.
    let develop = recorte::reparaciones(ancho, alto, &doc.develop, doc.develop.clone());
    let doc = Develop { develop, ..doc.clone() };
    let m = doc.develop.masks.iter().find(|m| m.id == g.mascara).ok_or_else(|| mal("no existe"))?;
    let forma = &m.components.get(g.parte).ok_or_else(|| mal("no tiene esa parte"))?.shape;
    let mapa = Mapa::nuevo(ancho, alto, &doc.effective(), m.on_photo);
    let (de, en) = if a.fino {
        let de = agarres(&mapa, forma)
            .into_iter()
            .find(|(n, _)| *n == g.asa)
            .ok_or_else(|| mal("esa parte no tiene ese agarre"))?
            .1;
        let v = mapa.vista(de).ok_or_else(|| mal("esa asa no tiene sitio en la vista"))?;
        (de, mapa.mascara([v[0] + a.hasta[0] - a.desde[0], v[1] + a.hasta[1] - a.desde[1]]))
    } else {
        (mapa.mascara(a.desde), mapa.mascara(a.hasta))
    };
    let mover = |p: Point| Point::new(p.x + en.x - de.x, p.y + en.y - de.y);
    let nueva = match (forma.clone(), g.asa) {
        (MaskShape::Linear { start, end }, 0) => MaskShape::Linear { start: mover(start), end: mover(end) },
        (MaskShape::Linear { end, .. }, 1) => MaskShape::Linear { start: en, end },
        (MaskShape::Linear { start, .. }, 2) => MaskShape::Linear { start, end: en },
        (MaskShape::Radial { center, rx, ry, angle, feather, invert }, asa @ 0..=5) => {
            let (dx, dy) = mapa.desde(center, en);
            let (s, co) = angle.to_radians().sin_cos();
            let (mut c, mut r, mut giro) = (center, (rx, ry), angle);
            match asa {
                0 => c = mover(center),
                1 | 3 => r = radios(dx * co + dy * s, rx, ry, a),
                2 | 4 => {
                    let (y, x) = radios(dy * co - dx * s, ry, rx, a);
                    r = (x, y);
                }
                _ => giro = dy.atan2(dx).to_degrees(),
            }
            MaskShape::Radial { center: c, rx: r.0, ry: r.1, angle: giro, feather, invert }
        }
        (MaskShape::Brush { mut strokes }, 0) => {
            strokes.iter_mut().flat_map(|t| &mut t.points).for_each(|p| *p = mover(*p));
            MaskShape::Brush { strokes }
        }
        _ => return Err(mal("esa parte no tiene ese agarre")),
    };
    // Ir y volver de la vista deja un resto en el último bit: un paso de través no cambia nada, y no ha de parecerlo.
    if a.fino && iguales(&json!(forma), &json!(nueva)) {
        return Ok(doc);
    }
    let p = json!({"id": g.mascara, "component": g.parte, "shape": nueva});
    Ok(mascaras::aplicar(&doc, ancho, alto, Some(g.mascara), "mask.update", &p)?.0)
}

/// `doc` con un degradado dibujado de un arrastre: una máscara nueva, o, con `op` en `p`, otra parte de la elegida. `clase` es
/// `linear` (desde donde empieza, con todo el efecto, hasta el puntero; ⇧, recto; ⌥, a los dos lados del principio) o `radial`
/// (centrado donde empieza, con una esquina de su caja en el puntero; ⇧, un círculo; ⌥, de esquina a esquina). `p` lleva lo
/// demás de la orden: el nombre, el difuminado…
pub fn dibujar(
    doc: &Develop,
    ancho: u32,
    alto: u32,
    activa: Option<u32>,
    clase: &str,
    p: &Value,
    a: Arrastre,
) -> Result<(Develop, Option<u32>)> {
    doc.sobre_lo_visible(&[], |d| dibujar_en(d, ancho, alto, activa, clase, p, a), |r| &mut r.0)
}

fn dibujar_en(
    doc: &Develop,
    ancho: u32,
    alto: u32,
    activa: Option<u32>,
    clase: &str,
    p: &Value,
    a: Arrastre,
) -> Result<(Develop, Option<u32>)> {
    // Una máscara nueva nace sobre la foto, y a una parte más de una vieja la orden la pasa a ella.
    let mapa = Mapa::nuevo(ancho, alto, &doc.effective(), true);
    let (de, mut en) = (mapa.mascara(a.desde), mapa.mascara(a.hasta));
    let (dx, dy) = mapa.desde(de, en);
    let mut p = p.clone();
    match clase {
        "linear" => {
            if a.mayusculas {
                en = if dx.abs() >= dy.abs() { Point::new(en.x, de.y) } else { Point::new(de.x, en.y) };
            }
            let start = if a.alt { Point::new(2.0 * de.x - en.x, 2.0 * de.y - en.y) } else { de };
            p["start"] = json!([start.x, start.y]);
            p["end"] = json!([en.x, en.y]);
        }
        "radial" => {
            let lado = dx.abs().max(dy.abs());
            let (dx, dy) = if a.mayusculas { (lado.copysign(dx), lado.copysign(dy)) } else { (dx, dy) };
            let medio = if a.alt { 0.5 } else { 1.0 };
            let c = if a.alt { mapa.a_lados(de, dx / 2.0, dy / 2.0) } else { de };
            p["center"] = json!([c.x, c.y]);
            p["rx"] = json!((dx * medio).abs().max(0.01));
            p["ry"] = json!((dy * medio).abs().max(0.01));
        }
        otra => return Err(Error::InvalidEdit(format!("«{otra}» no se dibuja con un arrastre"))),
    }
    p["kind"] = json!(clase);
    let orden = if p.get("op").is_some() { "mask.addComponent" } else { "mask.add" };
    if orden == "mask.addComponent" {
        let develop = recorte::reparaciones(ancho, alto, &doc.develop, doc.develop.clone());
        return mascaras::aplicar(&Develop { develop, ..doc.clone() }, ancho, alto, activa, orden, &p);
    }
    mascaras::aplicar(doc, ancho, alto, activa, orden, &p)
}

/// Lo que mide el radio de un pincel de tamaño 1 en la vista, en anchos de ella: el tamaño va en lados largos de la foto.
pub fn radio(ancho: u32, alto: u32, s: &DevelopSettings) -> f64 {
    Frame::new(ancho.max(1) as usize, alto.max(1) as usize, s, true).px_per_long(1)
}

/// Lo que se puede apartar el trazo de por donde pasó el puntero, y lo que hay como mucho entre dos toques, en radios del
/// pincel. El revelado interpola a un cuarto: con el pincel por defecto, el trazo sale rizado un 7 %; a un sexto, un 4 %. Más
/// juntos se paga en cada paso del trazo que se pinta; los de antes, guardados (T071).
const HOLGURA: f64 = 0.02;
const ENTRE_TOQUES: f64 = 1.0 / 6.0;
/// Los toques que se ponen de relleno en un trazo, como mucho; desde ahí van sólo los puntos por los que pasó, y el revelado los une a
/// un cuarto. Con el pincel más pequeño, son tres vueltas a la foto. Sin él, un trazo a saltos llenaba la memoria (T090).
const RELLENO_MAX: usize = 20_000;
/// Hasta dónde se sigue el puntero fuera de la foto, en fotos: más allá no pinta nada, y el trazo se rellenaría hasta allí.
const FUERA: f64 = 4.0;

/// Los toques de un trazo por `puntos`, separados a lo sumo `ENTRE_TOQUES` y sin los que sobran. El ratón manda un punto cada
/// pocos píxeles y el revelado da un toque en cada uno: con diez trazos, pintar pasaba de 33 ms por paso. Así, además, lo pintado
/// no depende de lo rápido que se mueva. Lo que ya está puesto no se mueve al seguir pintando, sólo el último toque. `radio` va
/// en anchos de la vista.
fn toques(puntos: &[[f64; 2]], aspecto: f64, radio: f64) -> Vec<[f64; 2]> {
    let v = |a: [f64; 2], b: [f64; 2]| [b[0] - a[0], (b[1] - a[1]) * aspecto];
    let lejos = |p: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        let (p, b) = (v(a, p), v(a, b));
        let t = ((p[0] * b[0] + p[1] * b[1]) / (b[0] * b[0] + b[1] * b[1]).max(1e-18)).clamp(0.0, 1.0);
        (p[0] - b[0] * t).hypot(p[1] - b[1] * t) > radio * HOLGURA
    };
    let largo = |a, b| {
        let d = v(a, b);
        d[0].hypot(d[1]) / (radio * ENTRE_TOQUES)
    };
    let mut hechos = vec![puntos[0]];
    let hasta = |hechos: &mut Vec<[f64; 2]>, b: [f64; 2]| {
        let a = hechos[hechos.len() - 1];
        let caben = RELLENO_MAX.saturating_sub(hechos.len()).max(1) as f64;
        let n = largo(a, b).ceil().clamp(1.0, 4096.0).min(caben);
        hechos.extend(
            (1..n as usize).map(|i| i as f64 / n).map(|t| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]),
        );
        hechos.push(b);
    };
    let mut desde = 0;
    for i in 2..puntos.len() {
        let (a, b) = (puntos[desde], puntos[i]);
        if largo(a, b) > 1.0 || (desde + 1..i).any(|k| lejos(puntos[k], a, b)) {
            desde = i - 1;
            hasta(&mut hechos, puntos[desde]);
        }
    }
    if puntos.len() > 1 {
        hasta(&mut hechos, puntos[puntos.len() - 1]);
    }
    hechos
}

/// `doc` con un trazo del pincel por `puntos` de la vista: en la máscara elegida o, si no hay, en una nueva que se llama como
/// diga `name`; con `op`, en otra parte de la elegida, que se suma, se resta o se cruza. `p` lleva lo demás de
/// `mask.brushStroke` (`size`, `feather`, `flow`, `density`, `erase`, `autoMask`, `pressure` y `connect`, el ⇧). `doc` es el de
/// antes del trazo: mientras se pinta, cada paso lleva todos los puntos desde el principio.
pub fn pintar(
    doc: &Develop,
    ancho: u32,
    alto: u32,
    activa: Option<u32>,
    puntos: &[[f64; 2]],
    p: &Value,
) -> Result<(Develop, Option<u32>)> {
    doc.sobre_lo_visible(&[], |d| pintar_en(d, ancho, alto, activa, puntos, p), |r| &mut r.0)
}

fn pintar_en(
    doc: &Develop,
    ancho: u32,
    alto: u32,
    activa: Option<u32>,
    puntos: &[[f64; 2]],
    p: &Value,
) -> Result<(Develop, Option<u32>)> {
    if puntos.is_empty() || puntos.iter().flatten().any(|v| !v.is_finite()) {
        return Err(Error::InvalidEdit("un trazo sin puntos, o con uno que no está en ningún sitio".into()));
    }
    if let Some(t) = p.get("size").and_then(Value::as_f64).filter(|t| !(*t > 0.0 && *t <= 10.0)) {
        return Err(Error::InvalidEdit(format!("un pincel de tamaño {t}")));
    }
    let puntos = &puntos.iter().map(|q| q.map(|v| v.clamp(-FUERA, 1.0 + FUERA))).collect::<Vec<_>>()[..];
    // Una máscara de antes pasa a la foto antes de pintar en ella, como hará la orden al guardarla.
    let develop = recorte::reparaciones(ancho, alto, &doc.develop, doc.develop.clone());
    let mut doc = Develop { develop, ..doc.clone() };
    let mut activa = activa.filter(|a| doc.develop.masks.iter().any(|m| m.id == *a));
    // de `name` u `op`, sólo el que diga algo
    let pincel = |clave: &str, v: Option<&Value>| {
        let mut q = json!({"kind": "brush"});
        if let Some(v) = v {
            q[clave] = v.clone();
        }
        q
    };
    if activa.is_none() {
        let nombre = p.get("name").filter(|n| n.is_string());
        (doc, activa) = mascaras::aplicar(&doc, ancho, alto, None, "mask.add", &pincel("name", nombre))?;
    } else if let Some(op) = p.get("op").filter(|o| !o.is_null()) {
        (doc, activa) = mascaras::aplicar(&doc, ancho, alto, activa, "mask.addComponent", &pincel("op", Some(op)))?;
    }
    let s = doc.effective();
    let mapa = Mapa::nuevo(ancho, alto, &s, true);
    let tam = p.get("size").and_then(Value::as_f64).unwrap_or(BrushStroke::default().size);
    let (w, h) = lightcraft_pipeline::native_output_size(ancho as usize, alto as usize, &s);
    let puntos = if p.get("pressure").is_some_and(|q| !q.is_null()) {
        puntos.to_vec()
    } else {
        toques(puntos, h / w.max(1.0), radio(ancho, alto, &s) * tam)
    };
    // A una diezmillonésima de la foto: sobra, y un trazo largo ocupa la mitad en el documento.
    let puntos: Vec<[f64; 2]> = puntos.iter().map(|q| mapa.mascara(*q)).map(|q| redondeo([q.x, q.y])).collect();
    let mut trazo = p.clone();
    trazo["points"] = json!(puntos);
    if let Some(t) = trazo.as_object_mut() {
        ["name", "op", "id", "continue"].iter().for_each(|k| drop(t.remove(*k)));
    }
    mascaras::aplicar(&doc, ancho, alto, activa, "mask.brushStroke", &trazo)
}

#[cfg(test)]
mod pruebas {
    use super::tramos;

    /// Una línea se parte donde la perspectiva no coloca un punto y donde salta de un lado a otro del pliegue; un punto suelto no
    /// es una línea.
    #[test]
    fn una_linea_se_parte_en_los_huecos_y_en_los_saltos() {
        let p = |x: f64| Some([x, 0.5]);
        let t = tramos([
            p(0.1),
            p(0.11),
            p(0.12),
            None,
            p(0.2),
            p(0.21),
            p(0.22),
            p(0.23),
            p(5.0),
            p(5.01),
            p(5.02),
            p(9.0),
        ]);
        let x: Vec<Vec<f64>> = t.iter().map(|t| t.iter().map(|q| q[0]).collect()).collect();
        assert_eq!(x, [vec![0.1, 0.11, 0.12], vec![0.2, 0.21, 0.22, 0.23], vec![5.0, 5.01, 5.02]]);
    }
}
