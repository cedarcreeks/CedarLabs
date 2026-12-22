//! I10: el negativo B/N contra su respuesta conocida.
//!
//! La ficha, el montaje y los criterios (K1–K5, P1 y los controles) están en `docs/RESEARCH.md` y se escribieron antes que
//! este código (commit fce9e65). Aquí se construye un negativo sintético de una escena de exposición conocida, se escribe
//! como lo daría un escáner (TIFF de 16 bits con su perfil) y se revela por la sesión entera: entrada, medida, Lightcraft
//! y vista Display P3 de 16 bits.

use std::sync::atomic::AtomicBool;

use cedar_develop::{DEFAULT_BORDER, Develop, Document, Interpretation, Session};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::{gray_profile, srgb_profile};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use proptest::prelude::*;

/// La tolerancia de K1, K2 y P1 en luminancia lineal, con su presupuesto de error (ficha).
const TOL: f64 = 0.03;
/// Los parches de la escena, en pasos sobre `H₀`.
const PARCHES: [f64; 10] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 7.5];
const LOG10_2: f64 = std::f64::consts::LOG10_2;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Codificacion {
    GrisLineal,
    GrisGamma22,
    RgbSrgb,
    /// El escaneo lineal sin perfil: el motor lo lee como sRGB (C1).
    GrisLinealSinPerfil,
}

#[derive(Clone, Copy, Debug)]
struct Pelicula {
    gamma: f64,
    d_min: f64,
    /// La base de la película en el escaneo, en luz lineal (lo fija la exposición del escáner).
    base: f64,
    /// Una película con pie (el control del pie): la densidad crece más despacio cerca de `H₀`.
    pie: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Zona {
    Margen,
    Rampa,
    Parche(usize),
    Sombra,
    Grano,
    /// Luz directa (una perforación) dentro del área medida: el control de la ficha.
    Luz,
}

/// Un negativo sintético: por píxel, su zona, la densidad y la exposición que la recta de la película le atribuye.
struct Negativo {
    w: usize,
    h: usize,
    zona: Vec<Zona>,
    densidad: Vec<f64>,
    /// `log2(H/H₀)` según la recta (lo que la conversión puede recuperar), ≥ 0.
    pasos: Vec<f64>,
    /// La exposición real de la escena en pasos sobre `H₀`; con pie, distinta de `pasos` (lo que la recta deduce).
    escena: Vec<f64>,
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

fn negativo(w: usize, h: usize, rango: f64, p: Pelicula, perforaciones: bool) -> Negativo {
    let (x0, x1) = ((w as f64 * 0.05) as usize, w - (w as f64 * 0.05) as usize);
    let (y0, y1) = ((h as f64 * 0.05) as usize, h - (h as f64 * 0.05) as usize);
    let mut semilla = 0x9E37_79B9_7F4A_7C15u64;
    let mut n = Negativo { w, h, zona: vec![], densidad: vec![], pasos: vec![], escena: vec![], pelicula: p };
    for y in 0..h {
        for x in 0..w {
            let fy = y as f64 / h as f64;
            let dentro = (x0..x1).contains(&x) && (y0..y1).contains(&y);
            let (zona, l) = if !dentro {
                (Zona::Margen, 0.0)
            } else if fy < 0.60 {
                (Zona::Rampa, rango * (x - x0) as f64 / (x1 - x0 - 1) as f64)
            } else if fy < 0.80 {
                let i = ((x - x0) * PARCHES.len() / (x1 - x0)).min(PARCHES.len() - 1);
                (Zona::Parche(i), PARCHES[i])
            } else if x < w / 2 {
                (Zona::Sombra, 0.0)
            } else {
                (Zona::Grano, 4.0)
            };
            let luz = perforaciones && (0.62..0.70).contains(&fy) && (x * 50 / w == 10 || x * 50 / w == 40);
            let recta = if p.pie { (l * l + 1.0).sqrt() - 1.0 } else { l };
            let mut d = p.d_min + p.gamma * LOG10_2 * recta;
            if zona == Zona::Grano {
                d += 0.01 * gauss(&mut semilla);
            }
            let zona = if luz { Zona::Luz } else { zona };
            if luz {
                // Luz directa: más clara que la base (densidad por debajo de la del soporte).
                d = p.d_min - (1.0f64 / p.base).log10();
            }
            n.zona.push(zona);
            n.densidad.push(d);
            n.pasos.push(((d - p.d_min) / (p.gamma * LOG10_2)).max(0.0));
            n.escena.push(l);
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

/// El escaneo en luz lineal: la base cae en `pelicula.base`.
fn lineal(n: &Negativo, i: usize) -> f64 {
    (n.pelicula.base * 10f64.powf(-(n.densidad[i] - n.pelicula.d_min))).clamp(0.0, 1.0)
}

/// El fichero que daría el escáner.
fn tiff(n: &Negativo, c: Codificacion) -> Vec<u8> {
    let q = |v: f64| (v.clamp(0.0, 1.0) * 65535.0).round() as u16;
    let total = n.w * n.h;
    match c {
        Codificacion::GrisLineal | Codificacion::GrisGamma22 => {
            let (icc, g) = if c == Codificacion::GrisLineal {
                (gray_profile("Gris lineal (prueba)", [1.0, 1.0, 0.0, 0.0, 0.0]), 1.0)
            } else {
                (gray_profile("Gris gamma 2,2 (prueba)", [2.2, 1.0, 0.0, 0.0, 0.0]), 2.2)
            };
            let v: Vec<u16> = (0..total).map(|i| q(lineal(n, i).powf(1.0 / g))).collect();
            let buf = RenderBuffer { width: n.w as u32, height: n.h as u32, channels: 1, data: RenderData::U16(v) };
            encode(&buf, &icc, ExportFormat::Tiff16).unwrap()
        }
        Codificacion::RgbSrgb => {
            let v: Vec<u16> =
                (0..total).flat_map(|i| [q(srgb_encode(lineal(n, i))); 3].into_iter().chain([u16::MAX])).collect();
            let buf = RenderBuffer { width: n.w as u32, height: n.h as u32, channels: 4, data: RenderData::U16(v) };
            encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()
        }
        Codificacion::GrisLinealSinPerfil => {
            let v: Vec<u16> = (0..total).map(|i| q(lineal(n, i))).collect();
            let mut out = std::io::Cursor::new(Vec::new());
            let mut e = tiff::encoder::TiffEncoder::new(&mut out).unwrap();
            e.write_image::<tiff::encoder::colortype::Gray16>(n.w as u32, n.h as u32, &v).unwrap();
            out.into_inner()
        }
    }
}

/// Si un píxel cae en el área que mide Lightcraft (el borde del 8 % fuera, como lo recorta `measure`).
fn medido(n: &Negativo, i: usize) -> bool {
    let (bx, by) = ((n.w as f32 * DEFAULT_BORDER as f32) as usize, (n.h as f32 * DEFAULT_BORDER as f32) as usize);
    let (x, y) = (i % n.w, i / n.w);
    (bx..n.w - bx).contains(&x) && (by..n.h - by).contains(&y)
}

/// Los pasos del negro y del blanco: los cuantiles 0,3 % y 99,7 % de la exposición en el área medida.
fn negro_y_blanco(n: &Negativo) -> (f64, f64) {
    cuantilas(n, &n.pasos)
}

/// Las cuantilas de la medida (0,3 % y 99,7 % del área medida sin luz directa) sobre una magnitud por píxel.
fn cuantilas(n: &Negativo, de: &[f64]) -> (f64, f64) {
    let mut v: Vec<f64> = (0..de.len()).filter(|&i| medido(n, i) && n.zona[i] != Zona::Luz).map(|i| de[i]).collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |p: f64| v[((p * v.len() as f64).ceil() as usize).clamp(1, v.len()) - 1];
    (q(0.003), q(0.997))
}

/// La respuesta conocida de K1: `(H − H_negro)/(H_blanco − H_negro)`, acotada a 0..1.
fn esperado(n: &Negativo, i: usize, (lb, lw): (f64, f64)) -> f64 {
    ((n.pasos[i].exp2() - lb.exp2()) / (lw.exp2() - lb.exp2())).clamp(0.0, 1.0)
}

enum Modo {
    /// K1: tono lineal, contraste total 0 y el rango de la escena.
    Lineal,
    /// K3: lo que dan los autores por defecto (Monochrome, Simple).
    Autores,
    /// Control positivo de K3: los de los autores con un paso de exposición de más, que tiene que recortar el blanco.
    Sobreexpuesto,
}

/// El blanco de la vista de 16 bits: el código que la misma sesión da a un blanco digital con el revelado neutro. No es
/// 65535: la curva de tono de Lightcraft (craft-libs, `ToneMap::display_hdr`) es una tabla por EV interpolada cuya muestra
/// por encima de 1 se recorta a 1, y con los ajustes neutros el blanco sale a 0,99952 en lineal (65521; medido el 15-dic).
/// Contar «en 1» como 65535 no veía ningún recorte.
fn blanco_de_la_vista() -> u16 {
    let v: Vec<u16> = (0..64 * 64).flat_map(|_| [u16::MAX; 4]).collect();
    let buf = RenderBuffer { width: 64, height: 64, channels: 4, data: RenderData::U16(v) };
    let s = Session::from_bytes(&encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap();
    let no = AtomicBool::new(false);
    let req = RenderRequest { max_side: 0, bits: 16, clip_overlay: false };
    let r = s.render(&Document::from(Develop::neutral()), req, &no).unwrap();
    let RenderData::U16(o) = &r.buffer.data else { panic!("la vista de 16 bits") };
    assert!(o[1] > 65000 && o[0] == o[1] && o[1] == o[2], "el blanco de la vista: {:?}", &o[..3]);
    o[1]
}

/// El positivo revelado por la sesión: luminancia lineal por píxel y las muestras de 16 bits de la vista (RGB).
struct Positivo {
    y: Vec<f64>,
    rgb: Vec<[u16; 3]>,
}

fn revelar(n: &Negativo, c: Codificacion, modo: Modo) -> Positivo {
    let s = Session::from_bytes(&tiff(n, c)).unwrap();
    let doc = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    let mut doc = s.measure_negative(&doc, DEFAULT_BORDER).unwrap();
    if let Modo::Lineal = modo {
        let (lb, lw) = negro_y_blanco(n);
        let neg = doc.interpretation.negative.as_mut().unwrap();
        neg.advanced = true;
        neg.tone = "linear".into();
        neg.contrast = -15.0; // el preset Monochrome suma +15
        neg.range = lw - lb;
    }
    if let Modo::Sobreexpuesto = modo {
        doc.interpretation.negative.as_mut().unwrap().exposure = 1.0;
    }
    let no = AtomicBool::new(false);
    let r = s.render(&Document::from(doc), RenderRequest { max_side: 0, bits: 16, clip_overlay: false }, &no).unwrap();
    assert_eq!((r.buffer.width as usize, r.buffer.height as usize), (n.w, n.h));
    let RenderData::U16(v) = &r.buffer.data else { panic!("la vista de 16 bits") };
    let rgb: Vec<[u16; 3]> = v.as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]]).collect();
    let y = rgb.iter().map(|p| srgb_decode(p[1] as f64 / 65535.0)).collect();
    Positivo { y, rgb }
}

/// El mayor error de K1 en la escena (todo píxel salvo la luz directa).
fn error_k1(n: &Negativo, p: &Positivo) -> (f64, Zona, f64) {
    let nb = negro_y_blanco(n);
    let mut peor = (0.0, Zona::Margen, 0.0);
    for i in 0..n.pasos.len() {
        if n.zona[i] == Zona::Luz {
            continue;
        }
        let e = (p.y[i] - esperado(n, i, nb)).abs();
        if e > peor.0 {
            peor = (e, n.zona[i], n.pasos[i]);
        }
    }
    peor
}

fn pelicula(gamma: f64) -> Pelicula {
    Pelicula { gamma, d_min: 0.25, base: 0.9, pie: false }
}

fn max_neutro(p: &Positivo) -> u16 {
    p.rgb.iter().map(|c| c[0].abs_diff(c[1]).max(c[1].abs_diff(c[2]))).max().unwrap()
}

#[test]
fn k1_k4_la_respuesta_conocida_en_tres_gammas_y_tres_codificaciones() {
    for gamma in [0.5, 0.65, 0.8] {
        let n = negativo(400, 300, 8.0, pelicula(gamma), false);
        for c in [Codificacion::GrisLineal, Codificacion::GrisGamma22, Codificacion::RgbSrgb] {
            let p = revelar(&n, c, Modo::Lineal);
            let (e, zona, pasos) = error_k1(&n, &p);
            eprintln!("K1 γ {gamma} {c:?}: error máximo {e:.4} ({zona:?}, {pasos:.2} pasos); K4 {}", max_neutro(&p));
            assert!(e <= TOL, "K1 γ {gamma} {c:?}: {e:.4} en {zona:?} a {pasos:.2} pasos");
            assert!(max_neutro(&p) <= 4, "K4 γ {gamma} {c:?}: {}", max_neutro(&p));
        }
    }
}

#[test]
fn k2_la_gamma_de_la_pelicula_se_cancela_al_medir() {
    let (a, b) = (negativo(400, 300, 8.0, pelicula(0.5), false), negativo(400, 300, 8.0, pelicula(0.8), false));
    let (pa, pb) =
        (revelar(&a, Codificacion::GrisLineal, Modo::Lineal), revelar(&b, Codificacion::GrisLineal, Modo::Lineal));
    let max = pa.y.iter().zip(&pb.y).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max);
    eprintln!("K2: diferencia máxima entre γ 0,5 y 0,8: {max:.4}");
    assert!(max <= TOL, "K2: {max:.4}");
}

#[test]
fn k3_k4_k5_sin_recortes_falsos_y_con_el_grano_con_los_ajustes_de_los_autores() {
    let tope = blanco_de_la_vista();
    for c in [Codificacion::GrisLineal, Codificacion::GrisGamma22, Codificacion::RgbSrgb] {
        let n = negativo(400, 300, 8.0, pelicula(0.65), false);
        let (lb, lw) = negro_y_blanco(&n);
        let p = revelar(&n, c, Modo::Autores);
        let area: Vec<usize> = (0..n.pasos.len()).filter(|&i| medido(&n, i)).collect();
        let negros = area.iter().filter(|&&i| n.pasos[i] > 0.0 && p.rgb[i][1] == 0).count();
        let blancos = area.iter().filter(|&&i| p.rgb[i][1] >= tope).count();
        let (fn_, fb) = (negros as f64 / area.len() as f64, blancos as f64 / area.len() as f64);
        // Cada parche entre negro y blanco, lejos de los extremos.
        let mut parches = Vec::new();
        for (k, l) in PARCHES.iter().enumerate() {
            let px: Vec<usize> = area.iter().copied().filter(|&i| n.zona[i] == Zona::Parche(k)).collect();
            let media = px.iter().map(|&i| p.y[i]).sum::<f64>() / px.len() as f64;
            parches.push(format!("{l}:{media:.3}"));
            if *l > lb && *l < lw {
                assert!(media > 0.004 && media < 0.996, "K3 {c:?}: el parche de {l} pasos sale a {media:.4}");
            }
        }
        // La rampa, en una fila del área medida: no decrece, y crece cada 0,25 pasos entre negro y blanco.
        let fila = n.h * 30 / 100;
        let rampa: Vec<usize> =
            (0..n.w).map(|x| fila * n.w + x).filter(|&i| medido(&n, i) && n.zona[i] == Zona::Rampa).collect();
        for par in rampa.windows(2) {
            assert!(
                p.rgb[par[1]][1] as i32 >= p.rgb[par[0]][1] as i32 - 4,
                "K3 {c:?}: la rampa decrece en x = {}",
                par[1] % n.w
            );
        }
        for &i in &rampa {
            if n.pasos[i] > lb && n.pasos[i] + 0.25 < lw {
                let j = rampa.iter().copied().find(|&j| n.pasos[j] >= n.pasos[i] + 0.25).unwrap();
                assert!(p.rgb[j][1] > p.rgb[i][1], "K3 {c:?}: plano entre {:.2} y {:.2} pasos", n.pasos[i], n.pasos[j]);
            }
        }
        // K5: el ruido de densidad del parche de grano sigue en el positivo.
        let grano: Vec<usize> = area.iter().copied().filter(|&i| n.zona[i] == Zona::Grano).collect();
        let r = correlacion(
            &grano.iter().map(|&i| n.densidad[i]).collect::<Vec<_>>(),
            &grano.iter().map(|&i| p.y[i]).collect::<Vec<_>>(),
        );
        eprintln!(
            "K3 {c:?}: negro {lb:.2} y blanco {lw:.2} pasos; con detalle en 0: {:.3} %; en el blanco ({tope}): {:.3} %; parches {}; K4 {}; K5 r = {r:.4}",
            fn_ * 100.0,
            fb * 100.0,
            parches.join(" "),
            max_neutro(&p)
        );
        assert!(fn_ <= 0.005 && fb <= 0.005, "K3 {c:?}: en 0 {fn_:.4}, en 1 {fb:.4}");
        assert!(max_neutro(&p) <= 4, "K4 {c:?}");
        assert!(r.abs() >= 0.99, "K5 {c:?}: r = {r:.4}");
    }
}

fn correlacion(a: &[f64], b: &[f64]) -> f64 {
    let (ma, mb) = (a.iter().sum::<f64>() / a.len() as f64, b.iter().sum::<f64>() / b.len() as f64);
    let cov: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
    let va: f64 = a.iter().map(|x| (x - ma).powi(2)).sum();
    let vb: f64 = b.iter().map(|y| (y - mb).powi(2)).sum();
    cov / (va * vb).sqrt()
}

#[test]
fn c1_un_escaneo_lineal_leido_como_srgb_no_pasa_k1() {
    let n = negativo(400, 300, 8.0, pelicula(0.65), false);
    let p = revelar(&n, Codificacion::GrisLinealSinPerfil, Modo::Lineal);
    let (e, zona, pasos) = error_k1(&n, &p);
    eprintln!("C1: un escaneo lineal leído como sRGB se aparta {e:.4} ({zona:?}, {pasos:.2} pasos)");
    assert!(e > TOL, "C1: la prueba no ve una codificación mal declarada ({e:.4})");
}

#[test]
fn k3_ve_un_recorte_de_verdad() {
    // Control positivo del contador de K3: un paso de exposición de más sobre los ajustes de los autores recorta el blanco
    // de los parches altos, y el contador tiene que verlo. El de antes (65535 exacto) se quedaba en 0 aun así.
    let tope = blanco_de_la_vista();
    let n = negativo(400, 300, 8.0, pelicula(0.65), false);
    let p = revelar(&n, Codificacion::GrisLineal, Modo::Sobreexpuesto);
    let area: Vec<usize> = (0..n.pasos.len()).filter(|&i| medido(&n, i)).collect();
    let fraccion =
        |f: &dyn Fn(u16) -> bool| area.iter().filter(|&&i| f(p.rgb[i][1])).count() as f64 / area.len() as f64;
    let (nuevo, viejo) = (fraccion(&|v| v >= tope), fraccion(&|v| v == u16::MAX));
    eprintln!(
        "K3, control positivo: blanco de la vista {tope}; con +1 paso, {:.2} % en el blanco (contando 65535, {:.2} %)",
        nuevo * 100.0,
        viejo * 100.0
    );
    assert!(nuevo > 0.005, "el contador de K3 no ve un recorte de +1 paso: {nuevo:.4}");
    assert_eq!(viejo, 0.0, "si la vista ya llega a 65535, el blanco de la vista hay que revisarlo");
}

#[test]
fn controles_sin_aceptacion_inversion_simple_pie_y_perforaciones() {
    // C2: el candidato A (invertir lo codificado y estirar entre negro y blanco), contra la misma respuesta.
    let n = negativo(400, 300, 8.0, pelicula(0.65), false);
    let nb = negro_y_blanco(&n);
    let v: Vec<f64> = (0..n.pasos.len()).map(|i| srgb_encode(lineal(&n, i))).collect();
    let lado = |l: f64| srgb_encode(n.pelicula.base * 10f64.powf(-n.pelicula.gamma * LOG10_2 * l));
    let (vb, vw) = (lado(nb.0), lado(nb.1));
    let a: Vec<f64> = v.iter().map(|x| srgb_decode(((vb - x) / (vb - vw)).clamp(0.0, 1.0))).collect();
    let (mut max, mut suma) = (0.0f64, 0.0);
    for (i, ai) in a.iter().enumerate() {
        let e = (ai - esperado(&n, i, nb)).abs();
        max = max.max(e);
        suma += e;
    }
    eprintln!("C2: la inversión simple se aparta {max:.4} como mucho y {:.4} de media", suma / n.pasos.len() as f64);
    // El pie: una película cuya densidad crece despacio cerca de H₀.
    let pie = negativo(400, 300, 8.0, Pelicula { pie: true, ..pelicula(0.65) }, false);
    let p = revelar(&pie, Codificacion::GrisLineal, Modo::Lineal);
    // La respuesta verdadera, en la exposición REAL de la escena: negro y blanco en pasos reales sobre los mismos píxeles que
    // elige la medida (la curva es monótona, así que las cuantilas de la densidad y de la escena caen en los mismos píxeles).
    let (lb, lw) = cuantilas(&pie, &pie.escena);
    let mut peor = (0.0f64, 0.0);
    let fila = (0..PARCHES.len())
        .map(|k| {
            let px: Vec<usize> = (0..pie.zona.len()).filter(|&i| pie.zona[i] == Zona::Parche(k)).collect();
            let y = px.iter().map(|&i| p.y[i]).sum::<f64>() / px.len() as f64;
            let real = ((PARCHES[k].exp2() - lb.exp2()) / (lw.exp2() - lb.exp2())).clamp(0.0, 1.0);
            if (y - real).abs() > peor.0 {
                peor = ((y - real).abs(), PARCHES[k]);
            }
            format!("{}: {y:.4} frente a {real:.4} ({:+.2} pasos)", PARCHES[k], (y / real).log2())
        })
        .collect::<Vec<_>>();
    eprintln!(
        "pie (negro {lb:.2} y blanco {lw:.2} pasos reales; parche: positivo frente a la escena, en lineal): {}; lo peor, {:.4} a {} pasos",
        fila.join("; "),
        peor.0,
        peor.1
    );
    // Perforaciones: luz directa en el 1–2 % del área medida, con los ajustes de los autores.
    let agujeros = negativo(400, 300, 8.0, pelicula(0.65), true);
    let area: Vec<usize> = (0..agujeros.zona.len()).filter(|&i| medido(&agujeros, i)).collect();
    let luz = area.iter().filter(|&&i| agujeros.zona[i] == Zona::Luz).count() as f64 / area.len() as f64;
    let p = revelar(&agujeros, Codificacion::GrisLineal, Modo::Autores);
    let sombra = area.iter().filter(|&&i| agujeros.zona[i] == Zona::Sombra).map(|&i| p.y[i]).fold(f64::MAX, f64::min);
    let sin = revelar(&negativo(400, 300, 8.0, pelicula(0.65), false), Codificacion::GrisLineal, Modo::Autores);
    let sombra_sin =
        area.iter().filter(|&&i| agujeros.zona[i] == Zona::Sombra).map(|&i| sin.y[i]).fold(f64::MAX, f64::min);
    eprintln!(
        "perforaciones en el {:.2} % del área medida: la sombra sin exponer sale a {sombra:.4} (sin ellas, {sombra_sin:.4})",
        luz * 100.0
    );
}

/// El caso que proptest encogió el 15-dic a las 23:58, durante el desarrollo (γ 0,45, `D_min` 0,1, base 0,6, 5 pasos,
/// lineal): el extremo de los cuatro rangos a la vez. Se prueba siempre, aunque la búsqueda al azar no vuelva a dar con él.
#[test]
fn p1_el_caso_que_fallo_el_15_dic() {
    let n = negativo(200, 150, 5.0, Pelicula { gamma: 0.45, d_min: 0.1, base: 0.6, pie: false }, false);
    let p = revelar(&n, Codificacion::GrisLineal, Modo::Lineal);
    let (e, zona, pasos) = error_k1(&n, &p);
    println!("P1, el caso del 15-dic: {e:.4} en {zona:?} a {pasos:.2} pasos");
    assert!(e <= TOL, "{e:.4} en {zona:?} a {pasos:.2} pasos");
}

proptest! {
    // Sin fichero de regresiones (en un test de integración proptest avisa en cada ejecución de que no encuentra lib.rs):
    // un caso que falle sale entero en el mensaje y se fija a mano como test, como `p1_el_caso_que_fallo_el_15_dic`.
    #![proptest_config(ProptestConfig { cases: 48, failure_persistence: None, ..ProptestConfig::default() })]

    /// P1: K1 con la película, la exposición del escáner, el rango de la escena y la codificación al azar.
    #[test]
    fn p1_la_respuesta_conocida_con_peliculas_y_escaneres_al_azar(
        gamma in 0.45f64..0.8,
        d_min in 0.1f64..0.45,
        base in 0.6f64..0.98,
        rango in 5.0f64..8.0,
        gamma22 in any::<bool>(),
    ) {
        let n = negativo(200, 150, rango, Pelicula { gamma, d_min, base, pie: false }, false);
        let c = if gamma22 { Codificacion::GrisGamma22 } else { Codificacion::GrisLineal };
        let p = revelar(&n, c, Modo::Lineal);
        let (e, zona, pasos) = error_k1(&n, &p);
        prop_assert!(e <= TOL, "P1 γ {gamma:.3} D_min {d_min:.3} base {base:.3} rango {rango:.2} {c:?}: {e:.4} en {zona:?} a {pasos:.2} pasos");
    }
}
