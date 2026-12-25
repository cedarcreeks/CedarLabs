//! Dónde está el fotograma de 35 mm en el escaneo de un negativo con margen (T097): entre la película sin exponer, el portanegativos y
//! el trozo de la foto de al lado. En un filo casi toda la línea se oscurece a la vez, aunque la película de fuera no sea uniforme (velo,
//! sombra del portanegativos): se busca ese salto, y se comprueba con lo que mide un fotograma. Si no cuadra, se dice y no se toca nada. El buscador de Lightcraft (`crop.toFilmFrame`) lee la película entera, y un portanegativos que tapa sus lados largos,
//! como el del V100, no se la enseña.

use lightcraft_geom::{Affine, CropGeometry, Point, Rect};
use lightcraft_raster::Rgb32f;
use lightcraft_raster::resample::{Filter, fit};
use rayon::prelude::*;

use crate::tecnico::{base_bn, base_de_lineas, densidad, puntos};

/// El lado mayor de la imagen en que se busca: 0,03 mm por punto en un fotograma.
const LADO: usize = 1250;
/// Y lo menos que ha de medir su lado menor: con menos no hay líneas que mirar.
const MINIMO: usize = 100;
/// Lo que mide un fotograma de 35 mm en la película: la ventanilla de la cámara, algo mayor que 36 × 24.
const LARGO: f64 = 36.4;
const ANCHO: f64 = 24.3;
/// Lo que puede apartarse el largo, y lo más ancho que puede ser: con un lado sin borde a la vista sale más ancho.
const LARGO_VALE: f64 = 0.015;
/// Lo que puede faltarle además si uno de sus filos es flojo: ahí la foto empieza antes de lo que se ve.
const FLOJO_VALE: f64 = 0.03;
const ANCHO_VALE: f64 = 1.03;
/// Lo menos que ha de quedar de un fotograma que tapa el portanegativos.
const TAPADO: f64 = 0.85;
/// Hasta dónde se busca un filo, en partes del lado.
const HONDO: f64 = 0.16;
/// Cuánto se oscurece un punto a los dos lados de un filo, en densidad, a cuántas líneas se mira, y qué parte de la línea ha de hacerlo.
const SALTO: f32 = 0.03;
const PASO: usize = 2;
/// Hasta cuánto cuenta un punto: que unas luces no hagan un filo.
const TOPE: f32 = 0.3;
const CASI_TODA: f32 = 0.6;
/// La película sin exponer: lo que puede apartarse de la base, y lo que varía la mitad más clara de una línea (la otra puede llevar velo): junto a un
/// salto, que ya dice mucho, y sin él.
const BASE: f32 = 0.2;
const LISA: f32 = 0.12;
const MUY_LISA: f32 = 0.06;
/// La película velada (le entró luz) sólo se reconoce si el salto es fuerte y una parte de la línea sigue siendo base.
const FUERTE: f32 = 0.15;
const VELO: f32 = 0.1;
/// En un filo sin salto (la noche deja la película casi sin exponer), la parte de la línea que ya tiene dibujo, y lo que se aparta.
const DIBUJO: f32 = 0.06;
const APARTA: f32 = 0.05;
/// El portanegativos: no deja pasar luz en toda la línea.
const TAPA: f32 = 2.3;
/// Lo que sigue oscureciendo la sombra del portanegativos, en densidad, y hasta dónde puede llegar, en mm: si se le ve a él o sólo a ella.
const SOMBRA: f32 = 0.03;
const SOMBRA_SUYA: f64 = 1.2;
const SOMBRA_SOLA: f64 = 0.5;
/// La línea en que acaba: qué parte se aclara, y cuánto en tres líneas.
const ENTERA: f32 = 0.9;
const GOLPE: f32 = 0.3;
/// Un filo flojo a menos de esto de un salto, en líneas, es el mismo filo.
const PEGADO: f64 = 6.0;
/// Lo más torcido que se busca, en grados, y lo menos que se endereza: girar una foto la ablanda un poco.
const TORCIDO: f64 = 2.0;
const RECTO: f64 = 0.2;
/// Lo que se quita además por cada lado, en mm: el filo no es limpio.
const MARGEN: f64 = 0.1;
/// Los puntos por pulgada que pueden ser los de un escaneo de película: 300 es un tamaño de impresión.
const PPI: std::ops::RangeInclusive<f64> = 600.0..=25600.0;

/// El recorte que deja sólo el fotograma: sus lados de 0 a 1 en el escaneo ya enderezado, y lo que se gira, en grados (el convenio del
/// recorte de Lightcraft).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Fotograma {
    pub caja: [f64; 4],
    pub angulo: f64,
}

impl Fotograma {
    /// El recorte de Lightcraft que lo deja solo, en un escaneo de `w` × `h`: el ángulo, en centésimas, como los suyos.
    pub(crate) fn recorte(&self, w: usize, h: usize) -> CropGeometry {
        let [x0, y0, x1, y1] = self.caja;
        let angle = (self.angulo * 100.0).round() / 100.0;
        let (w, h) = (w as f64, h as f64);
        let mut g = CropGeometry { rect: Rect::new(x0, y0, x1, y1), angle };
        // Una esquina que se sale del escaneo se recorta por su lado. `constrained` de Lightcraft mueve antes el recorte entero hacia
        // el centro, y volvería a meter el borde que se acaba de quitar.
        let vuelta = Affine::rotate_about(-angle.to_radians(), Point::new(w / 2.0, h / 2.0));
        for _ in 0..8 {
            if g.is_within_image(w, h) {
                break;
            }
            let e = g.rect_px(w, h).corners().map(|p| vuelta.apply(p));
            let sale = |f: &dyn Fn(Point) -> f64| {
                (e.iter().map(|p| f(*p)).fold(0.0, f64::max) + 0.01) / angle.to_radians().cos()
            };
            let r = &mut g.rect;
            r.x0 += sale(&|p| -p.x) / w;
            r.y0 += sale(&|p| -p.y) / h;
            r.x1 -= sale(&|p| p.x - w) / w;
            r.y1 -= sale(&|p| p.y - h) / h;
        }
        g.constrained(w, h)
    }
}

/// Por qué no se recorta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Motivo {
    /// No se ve película sin exponer.
    SinBase,
    /// No hay borde que quitar.
    SinBorde,
    /// Hay borde, y lo que queda dentro no mide lo que un fotograma de 35 mm.
    NoCuadra,
}

/// Cómo se ve un filo.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Clase {
    /// La línea entera se oscurece: con cuánta fuerza.
    Salto(f32),
    /// Lo mismo, con película velada fuera.
    Velado(f32),
    /// Empieza a haber dibujo en una parte de la línea.
    Flojo,
    /// Ahí acaba el portanegativos, o el escaneo.
    Tapado,
}

impl Clase {
    fn salta(self) -> bool {
        matches!(self, Clase::Salto(_) | Clase::Velado(_))
    }
}

/// Un filo: a cuántas líneas del borde del escaneo empieza la foto.
#[derive(Clone, Copy, Debug)]
struct Filo {
    en: f64,
    clase: Clase,
}

/// La densidad del escaneo sobre la base de su película, en el verde y sin el grano.
struct Mapa {
    w: usize,
    h: usize,
    d: Vec<f32>,
    /// Lo que tapa el portanegativos por cada lado (arriba, abajo, izquierda, derecha): ahí no se mira.
    tapa: [usize; 4],
}

/// Las líneas paralelas a un lado, de fuera adentro: `lineas` de `n` puntos. Fuera del escaneo, NaN.
struct Franja {
    n: usize,
    v: Vec<f32>,
}

/// Lo que hay en una línea: el 10 y el 50 % de sus puntos quedan por debajo.
#[derive(Clone, Copy)]
struct Linea {
    q10: f32,
    q50: f32,
}

impl Linea {
    fn lisa(&self, varia: f32) -> bool {
        self.q50.abs() <= BASE && self.q50 - self.q10 <= varia
    }
}

impl Mapa {
    fn de(px: &[[f64; 3]], w: usize, h: usize, base: f64) -> Mapa {
        let d: Vec<f32> = px.par_iter().map(|p| densidad(p[1], base) as f32).collect();
        let en = |x: usize, y: usize| {
            let (a, b) = (x.saturating_sub(1)..(x + 2).min(w), y.saturating_sub(1)..(y + 2).min(h));
            let n = (a.len() * b.len()) as f32;
            b.flat_map(|y| a.clone().map(move |x| y * w + x)).map(|i| d[i]).sum::<f32>() / n
        };
        let suave = (0..w * h).into_par_iter().map(|i| en(i % w, i / w)).collect();
        Mapa { w, h, d: suave, tapa: [0; 4] }
    }

    fn largo(&self, lado: usize) -> usize {
        if lado < 2 { self.h } else { self.w }
    }

    /// Lo que tapa el portanegativos por el lado `lado`, en líneas de la película torcida `t`, donde más tapa: puede estar torcido con
    /// ella (puesto de través en el cristal) o derecho (la película, mal metida en él). `foto` es lo que mide el fotograma por ahí.
    fn tapado(&self, lado: usize, t: f64, mm: f64, foto: f64) -> f64 {
        let (con, fuerza) = self.franja(lado, t).tapa(mm);
        let (recto, suya) = if t == 0.0 { (con, fuerza) } else { self.franja(lado, 0.0).tapa(mm) };
        if suya > fuerza { recto as f64 + t.abs() * foto / 2.0 } else { con as f64 }
    }

    /// Las líneas del lado `lado` (arriba, abajo, izquierda, derecha) en la película torcida con pendiente `t`, sin sus puntas ni lo
    /// que tapa el portanegativos por los otros dos.
    fn franja(&self, lado: usize, t: f64) -> Franja {
        let (largo, m) = (self.largo(lado), if lado < 2 { self.w } else { self.h });
        let (antes, luego) = if lado < 2 { (self.tapa[2], self.tapa[3]) } else { (self.tapa[0], self.tapa[1]) };
        let ve = m - antes - luego;
        let (a, b) = (antes + ve / 10, m - luego - ve / 10);
        let hondo = (largo as f64 * HONDO) as usize;
        let sube: Vec<isize> = (a..b)
            .step_by(2)
            .map(|j| ((j as f64 + 0.5 - m as f64 / 2.0) * if lado < 2 { t } else { -t }).round() as isize)
            .collect();
        let en = |i: usize, c: usize| {
            let k = if lado.is_multiple_of(2) { i } else { largo - 1 - i } as isize + sube[c];
            let j = a + 2 * c;
            match usize::try_from(k) {
                Ok(k) if k < largo => self.d[if lado < 2 { k * self.w + j } else { j * self.w + k }],
                _ => f32::NAN,
            }
        };
        let n = sube.len();
        Franja { n, v: (0..hondo).flat_map(|i| (0..n).map(move |c| (i, c))).map(|(i, c)| en(i, c)).collect() }
    }
}

impl Franja {
    fn lineas(&self) -> usize {
        self.v.len() / self.n
    }

    fn linea(&self, i: usize) -> &[f32] {
        &self.v[i * self.n..(i + 1) * self.n]
    }

    /// Lo que hay en cada línea; nada, si casi entera cae fuera del escaneo.
    fn mira(&self) -> Vec<Option<Linea>> {
        (0..self.lineas())
            .map(|i| {
                let mut s: Vec<f32> = self.linea(i).iter().copied().filter(|v| v.is_finite()).collect();
                if s.len() < self.n / 3 {
                    return None;
                }
                s.sort_unstable_by(f32::total_cmp);
                let q = |f: f32| s[((s.len() - 1) as f32 * f) as usize];
                Some(Linea { q10: q(0.1), q50: q(0.5) })
            })
            .collect()
    }

    /// Qué parte de la línea `i` se oscurece de `paso` líneas antes a `paso` después, y cuánto de media; cada punto cuenta hasta `tope`.
    fn salto(&self, i: usize, paso: usize, tope: f32) -> (f32, f32) {
        let (mut n, mut si, mut suma) = (0u32, 0u32, 0.0f32);
        for (a, b) in self.linea(i - paso).iter().zip(self.linea(i + paso)) {
            let s = b - a;
            if s.is_finite() {
                n += 1;
                si += u32::from(s > SALTO);
                suma += s.clamp(-tope, tope);
            }
        }
        if (n as usize) < self.n / 3 { (0.0, 0.0) } else { (si as f32 / n as f32, suma / n as f32) }
    }

    /// Los filos que se ven, de fuera adentro.
    fn filos(&self) -> Vec<Filo> {
        let (l, n) = (self.mira(), self.lineas());
        let lisa = |i: usize| l[i].is_some_and(|v| v.lisa(LISA));
        let muy_lisa = |i: usize| l[i].is_some_and(|v| v.lisa(MUY_LISA));
        let s: Vec<(f32, f32)> =
            (0..n).map(|i| if i < PASO || i + PASO >= n { (0.0, 0.0) } else { self.salto(i, PASO, TOPE) }).collect();
        let mut v = vec![];
        for i in PASO..n - PASO {
            let cerca = i.saturating_sub(2 * PASO)..(i + 2 * PASO + 1).min(n);
            let tope = cerca.clone().filter(|&k| k >= PASO && lisa(k - PASO)).map(|k| s[k].1).fold(0.0, f32::max);
            if lisa(i - PASO) && s[i].0 >= CASI_TODA && s[i].1 >= tope {
                v.push(Filo { en: i as f64, clase: Clase::Salto(s[i].1) });
            }
            let velada =
                l[i - PASO].is_some_and(|v| v.q10 <= VELO) && !cerca.clone().any(|k| k >= PASO && lisa(k - PASO));
            let mayor = cerca.map(|k| s[k].1).fold(0.0, f32::max);
            if velada && s[i].0 >= CASI_TODA && s[i].1 >= FUERTE.max(mayor) {
                v.push(Filo { en: i as f64, clase: Clase::Velado(s[i].1) });
            }
        }
        // Sin salto: tras una banda de película lisa, donde empieza a haber dibujo y lo sigue habiendo.
        let parte = |i: usize| {
            let q = l[i].map_or(0.0, |v| v.q50);
            self.linea(i).iter().filter(|v| (**v - q).abs() > APARTA).count() as f32 / self.n as f32
        };
        let sigue = |i: usize| (i..(i + 8).min(n)).map(parte).sum::<f32>() / (n - i).min(8) as f32 >= DIBUJO;
        if let Some(a) = (0..n - 4).find(|&i| (i..i + 4).all(|k| muy_lisa(k) && parte(k) < DIBUJO))
            && let Some(b) = (a + 4..n).find(|&i| parte(i) >= DIBUJO && sigue(i))
            && !v.iter().any(|f| (f.en - b as f64).abs() <= PEGADO)
        {
            v.push(Filo { en: b as f64, clase: Clase::Flojo });
        }
        v
    }

    /// Cuántas líneas tapa el portanegativos, con su sombra, y cuánto se aclara de golpe la línea en que
    /// acaba: con su inclinación, más.
    fn tapa(&self, mm: f64) -> (usize, f32) {
        let (l, n) = (self.mira(), self.lineas());
        let negra = |i: usize| l[i].is_none_or(|v| v.q10 >= TAPA);
        let suyo = (0..n).take_while(|&i| negra(i)).count().min(n - 5);
        let largo = if suyo > 0 { SOMBRA_SUYA } else { SOMBRA_SOLA };
        let hasta = (suyo + (largo * mm) as usize).min(n - 5);
        // Aclara casi toda la línea a la vez; el dibujo de la foto, no. Lo que cae fuera del escaneo no cuenta.
        let aclara = |i: usize| {
            let v = self.linea(i).iter().zip(self.linea(i + 3)).map(|(a, b)| a - b).filter(|v| v.is_finite());
            let (mut n, mut si, mut suma) = (0u32, 0u32, 0.0f32);
            for s in v {
                n += 1;
                si += u32::from(s > SOMBRA);
                suma += s;
            }
            if n == 0 { (1.0, 0.0) } else { (si as f32 / n as f32, suma / n as f32) }
        };
        // La sombra cae primero despacio: con el portanegativos a la vista, o si luego la línea entera se aclara de golpe, cuenta desde
        // donde cae más deprisa.
        let caida = |i: &usize| aclara(*i).1;
        let mayor = (suyo..hasta).max_by(|a, b| caida(a).total_cmp(&caida(b))).unwrap_or(suyo);
        let golpe = aclara(mayor).0 >= ENTERA && caida(&mayor) >= GOLPE;
        let desde = if suyo > 0 || golpe { mayor } else { 0 };
        let fin = (desde..hasta).find(|&i| aclara(i).0 < CASI_TODA).unwrap_or(hasta);
        (fin, if fin > 0 { caida(&mayor).max(0.0) } else { 0.0 })
    }
}

/// El fotograma que hay en el escaneo de un negativo, color o en blanco y negro (`bn`), con sus puntos por pulgada si se saben y el color
/// de su película sin exponer si ya se eligió.
pub fn halla(img: &Rgb32f, ppi: Option<f64>, bn: bool, base: Option<[f64; 3]>) -> Result<Fotograma, Motivo> {
    let r = fit(img, LADO, LADO, Filter::Box);
    let (w, h) = (r.width, r.height);
    if w.min(h) < MINIMO {
        return Err(Motivo::NoCuadra);
    }
    let px = puntos(&r);
    let del_borde = || if bn { base_bn(&px, w, h) } else { base_de_lineas(&px, w, h) };
    let base = base.or_else(del_borde).ok_or(Motivo::SinBase)?;
    let mut mapa = Mapa::de(&px, w, h, base[1]);
    // Sin los puntos por pulgada, un fotograma ocupa casi todo el lado largo.
    let mm = ppi
        .filter(|v| PPI.contains(v))
        .map_or(w.max(h) as f64 / 40.0, |v| v / 25.4 * w.max(h) as f64 / img.width.max(img.height) as f64);
    mapa.tapa = [0, 1, 2, 3].map(|l| mapa.franja(l, 0.0).tapa(mm).0);
    let t = torcida(&mapa);
    let largos = if h >= w { [0, 1, 2, 3] } else { [2, 3, 0, 1] };
    let filos = |l: usize| {
        let foto = if l == largos[0] || l == largos[1] { ANCHO } else { LARGO };
        let mut v = mapa.franja(l, t).filos();
        // Lo que parezca un filo debajo del portanegativos o de su sombra no lo es.
        let tapado = mapa.tapado(l, t, mm, foto * mm);
        v.retain(|f| f.en >= tapado);
        // Y donde se ve un filo, la foto no sigue por debajo del portanegativos: contarlo se comía un cielo de noche.
        if !v.iter().any(|f| f.clase.salta()) {
            v.push(Filo { en: tapado, clase: Clase::Tapado });
        }
        v
    };
    let f: Vec<Vec<Filo>> = (0..4).into_par_iter().map(filos).collect();
    let (n, m) = (mapa.largo(largos[0]) as f64, mapa.largo(largos[2]) as f64);
    let (a, b) = par(&f[largos[0]], &f[largos[1]], n, LARGO * mm).ok_or(Motivo::NoCuadra)?;
    let (c, d) = (f[largos[2]][0].en, f[largos[3]][0].en);
    if !(TAPADO..=ANCHO_VALE).contains(&((m - c - d) / (ANCHO * mm))) {
        return Err(Motivo::NoCuadra);
    }
    if [a, b, c, d].iter().all(|v| *v < MARGEN * mm) {
        return Err(Motivo::SinBorde);
    }
    let mut lados = [0.0; 4];
    for (l, v) in largos.into_iter().zip([a, b, c, d]) {
        lados[l] = v + MARGEN * mm;
    }
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let ang = -t.atan();
    let recto = |v: f64, c: f64| (c + (v - c) * ang.cos()) / (2.0 * c);
    Ok(Fotograma {
        caja: [
            recto(lados[2], cx),
            recto(lados[0], cy),
            recto(w as f64 - lados[3], cx),
            recto(h as f64 - lados[1], cy),
        ],
        angulo: ang.to_degrees(),
    })
}

/// Cuánto se notan los filos con la película torcida `t`: el salto mayor de cada lado, si es de casi toda la línea. Con `fino`, de una
/// línea a la siguiente y sin tope, que es lo que distingue una décima de grado.
fn nitidez(m: &Mapa, t: f64, fino: bool) -> f64 {
    let (paso, tope) = if fino { (1, f32::MAX) } else { (PASO, TOPE) };
    let lado = |l: usize| {
        let f = m.franja(l, t);
        let nota = |i| match f.salto(i, paso, tope) {
            (parte, s) if parte >= CASI_TODA => f64::from(s).max(0.0).powi(2),
            _ => 0.0,
        };
        (PASO..f.lineas() - PASO).map(nota).fold(0.0, f64::max)
    };
    (0..4).map(lado).sum()
}

/// La pendiente de la película: la que deja más nítidos los filos; recta, si no se gana nada.
fn torcida(m: &Mapa) -> f64 {
    let mejor = |v: Vec<f64>, fino: bool| {
        let n: Vec<(f64, f64)> = v.into_par_iter().map(|g: f64| (nitidez(m, g.to_radians().tan(), fino), g)).collect();
        n.into_iter().fold((f64::MIN, 0.0), |a, b| if b.0 > a.0 { b } else { a })
    };
    let pasos = |centro: f64, paso: f64, n: i32| (-n..=n).map(|i| centro + f64::from(i) * paso).collect::<Vec<_>>();
    let (_, g) = mejor(pasos(0.0, 0.1, (TORCIDO / 0.1) as i32), false);
    let (s, g) = mejor(pasos(g, 0.02, 10), true);
    if g.abs() >= RECTO && s > nitidez(m, 0.0, true) * 1.02 { g.to_radians().tan() } else { 0.0 }
}

/// Los dos filos de los extremos, entre los que cabe un fotograma de `largo`; si el portanegativos tapa una punta, lo que se ve; y si no
/// hay filo en ninguna, lo que dejan ver los dos portanegativos, si mide lo que un fotograma.
fn par(a: &[Filo], b: &[Filo], n: f64, largo: f64) -> Option<(f64, f64)> {
    let nota = |c: Clase| match c {
        Clase::Salto(s) => 1.0 + s,
        Clase::Velado(s) => 0.8 + s,
        Clase::Flojo => 0.5,
        Clase::Tapado => 0.0,
    };
    let pares = || a.iter().flat_map(|x| b.iter().map(move |y| (x, y, (n - x.en - y.en) / largo)));
    let nada = |x: &Filo, y: &Filo| x.clase == Clase::Tapado && y.clase == Clase::Tapado;
    let enteros = || {
        pares().filter(|(x, y, q)| {
            let flojo = x.clase == Clase::Flojo || y.clase == Clase::Flojo;
            (1.0 - LARGO_VALE - if flojo { FLOJO_VALE } else { 0.0 }..=1.0 + LARGO_VALE).contains(q)
        })
    };
    let entero = enteros()
        .filter(|(x, y, _)| !nada(x, y))
        .max_by(|p, q| (nota(p.0.clase) + nota(p.1.clase)).total_cmp(&(nota(q.0.clase) + nota(q.1.clase))));
    let tapado = || {
        pares()
            .filter(|(x, y, q)| (TAPADO..1.0).contains(q) && (x.clase.salta() != y.clase.salta()))
            .filter(|(x, y, _)| x.clase == Clase::Tapado || y.clase == Clase::Tapado)
            .max_by(|p, q| p.2.total_cmp(&q.2))
    };
    entero.or_else(tapado).or_else(|| enteros().next()).map(|(x, y, q)| {
        // Un filo flojo es lo más adentro que puede estar: lo que falte para un fotograma entero sale de ahí.
        let flojos = [x, y].map(|f| f.clase == Clase::Flojo);
        let falta = ((1.0 - q) * largo).max(0.0) / f64::from(u8::from(flojos[0]) + u8::from(flojos[1])).max(1.0);
        let en = |f: &Filo, flojo: bool| if flojo { (f.en - falta).max(0.0) } else { f.en };
        (en(x, flojos[0]), en(y, flojos[1]))
    })
}
