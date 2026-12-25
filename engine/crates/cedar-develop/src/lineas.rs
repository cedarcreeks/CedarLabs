//! La perspectiva guiada (T034): hasta cuatro líneas dibujadas sobre lo que en la realidad es vertical u horizontal, y la foto se
//! corrige para que lo sean. La orden y la cuenta son las de Lightcraft (`geometry.guides`, `upright::solve_guided`), y la
//! herramienta, la de su `guided_overlay` (`ui-egui/src/panels/detail/crop.rs`). Las líneas se guardan en la foto corregida del
//! objetivo y sin la perspectiva: por eso siguen sobre lo que marcan cuando la foto se endereza.

use cedar_engine::{Error, Result};
use lightcraft_develop::{DevelopSettings, Upright};
use lightcraft_geom::{Affine, Point};
use lightcraft_pipeline::geometry::Frame;
use serde_json::{Value, json};

use crate::documento::Develop;
use crate::recorte;

/// Las que caben: al dibujar una más se va la primera.
pub const MAXIMO: usize = 4;
/// Lo más corta que puede ser una, en lados de la foto: por debajo es un clic con pulso, y no dibuja nada.
const MINIMA: f64 = 0.02;

/// `geometry.guides`: las líneas de `guides` (`[[x0, y0, x1, y1], …]`; una mal escrita se salta), en lugar de las que había o,
/// con `add`, además. Deja la perspectiva en guiada.
pub(crate) fn fijar(d: &mut DevelopSettings, p: &Value) {
    let linea = |v: &Value| -> Option<(Point, Point)> {
        let a: Vec<f64> = v.as_array()?.iter().filter_map(Value::as_f64).collect();
        (a.len() == 4 && a.iter().all(|x| x.is_finite())).then(|| (Point::new(a[0], a[1]), Point::new(a[2], a[3])))
    };
    let nuevas =
        p.get("guides").and_then(Value::as_array).map(|a| a.iter().filter_map(linea).collect()).unwrap_or_default();
    let g = &mut d.geometry;
    if p.get("add").and_then(Value::as_bool).unwrap_or(false) {
        g.guides.extend(nuevas);
    } else {
        g.guides = nuevas;
    }
    let n = g.guides.len();
    if n > MAXIMO {
        g.guides.drain(..n - MAXIMO);
    }
    g.upright = Upright::Guided;
    g.upright_transform = None;
}

/// Entre la vista del revelado recortado (0–1 desde arriba a la izquierda) y las coordenadas de las líneas.
struct Mapa {
    marco: Frame,
    a_foto: Affine,
    a_vista: Affine,
}

impl Mapa {
    fn nuevo(ancho: u32, alto: u32, s: &DevelopSettings) -> Mapa {
        let marco = Frame::new(ancho.max(1) as usize, alto.max(1) as usize, s, true);
        let (a_foto, a_vista) = (marco.out_to_norm(1, 1), marco.norm_to_out(1, 1));
        Mapa { marco, a_foto, a_vista }
    }
    /// Un punto de la vista en la foto ya corregida, donde se mide lo larga que es una línea.
    fn corregido(&self, p: [f64; 2]) -> Point {
        self.a_foto.apply(Point::new(p[0], p[1]))
    }
    fn linea(&self, p: [f64; 2]) -> Point {
        self.marco.transformed_to_corrected(self.corregido(p))
    }
    fn vista(&self, n: Point) -> Option<[f64; 2]> {
        let v = self.a_vista.apply(self.marco.corrected_to_transformed(n));
        (v.x.is_finite() && v.y.is_finite()).then_some([v.x, v.y])
    }
}

/// Una línea en la vista, y lo que coge un clic de ella: un extremo (0 o 1) o, sin él, la línea.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Agarre {
    pub linea: usize,
    pub extremo: Option<u8>,
}

/// Las líneas de `s` en la vista: `[[[x, y], [x, y]], …]`, con un extremo a `null` si la perspectiva no lo coloca.
pub fn vista(ancho: u32, alto: u32, s: &DevelopSettings) -> Value {
    let m = Mapa::nuevo(ancho, alto, s);
    s.geometry.guides.iter().map(|(a, b)| json!([m.vista(*a), m.vista(*b)])).collect()
}

/// Lo que coge un clic en `p`, con la vista a `tam` puntos de pantalla: el extremo más cercano a menos de `tolerancia` puntos y,
/// si no hay, la línea más cercana.
pub fn tocar(
    ancho: u32,
    alto: u32,
    s: &DevelopSettings,
    p: [f64; 2],
    tam: [f64; 2],
    tolerancia: f64,
) -> Option<Agarre> {
    let m = Mapa::nuevo(ancho, alto, s);
    let en = |q: [f64; 2]| Point::new(q[0] * tam[0], q[1] * tam[1]);
    let q = en(p);
    let mejor = |de: Vec<(f64, Agarre)>| {
        de.into_iter().filter(|(d, _)| *d < tolerancia).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, a)| a)
    };
    let puestas: Vec<_> = s.geometry.guides.iter().map(|(a, b)| (m.vista(*a).map(en), m.vista(*b).map(en))).collect();
    let extremos = puestas.iter().enumerate().flat_map(|(linea, (a, b))| {
        [(0, a), (1, b)]
            .into_iter()
            .filter_map(move |(e, x)| x.map(|x| (x.dist(q), Agarre { linea, extremo: Some(e) })))
    });
    let lineas = puestas.iter().enumerate().filter_map(|(linea, (a, b))| {
        let (a, b) = ((*a)?, (*b)?);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let t = (((q.x - a.x) * dx + (q.y - a.y) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
        Some((Point::new(a.x + t * dx, a.y + t * dy).dist(q), Agarre { linea, extremo: None }))
    });
    mejor(extremos.collect()).or_else(|| mejor(lineas.collect()))
}

/// `doc` sin el ángulo del recorte ni los deslizadores que inclinan la foto. Van después de la perspectiva, guiada o automática: con
/// ellos, lo que ésta endereza quedaría recto en la foto y torcido en la vista. En Lightcraft pasa (T034, T075).
pub(crate) fn sin_torcer(doc: &Develop, ancho: u32, alto: u32) -> Result<Develop> {
    let mut d = doc.clone();
    let g = &mut d.develop.geometry;
    (g.vertical, g.horizontal, g.rotate) = (0.0, 0.0, 0.0);
    if d.develop.crop.geometry.angle == 0.0 {
        return Ok(d);
    }
    recorte::aplicar(&d, ancho, alto, "crop.straighten", &json!({"angle": 0.0}))
}

/// `doc` después de un gesto con las líneas: `{"dibujar": [[x, y], [x, y]]}`, una más de un punto de la vista a otro, que quita
/// lo que ya inclinase la foto (la línea lo sustituye);
/// `{"mover": {"linea": 0, "extremo": 1}, "a": [x, y]}`, un extremo a otro sitio; o `{"quitar": 0}`. Una línea que quedaría más
/// corta que `MINIMA` deja el documento como estaba.
pub fn gesto(doc: &Develop, ancho: u32, alto: u32, p: &Value) -> Result<Develop> {
    let mal = |que: &str| Error::InvalidEdit(format!("líneas de la perspectiva: {que}"));
    let punto = |v: Option<&Value>| -> Result<[f64; 2]> {
        let q: [f64; 2] =
            v.and_then(|v| serde_json::from_value(v.clone()).ok()).ok_or_else(|| mal("falta un punto [x, y]"))?;
        if q.iter().all(|x| x.is_finite()) { Ok(q) } else { Err(mal("un punto no es finito")) }
    };
    // el gesto se hizo sobre lo que se ve; con la geometría apagada, `recorte::aplicar` la enciende con lo que tuviera
    let m = Mapa::nuevo(ancho, alto, &doc.effective());
    let puestas = &doc.develop.geometry.guides;
    let poner = |doc: &Develop, l: &[(Point, Point)], mas: bool| {
        let guides: Vec<[f64; 4]> = l.iter().map(|(a, b)| [a.x, a.y, b.x, b.y]).collect();
        recorte::aplicar(doc, ancho, alto, "geometry.guides", &json!({"guides": guides, "add": mas}))
    };
    if let Some(l) = p.get("dibujar") {
        let (a, b) = (punto(l.get(0))?, punto(l.get(1))?);
        if m.corregido(a).dist(m.corregido(b)) <= MINIMA {
            return Ok(doc.clone());
        }
        return poner(&sin_torcer(doc, ancho, alto)?, &[(m.linea(a), m.linea(b))], true);
    }
    let cual = |i: usize| puestas.get(i).copied().ok_or_else(|| mal("no hay tantas"));
    if let Some(a) = p.get("mover") {
        let a: Agarre = serde_json::from_value(a.clone()).map_err(|e| mal(&e.to_string()))?;
        let hasta = punto(p.get("a"))?;
        let l = cual(a.linea)?;
        let quieto = if a.extremo == Some(0) { l.1 } else { l.0 };
        if a.extremo.is_none_or(|e| e > 1) {
            return Err(mal("el extremo es 0 o 1"));
        }
        if m.corregido(hasta).dist(m.marco.corrected_to_transformed(quieto)) <= MINIMA {
            return Ok(doc.clone());
        }
        let mut todas = puestas.clone();
        todas[a.linea] = if a.extremo == Some(0) { (m.linea(hasta), quieto) } else { (quieto, m.linea(hasta)) };
        return poner(doc, &todas, false);
    }
    let i = p.get("quitar").and_then(Value::as_u64).ok_or_else(|| mal("sin gesto: dibujar, mover o quitar"))? as usize;
    cual(i)?;
    let mut todas = puestas.clone();
    todas.remove(i);
    poner(doc, &todas, false)
}
