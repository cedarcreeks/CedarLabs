//! Operaciones punto a punto: la referencia en `f64` y su tabla exacta (DT006).
//!
//! Para cada canal y cada código de entrada posible se calcula, con la referencia, el código de salida:
//! decodificar con la curva del perfil → operar en lineal → recortar a [0, 1] → codificar con la **misma** curva. Aplicar
//! la tabla es leer memoria. Como cada entrada sale de la referencia, la tabla no aproxima nada.

use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;

use crate::edit::{ToneOp, apply_ops};
use crate::icc::{ColorInfo, Encoder};
use crate::image::{Image, Pixels};
use crate::{Error, Result};

/// El código de entrada ya estaba en el máximo (recorte en la adquisición).
pub const FLAG_SOURCE_HIGH: u8 = 1;
/// El código de entrada ya estaba en cero.
pub const FLAG_SOURCE_LOW: u8 = 2;
/// El revelado lleva al máximo lo que sin él no lo estaba.
pub const FLAG_PROCESS_HIGH: u8 = 4;
/// El revelado lleva a cero lo que sin él no lo estaba.
pub const FLAG_PROCESS_LOW: u8 = 8;

/// Tabla de tono por canal, de un código de entrada (0..=in_max) a uno de salida (0..=out_max), con sus marcas de recorte.
#[derive(Debug, Clone)]
pub struct ToneLut {
    pub in_max: u32,
    pub out_max: u32,
    pub tables: Vec<Vec<u16>>,
    pub flags: Vec<Vec<u8>>,
}

impl ToneLut {
    pub fn bytes(&self) -> usize {
        self.tables.iter().map(|t| t.len() * 3).sum()
    }
}

/// Construye la tabla. Con la cadena vacía y la misma profundidad, la tabla es la identidad exacta (el original sale tal
/// cual: spec, regla 10, no se corrige lo que no se ha pedido).
pub fn build_lut(color: &ColorInfo, channels: u8, ops: &[ToneOp], in_max: u32, out_max: u32) -> ToneLut {
    let mut tables = Vec::with_capacity(channels as usize);
    let mut flags = Vec::with_capacity(channels as usize);
    for c in 0..channels as usize {
        let trc = color.trc(c);
        let enc = Encoder::new(trc, out_max);
        let (t, f): (Vec<u16>, Vec<u8>) = (0..=in_max)
            .into_par_iter()
            .map(|i| {
                let lin = trc.to_linear(i as f64 / in_max as f64);
                let base = if in_max == out_max { i as u16 } else { enc.encode(lin) };
                let out = if ops.is_empty() { base } else { enc.encode(apply_ops(ops, lin).clamp(0.0, 1.0)) };
                let mut fl = 0;
                if i == in_max {
                    fl |= FLAG_SOURCE_HIGH;
                }
                if i == 0 {
                    fl |= FLAG_SOURCE_LOW;
                }
                if out as u32 == out_max && (base as u32) < out_max {
                    fl |= FLAG_PROCESS_HIGH;
                }
                if out == 0 && base > 0 {
                    fl |= FLAG_PROCESS_LOW;
                }
                (out, fl)
            })
            .unzip();
        tables.push(t);
        flags.push(f);
    }
    ToneLut { in_max, out_max, tables, flags }
}

/// Píxeles de salida: RGBX (4 canales, X al máximo) para RGB, o gris (1 canal). Listos para un `CGImage` sin copia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderData {
    U8(Vec<u8>),
    U16(Vec<u16>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderBuffer {
    pub width: u32,
    pub height: u32,
    pub channels: u8,
    pub data: RenderData,
}

impl RenderBuffer {
    pub fn bits(&self) -> u8 {
        match self.data {
            RenderData::U8(_) => 8,
            RenderData::U16(_) => 16,
        }
    }
    pub fn bytes_per_row(&self) -> usize {
        self.width as usize * self.channels as usize * (self.bits() as usize / 8)
    }
}

/// Opciones de aplicación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApplyOptions {
    /// Pinta el recorte: magenta el de origen, rojo el de altas luces del revelado, azul el de sombras. Sólo RGB.
    pub clip_overlay: bool,
    /// Reparte por bandas de filas en todos los núcleos (Rayon). En falso, secuencial: la referencia de los benchmarks.
    pub parallel: bool,
}

impl Default for ApplyOptions {
    fn default() -> Self {
        ApplyOptions { clip_overlay: false, parallel: true }
    }
}

const BAND_ROWS: usize = 32;

/// Aplica la tabla a una imagen. Comprueba la cancelación entre bandas de filas.
pub fn apply(img: &Image, lut: &ToneLut, opts: ApplyOptions, cancel: &AtomicBool) -> Result<RenderBuffer> {
    if lut.in_max != img.depth().max() || lut.tables.len() != img.channels as usize {
        return Err(Error::Internal("tabla de otra profundidad o canales".into()));
    }
    if opts.clip_overlay && img.channels != 3 {
        return Err(Error::Internal("la marca de recorte sólo existe para RGB".into()));
    }
    let out_ch = if img.channels == 3 { 4 } else { 1 };
    let w = img.width as usize;
    let n_out = img.pixel_count() * out_ch;
    let data = match (&img.pixels, lut.out_max) {
        (Pixels::U8(p), 255) => {
            RenderData::U8(run::<u8, u8>(p, w, img.channels as usize, out_ch, lut, opts, cancel, n_out)?)
        }
        (Pixels::U8(p), _) => {
            RenderData::U16(run::<u8, u16>(p, w, img.channels as usize, out_ch, lut, opts, cancel, n_out)?)
        }
        (Pixels::U16(p), 255) => {
            RenderData::U8(run::<u16, u8>(p, w, img.channels as usize, out_ch, lut, opts, cancel, n_out)?)
        }
        (Pixels::U16(p), _) => {
            RenderData::U16(run::<u16, u16>(p, w, img.channels as usize, out_ch, lut, opts, cancel, n_out)?)
        }
    };
    Ok(RenderBuffer { width: img.width, height: img.height, channels: out_ch as u8, data })
}

/// Conversión de los tipos de píxel desde y hacia índices de la tabla.
pub trait Sample: Copy + Send + Sync + Default {
    fn index(self) -> usize;
    fn from_code(c: u16) -> Self;
}
impl Sample for u8 {
    #[inline]
    fn index(self) -> usize {
        self as usize
    }
    #[inline]
    fn from_code(c: u16) -> Self {
        c as u8
    }
}
impl Sample for u16 {
    #[inline]
    fn index(self) -> usize {
        self as usize
    }
    #[inline]
    fn from_code(c: u16) -> Self {
        c
    }
}

#[allow(clippy::too_many_arguments)]
fn run<I: Sample, O: Sample>(
    input: &[I],
    width: usize,
    in_ch: usize,
    out_ch: usize,
    lut: &ToneLut,
    opts: ApplyOptions,
    cancel: &AtomicBool,
    n_out: usize,
) -> Result<Vec<O>> {
    let mut out = vec![O::default(); n_out];
    let in_band = width * in_ch * BAND_ROWS;
    let out_band = width * out_ch * BAND_ROWS;
    let max = O::from_code(lut.out_max as u16);
    let zero = O::from_code(0);
    let band = |(src, dst): (&[I], &mut [O])| -> bool {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        if in_ch == 1 {
            let t = &lut.tables[0];
            for (s, d) in src.iter().zip(dst.iter_mut()) {
                *d = O::from_code(t[s.index()]);
            }
            return true;
        }
        let (tr, tg, tb) = (&lut.tables[0], &lut.tables[1], &lut.tables[2]);
        for (s, d) in src.as_chunks::<3>().0.iter().zip(dst.as_chunks_mut::<4>().0.iter_mut()) {
            let (r, g, b) = (s[0].index(), s[1].index(), s[2].index());
            d[0] = O::from_code(tr[r]);
            d[1] = O::from_code(tg[g]);
            d[2] = O::from_code(tb[b]);
            d[3] = max;
            if opts.clip_overlay {
                let f = lut.flags[0][r] | lut.flags[1][g] | lut.flags[2][b];
                if f & FLAG_SOURCE_HIGH != 0 || all_low(lut, r, g, b) {
                    // Magenta: recorte que ya venía en el fichero.
                    (d[0], d[1], d[2]) = (max, zero, max);
                } else if f & FLAG_PROCESS_HIGH != 0 {
                    (d[0], d[1], d[2]) = (max, zero, zero);
                } else if f & FLAG_PROCESS_LOW != 0 {
                    (d[0], d[1], d[2]) = (zero, zero, max);
                }
            }
        }
        true
    };
    let ok = if opts.parallel {
        input.par_chunks(in_band).zip(out.par_chunks_mut(out_band)).map(band).all(|b| b)
    } else {
        input.chunks(in_band).zip(out.chunks_mut(out_band)).all(band)
    };
    if !ok {
        return Err(Error::Cancelled);
    }
    Ok(out)
}

/// Sombra recortada en origen: los tres canales a cero (un canal a cero suelto es color, no pérdida).
#[inline]
fn all_low(lut: &ToneLut, r: usize, g: usize, b: usize) -> bool {
    lut.flags[0][r] & lut.flags[1][g] & lut.flags[2][b] & FLAG_SOURCE_LOW != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icc::{ColorInfo, SRGB_PARA, Trc};
    use proptest::prelude::*;

    /// Inversa analítica de una curva `para` de tipo 3 con los parámetros **del perfil** (s15Fixed16, ya redondeados):
    /// despeja la ecuación en vez de buscar entre puntos medios como el codificador, así que lo juzga sin ser él.
    fn para3_inverse(p: &[f64; 7], y: f64) -> f64 {
        let [g, a, b, c, d, ..] = *p;
        if y < c * d { y / c } else { (y.powf(1.0 / g) - b) / a }
    }

    fn img_rgb16(w: u32, h: u32, f: impl Fn(usize) -> u16) -> Image {
        let n = (w * h * 3) as usize;
        Image {
            width: w,
            height: h,
            channels: 3,
            pixels: Pixels::U16((0..n).map(f).collect()),
            color: ColorInfo::assumed(3),
            notes: vec![],
        }
    }

    #[test]
    fn la_tabla_coincide_con_una_inversa_independiente() {
        let color = ColorInfo::assumed(3);
        let Trc::Parametric { kind: 3, p } = color.trc(0).clone() else { panic!("se esperaba para tipo 3") };
        assert!((p[0] - SRGB_PARA[0]).abs() < 1e-4, "el perfil asignado lleva la curva de sRGB");
        let ops = [ToneOp::Exposure { gain: 2f64.powf(0.7) }, ToneOp::Contrast { k: 2f64.powf(0.35) }];
        for (in_max, out_max) in [(255u32, 255u32), (65_535, 65_535), (255, 65_535), (65_535, 255)] {
            let lut = build_lut(&color, 3, &ops, in_max, out_max);
            let mut empates = 0;
            for i in (0..=in_max).step_by(if in_max > 255 { 13 } else { 1 }) {
                let lin = color.trc(0).to_linear(i as f64 / in_max as f64);
                let y = apply_ops(&ops, lin).clamp(0.0, 1.0);
                let exacto = (para3_inverse(&p, y) * out_max as f64).clamp(0.0, out_max as f64);
                let got = lut.tables[0][i as usize] as f64;
                if (exacto - exacto.floor() - 0.5).abs() < 1e-6 {
                    empates += 1;
                    assert!((got - exacto).abs() <= 0.5 + 1e-6);
                } else {
                    assert_eq!(got, exacto.round(), "entrada {i} de {in_max}, salida a {out_max}");
                }
            }
            assert!(empates < 3, "{empates} empates");
        }
    }

    #[test]
    fn el_documento_neutro_devuelve_el_original_bit_a_bit() {
        let img = img_rgb16(37, 19, |i| (i as u64 * 2_654_435_761 % 65_536) as u16);
        let lut = build_lut(&img.color, 3, &[], 65_535, 65_535);
        let out = apply(&img, &lut, ApplyOptions::default(), &AtomicBool::new(false)).unwrap();
        let RenderData::U16(o) = out.data else { panic!() };
        let Pixels::U16(p) = &img.pixels else { panic!() };
        for (k, px) in p.as_chunks::<3>().0.iter().enumerate() {
            assert_eq!(&o[4 * k..4 * k + 3], px);
            assert_eq!(o[4 * k + 3], 65_535);
        }
    }

    #[test]
    fn secuencial_y_paralelo_dan_lo_mismo() {
        let img = img_rgb16(301, 97, |i| (i * 7919 % 65_536) as u16);
        let lut = build_lut(&img.color, 3, &[ToneOp::Exposure { gain: 1.7 }], 65_535, 255);
        let c = AtomicBool::new(false);
        let a = apply(&img, &lut, ApplyOptions { parallel: true, clip_overlay: true }, &c).unwrap();
        let b = apply(&img, &lut, ApplyOptions { parallel: false, clip_overlay: true }, &c).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn una_cancelacion_previa_corta_el_render() {
        let img = img_rgb16(64, 64, |i| i as u16);
        let lut = build_lut(&img.color, 3, &[], 65_535, 65_535);
        let r = apply(&img, &lut, ApplyOptions::default(), &AtomicBool::new(true));
        assert_eq!(r, Err(Error::Cancelled));
    }

    #[test]
    fn las_marcas_separan_origen_y_revelado() {
        let color = ColorInfo::assumed(3);
        let lut = build_lut(&color, 3, &[ToneOp::Exposure { gain: 4.0 }], 255, 255);
        assert!(lut.flags[0][255] & FLAG_SOURCE_HIGH != 0);
        assert_eq!(lut.flags[0][255] & FLAG_PROCESS_HIGH, 0, "lo recortado en origen no cuenta como del revelado");
        assert!(lut.flags[0][250] & FLAG_PROCESS_HIGH != 0, "+2 EV recorta 250");
        assert_eq!(lut.flags[0][50] & FLAG_PROCESS_HIGH, 0);
        let lut = build_lut(&color, 3, &[ToneOp::Exposure { gain: 0.001 }], 255, 255);
        assert!(lut.flags[0][3] & FLAG_PROCESS_LOW != 0, "−10 EV hunde las sombras");
    }

    proptest! {
        #[test]
        fn mas_exposicion_nunca_oscurece(ev1 in -5.0f64..5.0, d in 0.0f64..3.0, contraste in -100.0f64..100.0) {
            let color = ColorInfo::assumed(3);
            let k = 2f64.powf(contraste / 100.0);
            let a = build_lut(&color, 3, &[ToneOp::Exposure { gain: 2f64.powf(ev1) }, ToneOp::Contrast { k }], 255, 255);
            let b = build_lut(&color, 3, &[ToneOp::Exposure { gain: 2f64.powf(ev1 + d) }, ToneOp::Contrast { k }], 255, 255);
            for i in 0..256 {
                prop_assert!(b.tables[1][i] >= a.tables[1][i]);
            }
        }

        #[test]
        fn cada_tabla_es_monotona(ev in -5.0f64..5.0, contraste in -100.0f64..100.0) {
            let color = ColorInfo::assumed(3);
            let ops = [ToneOp::Exposure { gain: 2f64.powf(ev) }, ToneOp::Contrast { k: 2f64.powf(contraste / 100.0) }];
            let lut = build_lut(&color, 3, &ops, 65_535, 65_535);
            prop_assert!(lut.tables[2].windows(2).all(|w| w[1] >= w[0]));
        }

        #[test]
        fn aplicar_la_tabla_es_aplicar_la_referencia_pixel_a_pixel(
            w in 1u32..40, h in 1u32..40, semilla in any::<u64>(), ev in -3.0f64..3.0, contraste in -100.0f64..100.0
        ) {
            let img = img_rgb16(w, h, |i| ((i as u64).wrapping_mul(semilla | 1).wrapping_add(semilla >> 7) % 65_536) as u16);
            let ops = [ToneOp::Exposure { gain: 2f64.powf(ev) }, ToneOp::Contrast { k: 2f64.powf(contraste / 100.0) }];
            let lut = build_lut(&img.color, 3, &ops, 65_535, 65_535);
            let out = apply(&img, &lut, ApplyOptions::default(), &AtomicBool::new(false)).unwrap();
            let RenderData::U16(o) = out.data else { panic!() };
            let Pixels::U16(p) = &img.pixels else { panic!() };
            let enc = crate::icc::Encoder::new(img.color.trc(0), 65_535);
            for (k, px) in p.as_chunks::<3>().0.iter().enumerate() {
                for c in 0..3 {
                    let lin = img.color.trc(c).to_linear(px[c] as f64 / 65_535.0);
                    let r = enc.encode(apply_ops(&ops, lin).clamp(0.0, 1.0));
                    prop_assert_eq!(o[4 * k + c], r);
                }
            }
        }
    }
}
