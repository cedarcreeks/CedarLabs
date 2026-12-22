//! Una diapositiva sintética y su escaneo, con respuesta conocida (I11, ficha en `docs/RESEARCH.md`).
//!
//! La escena (exposición relativa al gris del 18 %) pasa por una película E-6 por canal (densidad logística en `log10 H`) y
//! por un escáner en luz lineal: `S = g·T + o + f·desenfoque(g·T) + n`, codificado con la curva sRGB a los bits pedidos. Lo
//! usan el experimento de la ficha (`examples/diapositiva_densa.rs`) y las pruebas de A5.

#![allow(dead_code)]

pub const ANCHO: usize = 768;
pub const ALTO: usize = 512;
/// La montura opaca: un 6 % del lado en cada borde.
pub const MONTURA: f64 = 0.06;
pub const D_MIN: f64 = 0.20;
pub const D_MAX: [f64; 3] = [3.5, 3.6, 3.7];
pub const PENDIENTE: [f64; 3] = [1.8, 1.75, 1.85];
/// El gris del 18 % de la exposición correcta queda a esta densidad.
pub const D_GRIS: f64 = 1.1;

#[derive(Clone, Copy, Debug)]
pub struct Escaner {
    /// El negro de cada canal (lineal, en fracción del fondo de escala).
    pub negro: [f64; 3],
    /// La fracción de luz parásita (el velo local es `parasita · desenfoque(g·T)`).
    pub parasita: f64,
    pub sigma_lectura: f64,
    /// La varianza del ruido de fotones por unidad de señal.
    pub fotones: f64,
    /// Dónde cae la D_min: `g·T_max` (0,95 la deja dentro; por encima de 1, lo más claro se recorta en el original).
    pub fondo: f64,
    pub bits: u32,
}

impl Escaner {
    /// El escáner de la ficha.
    pub fn ficha(bits: u32) -> Escaner {
        Escaner {
            negro: [0.002, 0.0025, 0.004],
            parasita: 0.02,
            sigma_lectura: 0.0006,
            fotones: 1e-5,
            fondo: 0.95,
            bits,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zona {
    Montura,
    Cielo,
    Rampa,
    Parche,
}

pub struct Diapositiva {
    pub w: usize,
    pub h: usize,
    pub zona: Vec<Zona>,
    /// La señal sin velo ni ruido, `g·T`, por canal: lo que la diapositiva deja pasar, en unidades del escáner.
    pub senal: Vec<[f64; 3]>,
    /// Los valores codificados del fichero (curva sRGB, `bits` bits).
    pub codigo: Vec<[u16; 3]>,
    /// El escaneo decodificado a lineal.
    pub lineal: Vec<[f64; 3]>,
    pub maximo: u16,
}

/// Los 24 parches (lineales, gris del 18 % en 0,18), aproximados de una carta de color: bastan para tener colores y grises.
const PARCHES: [[f64; 3]; 24] = [
    [0.17, 0.08, 0.06],
    [0.55, 0.30, 0.23],
    [0.12, 0.19, 0.33],
    [0.10, 0.15, 0.06],
    [0.24, 0.22, 0.43],
    [0.13, 0.52, 0.41],
    [0.68, 0.20, 0.03],
    [0.06, 0.10, 0.39],
    [0.53, 0.08, 0.12],
    [0.10, 0.04, 0.14],
    [0.34, 0.50, 0.05],
    [0.75, 0.37, 0.02],
    [0.02, 0.05, 0.29],
    [0.06, 0.29, 0.06],
    [0.43, 0.03, 0.04],
    [0.84, 0.57, 0.01],
    [0.50, 0.08, 0.29],
    [0.00, 0.23, 0.38],
    [0.88, 0.88, 0.85],
    [0.58, 0.59, 0.59],
    [0.36, 0.36, 0.36],
    [0.18, 0.18, 0.18],
    [0.09, 0.09, 0.09],
    [0.03, 0.03, 0.03],
];

/// La densidad de la película en un canal para una exposición `h` (relativa al gris del 18 % de la exposición correcta).
pub fn densidad(c: usize, h: f64) -> f64 {
    let rango = D_MAX[c] - D_MIN;
    let k = 4.0 * PENDIENTE[c] / (rango * std::f64::consts::LN_10);
    let c0 = 0.18f64.log10() - (rango / (D_GRIS - D_MIN) - 1.0).log10() / k;
    if h <= 0.0 {
        return D_MAX[c];
    }
    D_MIN + rango / (1.0 + 10f64.powf(k * (h.log10() - c0)))
}

pub fn srgb_codificar(x: f64) -> f64 {
    if x <= 0.0031308 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

pub fn srgb_decodificar(v: f64) -> f64 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// La zona y la exposición de la escena en un píxel (`None` en la montura).
fn escena(x: usize, y: usize, w: usize, h: usize) -> (Zona, Option<[f64; 3]>) {
    let (mx, my) = ((w as f64 * MONTURA) as usize, (h as f64 * MONTURA) as usize);
    if x < mx || x >= w - mx || y < my || y >= h - my {
        return (Zona::Montura, None);
    }
    let u = (x - mx) as f64 / (w - 2 * mx) as f64;
    let v = (y - my) as f64 / (h - 2 * my) as f64;
    if v < 0.2 {
        // El cielo, claro y algo azul: la fuente de luz parásita.
        let e = 0.18 * 2f64.powf(3.5);
        return (Zona::Cielo, Some([0.9 * e, e, 1.2 * e]));
    }
    if v < 0.45 {
        // La rampa: de −8 a +4 pasos sobre el gris.
        let e = 0.18 * 2f64.powf(-8.0 + 12.0 * u);
        return (Zona::Rampa, Some([e, e, e]));
    }
    // Dos cartas de 6 × 4: la de la izquierda a la luz, la de la derecha a la sombra (−4 pasos).
    let col = ((u * 12.0) as usize).min(11);
    let fila = (((v - 0.45) / 0.55 * 4.0) as usize).min(3);
    let p = PARCHES[fila * 6 + col % 6];
    let sombra = if col >= 6 { 1.0 / 16.0 } else { 1.0 };
    (Zona::Parche, Some([p[0] * sombra, p[1] * sombra, p[2] * sombra]))
}

/// Desenfoque aproximadamente gaussiano (tres cajas) de un plano, con ceros fuera de la imagen.
fn desenfocar(plano: &mut [f64], w: usize, h: usize, sigma: f64) {
    let ancho = ((12.0 * sigma * sigma / 3.0 + 1.0).sqrt().round() as usize) | 1;
    let r = ancho / 2;
    let mut tmp = vec![0.0; w.max(h) + 1];
    for _ in 0..3 {
        for y in 0..h {
            let fila = &mut plano[y * w..(y + 1) * w];
            tmp[0] = 0.0;
            for (x, v) in fila.iter().enumerate() {
                tmp[x + 1] = tmp[x] + v;
            }
            for (x, v) in fila.iter_mut().enumerate() {
                let (a, b) = (x.saturating_sub(r), (x + r + 1).min(w));
                *v = (tmp[b] - tmp[a]) / ancho as f64;
            }
        }
        for x in 0..w {
            tmp[0] = 0.0;
            for y in 0..h {
                tmp[y + 1] = tmp[y] + plano[y * w + x];
            }
            for y in 0..h {
                let (a, b) = (y.saturating_sub(r), (y + r + 1).min(h));
                plano[y * w + x] = (tmp[b] - tmp[a]) / ancho as f64;
            }
        }
    }
}

/// Generador determinista (splitmix64) con normales por Box-Muller.
struct Azar(u64);
impl Azar {
    fn u(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn normal(&mut self) -> f64 {
        let (a, b) = (self.u().max(1e-300), self.u());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    }
}

/// La diapositiva expuesta `subexp` pasos por debajo de la correcta (0 = correcta, 2 = la densa de la ficha), escaneada.
pub fn diapositiva(subexp: f64, esc: &Escaner, semilla: u64) -> Diapositiva {
    let (w, h) = (ANCHO, ALTO);
    let t_max = 10f64.powf(-D_MIN);
    let g = esc.fondo / t_max;
    let mut zona = Vec::with_capacity(w * h);
    let mut senal = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (z, e) = escena(x, y, w, h);
            zona.push(z);
            senal.push(match e {
                None => [0.0; 3],
                Some(e) => {
                    let f = 2f64.powf(-subexp);
                    std::array::from_fn(|c| g * 10f64.powf(-densidad(c, e[c] * f)))
                }
            });
        }
    }
    let mut velo: Vec<Vec<f64>> = (0..3).map(|c| senal.iter().map(|s| s[c]).collect()).collect();
    for p in &mut velo {
        desenfocar(p, w, h, w as f64 / 8.0);
    }
    let maximo = ((1u32 << esc.bits) - 1) as u16;
    let mut azar = Azar(semilla);
    let mut codigo = Vec::with_capacity(w * h);
    let mut lineal = Vec::with_capacity(w * h);
    for (i, s) in senal.iter().enumerate() {
        let q: [u16; 3] = std::array::from_fn(|c| {
            let m = s[c] + esc.negro[c] + esc.parasita * velo[c][i];
            let sigma = (esc.sigma_lectura.powi(2) + esc.fotones * m.max(0.0)).sqrt();
            let v = (m + sigma * azar.normal()).clamp(0.0, 1.0);
            (srgb_codificar(v) * maximo as f64).round() as u16
        });
        lineal.push(std::array::from_fn(|c| srgb_decodificar(q[c] as f64 / maximo as f64)));
        codigo.push(q);
    }
    Diapositiva { w, h, zona, senal, codigo, lineal, maximo }
}
