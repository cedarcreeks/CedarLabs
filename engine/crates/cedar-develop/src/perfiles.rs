//! Los espacios de salida del revelado (los cinco de Lightcraft) y sus perfiles ICC, que genera el motor (DT021).
//!
//! Cada perfil es matriz/TRC v4.3 con los primarios de `OutputSpace` y la curva **exacta** con que se codifica la salida
//! (`trc`), adaptados al PCS D50 con Bradford. Así, lo que se etiqueta es lo que se escribió.

use std::sync::OnceLock;

use cedar_engine::icc::{self, ColorInfo, Model};
use lightcraft_color::{Mat3, RgbSpace, Xy, bradford};
use lightcraft_pipeline::{OutputSpace, OutputTrc};

/// El blanco del PCS como cromaticidad.
pub fn pcs_white() -> Xy {
    Xy::from_xyz(icc::PCS_D50)
}

/// De RGB lineal del espacio a XYZ con blanco D50 (el del PCS).
pub(crate) fn to_pcs(space: &RgbSpace) -> Mat3 {
    bradford(space.white, pcs_white()).mul(&space.to_xyz())
}

/// Primarios del espacio adaptados al PCS, como columnas (rXYZ, gXYZ, bXYZ).
pub fn colorants(space: OutputSpace) -> [[f64; 3]; 3] {
    let m = to_pcs(&space.rgb_space()).0;
    [0, 1, 2].map(|c| [m[0][c], m[1][c], m[2][c]])
}

/// La curva con que el motor codifica la salida de cada espacio: la de Lightcraft, salvo en Rec.2020.
///
/// Lightcraft codifica Rec.2020 con la OETF de BT.709/BT.2020 y la etiqueta con su inversa; ColorSync **no** la usa: a
/// toda curva `para` igual a esa inversa le aplica la γ 2,4 pura de BT.1886, también con el `ITU-2020.icc` del propio
/// macOS y con primarios sRGB (medido el 16-dic con rampas de grises: 0,5 → 0,18947, no 0,2596). Codificado con la OETF,
/// un Rec.2020 se vería más oscuro en toda aplicación del Mac. Con γ 2,4 y un perfil que lo dice, ColorSync y un lector
/// ICC estricto leen lo mismo (DT025).
pub fn trc(space: OutputSpace) -> OutputTrc {
    match space {
        OutputSpace::Rec2020 => OutputTrc::Gamma(2.4),
        s => s.trc(),
    }
}

/// Si la salida de `space` la codifica el motor (desde la lineal de Lightcraft) en vez de Lightcraft.
pub fn encoded_by_engine(space: OutputSpace) -> bool {
    trc(space) != space.trc()
}

/// La curva del espacio como `para` de ICC: (tipo, parámetros).
pub fn curve(space: OutputSpace) -> [f64; 5] {
    match trc(space) {
        OutputTrc::Srgb => {
            let p = icc::SRGB_PARA;
            [p[0], p[1], p[2], p[3], p[4]]
        }
        // γ pura como tipo 3 con a = 1 y sin tramo lineal: el tipo 0 lo lee ColorSync con pendiente cerca del negro (DT021).
        OutputTrc::Gamma(g) => [g as f64, 1.0, 0.0, 0.0, 0.0],
        // Inversa de la OETF de BT.709/BT.2020: (e + 0,099)/1,099 elevado a 1/0,45 desde 0,081; e/4,5 por debajo.
        OutputTrc::Rec709 => [1.0 / 0.45, 1.0 / 1.099, 0.099 / 1.099, 1.0 / 4.5, 0.081],
    }
}

fn description(space: OutputSpace) -> &'static str {
    match space {
        OutputSpace::Srgb => "sRGB (CedarLabs, IEC 61966-2-1)",
        OutputSpace::DisplayP3 => "Display P3 (CedarLabs)",
        OutputSpace::AdobeRgb => "Adobe RGB (1998) compatible (CedarLabs)",
        OutputSpace::ProPhoto => "ProPhoto RGB (CedarLabs)",
        OutputSpace::Rec2020 => "Rec. 2020 (CedarLabs)",
    }
}

fn build(space: OutputSpace) -> Vec<u8> {
    let chad = bradford(space.rgb_space().white, pcs_white()).0;
    let flat =
        [chad[0][0], chad[0][1], chad[0][2], chad[1][0], chad[1][1], chad[1][2], chad[2][0], chad[2][1], chad[2][2]];
    icc::rgb_matrix_profile(description(space), colorants(space), flat, curve(space))
}

/// El perfil de un espacio de salida. Determinista; se genera una vez por proceso.
pub fn profile(space: OutputSpace) -> &'static [u8] {
    static P: [OnceLock<Vec<u8>>; 5] = [const { OnceLock::new() }; 5];
    let i = OutputSpace::ALL.iter().position(|s| *s == space).expect("los cinco espacios");
    P[i].get_or_init(|| build(space))
}

/// El perfil gris con la curva de un espacio: el mismo número, la misma luz que un gris de ese espacio (T012).
pub fn gray_profile(space: OutputSpace) -> &'static [u8] {
    static P: [OnceLock<Vec<u8>>; 5] = [const { OnceLock::new() }; 5];
    let i = OutputSpace::ALL.iter().position(|s| *s == space).expect("los cinco espacios");
    P[i].get_or_init(|| icc::gray_profile(&format!("Gris con la curva de {}", description(space)), curve(space)))
}

/// Los pesos de R, G y B en la luminancia de un espacio.
pub fn luminance_weights(space: OutputSpace) -> [f64; 3] {
    let y = colorants(space).map(|c| c[1]);
    let suma: f64 = y.iter().sum();
    y.map(|v| v / suma)
}

/// Tolerancia para reconocer un perfil estándar y exportar en su espacio: los primarios redondeados a s15Fixed16 y
/// adaptados con otra Bradford (cada fabricante redondea distinto) se separan hasta ~2e-3 de los calculados. Y la curva,
/// medida en 65 puntos de su dominio, como diferencia de valor lineal.
const TOL_STANDARD: f64 = 3e-3;
/// Tolerancia para tratar el perfil como el estándar **exacto** (mismos números que Lightcraft): sólo el redondeo de
/// s15Fixed16 y de las tablas de referencia (medido: sRGB v4 habitual, 2,6e-4; el Adobe RGB de ImageIO, 8e-6).
const TOL_EXACT: f64 = 5e-4;

fn matching(color: &ColorInfo, tol: f64) -> Option<OutputSpace> {
    let Model::Rgb { trc, primaries } = &color.model else { return None };
    OutputSpace::ALL.into_iter().find(|&space| {
        let c = colorants(space);
        let prim_ok = (0..3).all(|i| (0..3).all(|k| (primaries[i][k] - c[i][k]).abs() <= tol));
        let t = self::trc(space);
        let curve_ok = trc.iter().all(|tr| {
            (0..=64).all(|i| {
                let x = i as f64 / 64.0;
                (tr.to_linear(x) - t.decode(x as f32) as f64).abs() <= tol
            })
        });
        prim_ok && curve_ok
    })
}

/// El espacio estándar que describe el perfil de la imagen, si es uno de los cinco: mismos primarios y misma curva en
/// los tres canales. Un perfil gris o de otro espacio da `None`.
pub fn standard_space(color: &ColorInfo) -> Option<OutputSpace> {
    matching(color, TOL_STANDARD)
}

/// El espacio estándar del perfil si sólo lo separa el redondeo: entonces la entrada usa los números exactos del
/// espacio, los mismos con los que Lightcraft vuelve a él, y el revelado neutro devuelve el original (DT021).
pub fn exact_standard_space(color: &ColorInfo) -> Option<OutputSpace> {
    matching(color, TOL_EXACT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_primarios_de_srgb_coinciden_con_los_del_perfil_srgb_de_referencia() {
        // Los de los perfiles sRGB v4 habituales (los que ya usa el motor para asignar sRGB). Ellos mismos no suman el
        // blanco del PCS (Z: 0,825189 frente a 0,8249, 2,9e-4 de redondeo): la tolerancia es ese error, no más.
        let ref_d50 = [[0.436065, 0.222493, 0.013924], [0.385154, 0.716888, 0.097093], [0.143066, 0.060608, 0.714172]];
        let c = colorants(OutputSpace::Srgb);
        for i in 0..3 {
            for k in 0..3 {
                assert!((c[i][k] - ref_d50[i][k]).abs() < 5e-4, "{i},{k}: {} frente a {}", c[i][k], ref_d50[i][k]);
            }
        }
    }

    #[test]
    fn los_primarios_calculados_suman_el_blanco_del_pcs() {
        for space in OutputSpace::ALL {
            let c = colorants(space);
            for k in 0..3 {
                let s: f64 = c.iter().map(|p| p[k]).sum();
                assert!((s - icc::PCS_D50[k]).abs() < 1e-9, "{space:?} componente {k}: {s}");
            }
        }
    }

    #[test]
    fn cada_perfil_generado_se_lee_y_describe_su_espacio() {
        for space in OutputSpace::ALL {
            let bytes = profile(space);
            let info = ColorInfo::from_embedded(bytes.to_vec(), 3).unwrap();
            assert_eq!(standard_space(&info), Some(space), "{space:?}");
            // La suma de los primarios es el blanco del PCS: el blanco del espacio va al blanco D50.
            let Model::Rgb { primaries, .. } = &info.model else { panic!() };
            for k in 0..3 {
                let s: f64 = primaries.iter().map(|p| p[k]).sum();
                assert!((s - icc::PCS_D50[k]).abs() < 2e-3, "{space:?} componente {k}: {s}");
            }
        }
    }

    #[test]
    fn cada_curva_va_como_para_de_tipo_3() {
        // ColorSync lee el tipo 0 (γ pura) con una pendiente lineal cerca del negro: un 1/255 de Adobe RGB, 48 veces más
        // claro (DT021). Lo que juzga de verdad es CedarChecks (la exportación de Adobe RGB contra ColorSync); esto lo
        // para antes, en `cargo test`.
        for space in OutputSpace::ALL {
            let p = profile(space);
            let mut i = 0;
            let mut n = 0;
            while let Some(k) = p[i..].windows(4).position(|w| w == b"para") {
                let at = i + k;
                assert_eq!(u16::from_be_bytes([p[at + 8], p[at + 9]]), 3, "{space:?}: para de tipo distinto de 3");
                n += 1;
                i = at + 4;
            }
            assert!(n >= 1, "{space:?}: sin curva para");
        }
    }

    #[test]
    fn la_curva_es_la_de_lightcraft_salvo_en_rec2020() {
        for space in OutputSpace::ALL {
            assert_eq!(encoded_by_engine(space), space == OutputSpace::Rec2020, "{space:?}");
        }
        assert_eq!(trc(OutputSpace::Rec2020), OutputTrc::Gamma(2.4));
    }

    #[test]
    fn la_curva_del_perfil_es_la_que_codifica_la_salida() {
        for space in OutputSpace::ALL {
            let info = ColorInfo::from_embedded(profile(space).to_vec(), 3).unwrap();
            let t = trc(space);
            for i in 0..=1000 {
                let e = i as f64 / 1000.0;
                let ours = info.trc(0).to_linear(e);
                let theirs = t.decode(e as f32) as f64;
                assert!((ours - theirs).abs() < 1e-4, "{space:?} en {e}: {ours} frente a {theirs}");
            }
        }
    }

    #[test]
    fn el_perfil_srgb_que_se_asigna_es_srgb_y_un_gris_no_es_ninguno() {
        assert_eq!(standard_space(&ColorInfo::assumed(3)), Some(OutputSpace::Srgb));
        assert_eq!(standard_space(&ColorInfo::assumed(1)), None);
    }

    #[test]
    fn el_perfil_es_siempre_el_mismo() {
        assert_eq!(build(OutputSpace::DisplayP3), build(OutputSpace::DisplayP3));
        assert_eq!(profile(OutputSpace::DisplayP3).as_ptr(), profile(OutputSpace::DisplayP3).as_ptr());
    }
}
