//! B1 de la beta: el negativo color (C-41) contra su respuesta conocida.
//!
//! La ficha, el montaje y los criterios (K1c–K6c, P1c, D0 y los controles C1–C4) están en `docs/RESEARCH.md` y se
//! escribieron antes que este código (commit 9b38635). Es la prueba del negativo B/N (`negativo_bn.rs`) con tres canales:
//! cada capa con su γ y su `D_min` (la máscara naranja), escrita como lo daría un escáner (TIFF RGB de 16 bits con su
//! perfil) y revelada por la sesión entera: entrada, medida, Lightcraft y vista Display P3 de 16 bits, que se lee en sRGB
//! lineal, los primarios en que convierte Lightcraft.

use std::sync::atomic::AtomicBool;

use cedar_develop::{ASPECTOS, BALANCES, COLOUR_PRESET, DEFAULT_BORDER, Develop, Document, Interpretation, Session};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::{srgb_linear_profile, srgb_profile};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use proptest::prelude::*;

/// La tolerancia de K1c, K2c, K4c y P1c en lineal, con su presupuesto de error (ficha).
const TOL: f64 = 0.03;
/// La de D0: cuánto puede apartarse de sí misma la respuesta esperada revelada como digital.
const TOL_D0: f64 = 0.01;
/// Los parches neutros, en pasos sobre `H₀` (los del B/N).
const PARCHES: [f64; 10] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 7.5];
/// Los parches de color sobre un gris de 4 pasos: rojo, verde, azul suben un paso su canal; cian, magenta, amarillo bajan
/// uno el suyo.
const COLORES: [[f64; 3]; 6] =
    [[5.0, 4.0, 4.0], [4.0, 5.0, 4.0], [4.0, 4.0, 5.0], [3.0, 4.0, 4.0], [4.0, 3.0, 4.0], [4.0, 4.0, 3.0]];
/// De cada parche de color, el canal que cambia y si sube.
const CAMBIO: [(usize, bool); 6] = [(0, true), (1, true), (2, true), (0, false), (1, false), (2, false)];
const LOG10_2: f64 = std::f64::consts::LOG10_2;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Codificacion {
    Srgb,
    Lineal,
    /// El escaneo lineal sin perfil: el motor lo lee como sRGB (C1).
    LinealSinPerfil,
}

#[derive(Clone, Copy, Debug)]
struct Pelicula {
    gamma: [f64; 3],
    d_min: [f64; 3],
    /// Lo que lee el escáner, en lineal, del canal más claro de la base.
    base: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Zona {
    Margen,
    Rampa,
    /// La mitad de la rampa, teñida de verde (C4).
    Verde,
    Neutro(usize),
    Color(usize),
    Sombra,
    Grano,
}

/// Un negativo sintético: por píxel, su zona, la exposición que la recta de cada capa le atribuye y el ruido de su grano.
struct Negativo {
    w: usize,
    h: usize,
    zona: Vec<Zona>,
    densidad: Vec<[f64; 3]>,
    /// `log2(H/H₀)` de cada canal según la recta, ≥ 0.
    pasos: Vec<[f64; 3]>,
    /// El ruido de densidad de cada capa (sólo en el grano).
    ruido: Vec<[f64; 3]>,
    pelicula: Pelicula,
}

fn azar(estado: &mut u64) -> f64 {
    *estado ^= *estado << 13;
    *estado ^= *estado >> 7;
    *estado ^= *estado << 17;
    (*estado >> 11) as f64 / (1u64 << 53) as f64
}

fn gauss(estado: &mut u64) -> f64 {
    let (u, v) = (azar(estado).max(1e-12), azar(estado));
    (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
}

fn negativo(w: usize, h: usize, rango: f64, p: Pelicula, verde: bool) -> Negativo {
    let (x0, x1) = ((w as f64 * 0.05) as usize, w - (w as f64 * 0.05) as usize);
    let (y0, y1) = ((h as f64 * 0.05) as usize, h - (h as f64 * 0.05) as usize);
    let mut semilla = 0x9E37_79B9_7F4A_7C15u64;
    let mut n = Negativo { w, h, zona: vec![], densidad: vec![], pasos: vec![], ruido: vec![], pelicula: p };
    for y in 0..h {
        for x in 0..w {
            let fy = y as f64 / h as f64;
            let dentro = (x0..x1).contains(&x) && (y0..y1).contains(&y);
            let (zona, l) = if !dentro {
                (Zona::Margen, [0.0; 3])
            } else if fy < 0.60 {
                let r = rango * (x - x0) as f64 / (x1 - x0 - 1) as f64;
                if verde && fy < 0.50 {
                    (Zona::Verde, [(r - 1.0).max(0.0), (r + 1.0).min(rango), (r - 1.0).max(0.0)])
                } else {
                    (Zona::Rampa, [r; 3])
                }
            } else if fy < 0.72 {
                let i = ((x - x0) * PARCHES.len() / (x1 - x0)).min(PARCHES.len() - 1);
                (Zona::Neutro(i), [PARCHES[i]; 3])
            } else if fy < 0.80 {
                let i = ((x - x0) * COLORES.len() / (x1 - x0)).min(COLORES.len() - 1);
                (Zona::Color(i), COLORES[i])
            } else if x < w / 2 {
                (Zona::Sombra, [0.0; 3])
            } else {
                (Zona::Grano, [4.0; 3])
            };
            let mut ruido = [0.0; 3];
            if zona == Zona::Grano {
                ruido = [0.01 * gauss(&mut semilla), 0.01 * gauss(&mut semilla), 0.01 * gauss(&mut semilla)];
            }
            let d: [f64; 3] = std::array::from_fn(|c| p.d_min[c] + p.gamma[c] * LOG10_2 * l[c] + ruido[c]);
            n.zona.push(zona);
            n.densidad.push(d);
            n.pasos.push(std::array::from_fn(|c| ((d[c] - p.d_min[c]) / (p.gamma[c] * LOG10_2)).max(0.0)));
            n.ruido.push(ruido);
        }
    }
    n
}

fn srgb_encode(v: f64) -> f64 {
    if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

fn srgb_decode(v: f64) -> f64 {
    if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// El escaneo en luz lineal (primarios sRGB): el canal más claro de la base cae en `pelicula.base`.
fn lineal(n: &Negativo, i: usize) -> [f64; 3] {
    let clara = n.pelicula.d_min.iter().copied().fold(f64::INFINITY, f64::min);
    std::array::from_fn(|c| (n.pelicula.base * 10f64.powf(-(n.densidad[i][c] - clara))).clamp(0.0, 1.0))
}

fn q16(v: f64) -> u16 {
    (v.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// Un TIFF RGB de 16 bits con `icc`, de valores ya codificados.
fn tiff_rgb(w: usize, h: usize, v: impl Iterator<Item = [f64; 3]>, icc: &[u8]) -> Vec<u8> {
    let datos: Vec<u16> = v.flat_map(|p| [q16(p[0]), q16(p[1]), q16(p[2]), u16::MAX]).collect();
    let buf = RenderBuffer { width: w as u32, height: h as u32, channels: 4, data: RenderData::U16(datos) };
    encode(&buf, icc, ExportFormat::Tiff16).unwrap()
}

/// El fichero que daría el escáner.
fn tiff(n: &Negativo, c: Codificacion) -> Vec<u8> {
    let total = n.w * n.h;
    match c {
        Codificacion::Srgb => tiff_rgb(n.w, n.h, (0..total).map(|i| lineal(n, i).map(srgb_encode)), &srgb_profile()),
        Codificacion::Lineal => tiff_rgb(n.w, n.h, (0..total).map(|i| lineal(n, i)), &srgb_linear_profile()),
        Codificacion::LinealSinPerfil => {
            let v: Vec<u16> = (0..total).flat_map(|i| lineal(n, i).map(q16)).collect();
            let mut out = std::io::Cursor::new(Vec::new());
            let mut e = tiff::encoder::TiffEncoder::new(&mut out).unwrap();
            e.write_image::<tiff::encoder::colortype::RGB16>(n.w as u32, n.h as u32, &v).unwrap();
            out.into_inner()
        }
    }
}

/// Si un píxel cae en el área que mide Lightcraft (el borde del 8 % fuera).
fn medido(n: &Negativo, i: usize) -> bool {
    let (bx, by) = ((n.w as f32 * DEFAULT_BORDER as f32) as usize, (n.h as f32 * DEFAULT_BORDER as f32) as usize);
    let (x, y) = (i % n.w, i / n.w);
    (bx..n.w - bx).contains(&x) && (by..n.h - by).contains(&y)
}

/// Los pasos del negro y del blanco de cada canal: los cuantiles 0,3 % y 99,7 % de su exposición en el área medida.
fn negro_y_blanco(n: &Negativo) -> [(f64, f64); 3] {
    std::array::from_fn(|c| {
        let mut v: Vec<f64> = (0..n.pasos.len()).filter(|&i| medido(n, i)).map(|i| n.pasos[i][c]).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let q = |p: f64| v[((p * v.len() as f64).ceil() as usize).clamp(1, v.len()) - 1];
        (q(0.003), q(0.997))
    })
}

/// La respuesta conocida de K1c en un canal: `(H − H_negro)/(H_blanco − H_negro)`, acotada a 0..1.
fn esperado(n: &Negativo, i: usize, c: usize, nb: &[(f64, f64); 3]) -> f64 {
    let (lb, lw) = nb[c];
    ((n.pasos[i][c].exp2() - lb.exp2()) / (lw.exp2() - lb.exp2())).clamp(0.0, 1.0)
}

/// De RGB lineal a XYZ, por los primarios y el blanco (x, y).
fn a_xyz(p: [[f64; 2]; 3], blanco: [f64; 2]) -> [[f64; 3]; 3] {
    let col = |x: f64, y: f64| [x / y, 1.0, (1.0 - x - y) / y];
    let (r, g, b) = (col(p[0][0], p[0][1]), col(p[1][0], p[1][1]), col(p[2][0], p[2][1]));
    let m = [[r[0], g[0], b[0]], [r[1], g[1], b[1]], [r[2], g[2], b[2]]];
    let s = por(&inversa(&m), col(blanco[0], blanco[1]));
    std::array::from_fn(|f| std::array::from_fn(|c| m[f][c] * s[c]))
}

fn inversa(m: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let c = |a: usize, b: usize, d: usize, e: usize| m[a][b] * m[d][e] - m[a][e] * m[d][b];
    [
        [c(1, 1, 2, 2) / det, -c(0, 1, 2, 2) / det, c(0, 1, 1, 2) / det],
        [-c(1, 0, 2, 2) / det, c(0, 0, 2, 2) / det, -c(0, 0, 1, 2) / det],
        [c(1, 0, 2, 1) / det, -c(0, 0, 2, 1) / det, c(0, 0, 1, 1) / det],
    ]
}

fn por(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|f| m[f][0] * v[0] + m[f][1] * v[1] + m[f][2] * v[2])
}

fn producto(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    std::array::from_fn(|f| std::array::from_fn(|c| (0..3).map(|k| a[f][k] * b[k][c]).sum()))
}

/// De Display P3 lineal a sRGB lineal (los dos con blanco D65).
fn p3_a_srgb() -> [[f64; 3]; 3] {
    let d65 = [0.3127, 0.3290];
    let srgb = a_xyz([[0.64, 0.33], [0.30, 0.60], [0.15, 0.06]], d65);
    let p3 = a_xyz([[0.680, 0.320], [0.265, 0.690], [0.150, 0.060]], d65);
    producto(&inversa(&srgb), &p3)
}

/// El positivo revelado por la sesión: las muestras de 16 bits de la vista (RGB) y el positivo en sRGB lineal.
struct Positivo {
    rgb: Vec<[u16; 3]>,
    lin: Vec<[f64; 3]>,
}

fn leer(r: &cedar_develop::Rendered<'_>) -> Positivo {
    let RenderData::U16(v) = &r.buffer.data else { panic!("la vista de 16 bits") };
    let m = p3_a_srgb();
    let rgb: Vec<[u16; 3]> = v.as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]]).collect();
    let lin = rgb.iter().map(|p| por(&m, p.map(|c| srgb_decode(c as f64 / 65535.0)))).collect();
    Positivo { rgb, lin }
}

#[derive(Clone, Copy, Debug)]
enum Modo {
    /// K1c: tono lineal, color identidad, «Color de la escena» y el rango de la escena.
    Lineal,
    /// Lo que dan los autores por defecto (Standard, Simple, «Neutral», borde 8 %).
    Autores,
    /// Los de los autores con «Color de la escena» (C4).
    AutoresEscena,
    /// Sin medir: la base típica de Standard (C3).
    SinMedir,
}

fn revelar(n: &Negativo, c: Codificacion, modo: Modo) -> Positivo {
    let s = Session::from_bytes(&tiff(n, c)).unwrap();
    let mut doc = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    if matches!(modo, Modo::Lineal | Modo::AutoresEscena) {
        doc.interpretation.negative.as_mut().unwrap().measure_neutral = false;
    }
    if !matches!(modo, Modo::SinMedir) {
        doc = s.measure_negative(&doc, DEFAULT_BORDER).unwrap();
    }
    if let Modo::Lineal = modo {
        let nb = negro_y_blanco(n);
        let neg = doc.interpretation.negative.as_mut().unwrap();
        neg.advanced = true;
        neg.tone = "linear".into();
        neg.look = "neutral".into();
        neg.range = nb[1].1 - nb[1].0;
    }
    let no = AtomicBool::new(false);
    let r = s.render(&Document::from(doc), RenderRequest { max_side: 0, bits: 16, clip_overlay: false }, &no).unwrap();
    assert_eq!((r.buffer.width as usize, r.buffer.height as usize), (n.w, n.h));
    leer(&r)
}

/// El mayor error de K1c en la escena: (error, zona, canal, pasos).
fn error_k1c(n: &Negativo, p: &Positivo) -> (f64, Zona, usize, f64) {
    let nb = negro_y_blanco(n);
    let mut peor = (0.0, Zona::Margen, 0, 0.0);
    for i in 0..n.pasos.len() {
        for c in 0..3 {
            let e = (p.lin[i][c] - esperado(n, i, c, &nb)).abs();
            if e > peor.0 {
                peor = (e, n.zona[i], c, n.pasos[i][c]);
            }
        }
    }
    peor
}

/// La media de cada canal (sRGB lineal) de los píxeles de una zona.
fn media(n: &Negativo, p: &Positivo, z: Zona) -> [f64; 3] {
    let v: Vec<[f64; 3]> = (0..n.zona.len()).filter(|&i| n.zona[i] == z).map(|i| p.lin[i]).collect();
    assert!(!v.is_empty(), "{z:?} sin píxeles");
    std::array::from_fn(|c| v.iter().map(|x| x[c]).sum::<f64>() / v.len() as f64)
}

/// K4c: el mayor `|R − G|` o `|G − B|` de la media de los diez parches neutros.
fn tinte_neutros(n: &Negativo, p: &Positivo) -> f64 {
    (0..PARCHES.len())
        .map(|i| {
            let m = media(n, p, Zona::Neutro(i));
            (m[0] - m[1]).abs().max((m[1] - m[2]).abs())
        })
        .fold(0.0, f64::max)
}

/// La máscara de Standard de Lightcraft (sRGB 0,80 / 0,52 / 0,36) como `D_min` de cada capa.
fn mascara_standard() -> [f64; 3] {
    [0.80, 0.52, 0.36].map(|v| -srgb_decode(v).log10())
}

fn pelicula(gamma: [f64; 3]) -> Pelicula {
    Pelicula { gamma, d_min: mascara_standard(), base: 0.9 }
}

const IGUALES: [f64; 3] = [0.6; 3];
const PORTRA: [f64; 3] = [0.56, 0.58, 0.60];
const SEPARADAS: [f64; 3] = [0.50, 0.65, 0.80];

/// El blanco de la vista de 16 bits (el del B/N): el código que da la sesión a un blanco digital con el revelado neutro.
fn blanco_de_la_vista() -> u16 {
    let v = (0..64 * 64).map(|_| [1.0; 3]);
    let s = Session::from_bytes(&tiff_rgb(64, 64, v, &srgb_profile())).unwrap();
    let no = AtomicBool::new(false);
    let req = RenderRequest { max_side: 0, bits: 16, clip_overlay: false };
    let p = leer(&s.render(&Document::from(Develop::neutral()), req, &no).unwrap());
    assert!(p.rgb[1][1] > 65000 && p.rgb[1][0] == p.rgb[1][1] && p.rgb[1][1] == p.rgb[1][2], "{:?}", p.rgb[1]);
    p.rgb[1][1]
}

#[test]
fn d0_la_respuesta_esperada_revelada_como_digital_es_ella_misma() {
    let n = negativo(400, 300, 8.0, pelicula(SEPARADAS), false);
    let nb = negro_y_blanco(&n);
    let esperada: Vec<[f64; 3]> =
        (0..n.pasos.len()).map(|i| std::array::from_fn(|c| esperado(&n, i, c, &nb))).collect();
    let s =
        Session::from_bytes(&tiff_rgb(n.w, n.h, esperada.iter().map(|p| p.map(srgb_encode)), &srgb_profile())).unwrap();
    let no = AtomicBool::new(false);
    let req = RenderRequest { max_side: 0, bits: 16, clip_overlay: false };
    let p = leer(&s.render(&Document::from(Develop::neutral()), req, &no).unwrap());
    let e = (0..esperada.len())
        .flat_map(|i| (0..3).map(move |c| (i, c)))
        .map(|(i, c)| (p.lin[i][c] - esperada[i][c]).abs());
    let max = e.fold(0.0, f64::max);
    eprintln!("D0: la esperada revelada como digital se aparta {max:.4} de sí misma");
    assert!(max <= TOL_D0, "D0: {max:.4}");
}

#[test]
fn k1c_k4c_k6c_la_respuesta_conocida_en_tres_peliculas_y_dos_codificaciones() {
    for (nombre, gamma) in [("iguales", IGUALES), ("Portra 160", PORTRA), ("separadas", SEPARADAS)] {
        let n = negativo(400, 300, 8.0, pelicula(gamma), false);
        for c in [Codificacion::Srgb, Codificacion::Lineal] {
            let p = revelar(&n, c, Modo::Lineal);
            let (e, zona, canal, pasos) = error_k1c(&n, &p);
            let tinte = tinte_neutros(&n, &p);
            eprintln!("K1c {nombre} {c:?}: {e:.4} (canal {canal}, {zona:?}, {pasos:.2} pasos); K4c {tinte:.4}");
            assert!(e <= TOL, "K1c {nombre} {c:?}: {e:.4} en el canal {canal} de {zona:?} a {pasos:.2} pasos");
            assert!(tinte <= TOL, "K4c {nombre} {c:?}: {tinte:.4}");
            for (i, (canal, sube)) in CAMBIO.iter().enumerate() {
                let m = media(&n, &p, Zona::Color(i));
                let otros = (0..3).filter(|k| k != canal).map(|k| m[k]);
                let ok =
                    if *sube { otros.clone().all(|v| m[*canal] > v) } else { otros.clone().all(|v| m[*canal] < v) };
                assert!(ok, "K6c {nombre} {c:?}: el parche {i} ({:?}) sale {m:?}", COLORES[i]);
            }
        }
    }
}

#[test]
fn k2c_la_mascara_y_las_gammas_se_cancelan_al_medir() {
    let (a, b) =
        (negativo(400, 300, 8.0, pelicula(IGUALES), false), negativo(400, 300, 8.0, pelicula(SEPARADAS), false));
    let (pa, pb) = (revelar(&a, Codificacion::Lineal, Modo::Lineal), revelar(&b, Codificacion::Lineal, Modo::Lineal));
    let max =
        pa.lin.iter().zip(&pb.lin).flat_map(|(x, y)| (0..3).map(move |c| (x[c] - y[c]).abs())).fold(0.0, f64::max);
    eprintln!("K2c: diferencia máxima entre γ iguales y separadas: {max:.4}");
    assert!(max <= TOL, "K2c: {max:.4}");
}

fn correlacion(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let cov: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
    let (va, vb): (f64, f64) = (a.iter().map(|x| (x - ma).powi(2)).sum(), b.iter().map(|y| (y - mb).powi(2)).sum());
    cov / (va * vb).sqrt()
}

#[test]
fn k3c_k4c_k5c_sin_recortes_falsos_neutro_y_con_el_grano_con_los_ajustes_de_los_autores() {
    let tope = blanco_de_la_vista();
    for c in [Codificacion::Srgb, Codificacion::Lineal] {
        let n = negativo(400, 300, 8.0, pelicula(PORTRA), false);
        let p = revelar(&n, c, Modo::Autores);
        let area: Vec<usize> = (0..n.pasos.len()).filter(|&i| medido(&n, i)).collect();
        for canal in 0..3 {
            let negros = area.iter().filter(|&&i| n.pasos[i][canal] > 0.0 && p.rgb[i][canal] == 0).count();
            let blancos = area.iter().filter(|&&i| p.rgb[i][canal] >= tope).count();
            let (pn, pb) = (100.0 * negros as f64 / area.len() as f64, 100.0 * blancos as f64 / area.len() as f64);
            eprintln!("K3c {c:?} canal {canal}: {pn:.3} % con detalle en 0, {pb:.3} % en el blanco ({tope})");
            assert!(pn <= 0.5 && pb <= 0.5, "K3c {c:?} canal {canal}: {pn:.3} % en 0, {pb:.3} % en el blanco");
        }
        let tinte = tinte_neutros(&n, &p);
        eprintln!("K4c, los de los autores, {c:?}: {tinte:.4}");
        assert!(tinte <= TOL, "K4c con los ajustes de los autores {c:?}: {tinte:.4}");
        let grano: Vec<usize> = (0..n.zona.len()).filter(|&i| n.zona[i] == Zona::Grano).collect();
        for canal in 0..3 {
            let r = correlacion(
                &grano.iter().map(|&i| n.ruido[i][canal]).collect::<Vec<_>>(),
                &grano.iter().map(|&i| p.lin[i][canal]).collect::<Vec<_>>(),
            );
            eprintln!("K5c {c:?} canal {canal}: r = {r:.4}");
            assert!(r.abs() >= 0.99, "K5c {c:?} canal {canal}: r = {r:.4}");
        }
    }
}

#[test]
fn c1_un_escaneo_lineal_leido_como_srgb_no_pasa_k1c() {
    let n = negativo(400, 300, 8.0, pelicula(PORTRA), false);
    let p = revelar(&n, Codificacion::LinealSinPerfil, Modo::Lineal);
    let (e, zona, canal, pasos) = error_k1c(&n, &p);
    eprintln!("C1: {e:.4} (canal {canal}, {zona:?}, {pasos:.2} pasos)");
    assert!(e > TOL, "C1: el escaneo lineal leído como sRGB pasa K1c ({e:.4}): la prueba no ve la codificación");
}

#[test]
fn c3_sin_medir_y_con_otra_mascara_los_neutros_salen_tenidos() {
    let mut p = pelicula(SEPARADAS);
    p.d_min[2] = 1.1;
    let n = negativo(400, 300, 8.0, p, false);
    let pos = revelar(&n, Codificacion::Srgb, Modo::SinMedir);
    let tinte = tinte_neutros(&n, &pos);
    eprintln!("C3: sin medir, el tinte de los neutros es {tinte:.4}");
    assert!(
        tinte > TOL,
        "C3: sin medir y con otra máscara los neutros salen neutros ({tinte:.4}): K4c no ve una máscara mal quitada"
    );
}

#[test]
fn controles_sin_aceptacion_inversion_simple_y_escena_verde() {
    // C2: la inversión simple de lo codificado (candidato A), contra la respuesta conocida.
    let n = negativo(400, 300, 8.0, pelicula(PORTRA), false);
    let nb = negro_y_blanco(&n);
    let (mut max, mut suma, mut cuantos) = (0.0f64, 0.0, 0usize);
    for i in 0..n.pasos.len() {
        let v = lineal(&n, i);
        for (c, vc) in v.iter().enumerate() {
            let e = (srgb_decode(1.0 - srgb_encode(*vc)) - esperado(&n, i, c, &nb)).abs();
            (max, suma, cuantos) = (max.max(e), suma + e, cuantos + 1);
        }
    }
    eprintln!("C2: la inversión simple se aparta {max:.4} como mucho y {:.4} de media", suma / cuantos as f64);
    // C4: media escena verde, con «Neutral» (los autores) y con «Color de la escena».
    let n = negativo(400, 300, 8.0, pelicula(PORTRA), true);
    for modo in [Modo::Autores, Modo::AutoresEscena] {
        let p = revelar(&n, Codificacion::Srgb, modo);
        let m = media(&n, &p, Zona::Neutro(5));
        eprintln!(
            "C4 {modo:?}: el parche neutro de 4 pasos sale {m:.4?} (verde − media de rojo y azul {:+.4})",
            m[1] - (m[0] + m[2]) / 2.0
        );
    }
}

/// La sesión de un negativo y su documento con los ajustes de los autores, medido.
fn medido_autores(n: &Negativo) -> (Session, Develop) {
    let s = Session::from_bytes(&tiff(n, Codificacion::Srgb)).unwrap();
    let doc = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    let doc = s.measure_negative(&doc, DEFAULT_BORDER).unwrap();
    (s, doc)
}

fn revelar_doc(s: &Session, d: &Develop) -> Positivo {
    let no = AtomicBool::new(false);
    leer(
        &s.render(&Document::from(d.clone()), RenderRequest { max_side: 0, bits: 16, clip_overlay: false }, &no)
            .unwrap(),
    )
}

/// El tinte de la media de una zona: el mayor de `|R − G|` y `|G − B|`.
fn tinte(m: [f64; 3]) -> f64 {
    (m[0] - m[1]).abs().max((m[1] - m[2]).abs())
}

/// K7c (añadido a la ficha antes de medirlo): el cuentagotas del gris sobre el parche de color que más se tiñe con los
/// ajustes de los autores lo deja gris.
#[test]
fn k7c_el_cuentagotas_del_gris_deja_gris_lo_que_toca() {
    let n = negativo(400, 300, 8.0, pelicula(PORTRA), false);
    let (s, doc) = medido_autores(&n);
    let antes = revelar_doc(&s, &doc);
    let (i, t0) = (0..COLORES.len())
        .map(|i| (i, tinte(media(&n, &antes, Zona::Color(i)))))
        .fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
    assert!(t0 > TOL, "el parche más teñido sólo se tiñe {t0:.4}: no prueba nada");
    // El centro del parche en la vista (sin recorte, la vista es el escaneo entero).
    let (x0, x1) = ((n.w as f64 * 0.05) as usize, n.w - (n.w as f64 * 0.05) as usize);
    let x = (x0 as f64 + (i as f64 + 0.5) * (x1 - x0) as f64 / COLORES.len() as f64) / n.w as f64;
    let gris = s.pick_negative_gray(&doc, x, 0.76).unwrap();
    let neg = gris.interpretation.negative.as_ref().unwrap();
    assert!(neg.gray.is_some() && neg.advanced, "el cuentagotas no dejó el gris o no pasó a Avanzada");
    let t1 = tinte(media(&n, &revelar_doc(&s, &gris), Zona::Color(i)));
    eprintln!("K7c: el parche {i} se tiñe {t0:.4} y, con el gris elegido en él, {t1:.4}");
    assert!(t1 <= 0.01, "K7c: tras el cuentagotas el parche {i} sigue teñido {t1:.4}");
    assert!(gris.without_negative_gray().unwrap().interpretation.negative.unwrap().gray.is_none());
    let bn = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    assert!(s.pick_negative_gray(&bn, x, 0.76).is_err(), "un punto gris en un negativo B/N");
}

/// K8c (añadido a la ficha antes de medirlo): cambiar «Medir» vuelve a medir; con «Color de la escena» el equilibrio de
/// la medida es 1, con «Neutral» no (la escena de C4, verde en la mitad).
#[test]
fn k8c_cambiar_medir_vuelve_a_medir() {
    let n = negativo(400, 300, 8.0, pelicula(PORTRA), true);
    let (s, neutro) = medido_autores(&n);
    let equilibrio = |d: &Develop| d.interpretation.negative.as_ref().unwrap().measured.unwrap().balance;
    assert!(equilibrio(&neutro).iter().any(|b| (b - 1.0).abs() > 1e-3), "{:?}", equilibrio(&neutro));
    let escena = s.with_negative_balance(&neutro, false).unwrap();
    assert!(!escena.interpretation.negative.as_ref().unwrap().measure_neutral);
    assert_eq!(equilibrio(&escena), [1.0; 3], "con «Color de la escena» no se equilibra");
    let otra_vez = s.with_negative_balance(&escena, true).unwrap();
    assert_eq!(otra_vez, neutro, "volver a «Neutral» no es el documento de antes");
    assert_eq!(s.with_negative_balance(&neutro, true).unwrap(), neutro, "lo mismo no cambia nada");
    let bn = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    assert!(s.with_negative_balance(&bn, false).is_err(), "«Medir» en un negativo B/N");
    assert!(s.with_negative_balance(&Develop::neutral(), false).is_err(), "«Medir» en un digital");
}

/// Las elecciones de la conversión (B1): las listas son las de Lightcraft; cada elección es un solo documento (la del
/// preset se guarda vacía); los presets mueven la imagen siempre, el aspecto y el balance en «Avanzada», como en Lightcraft.
#[test]
fn las_elecciones_de_la_conversion() {
    use lightcraft_pipeline::negative::film::{Look, WbPreset};
    let ids = |v: &[(&str, &str)]| v.iter().map(|x| x.0.to_string()).collect::<Vec<_>>();
    assert_eq!(ids(&ASPECTOS), Look::ALL.iter().map(|x| x.1.to_string()).collect::<Vec<_>>());
    assert_eq!(ids(&BALANCES), WbPreset::ALL.iter().map(|x| x.1.to_string()).collect::<Vec<_>>());
    for v in [&ASPECTOS[..], &BALANCES[..]] {
        let mut nombres: Vec<&str> = v.iter().map(|x| x.1).collect();
        nombres.dedup();
        assert_eq!(nombres.len(), v.len(), "nombres en español repetidos: {v:?}");
    }
    let n = negativo(200, 150, 8.0, pelicula(PORTRA), false);
    let (s, doc) = medido_autores(&n);
    assert_eq!(doc.negative_choices(), Some((COLOUR_PRESET, "neutral", "as_is")));
    let base = revelar_doc(&s, &doc).rgb;
    for p in cedar_develop::colour_presets() {
        let d = doc.with_negative_choice("preset", p).unwrap();
        assert_eq!(d.negative_choices().unwrap().0, p);
        assert_eq!(p == COLOUR_PRESET, revelar_doc(&s, &d).rgb == base, "{p}");
    }
    let av = doc.with_negative_advanced(true).unwrap();
    let base_av = revelar_doc(&s, &av).rgb;
    assert!(base_av == base, "Avanzada sin tocar nada cambia la conversión");
    for (clave, lista, del_preset) in [("look", &ASPECTOS[..], "neutral"), ("wb", &BALANCES[..], "as_is")] {
        for (id, _) in lista {
            let (d, d_av) = (doc.with_negative_choice(clave, id).unwrap(), av.with_negative_choice(clave, id).unwrap());
            if *id == del_preset {
                assert_eq!((&d, &d_av), (&doc, &av), "{clave} {id}: el del preset no se guarda vacío");
                continue;
            }
            assert!(revelar_doc(&s, &d).rgb == base, "{clave} {id} actúa en «Simple»");
            assert!(revelar_doc(&s, &d_av).rgb != base_av, "{clave} {id} no mueve la imagen en «Avanzada»");
        }
    }
    for (clave, valor) in
        [("preset", "Monochrome"), ("preset", "Portra 999"), ("look", "sepia"), ("wb", "daylight"), ("tono", "linear")]
    {
        assert!(doc.with_negative_choice(clave, valor).is_err(), "{clave} {valor} se acepta");
    }
    assert!(Develop::neutral().with_negative_choice("look", "print").is_err(), "un aspecto en un digital");
}

/// El caso que proptest encogió el 21-dic durante el desarrollo (el rojo con la máscara a 1,10 sobre los otros a 0,10, el
/// escáner a 0,6, lineal, 5 pasos): 0,0329. Repetido con el negro y el blanco exactos, 0,0056 (y 0,0009 en sRGB): era la
/// medida de Lightcraft, que daba el borde inferior de la caja del histograma (1024 cajas sobre lo codificado; con el blanco
/// a ~0,001 cada caja es un 7 % del valor). Se prueba siempre.
#[test]
fn p1c_el_caso_que_fallo_el_21_dic() {
    let p = Pelicula { gamma: [0.7727663167086551, 0.45, 0.45], d_min: [1.099, 0.1, 0.1], base: 0.6 };
    let n = negativo(200, 150, 5.0, p, false);
    let pos = revelar(&n, Codificacion::Lineal, Modo::Lineal);
    let (e, zona, canal, pasos) = error_k1c(&n, &pos);
    eprintln!("P1c, el caso del 21-dic: {e:.4} en el canal {canal} de {zona:?} a {pasos:.2} pasos");
    assert!(e <= TOL, "{e:.4} en el canal {canal} de {zona:?} a {pasos:.2} pasos");
}

proptest! {
    // Sin fichero de regresiones, como en el B/N: un caso que falle sale entero y se fija a mano como test.
    #![proptest_config(ProptestConfig { cases: 48, failure_persistence: None, ..ProptestConfig::default() })]

    /// P1c: K1c con las películas, la exposición del escáner, el rango de la escena y la codificación al azar.
    #[test]
    fn p1c_la_respuesta_conocida_con_peliculas_y_escaneres_al_azar(
        gamma in prop::array::uniform3(0.45f64..0.8),
        d_min in prop::array::uniform3(0.1f64..1.1),
        base in 0.6f64..0.98,
        rango in 5.0f64..8.0,
        es_lineal in any::<bool>(),
    ) {
        let n = negativo(200, 150, rango, Pelicula { gamma, d_min, base }, false);
        let c = if es_lineal { Codificacion::Lineal } else { Codificacion::Srgb };
        let p = revelar(&n, c, Modo::Lineal);
        let (e, zona, canal, pasos) = error_k1c(&n, &p);
        prop_assert!(e <= TOL, "P1c γ {gamma:.3?} D_min {d_min:.3?} base {base:.3} rango {rango:.2} {c:?}: {e:.4} en el canal {canal} de {zona:?} a {pasos:.2} pasos");
    }
}
