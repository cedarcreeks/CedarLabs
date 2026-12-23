//! Buscar motas de polvo en un escaneo de película (0.5, §12.6, DT085; la ficha, en `docs/RESEARCH.md`).
//!
//! Una mota tapa una fracción de la luz, la misma en los tres canales: la densidad del escaneo sube lo mismo en rojo, verde y
//! azul. Una luz o un botón blanco de la foto, no. Se mira la densidad del escaneo, no la foto revelada, y así vale igual para
//! un negativo (donde la mota sale clara) que para una diapositiva (donde sale oscura). Aquí sólo se busca: quitarlas es de
//! [`crate::retoque`], con los retoques de Lightcraft.

use lightcraft_raster::blur::{gauss_taps, gaussian_taps};
use lightcraft_raster::resample::{Filter, fit};
use lightcraft_raster::{Plane, Rgb32f};
use rayon::prelude::*;

/// El lado mayor de la imagen en que se busca: medio fotograma de 35 mm a 3200 ppi, donde una mota visible mide de 3 a 40
/// píxeles. Un escaneo más pequeño se mira tal cual.
pub const LADO: usize = 2520;
/// El lado de la ventana de la mediana que da «lo de alrededor»: más ancha que una pelusa y más estrecha que la escena.
const VENTANA: usize = 25;
/// Lo que se aparta de alrededor, en densidad, para mirar un sitio.
const UMBRAL: f32 = 0.08;
/// Por debajo, la densidad ya no distingue nada: casi sin luz.
const LUZ_MINIMA: f32 = 1e-5;
/// La densidad más alta que se mira.
const DENSIDAD_MAXIMA: f32 = 5.0;
/// Lo que se deja sin mirar junto al borde: la montura y la mediana cortada.
const BORDE: usize = 40;
/// Una pelusa más larga que esto (en píxeles de la imagen en que se busca) es una línea de la foto.
const LARGO_MAXIMO: usize = 110;
/// Menos píxeles que esto es grano.
const AREA_MINIMA: usize = 4;
/// Lo más larga que se admite una zona fina, y cómo de fina (su radio, en píxeles).
const LARGO_PELUSA: usize = 500;
const RADIO_PELUSA: f32 = 5.0;
/// Para seguir una pelusa: la parte de lo que sobresale su trazo que ha de quedar, y lo menos en densidad.
const PROLONGA: f32 = 0.25;
const PROLONGA_MINIMO: f32 = 0.025;
/// El anillo de alrededor con el que se compara.
const ANILLO: usize = 14;

/// Lo que se mide de cada sitio que se aparta de lo de alrededor.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Rasgos {
    /// Cuánto sobresale, en densidad: el máximo del canal en que menos sobresale.
    pub pico: f32,
    /// La subida media en rojo, verde y azul.
    pub subida: [f32; 3],
    /// La textura de alrededor (raíz del cuadrado medio de lo que se aparta), y la densidad entre el 10 y el 90 %.
    pub textura: f32,
    pub desnivel: f32,
    /// La densidad de alrededor, por canal.
    pub fondo: [f32; 3],
    pub area: usize,
}

/// Un sitio que se aparta de lo de alrededor, con su trazo: el camino que lo recorre y el radio que lo cubre, en píxeles de la
/// imagen en que se busca.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Candidata {
    pub rasgos: Rasgos,
    pub trazo: Vec<(f32, f32)>,
    pub radio: f32,
}

/// Con qué se compara: lo que se sabe de la película cambia con el material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pelicula {
    NegativoColor,
    Diapositiva,
    /// Sin color que comparar: sólo la forma.
    BlancoYNegro,
}

/// La subida, en densidad, por debajo de la cual una mota no se distingue del grano: no se propone.
const PICO_MINIMO: f32 = 0.108;

impl Rasgos {
    /// Cuánto parece una mota y no algo de la foto: más, más. Una regresión logística ajustada con 9.599 sitios de diez
    /// fotogramas de C-41: 62 son polvo según el escaneo del laboratorio de los mismos negativos, y 6.014, zonas con tanta
    /// textura que allí no se distinguiría, que cuentan como que no lo son (`docs/RESEARCH.md`).
    /// La del blanco y negro y la de la diapositiva son la misma sin lo que allí no vale (el color; la densidad de una
    /// película de color negativa), sin polvo comprobado con que juzgarlas.
    pub fn nota(&self, p: Pelicula) -> f32 {
        if self.pico < PICO_MINIMO {
            return f32::NEG_INFINITY;
        }
        let s = self.subida;
        let media = (s[0] + s[1] + s[2]) / 3.0;
        // Cuánto se aparta de subir lo mismo en los tres, en desviaciones de lo que se aparta el polvo. Lo que lo separa de la
        // foto es el rojo contra el verde (igual en el polvo, un 22 % menos en lo demás); el azul de una mota fuerte sube
        // hasta un 20 % más que ellos, y va con más holgura.
        let rojo = (s[0] - s[1]) / (0.06 * media).hypot(0.018);
        let azul = (s[2] - (s[0] + s[1]) / 2.0) / (0.3 * media).hypot(0.018);
        let color = ((rojo * rojo / 2.0 + azul * azul * 2.0 / 3.0).sqrt() + 0.3).ln();
        let entre_textura = (self.pico / (self.textura + 0.007)).ln();
        let desnivel = (self.desnivel + 0.018).ln();
        let pico = self.pico.ln();
        match p {
            Pelicula::NegativoColor => {
                -18.2785 - 4.0263 * color + 3.4274 * entre_textura - 1.1759 * desnivel - 3.8673 * pico
                    + 0.8102 * self.fondo[1]
            }
            Pelicula::Diapositiva => {
                -17.2535 - 4.076 * color + 3.4788 * entre_textura - 0.9876 * desnivel - 4.0222 * pico
            }
            Pelicula::BlancoYNegro => -20.4771 + 3.7663 * entre_textura - 1.0794 * desnivel - 4.9888 * pico,
        }
    }
}

/// La nota desde la que se propone con una sensibilidad de 0 a 100. Con 50, unas 3 falsas por foto de las medidas.
pub fn umbral(sensibilidad: f64) -> f32 {
    1.0 - 0.05 * sensibilidad.clamp(0.0, 100.0) as f32
}

/// La imagen en que se busca: el escaneo a [`LADO`], con la media de los píxeles que caen en cada uno.
pub fn reducida(src: &Rgb32f) -> Rgb32f {
    if src.width.max(src.height) <= LADO { src.clone() } else { fit(src, LADO, LADO, Filter::Box) }
}

fn densidad(img: &Rgb32f) -> Rgb32f {
    img.map(|p| p.map(|v| (-v.max(LUZ_MINIMA).log10()).clamp(0.0, DENSIDAD_MAXIMA)))
}

/// La mediana de una ventana cuadrada, por canal, con los bordes repetidos: un histograma que se desliza por cada fila.
fn mediana(d: &Rgb32f, lado: usize) -> Rgb32f {
    const NIVELES: usize = 1024;
    let (w, h, r) = (d.width, d.height, (lado / 2) as isize);
    let esc = (NIVELES - 1) as f32 / DENSIDAD_MAXIMA;
    let niveles: Vec<[u16; 3]> = d.data.par_iter().map(|p| p.map(|v| (v * esc + 0.5) as u16)).collect();
    let en =
        |x: isize, y: isize| niveles[y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize];
    let mitad = (lado * lado / 2) as i32;
    let mut out = Rgb32f::new(w, h);
    out.data.par_chunks_mut(w).enumerate().for_each(|(y, fila)| {
        let y = y as isize;
        let mut cuenta = vec![[0i32; 3]; NIVELES];
        for dy in -r..=r {
            for dx in -r..=r {
                let v = en(dx, y + dy);
                (0..3).for_each(|c| cuenta[v[c] as usize][c] += 1);
            }
        }
        // `m`: la mediana de cada canal; `debajo`: cuántos hay por debajo de ella
        let (mut m, mut debajo) = ([0usize; 3], [0i32; 3]);
        for (x, sale) in fila.iter_mut().enumerate() {
            if x > 0 {
                let x = x as isize;
                for dy in -r..=r {
                    let (fuera, dentro) = (en(x - 1 - r, y + dy), en(x + r, y + dy));
                    for c in 0..3 {
                        let (f, e) = (fuera[c] as usize, dentro[c] as usize);
                        cuenta[f][c] -= 1;
                        cuenta[e][c] += 1;
                        debajo[c] += i32::from(e < m[c]) - i32::from(f < m[c]);
                    }
                }
            }
            for c in 0..3 {
                while debajo[c] > mitad {
                    m[c] -= 1;
                    debajo[c] -= cuenta[m[c]][c];
                }
                while debajo[c] + cuenta[m[c]][c] <= mitad {
                    debajo[c] += cuenta[m[c]][c];
                    m[c] += 1;
                }
                sale[c] = m[c] as f32 / esc;
            }
        }
    });
    out
}

/// Los sitios que se apartan de lo de alrededor en los tres canales a la vez, con lo que se mide de cada uno. `img`, la de
/// [`reducida`].
pub fn candidatas(img: &Rgb32f) -> Vec<Candidata> {
    Busqueda::de(img).candidatas
}

/// Las candidatas de una imagen, con lo que hace falta para seguir una pelusa más allá de donde se deja de distinguir sola.
pub struct Busqueda {
    pub candidatas: Vec<Candidata>,
    /// El tamaño de la imagen en que se buscó: el de las coordenadas de las candidatas.
    pub ancho: usize,
    pub alto: usize,
    /// Lo que sube sobre su alrededor el canal que menos sube.
    menor: Plane,
}

impl Busqueda {
    pub fn de(img: &Rgb32f) -> Busqueda {
        let (menor, candidatas) = busca(img);
        Busqueda { candidatas, ancho: img.width, alto: img.height, menor }
    }

    /// El trazo de `c` llevado por sus dos puntas mientras la pelusa se siga viendo, aunque quede por debajo de [`UMBRAL`]:
    /// una pelusa se desenfoca a ratos y sale partida en varios trozos. Una mota redonda no se toca.
    pub fn prolongada(&self, c: &Candidata) -> Vec<(f32, f32)> {
        if c.trazo.len() < 3 {
            return c.trazo.clone();
        }
        let ancho = c.radio + 3.0;
        // cuánto sobresale el paso de `a` a `b` de lo que tiene a los lados
        let cresta = |a: (f32, f32), b: (f32, f32)| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l = dx.hypot(dy).max(1e-6);
            let (nx, ny) = (-dy / l * ancho, dx / l * ancho);
            [0.5f32, 1.0]
                .iter()
                .map(|k| {
                    let (x, y) = (a.0 + k * dx, a.1 + k * dy);
                    self.en(x, y) - self.en(x + nx, y + ny).max(self.en(x - nx, y - ny)).max(0.0)
                })
                .sum::<f32>()
                / 2.0
        };
        let propia = c.trazo.windows(2).map(|s| cresta(s[0], s[1])).sum::<f32>() / (c.trazo.len() - 1) as f32;
        let minimo = (PROLONGA * propia).max(PROLONGA_MINIMO);
        let mut t = c.trazo.clone();
        for _ in 0..2 {
            t.reverse();
            let (mut buenos, mut fallos) = (t.len(), 0);
            let u = t[t.len() - 1];
            let v = t[t.len().saturating_sub(4)];
            let mut rumbo = (u.1 - v.1).atan2(u.0 - v.0);
            while fallos < 3 && t.len() < 160 {
                let p = t[t.len() - 1];
                let paso = |a: f32| (p.0 + 3.0 * a.cos(), p.1 + 3.0 * a.sin());
                let (s, a) = (-4..=4)
                    .map(|k| rumbo + k as f32 * 0.17)
                    .map(|a| (cresta(p, paso(a)), a))
                    .fold((f32::MIN, rumbo), |m, q| if q.0 > m.0 { q } else { m });
                if s >= minimo {
                    rumbo += 0.6 * (a - rumbo);
                    t.push(paso(a));
                    (buenos, fallos) = (t.len(), 0);
                } else {
                    // un hueco corto se salta de frente
                    t.push(paso(rumbo));
                    fallos += 1;
                }
            }
            t.truncate(buenos);
        }
        t
    }

    fn en(&self, x: f32, y: f32) -> f32 {
        self.menor.get_clamped(x.round() as isize, y.round() as isize)
    }
}

fn busca(img: &Rgb32f) -> (Plane, Vec<Candidata>) {
    let (w, h) = (img.width, img.height);
    if w <= 2 * BORDE || h <= 2 * BORDE {
        return (img.map(|_| 0.0), Vec::new());
    }
    let d = densidad(img);
    let fondo = mediana(&d, VENTANA);
    let resto: Rgb32f = d.zip_map(&fondo, |a, b| std::array::from_fn(|c| a[c] - b[c]));
    let resto = gaussian_taps(&resto, &gauss_taps(0.8));
    let menor: Plane = resto.map(|p| p[0].min(p[1]).min(p[2]));
    let (etiqueta, zonas) = componentes(&menor);
    let candidatas = zonas
        .par_iter()
        .enumerate()
        .filter_map(|(i, z)| {
            let (x0, y0, x1, y1) = z.caja;
            if z.pixeles.len() < AREA_MINIMA || x0 < BORDE || y0 < BORDE || x1 + BORDE >= w || y1 + BORDE >= h {
                return None;
            }
            let largo = (x1 - x0).max(y1 - y0);
            if largo >= LARGO_PELUSA {
                return None;
            }
            // más larga que una mota, sólo si es fina: una pelusa
            medir(i as u32 + 1, z, &d, &resto, &menor, &etiqueta)
                .filter(|c| largo < LARGO_MAXIMO || c.radio <= RADIO_PELUSA)
        })
        .collect();
    (menor, candidatas)
}

struct Zona {
    pixeles: Vec<(usize, usize)>,
    /// La primera y la última columna y fila.
    caja: (usize, usize, usize, usize),
}

/// Las zonas de `menor` por encima de [`UMBRAL`], por vecindad de ocho: la etiqueta de cada píxel (0, ninguna) y las zonas.
fn componentes(menor: &Plane) -> (Vec<u32>, Vec<Zona>) {
    let (w, h) = (menor.width, menor.height);
    let mut etiqueta = vec![0u32; w * h];
    let mut zonas: Vec<Zona> = Vec::new();
    let mut pila = Vec::new();
    for i in 0..w * h {
        if etiqueta[i] != 0 || menor.data[i] <= UMBRAL {
            continue;
        }
        let n = zonas.len() as u32 + 1;
        let mut z = Zona { pixeles: Vec::new(), caja: (w, h, 0, 0) };
        etiqueta[i] = n;
        pila.push((i % w, i / w));
        while let Some((x, y)) = pila.pop() {
            z.pixeles.push((x, y));
            z.caja = (z.caja.0.min(x), z.caja.1.min(y), z.caja.2.max(x), z.caja.3.max(y));
            for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = yy * w + xx;
                    if etiqueta[j] == 0 && menor.data[j] > UMBRAL {
                        etiqueta[j] = n;
                        pila.push((xx, yy));
                    }
                }
            }
        }
        zonas.push(z);
    }
    (etiqueta, zonas)
}

fn cuantil(v: &mut [f32], q: f32) -> f32 {
    let k = ((v.len() - 1) as f32 * q).round() as usize;
    *v.select_nth_unstable_by(k, f32::total_cmp).1
}

fn medir(n: u32, z: &Zona, d: &Rgb32f, resto: &Rgb32f, menor: &Plane, etiqueta: &[u32]) -> Option<Candidata> {
    let (w, h) = (d.width, d.height);
    let (x0, y0, x1, y1) = z.caja;
    let (bx, by) = (x0.saturating_sub(ANILLO), y0.saturating_sub(ANILLO));
    let (ex, ey) = ((x1 + ANILLO).min(w - 1), (y1 + ANILLO).min(h - 1));
    let (cw, ch) = (ex - bx + 1, ey - by + 1);
    // el anillo: a entre 4 y `ANILLO` píxeles (en cuadrado) de la zona
    let propia: Vec<bool> = (0..cw * ch).map(|i| etiqueta[(by + i / cw) * w + bx + i % cw] == n).collect();
    let cerca = ensanchada(&propia, cw, ch, 3);
    let lejos = ensanchada(&propia, cw, ch, ANILLO);
    let anillo: Vec<usize> =
        (0..cw * ch).filter(|&i| lejos[i] && !cerca[i]).map(|i| (by + i / cw) * w + bx + i % cw).collect();
    if anillo.len() < 16 {
        return None;
    }
    let medio = |p: [f32; 3]| (p[0] + p[1] + p[2]) / 3.0;
    let textura =
        (anillo.iter().map(|&i| medio(resto.data[i]).abs().min(0.5).powi(2)).sum::<f32>() / anillo.len() as f32).sqrt();
    let canal = |c: usize| anillo.iter().map(|&i| d.data[i][c]).collect::<Vec<f32>>();
    let fondo: [f32; 3] = std::array::from_fn(|c| cuantil(&mut canal(c), 0.5));
    let mut verde = canal(1);
    let desnivel = cuantil(&mut verde, 0.9) - cuantil(&mut verde, 0.1);
    let area = z.pixeles.len();
    let en = |&(x, y): &(usize, usize)| y * w + x;
    let subida = std::array::from_fn(|c| z.pixeles.iter().map(|p| resto.data[en(p)][c]).sum::<f32>() / area as f32);
    let pico = z.pixeles.iter().map(|p| menor.data[en(p)]).fold(0.0, f32::max);
    let (trazo, radio) = trazar(z);
    Some(Candidata { rasgos: Rasgos { pico, subida, textura, desnivel, fondo, area }, trazo, radio })
}

/// `m` ensanchada `r` píxeles en cuadrado.
fn ensanchada(m: &[bool], w: usize, h: usize, r: usize) -> Vec<bool> {
    let pasa = |m: &[bool], horizontal: bool| -> Vec<bool> {
        (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                if horizontal {
                    (x.saturating_sub(r)..=(x + r).min(w - 1)).any(|xx| m[y * w + xx])
                } else {
                    (y.saturating_sub(r)..=(y + r).min(h - 1)).any(|yy| m[yy * w + x])
                }
            })
            .collect()
    };
    pasa(&pasa(m, true), false)
}

/// La distancia de `p` a la línea quebrada `t`.
pub(crate) fn al_trazo(p: (f32, f32), t: &[(f32, f32)]) -> f32 {
    if t.len() == 1 {
        return (p.0 - t[0].0).hypot(p.1 - t[0].1);
    }
    t.windows(2)
        .map(|s| {
            let (a, b) = (s[0], s[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l = dx * dx + dy * dy;
            let k = if l > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
            (p.0 - a.0 - k * dx).hypot(p.1 - a.1 - k * dy)
        })
        .fold(f32::MAX, f32::min)
}

/// El camino más largo dentro de la zona (de punta a punta de una pelusa, aunque esté doblada) y el radio que, recorriéndolo,
/// la cubre entera.
fn trazar(z: &Zona) -> (Vec<(f32, f32)>, f32) {
    let (x0, y0, x1, y1) = z.caja;
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut dentro = vec![false; w * h];
    z.pixeles.iter().for_each(|&(x, y)| dentro[(y - y0) * w + x - x0] = true);
    // en anchura desde `i`: de dónde se llega a cada píxel, y el último en alcanzarse
    let recorre = |i: usize| -> (Vec<usize>, usize) {
        let mut de = vec![usize::MAX; w * h];
        de[i] = i;
        let mut cola = std::collections::VecDeque::from([i]);
        let mut ultimo = i;
        while let Some(j) = cola.pop_front() {
            ultimo = j;
            let (x, y) = (j % w, j / w);
            for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (xx, yy) = (x as i32 + dx, y as i32 + dy);
                if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
                    continue;
                }
                let k = yy as usize * w + xx as usize;
                if dentro[k] && de[k] == usize::MAX {
                    de[k] = j;
                    cola.push_back(k);
                }
            }
        }
        (de, ultimo)
    };
    let i0 = dentro.iter().position(|&b| b).unwrap_or(0);
    let (_, a) = recorre(i0);
    let (de, b) = recorre(a);
    let mut camino = vec![b];
    while *camino.last().expect("no vacío") != a {
        camino.push(de[*camino.last().expect("no vacío")]);
    }
    let punto = |i: usize| ((x0 + i % w) as f32, (y0 + i / w) as f32);
    let lejos =
        |ps: &[(f32, f32)]| z.pixeles.iter().map(|&(x, y)| al_trazo((x as f32, y as f32), ps)).fold(0.0, f32::max);
    // una mota redonda: basta su centro
    let n = z.pixeles.len() as f32;
    let centro = [(
        z.pixeles.iter().map(|p| p.0 as f32).sum::<f32>() / n,
        z.pixeles.iter().map(|p| p.1 as f32).sum::<f32>() / n,
    )];
    let r = lejos(&centro);
    if std::f32::consts::PI * (r + 1.0).powi(2) < 2.5 * n + 12.0 {
        return (centro.to_vec(), r);
    }
    // el camino más corto va de borde en borde: cada punto, al medio de la zona a lo ancho. Sin esto una pelusa sale el doble de
    // gruesa de lo que es: se cambia más foto de la debida, y las largas se toman por líneas de la escena
    let orilla: Vec<(f32, f32)> = camino.iter().map(|&i| punto(i)).collect();
    let es = |x: f32, y: f32| {
        let (i, j) = (x.round() as i64 - x0 as i64, y.round() as i64 - y0 as i64);
        i >= 0 && j >= 0 && i < w as i64 && j < h as i64 && dentro[j as usize * w + i as usize]
    };
    let linea: Vec<(f32, f32)> = (0..orilla.len())
        .map(|i| {
            let (a, b, p) = (orilla[i.saturating_sub(4)], orilla[(i + 4).min(orilla.len() - 1)], orilla[i]);
            let l = (b.0 - a.0).hypot(b.1 - a.1).max(1e-6);
            let n = ((a.1 - b.1) / l, (b.0 - a.0) / l);
            let hasta =
                |s: f32| (1..).take_while(|&k| es(p.0 + s * k as f32 * n.0, p.1 + s * k as f32 * n.1)).count() as f32;
            let k = (hasta(1.0) - hasta(-1.0)) / 2.0;
            // `es` redondea: en una esquina, el medio caería hasta medio píxel fuera
            ((p.0 + k * n.0).clamp(x0 as f32, x1 as f32), (p.1 + k * n.1).clamp(y0 as f32, y1 as f32))
        })
        .collect();
    // un punto cada tres, y siempre el último; la media de tres vecinos quita los escalones
    let suave: Vec<(f32, f32)> = (0..linea.len())
        .map(|i| {
            let v = &linea[i.saturating_sub(1)..(i + 2).min(linea.len())];
            (v.iter().map(|p| p.0).sum::<f32>() / v.len() as f32, v.iter().map(|p| p.1).sum::<f32>() / v.len() as f32)
        })
        .collect();
    let mut trazo: Vec<(f32, f32)> = suave.iter().copied().step_by(3).collect();
    if !(suave.len() - 1).is_multiple_of(3) {
        trazo.push(*suave.last().expect("no vacío"));
    }
    let r = lejos(&trazo);
    (trazo, r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig { cases: 60, failure_persistence: None, ..ProptestConfig::default() })]

        /// La mediana que se desliza es la de ordenar cada ventana, hasta el paso del histograma.
        #[test]
        fn la_mediana_es_la_de_ordenar(
            w in 1usize..24, h in 1usize..24, radio in 0usize..6, semilla in any::<u64>(), niveles in 2u64..5000,
        ) {
            let mut azar = semilla | 1;
            let mut img = Rgb32f::new(w, h);
            for p in &mut img.data {
                for v in p {
                    azar ^= azar << 13;
                    azar ^= azar >> 7;
                    azar ^= azar << 17;
                    *v = (azar % niveles) as f32 / (niveles - 1) as f32 * DENSIDAD_MAXIMA;
                }
            }
            let lado = 2 * radio + 1;
            let m = mediana(&img, lado);
            let paso = DENSIDAD_MAXIMA / 1023.0;
            for (i, m) in m.data.iter().enumerate() {
                for c in 0..3 {
                    let mut v: Vec<f32> = (0..lado * lado)
                        .map(|k| {
                            let x = (i % w + k % lado).saturating_sub(radio).min(w - 1);
                            let y = (i / w + k / lado).saturating_sub(radio).min(h - 1);
                            img.data[y * w + x][c]
                        })
                        .collect();
                    v.sort_by(f32::total_cmp);
                    let buena = v[lado * lado / 2];
                    prop_assert!((m[c] - buena).abs() <= 0.51 * paso, "{} por {buena}", m[c]);
                }
            }
        }

        /// El trazo de una zona, con su radio, la cubre entera, y no sale de su caja.
        #[test]
        fn el_trazo_cubre_su_zona(pasos in prop::collection::vec((-1i32..=1, -1i32..=1), 3..120), grueso in 0i32..3) {
            let mut en = std::collections::BTreeSet::new();
            let (mut x, mut y) = (200i32, 200i32);
            for (dx, dy) in pasos {
                (x, y) = (x + dx, y + dy);
                for a in -grueso..=grueso {
                    for b in -grueso..=grueso {
                        en.insert(((x + a) as usize, (y + b) as usize));
                    }
                }
            }
            let pixeles: Vec<(usize, usize)> = en.into_iter().collect();
            let caja = pixeles.iter().fold((usize::MAX, usize::MAX, 0, 0), |c, p| {
                (c.0.min(p.0), c.1.min(p.1), c.2.max(p.0), c.3.max(p.1))
            });
            let (t, r) = trazar(&Zona { pixeles: pixeles.clone(), caja });
            for p in &pixeles {
                let q = (p.0 as f32, p.1 as f32);
                // a fuerza bruta: cien puntos por tramo
                let l = (0..t.len().max(2) - 1)
                    .flat_map(|i| (0..=100).map(move |k| (i, k as f32 / 100.0)))
                    .map(|(i, k)| {
                        let (a, b) = (t[i], t[(i + 1).min(t.len() - 1)]);
                        (q.0 - a.0 - k * (b.0 - a.0)).hypot(q.1 - a.1 - k * (b.1 - a.1))
                    })
                    .fold(f32::MAX, f32::min);
                prop_assert!(l <= r + 0.02, "{p:?} queda a {l} de un trazo de radio {r}");
            }
            for q in &t {
                prop_assert!(q.0 >= caja.0 as f32 && q.0 <= caja.2 as f32 && q.1 >= caja.1 as f32 && q.1 <= caja.3 as f32);
            }
        }
    }

    /// Lo que tapa la luz la tapa en los tres canales: algo que sólo sube en uno (una capa de color) ni se mira.
    /// Una pelusa de grosor sabido, larga y curva: su trazo va por el medio y su radio es el suyo, no el doble.
    #[test]
    fn el_trazo_de_una_pelusa_va_por_el_medio() {
        for grueso in [1.5f32, 2.0, 3.0] {
            let eje = |k: f32| (60.0 + k, 80.0 + 30.0 * (k / 42.0).sin());
            let mut pixeles = Vec::new();
            for y in 40..120usize {
                for x in 50..260usize {
                    if (0..=720).any(|i| {
                        let (a, b) = eje(i as f32 / 4.0);
                        (x as f32 - a).hypot(y as f32 - b) <= grueso
                    }) {
                        pixeles.push((x, y));
                    }
                }
            }
            let caja = pixeles.iter().fold((999, 999, 0, 0), |c: (usize, usize, usize, usize), p| {
                (c.0.min(p.0), c.1.min(p.1), c.2.max(p.0), c.3.max(p.1))
            });
            let (trazo, radio) = trazar(&Zona { pixeles, caja });
            assert!(radio <= grueso + 1.3, "de {grueso}: radio {radio}");
            let largo: f32 = trazo.windows(2).map(|s| (s[0].0 - s[1].0).hypot(s[0].1 - s[1].1)).sum();
            assert!((185.0..230.0).contains(&largo), "de {grueso}: largo {largo}");
        }
    }

    #[test]
    fn lo_que_sube_en_un_solo_canal_no_es_candidata() {
        let con = |sube: [f32; 3]| {
            let mut img = Rgb32f::new(200, 200);
            for (i, p) in img.data.iter_mut().enumerate() {
                let dentro = (i as f32 % 200.0 - 100.0).hypot((i / 200) as f32 - 100.0) <= 3.0;
                *p = sube.map(|s| 10f32.powf(-0.5 - if dentro { s } else { 0.0 }));
            }
            candidatas(&img).len()
        };
        assert_eq!(con([0.4; 3]), 1);
        assert_eq!([con([0.0, 0.0, 0.4]), con([0.4, 0.0, 0.0]), con([0.4, 0.4, 0.0])], [0, 0, 0]);
    }

    /// Una imagen más pequeña que el borde que no se mira no tiene candidatas, y no revienta.
    #[test]
    fn una_imagen_minima_no_tiene_motas() {
        for (w, h) in [(1, 1), (80, 80), (81, 81), (30, 500)] {
            assert!(candidatas(&Rgb32f::new(w, h)).is_empty());
        }
    }
}
