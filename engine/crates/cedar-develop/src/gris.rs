//! Un blanco y negro, en un solo canal (T012, DT104).

use cedar_engine::tone::{RenderBuffer, RenderData};

/// Hasta dónde se separan R, G y B en una foto en blanco y negro, en 16 y en 8 bits. En los seis negativos medidos, 1 (36 con
/// «Tri-X»), y el virado más leve de la app, 95 o más (T012).
pub const NEUTRAL_U16: u16 = 64;
pub const NEUTRAL_U8: u8 = 1;

/// Una imagen sin color, en un canal: la luminancia de cada píxel con los pesos de su espacio (`pesos`, de R, G y B), en la
/// misma codificación. `None` si algún píxel tiene color.
pub fn neutral_to_gray(buf: &RenderBuffer, pesos: [f64; 3]) -> Option<RenderBuffer> {
    fn gris<T: Copy + Ord + Into<f64>>(v: &[T], tope: f64, pesos: [f64; 3], de: impl Fn(f64) -> T) -> Option<Vec<T>> {
        v.as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                let (min, max) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
                let [r, g, b] = [p[0], p[1], p[2]].map(Into::into);
                (max.into() - min.into() <= tope)
                    .then(|| de((pesos[0] * r + pesos[1] * g + pesos[2] * b).round().clamp(min.into(), max.into())))
            })
            .collect()
    }
    if buf.channels != 4 {
        return None;
    }
    let data = match &buf.data {
        RenderData::U8(v) => RenderData::U8(gris(v, NEUTRAL_U8.into(), pesos, |x| x as u8)?),
        RenderData::U16(v) => RenderData::U16(gris(v, NEUTRAL_U16.into(), pesos, |x| x as u16)?),
    };
    Some(RenderBuffer { width: buf.width, height: buf.height, channels: 1, data })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRGB: [f64; 3] = [0.2126, 0.7152, 0.0722];

    fn de(data: RenderData, channels: u8) -> Option<RenderData> {
        neutral_to_gray(&RenderBuffer { width: 1, height: 1, channels, data }, SRGB).map(|b| {
            assert_eq!((b.width, b.height, b.channels), (1, 1, 1));
            b.data
        })
    }

    /// Con números a mano: la luminancia (1.000 · 0,2126 + 1.030 · 0,7152 + 1.060 · 0,0722 = 1.025,8), y el alfa no cuenta.
    #[test]
    fn el_gris_es_la_luminancia() {
        assert_eq!(de(RenderData::U16(vec![1000, 1030, 1060, 65535]), 4), Some(RenderData::U16(vec![1026])));
        assert_eq!(de(RenderData::U8(vec![100, 101, 101, 0]), 4), Some(RenderData::U8(vec![101])));
        assert_eq!(de(RenderData::U8(vec![101, 100, 100, 0]), 4), Some(RenderData::U8(vec![100])));
        assert_eq!(de(RenderData::U8(vec![255; 4]), 4), Some(RenderData::U8(vec![255])));
        assert_eq!(de(RenderData::U16(vec![65535; 4]), 4), Some(RenderData::U16(vec![65535])));
    }

    #[test]
    fn el_umbral_a_cada_lado() {
        assert!(de(RenderData::U16(vec![1000, 1064, 1000, 0]), 4).is_some());
        assert!(de(RenderData::U16(vec![1000, 1000, 1065, 0]), 4).is_none());
        assert!(de(RenderData::U8(vec![9, 10, 9, 0]), 4).is_some());
        assert!(de(RenderData::U8(vec![9, 9, 11, 0]), 4).is_none());
        assert!(de(RenderData::U8(vec![9]), 1).is_none(), "lo que ya es gris se queda como está");
    }
}
