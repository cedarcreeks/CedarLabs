//! Histogramas (spec §7.3).
//!
//! - **RGB, exacto y a resolución completa**: se cuentan una vez los códigos de entrada de cada canal (la «cuenta de
//!   origen», en caché) y cada render los lleva a la salida con la tabla de tono. Cambiar un parámetro no recorre la imagen.
//! - **Luminancia** (L\*, con los pesos de los primarios del perfil): por píxel, sobre la vista reducida.
//! - **Recorte**: lo que ya venía recortado en el fichero (origen) separado de lo que recorta el revelado.

use rayon::prelude::*;
use serde::Serialize;

use crate::image::{Image, Pixels};
use crate::tone::{FLAG_PROCESS_HIGH, FLAG_PROCESS_LOW, FLAG_SOURCE_HIGH, FLAG_SOURCE_LOW, Sample, ToneLut};

pub const BINS: usize = 256;

/// Cuántos píxeles tienen cada código de entrada, por canal.
#[derive(Debug, Clone)]
pub struct SourceCounts {
    pub per_channel: Vec<Vec<u64>>,
    pub pixels: u64,
}

impl SourceCounts {
    pub fn bytes(&self) -> usize {
        self.per_channel.iter().map(|c| c.len() * 8).sum()
    }
}

pub fn source_counts(img: &Image) -> SourceCounts {
    let ch = img.channels as usize;
    let bins = img.depth().max() as usize + 1;
    let per_channel = match &img.pixels {
        Pixels::U8(v) => count(v, ch, bins),
        Pixels::U16(v) => count(v, ch, bins),
    };
    SourceCounts { per_channel, pixels: img.pixel_count() as u64 }
}

fn count<T: Sample>(v: &[T], ch: usize, bins: usize) -> Vec<Vec<u64>> {
    let empty = || vec![vec![0u64; bins]; ch];
    v.par_chunks(ch * 65_536)
        .fold(empty, |mut acc, chunk| {
            for px in chunk.chunks_exact(ch) {
                for (c, x) in px.iter().enumerate() {
                    acc[c][x.index()] += 1;
                }
            }
            acc
        })
        .reduce(empty, |mut a, b| {
            for (x, y) in a.iter_mut().zip(b) {
                x.iter_mut().zip(y).for_each(|(p, q)| *p += q);
            }
            a
        })
}

/// Recuento de recorte de un canal, en píxeles.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ClipCounts {
    pub source_high: u64,
    pub source_low: u64,
    pub process_high: u64,
    pub process_low: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Histogram {
    pub channels: u8,
    pub pixels: u64,
    /// Un histograma de 256 casillas por canal, a resolución completa.
    pub rgb: Vec<Vec<u64>>,
    /// Luminancia L\* en 256 casillas (0 = negro, 255 = L\* 100), sobre la vista reducida.
    pub luma: Vec<u64>,
    pub luma_pixels: u64,
    pub clip: Vec<ClipCounts>,
}

/// Histograma RGB a partir de la cuenta de origen y de la tabla de tono a 8 bits de salida.
pub fn rgb_from_counts(counts: &SourceCounts, lut8: &ToneLut) -> (Vec<Vec<u64>>, Vec<ClipCounts>) {
    let mut rgb = Vec::new();
    let mut clip = Vec::new();
    for (c, cnt) in counts.per_channel.iter().enumerate() {
        let mut h = vec![0u64; BINS];
        let mut k = ClipCounts::default();
        for (i, &n) in cnt.iter().enumerate() {
            if n == 0 {
                continue;
            }
            h[lut8.tables[c][i] as usize] += n;
            let f = lut8.flags[c][i];
            if f & FLAG_SOURCE_HIGH != 0 {
                k.source_high += n;
            }
            if f & FLAG_SOURCE_LOW != 0 {
                k.source_low += n;
            }
            if f & FLAG_PROCESS_HIGH != 0 {
                k.process_high += n;
            }
            if f & FLAG_PROCESS_LOW != 0 {
                k.process_low += n;
            }
        }
        rgb.push(h);
        clip.push(k);
    }
    (rgb, clip)
}

/// L\* (CIE 1976) de una luminancia relativa.
#[inline]
pub fn lstar(y: f64) -> f64 {
    let e = 216.0 / 24_389.0;
    let k = 24_389.0 / 27.0;
    if y > e { 116.0 * y.cbrt() - 16.0 } else { k * y }
}

/// Histograma de luminancia de la vista reducida (16 bits) tras la tabla de tono de 16 bits.
pub fn luma(proxy: &Image, lut16: &ToneLut) -> Vec<u64> {
    let ch = proxy.channels as usize;
    let w = proxy.color.luminance_weights();
    let lin: Vec<Vec<f64>> =
        (0..ch).map(|c| (0..=65_535u32).map(|i| proxy.color.trc(c).to_linear(i as f64 / 65_535.0)).collect()).collect();
    let Pixels::U16(v) = &proxy.pixels else { return vec![0; BINS] };
    v.par_chunks(ch * 4096)
        .fold(
            || vec![0u64; BINS],
            |mut h, chunk| {
                for px in chunk.chunks_exact(ch) {
                    let y: f64 = (0..ch).map(|c| w[c] * lin[c][lut16.tables[c][px[c] as usize] as usize]).sum();
                    let bin = (lstar(y.clamp(0.0, 1.0)) / 100.0 * 255.0).round() as usize;
                    h[bin.min(BINS - 1)] += 1;
                }
                h
            },
        )
        .reduce(
            || vec![0u64; BINS],
            |mut a, b| {
                a.iter_mut().zip(b).for_each(|(x, y)| *x += y);
                a
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icc::ColorInfo;
    use crate::tone::build_lut;

    fn img() -> Image {
        Image {
            width: 4,
            height: 1,
            channels: 3,
            pixels: Pixels::U8(vec![0, 0, 0, 255, 255, 255, 128, 64, 32, 255, 10, 10]),
            color: ColorInfo::assumed(3),
            notes: vec![],
        }
    }

    #[test]
    fn la_cuenta_de_origen_es_exacta() {
        let c = source_counts(&img());
        assert_eq!(c.per_channel[0][255], 2);
        assert_eq!(c.per_channel[0][0], 1);
        assert_eq!(c.per_channel[1].iter().sum::<u64>(), 4);
    }

    #[test]
    fn el_histograma_y_el_recorte_salen_de_la_tabla() {
        let i = img();
        let c = source_counts(&i);
        let lut = build_lut(&i.color, 3, &[crate::edit::ToneOp::Exposure { gain: 8.0 }], 255, 255);
        let (rgb, clip) = rgb_from_counts(&c, &lut);
        assert_eq!(rgb[0].iter().sum::<u64>(), 4);
        assert_eq!(clip[0].source_high, 2, "dos píxeles con R = 255 en el fichero");
        assert_eq!(clip[0].process_high, 1, "+3 EV recorta el R = 128");
        assert_eq!(clip[0].source_low, 1);
    }

    #[test]
    fn la_luminancia_de_blanco_y_negro_va_a_los_extremos() {
        assert!(lstar(1.0) - 100.0 < 1e-9);
        assert_eq!(lstar(0.0), 0.0);
        assert!((lstar(0.18) - 49.496).abs() < 0.01);
    }
}
