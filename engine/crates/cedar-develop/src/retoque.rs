//! Quitar motas y pelusas (0.5, §12.6, DT085): lo que encuentra [`crate::polvo`] y lo que marca la persona se guarda como
//! retoques de Lightcraft (`DevelopSettings::spots`), que ya se revelan y se exportan. Lo que pone este módulo es dónde va
//! cada uno y de dónde copia: Lightcraft elige el origen en una reducción de 512 píxeles, donde una mota no llega a uno.

use cedar_engine::{Error, Result};
use lightcraft_develop::{Spot, SpotMode};
use lightcraft_geom::{Affine, Orientation, Point};
use lightcraft_pipeline::geometry::Frame;
use lightcraft_pipeline::{SourceInfo, frame_for, negative};
use lightcraft_raster::Rgb32f;

use crate::polvo::{self, Busqueda, Candidata, Pelicula, al_trazo};
use crate::{Develop, Material};

/// Lo que el retoque se ensancha más allá de la mota, en píxeles de la imagen en que se busca: su borde es borroso.
const MARGEN: f32 = 2.0;
/// El borde difuso de cada retoque, de 0 a 100 (`Spot::feather`): poco, para que la mota quede entera en lo que se cambia.
const DIFUSO: f64 = 30.0;
/// Lo que ha de parecer una mota lo que hay bajo un clic para tomar su trazo: menos que para proponerla, porque aquí ya la
/// ha señalado alguien.
const NOTA_CLIC: f32 = -6.0;
/// Lo que Lightcraft admite de radio, en lados mayores de la foto (`SPOT_SIZE`).
const TAMANO: (f64, f64) = (0.001, 0.25);

/// Una mota que se propone quitar: su trazo y su radio en las coordenadas de los retoques de Lightcraft (de 0 a 1 en la foto
/// orientada y sin recortar; el radio, en lados mayores).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Mota {
    pub puntos: Vec<[f64; 2]>,
    pub radio: f64,
    /// Los mismos en la vista, de 0 a 1 desde arriba a la izquierda del recorte; el radio, en anchos de la vista.
    pub vista: Vec<[f64; 2]>,
    pub radio_vista: f64,
    /// Cuánto sobresale, en densidad, y cuánto parece una mota.
    pub pico: f32,
    pub nota: f32,
}

fn marco_de(src: &Rgb32f, d: &Develop) -> Frame {
    frame_for(src, &SourceInfo::default(), &d.effective(), true)
}

/// El ancho y el alto de la vista recortada, en píxeles de un lado mayor de [`polvo::LADO`].
fn vista(marco: &Frame) -> (usize, usize) {
    marco.fit(polvo::LADO, polvo::LADO)
}

/// La película de `d`, para saber con qué comparar; en una foto digital no se busca polvo.
pub(crate) fn pelicula(d: &Develop) -> Result<Pelicula> {
    match d.interpretation.material {
        Material::NegativeColour => Ok(Pelicula::NegativoColor),
        Material::NegativeBw => Ok(Pelicula::BlancoYNegro),
        Material::PositiveColour => Ok(Pelicula::Diapositiva),
        Material::Digital => {
            Err(Error::InvalidEdit("el polvo se busca en un escaneo de película, y el material es digital".into()))
        }
    }
}

/// Lleva las candidatas de una búsqueda a la foto de un documento.
struct Colocador<'a> {
    marco: &'a Frame,
    orientacion: Orientation,
    ancho: f64,
    alto: f64,
    a_vista: Affine,
    vista: (usize, usize),
}

impl<'a> Colocador<'a> {
    fn new(b: &Busqueda, marco: &'a Frame, d: &Develop) -> Self {
        let vista = vista(marco);
        let (ancho, alto) = (b.ancho as f64, b.alto as f64);
        let a_vista = marco.norm_to_out(vista.0, vista.1);
        Colocador { marco, orientacion: d.develop.orientation, ancho, alto, a_vista, vista }
    }

    /// El trazo de la candidata `c`, entero y en la foto; `None` si no toca el recorte.
    fn mota(&self, b: &Busqueda, c: &Candidata, nota: f32) -> Option<Mota> {
        let en_foto = self.marco.for_mask(true);
        let puntos: Vec<[f64; 2]> = b
            .prolongada(c)
            .iter()
            .map(|&(x, y)| {
                // el centro del píxel, a la foto orientada y a donde la deja la perspectiva
                let (u, v) = ((x as f64 + 0.5) / self.ancho, (y as f64 + 0.5) / self.alto);
                let (u, v) = self.orientacion.map(u, v, 1.0, 1.0);
                let p = en_foto.mask_to_norm(Point::new(u, v));
                [p.x, p.y]
            })
            .collect();
        let radio = f64::from((c.radio + MARGEN) / (1.0 - 0.8 * DIFUSO as f32 / 100.0)) / self.ancho.max(self.alto);
        let m = self.en_vista(puntos, radio.clamp(TAMANO.0, TAMANO.1), c.rasgos.pico, nota);
        // también la que asoma: con su centro fuera, se ve la otra mitad
        let (rx, ry) = (m.radio_vista, m.radio_vista * self.vista.0 as f64 / self.vista.1 as f64);
        let dentro = |p: &[f64; 2]| p[0] > -rx && p[0] < 1.0 + rx && p[1] > -ry && p[1] < 1.0 + ry;
        m.vista.iter().any(dentro).then_some(m)
    }

    fn en_vista(&self, puntos: Vec<[f64; 2]>, radio: f64, pico: f32, nota: f32) -> Mota {
        let (w, h) = (self.vista.0 as f64, self.vista.1 as f64);
        let vista = puntos
            .iter()
            .map(|p| {
                let q = self.a_vista.apply(Point::new(p[0], p[1]));
                [q.x / w, q.y / h]
            })
            .collect();
        Mota { puntos, radio, vista, radio_vista: radio * self.marco.px_per_long(self.vista.0) / w, pico, nota }
    }
}

/// Las motas de la búsqueda `b` (la del escaneo de trabajo `src`, sin orientar) dentro del recorte de `d`, de la que más lo
/// parece a la que menos. No cambia nada: se enseñan para revisarlas. Lo que ya tiene un retoque encima no se vuelve a
/// proponer.
pub fn buscar(b: &Busqueda, src: &Rgb32f, d: &Develop, sensibilidad: f64) -> Result<Vec<Mota>> {
    let pelicula = pelicula(d)?;
    if !sensibilidad.is_finite() {
        return Err(Error::InvalidEdit(format!("sensibilidad {sensibilidad}: ha de ser un número de 0 a 100")));
    }
    let marco = marco_de(src, d);
    let umbral = polvo::umbral(sensibilidad);
    let col = Colocador::new(b, &marco, d);
    let mut motas: Vec<Mota> = b
        .candidatas
        .iter()
        .filter_map(|c| {
            let nota = c.rasgos.nota(pelicula);
            if nota < umbral {
                return None;
            }
            col.mota(b, c, nota).filter(|m| !d.develop.spots.iter().any(|s| tapa(s, m, &marco)))
        })
        .collect();
    motas.sort_by(|a, b| b.nota.total_cmp(&a.nota));
    // los trozos de una misma pelusa: vale el trazo que ya los cubre
    let mut salen: Vec<Mota> = Vec::with_capacity(motas.len());
    for m in motas {
        if !salen.iter().any(|s| cubre(s, &m, &marco)) {
            salen.push(m);
        }
    }
    Ok(salen)
}

/// Lo que se quita con un clic o un arrastre en la vista: `puntos`, de 0 a 1 desde arriba a la izquierda del recorte, y
/// `radio`, en anchos de la vista. Con un clic en una mota, su trazo entero (y con él su pelusa); si no hay ninguna debajo, o
/// en un arrastre, lo marcado.
pub fn marcado(b: Option<&Busqueda>, src: &Rgb32f, d: &Develop, puntos: &[[f64; 2]], radio: f64) -> Result<Mota> {
    if puntos.is_empty() || puntos.iter().flatten().any(|v| !v.is_finite()) || !(radio.is_finite() && radio > 0.0) {
        return Err(Error::InvalidEdit("un retoque sin puntos, o con un punto o un radio que no son números".into()));
    }
    let marco = marco_de(src, d);
    let vista = vista(&marco);
    let (w, h) = (vista.0 as f64, vista.1 as f64);
    if let (Some(b), Ok(pelicula), [p]) = (b, pelicula(d), puntos) {
        let col = Colocador::new(b, &marco, d);
        let clic = ((p[0] * w) as f32, (p[1] * h) as f32);
        let alcance = (radio * w) as f32;
        // la más cercana al clic; de lejos no se prolonga
        let cerca = b
            .candidatas
            .iter()
            .filter(|c| c.rasgos.nota(pelicula) > NOTA_CLIC)
            .filter_map(|c| col.mota(b, c, c.rasgos.nota(pelicula)))
            .map(|m| {
                let t: Vec<(f32, f32)> = m.vista.iter().map(|q| ((q[0] * w) as f32, (q[1] * h) as f32)).collect();
                (al_trazo(clic, &t), m)
            })
            .filter(|(l, m)| *l <= alcance.max((m.radio_vista * w) as f32))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, m)) = cerca {
            return Ok(m);
        }
    }
    let a_foto = marco.out_to_norm(vista.0, vista.1);
    let puntos = puntos
        .iter()
        .map(|p| {
            let q = a_foto.apply(Point::new(p[0].clamp(0.0, 1.0) * w, p[1].clamp(0.0, 1.0) * h));
            [q.x, q.y]
        })
        .collect();
    let radio = (radio * w / marco.px_per_long(vista.0)).clamp(TAMANO.0, TAMANO.1);
    Ok(Mota { puntos, radio, vista: Vec::new(), radio_vista: 0.0, pico: 0.0, nota: 0.0 })
}

/// Los retoques de `d` donde se ven: su trazo y su radio en la vista, en su orden.
pub fn en_vista(ancho: usize, alto: usize, d: &Develop) -> Vec<Mota> {
    let marco = Frame::new(ancho.max(1), alto.max(1), &d.effective(), true);
    let col = Colocador {
        orientacion: d.develop.orientation,
        ancho: ancho as f64,
        alto: alto as f64,
        vista: vista(&marco),
        a_vista: {
            let v = vista(&marco);
            marco.norm_to_out(v.0, v.1)
        },
        marco: &marco,
    };
    d.develop
        .spots
        .iter()
        .map(|s| col.en_vista(s.points.iter().map(|p| [p.x, p.y]).collect(), s.size, 0.0, 0.0))
        .collect()
}

/// `d` sin el retoque `i`, o sin ninguno.
pub fn sin(d: &Develop, i: Option<usize>) -> Result<Develop> {
    let mut out = d.clone();
    match i {
        None => out.develop.spots.clear(),
        Some(i) if i < out.develop.spots.len() => {
            out.develop.spots.remove(i);
        }
        Some(i) => return Err(Error::InvalidEdit(format!("no hay un retoque {i}: hay {}", out.develop.spots.len()))),
    }
    Ok(out)
}

/// Si el trazo de `s` pasa por encima de todo el de `m`.
fn cubre(s: &Mota, m: &Mota, marco: &Frame) -> bool {
    let a_largo = |ps: &[[f64; 2]]| -> Vec<(f32, f32)> {
        ps.iter()
            .map(|p| {
                let q = marco.norm_to_long(Point::new(p[0], p[1]));
                (q.x as f32, q.y as f32)
            })
            .collect()
    };
    let t = a_largo(&s.puntos);
    a_largo(&m.puntos).iter().all(|p| f64::from(al_trazo(*p, &t)) < s.radio)
}

/// Si el retoque `s` ya cubre el centro de `m`.
fn tapa(s: &Spot, m: &Mota, marco: &Frame) -> bool {
    let c = m.puntos[m.puntos.len() / 2];
    let c = marco.norm_to_long(Point::new(c[0], c[1]));
    let ps: Vec<(f32, f32)> = s
        .points
        .iter()
        .map(|p| {
            let q = marco.norm_to_long(*p);
            (q.x as f32, q.y as f32)
        })
        .collect();
    f64::from(al_trazo((c.x as f32, c.y as f32), &ps)) < s.size
}

/// `d` con un retoque por cada mota (de ellas, sólo sus puntos y su radio), y cada uno con su origen.
pub fn quitar(src: &Rgb32f, d: &Develop, motas: &[Mota]) -> Result<Develop> {
    if motas.is_empty() {
        return Ok(d.clone());
    }
    for m in motas {
        if m.puntos.is_empty()
            || m.puntos.iter().flatten().any(|v| !v.is_finite())
            || !(m.radio.is_finite() && m.radio > 0.0)
        {
            return Err(Error::InvalidEdit(
                "un retoque sin puntos, o con un punto o un radio que no son números".into(),
            ));
        }
    }
    let marco = marco_de(src, d);
    let (w, h) = vista(&marco);
    let mut foto = marco.sample(src, w, h);
    // el retoque se hace en el positivo, así que su origen se elige ahí
    negative::apply_in(&mut foto, &d.effective(), Some(&marco));
    let (a_vista, a_foto) = (marco.norm_to_out(w, h), marco.out_to_norm(w, h));
    let ppl = marco.px_per_long(w);
    let en_vista = |ps: &mut dyn Iterator<Item = Point>| -> Vec<(f32, f32)> {
        ps.map(|p| {
            let q = a_vista.apply(p);
            (q.x as f32, q.y as f32)
        })
        .collect()
    };
    let mut ocupado: Vec<(Vec<(f32, f32)>, f32)> =
        d.develop.spots.iter().map(|s| (en_vista(&mut s.points.iter().copied()), (s.size * ppl) as f32)).collect();
    let nuevos = ocupado.len();
    ocupado.extend(motas.iter().map(|m| {
        let r = (m.radio.clamp(TAMANO.0, TAMANO.1) * ppl).max(1.0) as f32;
        (en_vista(&mut m.puntos.iter().map(|p| Point::new(p[0], p[1]))), r)
    }));
    let mut out = d.clone();
    for (i, m) in motas.iter().enumerate() {
        let (t, radio) = &ocupado[nuevos + i];
        let origen = elegir_origen(&foto, t, *radio, &ocupado).map(|(dx, dy)| {
            let (a, b) = (a_foto.apply(Point::new(0.0, 0.0)), a_foto.apply(Point::new(dx as f64, dy as f64)));
            Point::new(b.x - a.x, b.y - a.y)
        });
        out.develop.spots.push(Spot {
            // sin un sitio limpio de donde copiar, se rellena con lo de alrededor
            mode: if origen.is_some() { SpotMode::Remove } else { SpotMode::Fill },
            points: m.puntos.iter().map(|p| Point::new(p[0], p[1])).collect(),
            size: m.radio.clamp(TAMANO.0, TAMANO.1),
            feather: DIFUSO,
            opacity: 100.0,
            source_offset: origen,
        });
    }
    out.validate()?;
    Ok(out)
}

/// De dónde copiar para tapar el trazo `t` de radio `r`: el desplazamiento cuyo contorno más se parece al de la mota y cuyo
/// interior es tan liso como él, sin caer en otra mota ni en la misma. `None` si no hay ninguno dentro de la foto.
fn elegir_origen(foto: &Rgb32f, t: &[(f32, f32)], r: f32, ocupado: &[(Vec<(f32, f32)>, f32)]) -> Option<(f32, f32)> {
    let (w, h) = (foto.width as f32, foto.height as f32);
    let ancho = r + (0.5 * r).max(2.0);
    let (x0, x1) = t.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
    let (y0, y1) = t.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let (mut contorno, mut interior) = (Vec::new(), Vec::new());
    // Lo que hay de cada píxel al trazo, mirando cada tramo sólo donde alcanza: en una raya larga, casi toda la zona está lejos de
    // casi todos, y con todos contra todos un garabato fino tardaba medio minuto (T090).
    let (ox, oy) = ((x0 - ancho).floor() as i32, (y0 - ancho).floor() as i32);
    let (nx, ny) = ((x1 + ancho).ceil() as i32 - ox + 1, (y1 + ancho).ceil() as i32 - oy + 1);
    let mut lejos = vec![f32::INFINITY; nx as usize * ny as usize];
    for tramo in tramos(t) {
        let (a, b) = (tramo[0], tramo[tramo.len() - 1]);
        let entre = |a: f32, b: f32, o: i32, n: i32| {
            let desde = (a.min(b) - ancho).floor() as i32 - o;
            desde.max(0)..((a.max(b) + ancho).ceil() as i32 - o + 1).min(n)
        };
        for y in entre(a.1, b.1, oy, ny) {
            for x in entre(a.0, b.0, ox, nx) {
                let l = &mut lejos[(y * nx + x) as usize];
                *l = l.min(al_trazo(((x + ox) as f32 + 0.5, (y + oy) as f32 + 0.5), tramo));
            }
        }
    }
    for y in oy..oy + ny {
        for x in ox..ox + nx {
            let q = (x as f32 + 0.5, y as f32 + 0.5);
            let l = lejos[((y - oy) * nx + x - ox) as usize];
            if l <= r {
                interior.push((x, y));
            } else if l <= ancho && q.0 >= 0.0 && q.1 >= 0.0 && q.0 < w && q.1 < h {
                contorno.push((x, y));
            }
        }
    }
    if contorno.is_empty() || interior.is_empty() {
        return None;
    }
    // la cuenta, en una escala parecida a la que se ve
    let en = |x: i32, y: i32| foto.get_clamped(x as isize, y as isize).map(|v| v.max(0.0).sqrt());
    let cerca: Vec<&(Vec<(f32, f32)>, f32)> = ocupado
        .iter()
        .filter(|(p, rr)| {
            let l = 6.0 * r + rr;
            p.iter().any(|p| p.0 > x0 - l && p.0 < x1 + l && p.1 > y0 - l && p.1 < y1 + l)
        })
        .collect();
    let ocupa: Vec<Ocupado> = cerca.iter().map(|(q, rr)| Ocupado::nuevo(q, r + rr)).collect();
    let borde: Vec<[f32; 3]> = contorno.iter().map(|&(x, y)| en(x, y)).collect();
    let mut mejor: Option<(f32, (f32, f32))> = None;
    for anillo in [2.2f32, 3.0, 4.0, 5.5] {
        for k in 0..16 {
            let a = k as f32 / 16.0 * std::f32::consts::TAU;
            let (dx, dy) = ((a.cos() * r * anillo).round(), (a.sin() * r * anillo).round());
            if x0 + dx < ancho || y0 + dy < ancho || x1 + dx + ancho >= w || y1 + dy + ancho >= h {
                continue;
            }
            let (ix, iy) = (dx as i32, dy as i32);
            let sucio = t.iter().any(|p| ocupa.iter().any(|o| o.toca((p.0 + dx, p.1 + dy))));
            if sucio {
                continue;
            }
            let mut suma = 0.0;
            let mut media = [0.0f32; 3];
            for (&(x, y), b) in contorno.iter().zip(&borde) {
                let v = en(x + ix, y + iy);
                (0..3).for_each(|c| {
                    suma += (v[c] - b[c]).powi(2);
                    media[c] += v[c];
                });
            }
            let n = contorno.len() as f32;
            let parecido = suma / n;
            let dentro = interior
                .iter()
                .map(|&(x, y)| {
                    let v = en(x + ix, y + iy);
                    (0..3).map(|c| (v[c] - media[c] / n).powi(2)).sum::<f32>()
                })
                .sum::<f32>()
                / interior.len() as f32;
            let coste = parecido + 0.5 * dentro;
            if mejor.is_none_or(|(m, _)| coste < m) {
                mejor = Some((coste, (dx, dy)));
            }
        }
    }
    mejor.map(|(_, o)| o)
}

/// Los tramos de un trazo, de dos en dos puntos; el de un clic es el punto solo.
fn tramos(t: &[(f32, f32)]) -> impl Iterator<Item = &[(f32, f32)]> {
    t.windows(2.min(t.len()))
}

/// Un trazo repartido en casillas, para saber si un punto cae a menos de `alcance` sin mirar todos sus tramos.
struct Ocupado<'a> {
    trazo: &'a [(f32, f32)],
    alcance: f32,
    esquina: (f32, f32),
    ancho: usize,
    lado: f32,
    casillas: Vec<Vec<u32>>,
}

impl<'a> Ocupado<'a> {
    fn nuevo(trazo: &'a [(f32, f32)], alcance: f32) -> Self {
        let (mut a, mut b) = (trazo[0], trazo[0]);
        for p in trazo {
            a = (a.0.min(p.0), a.1.min(p.1));
            b = (b.0.max(p.0), b.1.max(p.1));
        }
        let esquina = (a.0 - alcance, a.1 - alcance);
        let (w, h) = (b.0 - a.0 + 2.0 * alcance, b.1 - a.1 + 2.0 * alcance);
        // con 64 por lado, un trazo por toda la foto cabe de sobra
        let lado = alcance.max(w.max(h) / 64.0).max(1.0);
        let (ancho, alto) = ((w / lado) as usize + 1, (h / lado) as usize + 1);
        let mut casillas = vec![Vec::new(); ancho * alto];
        for (i, s) in tramos(trazo).enumerate() {
            let (p, q) = (s[0], s[s.len() - 1]);
            let entre = |p: f32, q: f32, o: f32, n: usize| {
                let k = |v: f32| ((v - o) / lado).max(0.0) as usize;
                k(p.min(q) - alcance)..=k(p.max(q) + alcance).min(n - 1)
            };
            for y in entre(p.1, q.1, esquina.1, alto) {
                for x in entre(p.0, q.0, esquina.0, ancho) {
                    casillas[y * ancho + x].push(i as u32);
                }
            }
        }
        Ocupado { trazo, alcance, esquina, ancho, lado, casillas }
    }

    fn toca(&self, p: (f32, f32)) -> bool {
        let (x, y) = ((p.0 - self.esquina.0) / self.lado, (p.1 - self.esquina.1) / self.lado);
        if x < 0.0 || y < 0.0 || x as usize >= self.ancho {
            return false;
        }
        let n = 2.min(self.trazo.len());
        self.casillas
            .get(y as usize * self.ancho + x as usize)
            .is_some_and(|c| c.iter().any(|&i| al_trazo(p, &self.trazo[i as usize..i as usize + n]) < self.alcance))
    }
}

#[cfg(test)]
mod pruebas {
    use proptest::prelude::*;

    use super::{Rgb32f, al_trazo, elegir_origen as rapida};

    /// La de antes de T090, todos los píxeles contra todos los tramos: lenta y a la vista correcta.
    fn elegir_origen(
        foto: &Rgb32f,
        t: &[(f32, f32)],
        r: f32,
        ocupado: &[(Vec<(f32, f32)>, f32)],
    ) -> Option<(f32, f32)> {
        let (w, h) = (foto.width as f32, foto.height as f32);
        let ancho = r + (0.5 * r).max(2.0);
        let (x0, x1) = t.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
        let (y0, y1) = t.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
        let (mut contorno, mut interior) = (Vec::new(), Vec::new());
        for y in (y0 - ancho).floor() as i32..=(y1 + ancho).ceil() as i32 {
            for x in (x0 - ancho).floor() as i32..=(x1 + ancho).ceil() as i32 {
                let q = (x as f32 + 0.5, y as f32 + 0.5);
                let l = al_trazo(q, t);
                if l <= r {
                    interior.push((x, y));
                } else if l <= ancho && q.0 >= 0.0 && q.1 >= 0.0 && q.0 < w && q.1 < h {
                    contorno.push((x, y));
                }
            }
        }
        if contorno.is_empty() || interior.is_empty() {
            return None;
        }
        // la cuenta, en una escala parecida a la que se ve
        let en = |x: i32, y: i32| foto.get_clamped(x as isize, y as isize).map(|v| v.max(0.0).sqrt());
        let cerca: Vec<&(Vec<(f32, f32)>, f32)> = ocupado
            .iter()
            .filter(|(p, rr)| {
                let l = 6.0 * r + rr;
                p.iter().any(|p| p.0 > x0 - l && p.0 < x1 + l && p.1 > y0 - l && p.1 < y1 + l)
            })
            .collect();
        let borde: Vec<[f32; 3]> = contorno.iter().map(|&(x, y)| en(x, y)).collect();
        let mut mejor: Option<(f32, (f32, f32))> = None;
        for anillo in [2.2f32, 3.0, 4.0, 5.5] {
            for k in 0..16 {
                let a = k as f32 / 16.0 * std::f32::consts::TAU;
                let (dx, dy) = ((a.cos() * r * anillo).round(), (a.sin() * r * anillo).round());
                if x0 + dx < ancho || y0 + dy < ancho || x1 + dx + ancho >= w || y1 + dy + ancho >= h {
                    continue;
                }
                let (ix, iy) = (dx as i32, dy as i32);
                let sucio = t.iter().any(|p| cerca.iter().any(|(q, rr)| al_trazo((p.0 + dx, p.1 + dy), q) < r + rr));
                if sucio {
                    continue;
                }
                let mut suma = 0.0;
                let mut media = [0.0f32; 3];
                for (&(x, y), b) in contorno.iter().zip(&borde) {
                    let v = en(x + ix, y + iy);
                    (0..3).for_each(|c| {
                        suma += (v[c] - b[c]).powi(2);
                        media[c] += v[c];
                    });
                }
                let n = contorno.len() as f32;
                let parecido = suma / n;
                let dentro = interior
                    .iter()
                    .map(|&(x, y)| {
                        let v = en(x + ix, y + iy);
                        (0..3).map(|c| (v[c] - media[c] / n).powi(2)).sum::<f32>()
                    })
                    .sum::<f32>()
                    / interior.len() as f32;
                let coste = parecido + 0.5 * dentro;
                if mejor.is_none_or(|(m, _)| coste < m) {
                    mejor = Some((coste, (dx, dy)));
                }
            }
        }
        mejor.map(|(_, o)| o)
    }

    fn foto(w: usize, h: usize) -> Rgb32f {
        let mut f = Rgb32f::new(w, h);
        for (i, p) in f.data.iter_mut().enumerate() {
            let k = (i as u32).wrapping_mul(2_654_435_761) >> 24;
            *p = [k as f32 / 255.0, (i % w) as f32 / w as f32, (i / w) as f32 / h as f32];
        }
        f
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(400))]

        /// Mirar sólo lo que hay cerca de cada tramo elige el mismo sitio que mirarlo todo.
        #[test]
        fn el_origen_es_el_de_mirarlo_todo(
            trazos in prop::collection::vec(
                (prop::collection::vec((-20.0f32..200.0, -20.0f32..140.0), 1..9), 0.5f32..22.0), 1..5),
        ) {
            let f = foto(180, 120);
            for (t, r) in &trazos {
                prop_assert_eq!(rapida(&f, t, *r, &trazos), elegir_origen(&f, t, *r, &trazos));
            }
        }
    }

    /// Un garabato fino por toda la foto tardaba 33 s, con la ventana parada (T090).
    #[test]
    fn un_garabato_no_se_eterniza() {
        let f = foto(2520, 1680);
        let t: Vec<(f32, f32)> = (0..4800)
            .map(|i| (i as f32 * 3.15 % 5040.0, i as f32 * 0.35))
            .map(|(x, y)| (if x > 2520.0 { 5040.0 - x } else { x }, y))
            .collect();
        let antes = std::time::Instant::now();
        rapida(&f, &t, 12.6, &[(t.clone(), 12.6)]);
        assert!(antes.elapsed().as_secs() < 5, "{:?}", antes.elapsed());
    }
}
