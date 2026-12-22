//! Versión reducida para la vista previa (spec §17.5).
//!
//! Se promedia por bloques **en luz lineal** (promediar valores codificados oscurece los bordes de alto contraste) y se
//! vuelve a codificar a 16 bits con la misma curva. La vista previa pasa después por la misma tabla de tono que la
//! exportación: las dos sólo difieren por el remuestreo, no por el color (regla 35).

use rayon::prelude::*;

use crate::icc::Encoder;
use crate::image::{Image, Pixels};

/// Factor entero de reducción para que el lado mayor quepa en `max_side` (1 = sin reducir).
pub fn factor(width: u32, height: u32, max_side: u32) -> u32 {
    if max_side == 0 {
        return 1;
    }
    width.max(height).div_ceil(max_side).max(1)
}

/// Reduce por bloques de `f`×`f` (los del borde, con los píxeles que haya). Con `f == 1` devuelve una copia en 16 bits.
pub fn downsample(img: &Image, f: u32) -> Image {
    let ch = img.channels as usize;
    let (w, h) = (img.width as usize, img.height as usize);
    let f = f.max(1) as usize;
    let (ow, oh) = (w.div_ceil(f), h.div_ceil(f));
    let in_max = img.depth().max();
    let decode: Vec<Vec<f64>> =
        (0..ch).map(|c| (0..=in_max).map(|i| img.color.trc(c).to_linear(i as f64 / in_max as f64)).collect()).collect();
    let encoders: Vec<Encoder> = (0..ch).map(|c| Encoder::new(img.color.trc(c), 65_535)).collect();
    let sample = |idx: usize| -> usize {
        match &img.pixels {
            Pixels::U8(v) => v[idx] as usize,
            Pixels::U16(v) => v[idx] as usize,
        }
    };
    let mut out = vec![0u16; ow * oh * ch];
    out.par_chunks_mut(ow * ch).enumerate().for_each(|(oy, row)| {
        let y0 = oy * f;
        let y1 = (y0 + f).min(h);
        let mut acc = vec![0f64; ch];
        for ox in 0..ow {
            let x0 = ox * f;
            let x1 = (x0 + f).min(w);
            acc.iter_mut().for_each(|a| *a = 0.0);
            for y in y0..y1 {
                let base = (y * w) * ch;
                for x in x0..x1 {
                    for (c, a) in acc.iter_mut().enumerate() {
                        *a += decode[c][sample(base + x * ch + c)];
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as f64;
            for c in 0..ch {
                row[ox * ch + c] = encoders[c].encode(acc[c] / n);
            }
        }
    });
    Image {
        width: ow as u32,
        height: oh as u32,
        channels: img.channels,
        pixels: Pixels::U16(out),
        color: img.color.clone(),
        notes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icc::ColorInfo;

    #[test]
    fn el_factor_cubre_el_lado_mayor() {
        assert_eq!(factor(4000, 3000, 2048), 2);
        assert_eq!(factor(4097, 100, 2048), 3);
        assert_eq!(factor(1000, 800, 2048), 1);
        assert_eq!(factor(1000, 800, 0), 1);
    }

    #[test]
    fn promedia_en_lineal_y_no_en_codificado() {
        // Un bloque 2×1 con 0 y 188: la media en lineal y la media en codificado dan códigos distintos (0 y 255 no
        // sirven: son puntos fijos de la curva y las dos medias coinciden).
        let img = Image {
            width: 2,
            height: 1,
            channels: 1,
            pixels: Pixels::U8(vec![0, 188]),
            color: ColorInfo::assumed(1),
            notes: vec![],
        };
        let p = downsample(&img, 2);
        let Pixels::U16(v) = p.pixels else { panic!() };
        let lin = ((188.0 / 255.0 + 0.055) / 1.055f64).powf(2.4) / 2.0;
        let esperado = (1.055 * lin.powf(1.0 / 2.4) - 0.055) * 65_535.0;
        let en_codificado = 94.0 / 255.0 * 65_535.0;
        assert!((esperado - en_codificado).abs() > 5_000.0, "el caso tiene que separar las dos medias");
        assert!((v[0] as f64 - esperado).abs() <= 1.0, "{} frente a {esperado}", v[0]);
    }

    #[test]
    fn los_bloques_del_borde_usan_lo_que_hay() {
        let img = Image {
            width: 3,
            height: 1,
            channels: 1,
            pixels: Pixels::U16(vec![100, 100, 40_000]),
            color: ColorInfo::assumed(1),
            notes: vec![],
        };
        let p = downsample(&img, 2);
        assert_eq!((p.width, p.height), (2, 1));
        let Pixels::U16(v) = p.pixels else { panic!() };
        assert_eq!(v[1], 40_000, "el último bloque sólo tiene un píxel");
        assert!((v[0] as i32 - 100).abs() <= 1);
    }
}
