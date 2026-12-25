//! Leer la foto (T086, DT117): lo que hay bajo el puntero, la forma de onda y el vectorscopio.
//!
//! Las cuentas de los dos medidores son las de Lightcraft (`lightcraft_raster::scope`), sobre una muestra de la vista pasada a
//! sRGB, que es en lo que se leen los valores y en lo que sale casi todo. El valor bajo el puntero, en cambio, se revela a 16 bits
//! al tamaño de la vista que se está enseñando, sólo alrededor del punto. Lightcraft lo lee de una miniatura de 512 px, donde un
//! detalle fino ya está promediado; y pasar a sRGB los 8 bits de la vista (Display P3) se va hasta 9 niveles en un color muy vivo.

use std::sync::OnceLock;

use cedar_engine::tone::{RenderBuffer, RenderData};
use lightcraft_color::perceptual::srgb_to_cielab;
use lightcraft_raster::Rgba8;
use lightcraft_raster::scope::{ColumnGrid, ScopeSpace, SkinTones, Vectorscope, Waveform, chroma};
use rayon::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use crate::VIEW_SPACE;

/// Lo que hay en un punto de la vista: la media de los 3 × 3 píxeles de alrededor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Punto {
    pub srgb: [u8; 3],
    pub lab: [f32; 3],
    /// Dónde cae en el dibujo del vectorscopio, de 0 a 1 desde arriba a la izquierda.
    pub vector: [f32; 2],
}

/// Lo que la película quita de luz en un punto, por canal, sobre lo que quita su base (la película sin exponer).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Densidad {
    pub sobre_base: [f64; 3],
    /// Menos de lo que se distingue de la película sin exponer en los tres canales: ahí no hay foto.
    pub sin_imagen: bool,
    /// La base la ha elegido quien revela; si no, es la que se ve en el borde del escaneo.
    pub elegida: bool,
}

/// Las filas y columnas del dibujo de cada canal de la forma de onda, y lo que los separa.
pub const ONDA: (usize, usize) = (256, 128);
pub const HUECO: usize = 6;
/// Los píxeles que se miran como mucho para un medidor: con cuatro veces más, el dibujo es el mismo y tarda más.
const MUESTRA: f64 = 400_000.0;
/// El fondo del dibujo, el del histograma.
const FONDO: u8 = 26;

fn a_srgb() -> &'static [[f32; 3]; 3] {
    static M: OnceLock<[[f32; 3]; 3]> = OnceLock::new();
    M.get_or_init(|| VIEW_SPACE.rgb_space().to_space(&lightcraft_color::SRGB).to_f32())
}

fn ocho(v: f32) -> u8 {
    (v * 255.0).round() as u8
}

/// Lo que se revela alrededor de un punto para leerlo, en píxeles de una vista de `largo` de lado mayor: lo que miran la textura, el
/// enfoque, las luces o las sombras para decidirlo. Con un 5 % el valor es el del revelado entero (con uno, las luces se van).
pub(crate) fn margen(largo: usize) -> usize {
    (largo / 20).clamp(16, 512)
}

/// Lo que hay en un punto, de la media de los píxeles de alrededor (sRGB codificado, de 0 a 1).
pub(crate) fn punto(media: [f32; 3]) -> Punto {
    let srgb = media.map(ocho);
    Punto { srgb, lab: srgb_to_cielab(media), vector: Vectorscope::plot_position(chroma(srgb)) }
}

/// Una muestra pareja de la vista de 8 bits, en sRGB.
pub(crate) fn muestra(vista: &RenderBuffer) -> Rgba8 {
    let (w, h) = (vista.width as usize, vista.height as usize);
    let RenderData::U8(v) = &vista.data else { return Rgba8::new(0, 0) };
    let k = ((w as f64 * h as f64 / MUESTRA).sqrt().ceil() as usize).max(1);
    // Lineal → sRGB de 8 bits, por tabla: con 2¹⁶ casillas, la más estrecha de sus 256 salidas ocupa veinte.
    static TABLA: OnceLock<Vec<u8>> = OnceLock::new();
    let tabla = TABLA.get_or_init(|| {
        (0..=u16::MAX).map(|i| ocho(lightcraft_color::transfer::linear_to_srgb(f32::from(i) / 65_535.0))).collect()
    });
    static LUZ: OnceLock<[f32; 256]> = OnceLock::new();
    let luz = LUZ.get_or_init(|| std::array::from_fn(|i| VIEW_SPACE.trc().decode(i as f32 / 255.0)));
    let m = a_srgb();
    let mut out = Rgba8::new(w.div_ceil(k), h.div_ceil(k));
    let ancho = out.width.max(1);
    out.data.par_chunks_mut(ancho).enumerate().for_each(|(y, fila)| {
        let origen = &v[y * k * w * 4..][..w * 4];
        for (x, px) in fila.iter_mut().enumerate() {
            // Cada fila empieza una más allá, para no ver un dibujo repetido siempre en la misma fase (como Lightcraft).
            let p = &origen[(x * k + y % k).min(w - 1) * 4..][..3];
            let lin = [luz[p[0] as usize], luz[p[1] as usize], luz[p[2] as usize]];
            let [r, g, b] = m.map(|f| {
                let v = f[0] * lin[0] + f[1] * lin[1] + f[2] * lin[2];
                tabla[(v.clamp(0.0, 1.0) * 65_535.0).round() as usize]
            });
            *px = [r, g, b, 255];
        }
    });
    out
}

/// Lo que se ve de una casilla de la forma de onda según la parte de su columna que cae en ella (`waveform::opacity` de
/// Lightcraft, con su ganancia de siempre).
fn opacidad(densidad: f32) -> f32 {
    densidad.clamp(0.0, 1.0).sqrt() * 0.95
}

fn sobre_fondo(color: [u8; 3], alfa: f32) -> [u8; 4] {
    let [r, g, b] =
        color.map(|c| (f32::from(FONDO) + (f32::from(c) - f32::from(FONDO)) * alfa.clamp(0.0, 1.0)).round() as u8);
    [r, g, b, 255]
}

fn lienzo(w: usize, h: usize, px: Vec<[u8; 4]>) -> RenderBuffer {
    RenderBuffer { width: w as u32, height: h as u32, channels: 4, data: RenderData::U8(px.into_flattened()) }
}

/// El dibujo de la forma de onda: el rojo, el verde y el azul, uno al lado de otro. En cada uno, de izquierda a derecha la foto y
/// de abajo arriba sus valores, de 0 a 255.
pub fn dibujar_onda(o: &Waveform) -> RenderBuffer {
    let (alto, ancho) = ONDA;
    let w = 3 * ancho + 2 * HUECO;
    let mut px = vec![[FONDO, FONDO, FONDO, 255]; w * alto];
    let tonos = [[255, 92, 84], [96, 224, 110], [92, 148, 255]];
    for (c, (g, tono)) in [&o.red, &o.green, &o.blue].into_iter().zip(tonos).enumerate() {
        for y in 0..alto {
            for x in 0..ancho {
                let d = densidad(g, x, y);
                if d > 0.0 {
                    px[y * w + c * (ancho + HUECO) + x] = sobre_fondo(tono, opacidad(d));
                }
            }
        }
    }
    lienzo(w, alto, px)
}

/// Lo más denso de las casillas de `g` que caen en la (`x`, `y`) del dibujo.
fn densidad(g: &ColumnGrid, x: usize, y: usize) -> f32 {
    let (alto, ancho) = ONDA;
    let tramo = |i: usize, n: usize, de: usize| (i * de / n)..((i + 1) * de).div_ceil(n).max(i * de / n + 1).min(de);
    let filas = tramo(y, alto, g.levels);
    filas
        .flat_map(|f| tramo(x, ancho, g.columns).map(move |c| f * g.columns + c))
        .map(|i| g.density(i))
        .fold(0.0, f32::max)
}

/// El dibujo del vectorscopio: el centro es gris, el ángulo el tono y la distancia lo vivo que es. Cada punto, con el color de los
/// píxeles que caen en él, aclarado para que se vea (`vectorscope::trace_color` de Lightcraft).
pub fn dibujar_vectorscopio(v: &Vectorscope) -> RenderBuffer {
    let tope = (1.0 + v.peak() as f32).ln().max(1e-6);
    let px = (0..v.size * v.size)
        .map(|i| match v.mean_color(i) {
            None => [FONDO, FONDO, FONDO, 255],
            Some(c) => sobre_fondo(tinta(c), 0.35 + 0.65 * (1.0 + v.counts[i] as f32).ln() / tope),
        })
        .collect();
    lienzo(v.size, v.size, px)
}

fn tinta(rgb: [u8; 3]) -> [u8; 3] {
    let c = chroma(rgb);
    let v = rgb.map(|v| f32::from(v) / 255.0);
    let tope = v[0].max(v[1]).max(v[2]).max(1e-3);
    let gris = (1.0 - c[0].hypot(c[1]) / 0.06).clamp(0.0, 1.0);
    v.map(|v| ocho((v / tope * 0.75 + 0.25) * (1.0 - gris) + 0.86 * gris))
}

/// Lo que se dibuja encima de los medidores: dónde caen los seis colores puros y la línea de la piel en el vectorscopio, y dónde
/// empieza y acaba cada canal en la forma de onda. Todo de 0 a 1.
pub fn guias() -> Value {
    let nombres = ["R", "Mg", "B", "Cy", "G", "Yl"];
    let colores: Vec<Value> = nombres
        .iter()
        .zip(ScopeSpace::SRGB.targets())
        .map(|(n, c)| json!({"nombre": n, "en": Vectorscope::plot_position(c)}))
        .collect();
    let a = SkinTones::CENTER.to_radians();
    let piel = Vectorscope::plot_position([Vectorscope::REACH * a.cos(), Vectorscope::REACH * a.sin()]);
    let w = (3 * ONDA.1 + 2 * HUECO) as f64;
    let canales: Vec<[f64; 2]> =
        (0..3).map(|c| (c * (ONDA.1 + HUECO)) as f64).map(|x| [x / w, (x + ONDA.1 as f64) / w]).collect();
    json!({"colores": colores, "piel": piel, "canales": canales})
}
