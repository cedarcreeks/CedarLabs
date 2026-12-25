//! Lo que la foto se pone sola (T079, §12.1): «Auto» en la luz, el balance de blancos automático y su cuentagotas, y la mezcla
//! del blanco y negro. Las cuentas son las de Lightcraft (`lightcraft_pipeline::auto`, lo que usan sus `develop.auto`,
//! `develop.wb`, `develop.wbPick` y `develop.autoBwMix`); lo de aquí es **qué se mide** y **cuándo no se puede**.

use std::borrow::Cow;

use cedar_engine::icc::ColorSource;
use cedar_engine::image::{Image, Pixels};
use cedar_engine::{Error, Result};
use lightcraft_develop::WbMode;
use lightcraft_geom::Point;
use lightcraft_pipeline::{SourceInfo, auto, local};
use lightcraft_raster::Rgb32f;
use rayon::prelude::*;

use crate::documento::{DEFAULT_BORDER, Develop, Material};
use crate::{encuadre, inspector};

/// Un balance elegido: el documento y, si la dominante no cabía entera en los topes, cuánto color le queda a lo pinchado (la
/// diferencia entre su canal mayor y el menor, de 0 a 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Balance {
    pub documento: Develop,
    pub resto: Option<f64>,
}

/// Con más de este color al terminar, la dominante no cabía en los topes y se dice.
const RESTO_VISIBLE: f64 = 0.03;
/// Por debajo, no hay luz bastante para leer un color (en sRGB, un 10 de 255).
const CASI_NEGRO: f64 = 0.003;
/// De los píxeles leídos, los que hacen falta con información.
const MINIMO_LEIDO: f64 = 0.5;
/// Hasta dónde se aleja un píxel de la mediana de su canal para contar: 3 desviaciones de un ruido normal, medidas con la
/// desviación absoluta mediana (MAD), que una mota o el objeto de al lado no mueven.
const LEJOS: f64 = 3.0 * 1.4826;
/// Y al menos esto, relativo a la mediana: en 8 bits, un color liso tiene MAD 0.
const LEJOS_MINIMO: f64 = 0.02;
/// El gris al que se lleva lo leído antes de la cuenta de Lightcraft, que pesa por la luz y descarta lo oscuro; aquí sólo
/// importa el color.
const GRIS_MEDIO: f64 = 0.18;

fn luz(p: [f64; 3]) -> f64 {
    0.2627 * p[0] + 0.6780 * p[1] + 0.0593 * p[2]
}

/// En un negativo, ni «Auto» ni el balance automático. Medido con doce copias de un laboratorio (T079, 24-dic): el positivo queda más
/// lejos de ellas con «Auto» que sin él (dE76 medio, de 13,95 a 16,21; partiendo de la copia que propone `tecnico`, de 7,93 a 14,75), y
/// con el balance, igual (14,01).
pub const MOTIVO_NEGATIVO: &str = "en un negativo, la luz y el color los pone su conversión, y «Auto» los aleja de una copia de laboratorio: \
     para eso están «Corregir como un laboratorio» y el punto gris";

/// En uno en blanco y negro no se ha medido contra ninguna copia: no se ofrece porque la receta está ajustada con fotos digitales.
pub const MOTIVO_NEGATIVO_BN: &str =
    "en un negativo, el tono lo pone su conversión: «Auto» está hecho para una foto digital";

fn sin_negativo(d: &Develop) -> Result<()> {
    match d.interpretation.material {
        Material::NegativeColour => invalido(MOTIVO_NEGATIVO),
        Material::NegativeBw => invalido(MOTIVO_NEGATIVO_BN),
        _ => Ok(()),
    }
}

fn invalido<T>(que: &str) -> Result<T> {
    Err(Error::InvalidEdit(que.into()))
}

/// La foto que se mide: lo que hay dentro del recorte, ya en positivo. En una película se deja fuera, además, el borde que deja
/// fuera la medida del negativo: suele ser película sin exponer. Entera y sin promediar: las cuentas de Lightcraft ya la
/// reducen (sus órdenes miden una miniatura de 512 px de su decodificador, que en líneas finas da hasta 0,14 EV más).
fn a_medir(src: &Rgb32f, d: &Develop) -> Result<Rgb32f> {
    let recorte = encuadre::a_medir(src, &d.develop, 0.0)?;
    let b = if d.interpretation.material == Material::Digital { 0.0 } else { DEFAULT_BORDER };
    let (w, h) = (recorte.width, recorte.height);
    let en = |n: usize| ((n as f64 * b).round() as usize).min(n.saturating_sub(1) / 2);
    let (x, y) = (en(w), en(h));
    let dentro: Cow<Rgb32f> =
        if (x, y) == (0, 0) { recorte } else { Cow::Owned(recorte.crop(x, y, w - 2 * x, h - 2 * y)) };
    if dentro.data.is_empty() {
        return invalido("la foto no tiene píxeles que medir");
    }
    Ok(lightcraft_pipeline::negative::positive(&dentro, &d.effective()).into_owned())
}

/// «Auto» de la luz (`develop.auto`).
pub(crate) fn luz_automatica(src: &Rgb32f, info: &SourceInfo, d: &Develop) -> Result<Develop> {
    sin_negativo(d)?;
    d.sobre_lo_visible(&[], |d| luz_de(src, info, d), |d| d)
}

fn luz_de(src: &Rgb32f, info: &SourceInfo, d: &Develop) -> Result<Develop> {
    let a = auto::auto_tone(&a_medir(src, d)?, info, &d.effective());
    let mut out = d.clone();
    for (id, v) in [
        ("light.exposure", a.exposure),
        ("light.contrast", a.contrast),
        ("light.highlights", a.highlights),
        ("light.shadows", a.shadows),
        ("light.whites", a.whites),
        ("light.blacks", a.blacks),
        ("color.vibrance", a.vibrance),
        ("color.saturation", a.saturation),
    ] {
        out.set(id, v)?;
    }
    out.validate()?;
    Ok(out)
}

fn con_color(d: &Develop) -> Result<()> {
    match inspector::oculto("wb.temp", d.interpretation.material) {
        Some(por) => invalido(por),
        None => Ok(()),
    }
}

fn poner(d: &Develop, info: &SourceInfo, modo: WbMode, (t, matiz): (f64, f64)) -> Result<Develop> {
    let mut out = d.con_encendida("color").into_owned();
    local::normalize_wb(&mut out.develop, info);
    out.develop.wb.mode = modo;
    out.develop.wb.temp = t.clamp(2000.0, 50000.0);
    out.develop.wb.tint = matiz.clamp(-150.0, 150.0);
    out.validate()?;
    Ok(out)
}

/// El balance automático (`develop.wb` con `auto`): la media de los medios tonos con poco color, gris. Sin lo quemado: Lightcraft lo
/// cuenta como un gris perfecto, y con una ventana quemada en la cuarta parte de la foto corrige 600 K de los 3.100 que hacen falta.
pub(crate) fn balance_automatico(img: &Image, src: &Rgb32f, info: &SourceInfo, d: &Develop) -> Result<Develop> {
    sin_negativo(d)?;
    poner(d, info, WbMode::Auto, auto::auto_wb(&a_medir(&sin_quemar(img, src), d)?, info))
}

/// Desde cuánto hay una dominante que quitar, en mired o en matiz: los de `auto_fix` de Lightcraft. Por debajo, la foto ya es neutra.
const DOMINANTE_MIRED: f64 = 8.0;
const DOMINANTE_MATIZ: f64 = 4.0;

/// La luz y el balance en una orden (`develop.autoFix`, T100): el balance automático si hay una dominante clara, y la luz medida con él
/// puesto. Se compara el balance ya acotado: uno que no cabía en los topes no se vuelve a mover.
pub(crate) fn luz_y_balance(img: &Image, src: &Rgb32f, info: &SourceInfo, d: &Develop) -> Result<Develop> {
    let b = balance_automatico(img, src, info, d)?;
    let (temp, matiz) = auto::current_wb(info, &d.effective());
    let mired = |t: f64| 1e6 / t.max(1.0);
    let hay = (mired(b.develop.wb.temp) - mired(temp)).abs() >= DOMINANTE_MIRED
        || (b.develop.wb.tint - matiz).abs() >= DOMINANTE_MATIZ;
    luz_automatica(src, info, if hay { &b } else { d })
}

/// La foto con lo quemado a cero, que las cuentas del balance no miran (`auto_wb` empieza en el 1 % de luz).
fn sin_quemar<'a>(img: &Image, src: &'a Rgb32f) -> Cow<'a, Rgb32f> {
    let alto = quemado_desde(img);
    let quemados: Vec<usize> =
        (0..src.data.len()).into_par_iter().filter(|&i| muestras(img, i).any(|v| v >= alto)).collect();
    if quemados.is_empty() {
        return Cow::Borrowed(src);
    }
    let mut out = src.clone();
    for i in quemados {
        out.data[i] = [0.0; 3];
    }
    Cow::Owned(out)
}

/// Los números de un píxel en el fichero: sus tres colores, o el gris.
fn muestras(img: &Image, i: usize) -> impl Iterator<Item = u32> + '_ {
    let n = img.channels as usize;
    (0..if n >= 3 { 3 } else { 1 }).map(move |c| match &img.pixels {
        Pixels::U8(p) => p[i * n + c] as u32,
        Pixels::U16(p) => p[i * n + c] as u32,
    })
}

/// Desde qué número está quemado: un JPEG quema en 253 o 254 tanto como en 255. En la copia de un RAW, sólo el tope: lo demás, aunque
/// pase del blanco, lo captó el sensor (`raw::copia`).
fn quemado_desde(img: &Image) -> u32 {
    let tope = img.depth().max();
    if img.color.source == ColorSource::CameraRaw { tope } else { tope - tope / 100 }
}

/// El balance de la cámara (o del escaneo) otra vez.
pub fn balance_original(d: &Develop) -> Result<Develop> {
    con_color(d)?;
    let mut out = d.con_encendida("color").into_owned();
    out.develop.wb = Default::default();
    Ok(out)
}

/// `despues` con sólo una parte (`q`, de 0 a 1) del cambio de balance que lo separa de `antes`. En mired, que es donde un paso
/// igual se ve igual.
pub fn balance_parcial(antes: &Develop, despues: &Develop, q: f64) -> Result<Develop> {
    if !(0.0..=1.0).contains(&q) {
        return invalido("la intensidad del balance va de 0 a 1");
    }
    if q == 1.0 {
        return Ok(despues.clone());
    }
    let (mut out, antes) = (despues.clone(), antes.visible());
    if q == 0.0 {
        out.develop.wb = antes.develop.wb;
        return Ok(out);
    }
    let info = SourceInfo::default();
    let (a, b) = (local::effective_wb(&info, &antes.develop), local::effective_wb(&info, &despues.develop));
    let mezcla = |a: f64, b: f64| a + (b - a) * q;
    out.develop.wb.mode = WbMode::Custom;
    out.develop.wb.temp = 1e6 / mezcla(1e6 / a.0, 1e6 / b.0);
    out.develop.wb.tint = mezcla(a.1, b.1);
    out.validate()?;
    Ok(out)
}

/// El cuentagotas del balance (`develop.wbPick`): lo que hay alrededor del punto (`x`, `y`) de la vista, de 0 a 1, sale gris.
/// `parte`, el lado del cuadro que mide en lados largos de la foto, de 0 a 1; 0, el de siempre (`radio`).
pub(crate) fn balance_en(
    img: &Image,
    src: &Rgb32f,
    info: &SourceInfo,
    d: &Develop,
    (x, y): (f64, f64),
    parte: f64,
) -> Result<Balance> {
    con_color(d)?;
    let radio = radio(src.width, src.height, parte)?;
    if !((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)) {
        return Err(Error::InvalidEdit(format!("el punto ({x}, {y}) está fuera de la foto")));
    }
    let s = d.effective();
    let marco = lightcraft_pipeline::frame_for(src, info, &s, true);
    let foto = marco.for_mask(true);
    // el borde de la vista es del último píxel
    let dentro = |v: f64| v.min(1.0 - 1e-6);
    let en = lightcraft_pipeline::redeye::oriented_to_source(
        marco.orient,
        foto.out_to_mask(1, 1).apply(Point::new(dentro(x), dentro(y))),
    );
    let (w, h) = (src.width as isize, src.height as isize);
    let (cx, cy) = ((en.x * w as f64).floor(), (en.y * h as f64).floor());
    if !(cx >= 0.0 && cy >= 0.0 && cx < w as f64 && cy < h as f64) {
        return invalido("ahí no hay foto");
    }
    let leido = leer(img, src, d, (cx as isize, cy as isize), radio)?;
    let y = luz(leido);
    if y < CASI_NEGRO {
        return invalido("ahí está casi negro y no se lee ningún color: elige un gris más claro");
    }
    let gris = leido.map(|v| (v * GRIS_MEDIO / y) as f32);
    let documento = poner(d, info, WbMode::Custom, auto::auto_wb(&Rgb32f::filled(4, 4, gris), info))?;
    let m = local::wb_matrix_for(info, &documento.effective());
    let sale = m.map_or(gris, |m| m.map(|f| f[0] * gris[0] + f[1] * gris[1] + f[2] * gris[2]));
    let (mayor, menor) = (sale[0].max(sale[1]).max(sale[2]) as f64, sale[0].min(sale[1]).min(sale[2]) as f64);
    let resto = if mayor > 0.0 { 1.0 - menor / mayor } else { 1.0 };
    Ok(Balance { documento, resto: (resto > RESTO_VISIBLE).then_some(resto) })
}

/// Lo que puede medir el cuentagotas, en lados largos de la foto: de los 5 a los 101 píxeles de 2.560 de Lightcraft.
pub const PARTE_CUENTAGOTAS: std::ops::RangeInclusive<f64> = 0.002..=0.04;

/// El radio del cuadro que mide, en píxeles del original. Con `parte` 0, un 1 % del lado largo, y en una foto pequeña 17 × 17: con
/// menos, el grano decide. Pedido, el que se pida, y nunca menos de 5 × 5.
pub(crate) fn radio(w: usize, h: usize, parte: f64) -> Result<isize> {
    let largo = w.max(h);
    if parte == 0.0 {
        return Ok((largo as isize / 200).clamp(8, 32));
    }
    if !PARTE_CUENTAGOTAS.contains(&parte) {
        return Err(Error::InvalidEdit(format!("el cuentagotas mide de 0,002 a 0,04 lados de la foto, no {parte}")));
    }
    // el lado, `2 · radio + 1`, es el impar más cercano a lo pedido
    Ok((((largo as f64 * parte - 1.0) / 2.0).round() as isize).max(2))
}

/// El color alrededor de un píxel del original, en el positivo que recibe el revelado: la media de lo que queda sin los píxeles
/// quemados (o a cero) y sin los que se salen de lo que hay alrededor (motas, brillos, el objeto de al lado).
fn leer(img: &Image, src: &Rgb32f, d: &Develop, (cx, cy): (isize, isize), radio: isize) -> Result<[f64; 3]> {
    let (w, h) = (src.width as isize, src.height as isize);
    let positivo = lightcraft_pipeline::negative::pixel_converter(&d.effective());
    let alto = quemado_desde(img);
    let con_datos = |x: isize, y: isize| muestras(img, (y * w + x) as usize).all(|v| v > 0 && v < alto);
    let mut leidos: Vec<[f64; 3]> = Vec::new();
    let mut total = 0usize;
    for y in (cy - radio).max(0)..=(cy + radio).min(h - 1) {
        for x in (cx - radio).max(0)..=(cx + radio).min(w - 1) {
            total += 1;
            if !con_datos(x, y) {
                continue;
            }
            let p = positivo(src.data[(y * w + x) as usize]).map(f64::from);
            if p.iter().all(|v| v.is_finite()) {
                leidos.push(p);
            }
        }
    }
    if (leidos.len() as f64) < MINIMO_LEIDO * total as f64 {
        return invalido(
            "ahí la foto está quemada (o a cero) y no queda color que leer: elige un gris que no sea blanco del todo",
        );
    }
    let margen: [(f64, f64); 3] = std::array::from_fn(|c| {
        let centro = mediana(leidos.iter().map(|p| p[c]).collect());
        let mad = mediana(leidos.iter().map(|p| (p[c] - centro).abs()).collect());
        (centro, (LEJOS * mad).max(LEJOS_MINIMO * centro.abs()))
    });
    let (mut suma, mut n) = ([0.0; 3], 0.0);
    for p in leidos.iter().filter(|p| (0..3).all(|c| (p[c] - margen[c].0).abs() <= margen[c].1)) {
        for c in 0..3 {
            suma[c] += p[c];
        }
        n += 1.0;
    }
    // ninguno cumple en los tres canales a la vez sólo si no hay un color que domine
    if n == 0.0 {
        return invalido("ahí no hay un color que domine: elige un sitio más liso");
    }
    Ok(suma.map(|v| v / n))
}

fn mediana(mut v: Vec<f64>) -> f64 {
    let m = v.len() / 2;
    *v.select_nth_unstable_by(m, f64::total_cmp).1
}

/// La mezcla del blanco y negro a partir de los colores de la foto (`develop.autoBwMix`), que pasa a blanco y negro.
pub(crate) fn mezcla_bn_automatica(src: &Rgb32f, info: &SourceInfo, d: &Develop) -> Result<Develop> {
    let mut out = d.con_encendida("bn").with_bw(true)?;
    let m = auto::auto_bw_mix(&a_medir(src, d)?, info, &d.effective());
    let b = &mut out.develop.bw_mix;
    [b.red, b.orange, b.yellow, b.green, b.aqua, b.blue, b.purple, b.magenta] = m;
    out.validate()?;
    Ok(out)
}
