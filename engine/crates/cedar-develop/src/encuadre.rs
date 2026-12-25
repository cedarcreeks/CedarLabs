//! El trozo del escaneo que se mide (T041): el recorte tal como lo enseña el revelado, con su orientación y su giro. Portado
//! de `measure_scan` y sus dos guardas de Lightcraft (`crates/engine/src/cmd/negative.rs`, rev 8bafed2, MIT o Apache-2.0), que
//! allí son privadas. Sin corrección de lente ni perspectiva: cambian lo que se lee y no son de la película.

use std::borrow::Cow;

use cedar_engine::{Error, Result};
use lightcraft_develop::DevelopSettings;
use lightcraft_geom::{Affine, Orientation, Point, Rect};
use lightcraft_pipeline::SourceInfo;
use lightcraft_pipeline::geometry::Frame;
use lightcraft_pipeline::negative::film::MeasureOptions;
use lightcraft_raster::Rgb32f;

/// El lado mayor de un recorte girado al muestrearlo (el tope de Lightcraft).
const TOPE_LADO: f64 = 16384.0;

fn sin_pixeles() -> Error {
    Error::InvalidEdit("el recorte es demasiado pequeño para medir: no tiene píxeles al tamaño del escaneo".into())
}

/// La parte de `src` que hay dentro del recorte de `s`, a la que la medida quita después `border` de cada lado. Un recorte
/// sin píxeles, o que no toca el escaneo, es un error: medir el escaneo entero en su lugar daría otro número sin decirlo.
pub(crate) fn a_medir<'a>(src: &'a Rgb32f, s: &DevelopSettings, border: f64) -> Result<Cow<'a, Rgb32f>> {
    let g = &s.crop.geometry;
    if g.angle.is_finite() && g.angle != 0.0 {
        return girado(src, s, border).map(Cow::Owned);
    }
    let o = match s.orientation {
        Orientation::Normal => Cow::Borrowed(src),
        otra => Cow::Owned(src.oriented(otra)),
    };
    let r = g.rect;
    let (w, h) = (o.width as f64, o.height as f64);
    if ![r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite()) || r.is_empty() {
        return Ok(o);
    }
    // Se mira lo que mide antes de redondear los extremos: medio píxel no es un recorte.
    let mide = |a: f64, b: f64, n: f64| (b.clamp(0.0, 1.0) - a.clamp(0.0, 1.0)) * n;
    if mide(r.x0, r.x1, w).round() < 1.0 || mide(r.y0, r.y1, h).round() < 1.0 {
        return Err(sin_pixeles());
    }
    let en = |v: f64, n: f64| (v.clamp(0.0, 1.0) * n).round() as usize;
    let (x0, y0) = (en(r.x0, w).min(o.width.saturating_sub(1)), en(r.y0, h).min(o.height.saturating_sub(1)));
    let (x1, y1) = (en(r.x1, w).max(x0 + 1), en(r.y1, h).max(y0 + 1));
    if (x0, y0, x1, y1) == (0, 0, o.width, o.height) {
        return Ok(o);
    }
    Ok(Cow::Owned(o.crop(x0, y0, x1 - x0, y1 - y0)))
}

/// El color del escaneo (sRGB lineal, de 0 a 1) alrededor del punto (`x`, `y`) de la vista, de 0 a 1: la media de los puntos que hay
/// a menos de una doscientosava parte del lado largo, de 2 a 32. El punto se lleva al escaneo con la orientación y el recorte, como
/// el cuentagotas de Lightcraft (`develop.negativePick`); la lente y la perspectiva no son de la película.
pub(crate) fn color_del_escaneo(src: &Rgb32f, s: &DevelopSettings, x: f64, y: f64) -> Result<[f64; 3]> {
    if src.width == 0 || src.height == 0 {
        return Err(Error::InvalidEdit("el escaneo no tiene píxeles".into()));
    }
    let encuadre = DevelopSettings { orientation: s.orientation, crop: s.crop, ..Default::default() };
    let frame = lightcraft_pipeline::frame_for(src, &Default::default(), &encuadre, true);
    let r = frame.crop.rect_px(frame.ow, frame.oh);
    let lado = |v: f64| if v.is_finite() { v.round().clamp(1.0, 65536.0) as usize } else { 1 };
    let (w, h) = (lado(r.x1 - r.x0), lado(r.y1 - r.y0));
    let (px, py) = frame.out_to_oriented(w, h).apply_real(x.clamp(0.0, 1.0) * w as f64, y.clamp(0.0, 1.0) * h as f64);
    let (ow, oh) = if s.orientation.swaps_axes() { (src.height, src.width) } else { (src.width, src.height) };
    let en = |v: f64, n: usize| if v.is_finite() { (v.floor() as isize).clamp(0, n as isize - 1) } else { 0 };
    let (cx, cy) = (en(px, ow), en(py, oh));
    let radio = (ow.max(oh) / 200).clamp(2, 32) as isize;
    // Punto a punto y no girando el escaneo entero: esto se pregunta con cada movimiento del puntero.
    let (fw, fh) = (src.width as isize - 1, src.height as isize - 1);
    let vecinos: Vec<[f32; 3]> = (-radio..=radio)
        .flat_map(|dy| (-radio..=radio).map(move |dx| (dx, dy)))
        .map(|(dx, dy)| {
            let (x, y) = ((cx + dx).clamp(0, ow as isize - 1), (cy + dy).clamp(0, oh as isize - 1));
            let (sx, sy) = match s.orientation {
                Orientation::Normal => (x, y),
                Orientation::FlipH => (fw - x, y),
                Orientation::Rotate180 => (fw - x, fh - y),
                Orientation::FlipV => (x, fh - y),
                Orientation::Transpose => (y, x),
                Orientation::Rotate90 => (y, fh - x),
                Orientation::Transverse => (fw - y, fh - x),
                Orientation::Rotate270 => (fw - y, x),
            };
            src.get(sx as usize, sy as usize)
        })
        .collect();
    Ok(lightcraft_pipeline::negative::scan_colour_mean(&vecinos))
}

/// El lado largo, en puntos, al que se promedia lo que se mide (T056).
const LADO_MEDIDA: f64 = 800.0;

/// Lo que se mide, promediado por bloques en luz lineal hasta unos [`LADO_MEDIDA`] puntos de lado largo; lo que ya cabe, tal
/// cual. El negro y el blanco de la medida son cuantiles (el 0,3 % de cada extremo): píxel a píxel, en lo más denso de la
/// película los decide el ruido y no la luz, sobre todo en azul, y un mismo fotograma mediría distinto según los puntos por
/// pulgada del escaneo. Las filas y columnas que no completan un bloque caen en el borde, que no se mide.
pub(crate) fn sin_ruido(src: Cow<'_, Rgb32f>) -> Cow<'_, Rgb32f> {
    use rayon::prelude::*;
    let k = (src.width.max(src.height) as f64 / LADO_MEDIDA).round() as usize;
    if k < 2 || src.width < k || src.height < k {
        return src;
    }
    let (w, h) = (src.width / k, src.height / k);
    let n = (k * k) as f64;
    let mut out = Rgb32f::new(w, h);
    out.data.par_chunks_mut(w).enumerate().for_each(|(y, fila)| {
        for (x, px) in fila.iter_mut().enumerate() {
            let mut suma = [0.0f64; 3];
            for j in 0..k {
                let i = (y * k + j) * src.width + x * k;
                for v in &src.data[i..i + k] {
                    for c in 0..3 {
                        // Un valor que no es un número no es luz: cuenta como 0, igual que en la medida de Lightcraft.
                        suma[c] += if v[c].is_finite() { v[c] as f64 } else { 0.0 };
                    }
                }
            }
            *px = suma.map(|s| (s / n) as f32);
        }
    });
    Cow::Owned(out)
}

/// Un recorte girado no es una caja del escaneo: se muestrea enderezado, como en el revelado.
fn girado(src: &Rgb32f, s: &DevelopSettings, border: f64) -> Result<Rgb32f> {
    let (w, h) = (src.width as f64, src.height as f64);
    let (ow, oh) = if s.orientation.swaps_axes() { (h, w) } else { (w, h) };
    let px = s.crop.geometry.rect_px(ow, oh);
    let finito = [px.x0, px.y0, px.x1, px.y1].iter().all(|v| v.is_finite());
    // `frame_for` cambia un recorte que no toca el escaneo por el escaneo entero: se mira antes.
    if finito && !px.is_empty() && !toca_el_escaneo(&px, ow, oh, s.crop.geometry.angle) {
        return Err(sin_pixeles());
    }
    let encuadre = DevelopSettings { orientation: s.orientation, crop: s.crop, ..Default::default() };
    let frame = lightcraft_pipeline::frame_for(src, &SourceInfo::default(), &encuadre, true);
    let r = frame.crop.rect_px(frame.ow, frame.oh);
    let lado = |v: f64| if v.is_finite() { v.round().clamp(0.0, TOPE_LADO) as usize } else { 0 };
    let (w, h) = (lado(r.x1 - r.x0), lado(r.y1 - r.y0));
    if w == 0 || h == 0 || !se_lee_el_escaneo(&frame, w, h, border) {
        return Err(sin_pixeles());
    }
    Ok(frame.sample(src, w, h))
}

/// Si el recorte `px` pisa el escaneo de `ow` × `oh` girado `angulo` grados: ejes separadores de los dos rectángulos.
fn toca_el_escaneo(px: &Rect, ow: f64, oh: f64, angulo: f64) -> bool {
    let angulo = angulo.clamp(-45.0, 45.0).to_radians();
    let giro = Affine::rotate_about(angulo, Point::new(ow / 2.0, oh / 2.0));
    let escaneo = Rect::new(0.0, 0.0, ow, oh).corners().map(|p| giro.apply(p));
    let recorte = px.corners();
    let (sen, cos) = angulo.sin_cos();
    [(1.0, 0.0), (0.0, 1.0), (cos, sen), (-sen, cos)].iter().all(|&(ax, ay)| {
        let tramo = |q: &[Point; 4]| {
            q.iter()
                .map(|p| p.x * ax + p.y * ay)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)))
        };
        let (a, b) = (tramo(&escaneo), tramo(&recorte));
        a.0 < b.1 && b.0 < a.1
    })
}

/// Si alguna de las muestras que toma la medida cae dentro del escaneo: fuera de él, el muestreo repite el píxel del borde.
/// Recorre las que conservan `negative::measure` y `film::measure` (cada `paso`, y dentro del borde, otra vez cada `paso`).
fn se_lee_el_escaneo(frame: &Frame, w: usize, h: usize, border: f64) -> bool {
    let tope = MeasureOptions::default().max_samples.max(1) as f64;
    let paso1 = (((w as f64 * h as f64) / tope).sqrt().ceil() as usize).max(1);
    let (sw, sh) = (w.div_ceil(paso1), h.div_ceil(paso1));
    let border = if border.is_finite() { (border as f32).clamp(0.0, 0.45) } else { 0.0 };
    let (bx, by) = ((sw as f32 * border) as usize, (sh as f32 * border) as usize);
    let (x0, x1, y0, y1) = (bx, sw.saturating_sub(bx), by, sh.saturating_sub(by));
    if x1 <= x0 || y1 <= y0 {
        return false;
    }
    let area = (x1 - x0).saturating_mul(y1 - y0);
    let paso2 = ((area as f64 / tope).sqrt().ceil() as usize).max(1);
    let al_escaneo = frame.out_to_oriented(w, h);
    (y0..y1).step_by(paso2).any(|y| {
        (x0..x1).step_by(paso2).any(|x| {
            let p = al_escaneo.apply(Point::new((x * paso1) as f64 + 0.5, (y * paso1) as f64 + 0.5));
            p.x >= 0.0 && p.x < frame.ow && p.y >= 0.0 && p.y < frame.oh
        })
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Una imagen sin ninguna simetría: cada punto y cada canal, su valor.
    fn imagen(w: usize, h: usize) -> Rgb32f {
        let mut img = Rgb32f::new(w, h);
        for (i, px) in img.data.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            *px = [0.2 + 0.5 * x * y, 0.6 - 0.4 * y * y, 0.1 + 0.3 * x + ((i * 7919) % 101) as f32 / 1000.0];
        }
        img
    }

    /// T056: cada punto es la media de su bloque. El juez es la cuenta ingenua, píxel a píxel del original y en otro orden.
    #[test]
    fn t056_cada_punto_es_la_media_de_su_bloque() {
        // 2407 × 1603 a unos 800: bloques de 3, y sobra una columna y una fila que no completan ninguno.
        let (img, k) = (imagen(2407, 1603), 3);
        let r = sin_ruido(Cow::Borrowed(&img));
        assert_eq!((r.width, r.height), (802, 534));
        let mut suma = vec![[0.0f64; 3]; r.data.len()];
        for (i, v) in img.data.iter().enumerate() {
            let (x, y) = (i % img.width / k, i / img.width / k);
            if x < r.width && y < r.height {
                (0..3).for_each(|c| suma[y * r.width + x][c] += v[c] as f64 / (k * k) as f64);
            }
        }
        for (a, b) in r.data.iter().zip(&suma) {
            assert!((0..3).all(|c| (a[c] as f64 - b[c]).abs() < 1e-6), "{a:?} y la media de su bloque es {b:?}");
        }
    }

    #[test]
    fn t056_lo_que_no_es_un_numero_no_se_extiende_a_su_bloque() {
        let mut img = imagen(1600, 1000);
        img.data[0] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        let (a, b) = (&img.data[1], &img.data[1600]);
        let quiere = [0, 1, 2].map(|c| (a[c] + b[c] + img.data[1601][c]) / 4.0);
        let r = sin_ruido(Cow::Borrowed(&img));
        assert!((0..3).all(|c| (r.data[0][c] - quiere[c]).abs() < 1e-6), "{:?} y {quiere:?}", r.data[0]);
    }

    #[test]
    fn t056_lo_que_cabe_no_se_copia_ni_se_toca() {
        let img = imagen(1100, 700);
        assert!(matches!(sin_ruido(Cow::Borrowed(&img)), Cow::Borrowed(_)));
    }
}
