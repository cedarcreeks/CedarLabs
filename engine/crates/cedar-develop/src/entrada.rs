//! De la imagen decodificada al espacio de trabajo del revelado: RGB lineal Rec.2020 (blanco D65) en `f32` (DT021).
//!
//! Es una **conversión** explícita, no una asignación: cada canal se linealiza con la curva de su perfil y el RGB
//! lineal pasa a XYZ del PCS (D50) con los primarios del perfil, de D50 a D65 con Bradford y a Rec.2020. Un gris pasa a
//! un neutro (R = G = B = Y). Nada de esto lo decide la interfaz ni ColorSync: es la misma cuenta en cada máquina.

use cedar_engine::icc::{self, ColorInfo, Model};
use cedar_engine::image::{Image, Pixels};
use lightcraft_color::{D65, Mat3, REC2020, bradford};
use lightcraft_raster::Rgb32f;
use rayon::prelude::*;

use crate::documento::StandardSpace;
use crate::perfiles::{self, pcs_white};

/// La matriz de RGB lineal del perfil a Rec.2020 lineal. `None` para un gris (o un perfil sin matriz invertible).
///
/// - Si el perfil es uno de los cinco espacios estándar salvo redondeo (`exact_standard_space`), la matriz exacta del
///   espacio, la misma que usa Lightcraft para volver a él: con los primarios del fichero (a 8e-6 en el Adobe RGB de
///   ImageIO) el magenta puro volvía con 1,6 niveles de verde, porque la curva de potencia pura amplifica cerca de 0.
/// - Si no, la de sus primarios. Van redondeados a s15Fixed16 y su suma no da exactamente el blanco del PCS (en el sRGB
///   v4 habitual, 2,9e-4 de más en Z): usados tal cual, un gris R = G = B sale teñido (±2e-4). Se escala cada primario
///   para que el blanco del perfil vaya exactamente al blanco de trabajo: un neutro sigue neutro (película B/N).
pub fn matrix_to_working(color: &ColorInfo) -> Option<Mat3> {
    if let Some(space) = crate::perfiles::exact_standard_space(color) {
        return Some(space.rgb_space().to_space(&REC2020));
    }
    let Model::Rgb { primaries, .. } = &color.model else { return None };
    // Columnas rXYZ, gXYZ, bXYZ: la fila k de la matriz es la componente k de cada primario.
    let to_pcs = Mat3([0, 1, 2].map(|k| [primaries[0][k], primaries[1][k], primaries[2][k]]));
    let s = to_pcs.inverse()?.apply(cedar_engine::icc::PCS_D50);
    let to_pcs = to_pcs.mul(&Mat3::diag(s[0], s[1], s[2]));
    Some(REC2020.from_xyz().mul(&bradford(pcs_white(), D65)).mul(&to_pcs))
}

/// La interpretación de color que da un perfil **asignado** (I12, DT025): el perfil del espacio que genera el motor y, en
/// una imagen gris, un gris con la curva del espacio. Sólo sirve para leer los números del original; lo que sale se
/// etiqueta con el perfil de su salida, no con éste.
pub fn assigned_color(space: StandardSpace, img: &Image) -> ColorInfo {
    let out = space.output();
    let (bytes, channels) = match img.color.model {
        Model::Gray { .. } => {
            (icc::gray_profile(&format!("Gris con la curva de {}", out.label()), perfiles::curve(out)), 1)
        }
        Model::Rgb { .. } => (perfiles::profile(out).to_vec(), 3),
    };
    ColorInfo::from_embedded(bytes, channels).expect("los perfiles del motor se leen")
}

/// La imagen en el espacio de trabajo, a su resolución, con su perfil (el del fichero o el que se le supone).
pub fn to_working(img: &Image) -> Rgb32f {
    to_working_as(img, &img.color)
}

/// La imagen en el espacio de trabajo leyendo sus números con `color`: el suyo, o uno asignado (`assigned_color`).
pub fn to_working_as(img: &Image, color: &ColorInfo) -> Rgb32f {
    let (w, h) = (img.width as usize, img.height as usize);
    let ch = img.channels as usize;
    let max = img.depth().max();
    // Una tabla por canal: el valor lineal de cada código, con la curva del perfil en f64.
    let luts: Vec<Vec<f32>> =
        (0..ch).map(|c| (0..=max).map(|i| color.trc(c).to_linear(i as f64 / max as f64) as f32).collect()).collect();
    let m = matrix_to_working(color).map(|m| m.to_f32());
    let mut data = vec![[0f32; 3]; w * h];
    let code = |i: usize| -> usize {
        match &img.pixels {
            Pixels::U8(v) => v[i] as usize,
            Pixels::U16(v) => v[i] as usize,
        }
    };
    data.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let base = y * w * ch;
        for (x, out) in row.iter_mut().enumerate() {
            let i = base + x * ch;
            *out = match m {
                Some(m) => {
                    let l = [luts[0][code(i)], luts[1][code(i + 1)], luts[2][code(i + 2)]];
                    [0, 1, 2].map(|r| m[r][0] * l[0] + m[r][1] * l[1] + m[r][2] * l[2])
                }
                None => {
                    let g = luts[0][code(i)];
                    [g, g, g]
                }
            };
        }
    });
    Rgb32f { width: w, height: h, data }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lightcraft_color::SRGB;

    fn imagen(pixels: Pixels, channels: u8, w: u32, color: ColorInfo) -> Image {
        let n = pixels.len() as u32 / channels as u32;
        Image { width: w, height: n / w, channels, pixels, color, notes: vec![] }
    }

    #[test]
    fn el_blanco_de_cualquier_perfil_rgb_va_al_blanco_de_trabajo() {
        for space in lightcraft_pipeline::OutputSpace::ALL {
            let info = ColorInfo::from_embedded(crate::perfiles::profile(space).to_vec(), 3).unwrap();
            let m = matrix_to_working(&info).unwrap();
            let w = m.apply([1.0, 1.0, 1.0]);
            for (c, v) in w.iter().enumerate() {
                assert!((v - 1.0).abs() < 1e-9, "{space:?} canal {c}: {v}");
            }
        }
    }

    #[test]
    fn srgb_va_a_rec2020_como_dice_bt2087() {
        // BT.2087-0, matriz de BT.709 lineal a BT.2020 lineal (mismo blanco D65).
        let bt2087 = [[0.6274, 0.3293, 0.0433], [0.0691, 0.9195, 0.0114], [0.0164, 0.0880, 0.8956]];
        let m = matrix_to_working(&ColorInfo::assumed(3)).unwrap().0;
        for r in 0..3 {
            for c in 0..3 {
                assert!((m[r][c] - bt2087[r][c]).abs() < 1e-3, "{r},{c}: {} frente a {}", m[r][c], bt2087[r][c]);
            }
        }
        // Y la que calcula Lightcraft entre sus dos espacios, por otra vía (sin pasar por el PCS).
        let directa = SRGB.to_space(&REC2020).0;
        for r in 0..3 {
            for c in 0..3 {
                assert!((m[r][c] - directa[r][c]).abs() < 1e-3, "{r},{c}");
            }
        }
    }

    /// Un perfil de escáner inventado (primarios que no son de ningún estándar), escrito y leído como ICC: sus primarios
    /// quedan redondeados a s15Fixed16, como los de un fichero real.
    fn perfil_no_estandar() -> ColorInfo {
        use lightcraft_color::{RgbSpace, Xy};
        let sp = RgbSpace {
            name: "escáner",
            r: Xy::new(0.68, 0.31),
            g: Xy::new(0.21, 0.71),
            b: Xy::new(0.15, 0.05),
            white: D65,
        };
        let m = crate::perfiles::to_pcs(&sp).0;
        let col = [0, 1, 2].map(|c| [m[0][c], m[1][c], m[2][c]]);
        let chad = bradford(D65, pcs_white()).0;
        let flat = [
            chad[0][0], chad[0][1], chad[0][2], chad[1][0], chad[1][1], chad[1][2], chad[2][0], chad[2][1], chad[2][2],
        ];
        let bytes = cedar_engine::icc::rgb_matrix_profile("escáner", col, flat, [2.2, 1.0, 0.0, 0.0, 0.0]);
        ColorInfo::from_embedded(bytes, 3).unwrap()
    }

    #[test]
    fn con_un_perfil_que_no_es_estandar_el_blanco_y_los_grises_siguen_neutros() {
        let info = perfil_no_estandar();
        assert_eq!(crate::perfiles::standard_space(&info), None);
        let m = matrix_to_working(&info).unwrap();
        for v in m.apply([1.0, 1.0, 1.0]) {
            assert!((v - 1.0).abs() < 1e-9, "{v}");
        }
        let img = imagen(Pixels::U16(vec![20_000; 3]), 3, 1, info.clone());
        let g = to_working(&img).data[0];
        let esperado = info.trc(0).to_linear(20_000.0 / 65_535.0) as f32;
        for c in 0..3 {
            assert!((g[c] - esperado).abs() < 1e-6, "un gris con color: {g:?}");
        }
    }

    #[test]
    fn un_perfil_estandar_salvo_redondeo_usa_la_matriz_exacta_del_espacio() {
        let info = ColorInfo::assumed(3);
        assert_eq!(crate::perfiles::exact_standard_space(&info), Some(lightcraft_pipeline::OutputSpace::Srgb));
        assert_eq!(matrix_to_working(&info).unwrap(), SRGB.to_space(&REC2020));
    }

    #[test]
    fn un_gris_sale_neutro_y_lineal() {
        let img = imagen(Pixels::U8(vec![0, 128, 255]), 1, 3, ColorInfo::assumed(1));
        let t = to_working(&img);
        assert_eq!(t.data[0], [0.0, 0.0, 0.0]);
        let g = t.data[1];
        assert!(g[0] == g[1] && g[1] == g[2]);
        assert!((g[0] - 0.2158605).abs() < 1e-5, "{}", g[0]); // sRGB 128/255 → lineal
        assert_eq!(t.data[2], [1.0, 1.0, 1.0]);
    }

    #[test]
    fn cada_codigo_de_16_bits_se_linealiza_con_su_curva() {
        let info = ColorInfo::assumed(3);
        let v: Vec<u16> = vec![0, 0, 0, 32_768, 32_768, 32_768, 65_535, 0, 0];
        let t = to_working(&imagen(Pixels::U16(v), 3, 3, info.clone()));
        let gris = info.trc(0).to_linear(32_768.0 / 65_535.0) as f32;
        for c in 0..3 {
            assert!((t.data[1][c] - gris).abs() < 1e-6, "un neutro sigue neutro: {:?}", t.data[1]);
        }
        // El rojo puro de sRGB, en Rec.2020: la primera columna de la matriz.
        let m = matrix_to_working(&info).unwrap().0;
        for r in 0..3 {
            assert!((t.data[2][r] as f64 - m[r][0]).abs() < 1e-5);
        }
    }
}
