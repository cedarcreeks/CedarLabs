//! La imagen de prueba del inspector (I13.1, C1 de `docs/ROADMAP.md`): todo lo que un control puede mover. El tono recorre
//! el ancho y la luz el alto (de blanco a negro), la saturación cambia por bandas, y lleva ruido fijo, una franja de detalle
//! fino (enfoque, textura, reducción de ruido) y otra de bordes de alto contraste con flecos verdes y púrpuras (las
//! correcciones de franjas). TIFF RGB de 16 bits con perfil sRGB, como lo daría un escáner; siempre la misma (semilla fija).

use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_profile;
use cedar_engine::tone::{RenderBuffer, RenderData};

pub const ANCHO: usize = 384;
pub const ALTO: usize = 256;

fn tono(h: f64) -> [f64; 3] {
    let f = (h % 2.0 - 1.0).abs();
    match h as usize {
        0 => [1.0, 1.0 - f, 0.0],
        1 => [1.0 - f, 1.0, 0.0],
        2 => [0.0, 1.0, 1.0 - f],
        3 => [0.0, 1.0 - f, 1.0],
        4 => [1.0 - f, 0.0, 1.0],
        _ => [1.0, 0.0, 1.0 - f],
    }
}

/// Los valores sRGB codificados (0–1) de cada píxel.
pub fn pixeles() -> Vec<[f64; 3]> {
    let mut semilla: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut azar = || {
        semilla ^= semilla >> 12;
        semilla ^= semilla << 25;
        semilla ^= semilla >> 27;
        (semilla.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut v = Vec::with_capacity(ANCHO * ALTO);
    for y in 0..ALTO {
        let luz = 1.0 - y as f64 / (ALTO - 1) as f64;
        for x in 0..ANCHO {
            let sat = [1.0, 0.6, 0.25, 0.0][(y * 4 / ALTO).min(3)] * if x % 64 < 48 { 1.0 } else { 0.5 };
            let c = tono(x as f64 / ANCHO as f64 * 6.0);
            let mut p = c.map(|c| luz * (1.0 - sat + sat * c));
            if (y / 8) % 4 == 1 {
                // detalle fino: un damero de ±0,08
                let d = if (x + y) % 2 == 0 { 0.08 } else { -0.08 };
                p = p.map(|q| q + d);
            }
            if (96..112).contains(&y) {
                // bordes de alto contraste, con un fleco púrpura al subir y uno verde al bajar
                p = match x % 16 {
                    0..=6 => [0.03; 3],
                    7 => [0.55, 0.15, 0.75],
                    8..=14 => [0.97; 3],
                    _ => [0.25, 0.75, 0.2],
                };
            }
            v.push(p.map(|q| q + (azar() - 0.5) * 0.04));
        }
    }
    v
}

pub fn tiff() -> Vec<u8> {
    let q = |x: f64| (x.clamp(0.0, 1.0) * 65535.0).round() as u16;
    let datos: Vec<u16> = pixeles().iter().flat_map(|p| [q(p[0]), q(p[1]), q(p[2]), u16::MAX]).collect();
    let buf = RenderBuffer { width: ANCHO as u32, height: ALTO as u32, channels: 4, data: RenderData::U16(datos) };
    encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()
}

pub fn srgb_decodificar(v: f64) -> f64 {
    if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

pub fn srgb_codificar(v: f64) -> f64 {
    if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

/// Si un píxel cae en el margen (`1/n` de cada lado): la base sin exponer de un negativo, o la montura de una diapositiva
/// (ésta, más ancha que la franja del 8 % que mide el velo).
fn margen(i: usize, n: usize) -> bool {
    let (x, y) = (i % ANCHO, i / ANCHO);
    let (mx, my) = (ANCHO / n, ALTO / n);
    x < mx || x >= ANCHO - mx || y < my || y >= ALTO - my
}

/// Un TIFF RGB de 16 bits con perfil sRGB de `ANCHO` × `ALTO`, con el color lineal de cada píxel (índice fila a fila).
pub fn tiff_rgb(lineal: impl Fn(usize) -> [f64; 3]) -> Vec<u8> {
    let q = |x: f64| (srgb_codificar(x.clamp(0.0, 1.0)) * 65535.0).round() as u16;
    let datos: Vec<u16> = (0..ANCHO * ALTO)
        .flat_map(|i| {
            let l = lineal(i);
            [q(l[0]), q(l[1]), q(l[2]), u16::MAX]
        })
        .collect();
    let buf = RenderBuffer { width: ANCHO as u32, height: ALTO as u32, channels: 4, data: RenderData::U16(datos) };
    encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()
}

/// La misma escena en un negativo B/N escaneado en RGB: película de gamma 0,65 y densidad mínima 0,25, la base a 0,9 de
/// luz lineal en el escáner, 8 pasos de escena sobre el umbral, y el margen sin exponer (la base) para medir.
pub fn tiff_negativo_bn() -> Vec<u8> {
    let p = pixeles();
    let (gamma, base) = (0.65, 0.9);
    tiff_rgb(|i| {
        let l = if margen(i, 20) {
            0.0
        } else {
            let c = p[i].map(|v| srgb_decodificar(v.clamp(0.0, 1.0)));
            let y = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).max(1.0 / 256.0);
            (y * 256.0).log2()
        };
        [base * 10f64.powf(-gamma * std::f64::consts::LOG10_2 * l); 3]
    })
}

/// La misma escena en un negativo color (C-41, B1): cada canal, su capa, con la máscara del preset Standard de Lightcraft
/// (la base en sRGB 0,80 / 0,52 / 0,36) y gammas de Portra 160 (0,56 / 0,58 / 0,60), 8 pasos de escena sobre el umbral por
/// canal, y el margen sin exponer (la base) para medir.
#[allow(dead_code)]
pub fn negativo_color_lineal() -> Vec<[f64; 3]> {
    let p = pixeles();
    let base = [0.80, 0.52, 0.36].map(srgb_decodificar);
    let gamma = [0.56, 0.58, 0.60];
    (0..ANCHO * ALTO)
        .map(|i| {
            let c = p[i].map(|v| srgb_decodificar(v.clamp(0.0, 1.0)));
            std::array::from_fn(|k| {
                let l = if margen(i, 20) { 0.0 } else { (c[k].max(1.0 / 256.0) * 256.0).log2() };
                base[k] * 10f64.powf(-gamma[k] * std::f64::consts::LOG10_2 * l)
            })
        })
        .collect()
}

/// `negativo_color_lineal` en un TIFF RGB de 16 bits con perfil sRGB: el de las pruebas y el de la app
/// (`engine/fixtures/negativo_color_16.tif`, para `scripts/verificar_app.sh`).
#[allow(dead_code)]
pub fn tiff_negativo_color() -> Vec<u8> {
    let n = negativo_color_lineal();
    tiff_rgb(|i| n[i])
}

/// La misma escena como diapositiva en su montura: el marco opaco deja pasar un velo de 0,004 por canal (el negro que se
/// mide), y la escena lleva ese velo encima, como en un escaneo real.
pub fn tiff_diapositiva() -> Vec<u8> {
    let p = pixeles();
    let velo = [0.004, 0.0045, 0.005];
    tiff_rgb(|i| {
        if margen(i, 10) {
            velo
        } else {
            let c = p[i].map(|v| srgb_decodificar(v.clamp(0.0, 1.0)));
            [c[0] + velo[0], c[1] + velo[1], c[2] + velo[2]]
        }
    })
}

/// El negativo B/N de `tiff_negativo_bn`, en gris de 16 bits con gamma 2,2 (un escaneo en gris): el de la app
/// (`engine/fixtures/negativo_bn_16.tif`, para `scripts/verificar_app.sh`).
#[allow(dead_code)]
pub fn tiff_negativo_bn_gris() -> Vec<u8> {
    use cedar_engine::icc::gray_profile;
    let p = pixeles();
    let (gamma, base) = (0.65, 0.9);
    let q = |x: f64| (x.clamp(0.0, 1.0).powf(1.0 / 2.2) * 65535.0).round() as u16;
    let datos: Vec<u16> = (0..ANCHO * ALTO)
        .map(|i| {
            let l = if margen(i, 20) {
                0.0
            } else {
                let c = p[i].map(|v| srgb_decodificar(v.clamp(0.0, 1.0)));
                ((0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).max(1.0 / 256.0) * 256.0).log2()
            };
            q(base * 10f64.powf(-gamma * std::f64::consts::LOG10_2 * l))
        })
        .collect();
    let buf = RenderBuffer { width: ANCHO as u32, height: ALTO as u32, channels: 1, data: RenderData::U16(datos) };
    encode(&buf, &gray_profile("Gris gamma 2,2 (CedarLabs, prueba)", [2.2, 1.0, 0.0, 0.0, 0.0]), ExportFormat::Tiff16)
        .unwrap()
}
