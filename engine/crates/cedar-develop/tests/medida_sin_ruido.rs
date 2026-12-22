//! T056: la medida del negativo no la decide el ruido. De día, el cielo es lo más denso de un negativo color, y en azul deja
//! pasar tan poca luz que el grano y el ruido del escáner valen casi tanto como ella: el 0,3 % más denso, píxel a píxel, era la
//! cola del ruido, el blanco del azul quedaba más allá del cielo y el cielo salía amarillo. El juez es la misma película sin
//! ruido.

use cedar_develop::{DEFAULT_BORDER, Develop, Interpretation, Session};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_profile;
use cedar_engine::tone::{RenderBuffer, RenderData};
use lightcraft_develop::NegativeMeasurement;

/// Un número de 0 a 1 que depende sólo del píxel y del canal (splitmix64).
fn azar(x: usize, y: usize, c: usize) -> f64 {
    let mut z = ((x as u64) << 34 ^ (y as u64) << 4 ^ c as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)) as f64 / u64::MAX as f64
}

/// La película de un escaneo de `w` × `h`: a la izquierda la rampa de la escena y a la derecha, un tercio de cielo liso. En luz
/// lineal, con lo que se midió en la tira de día del V100: base 0,31/0,083/0,020 y cielo 0,020/0,0019/0,0008. `ruido` es el
/// ruido aditivo, igual en los tres canales, como el de un sensor.
fn pelicula(w: usize, h: usize, ruido: f64) -> Session {
    let (base, cielo) = ([0.31, 0.083, 0.020], [0.020, 0.0019, 0.0008f64]);
    let srgb = |v: f64| if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    let mut datos = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let t = (x as f64 / (w - 1) as f64 * 1.5).min(1.0);
            for c in 0..3 {
                // Densidad proporcional a la escena, y dos sorteos sumados: una cola suave, no un escalón.
                let v: f64 = base[c] * (cielo[c] / base[c]).powf(t);
                let v = v + ruido * (azar(x, y, c) + azar(x, y, c + 3) - 1.0);
                datos.push((srgb(v.clamp(0.0, 1.0)) * 65535.0).round() as u16);
            }
            datos.push(u16::MAX);
        }
    }
    let buf = RenderBuffer { width: w as u32, height: h as u32, channels: 4, data: RenderData::U16(datos) };
    Session::from_bytes(&encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap()
}

fn medida(s: &Session) -> NegativeMeasurement {
    let d = Develop { interpretation: Interpretation::negative_colour(), ..Develop::neutral() };
    s.measure_negative(&d, DEFAULT_BORDER).unwrap().interpretation.negative.unwrap().measured.unwrap()
}

/// Lo que se separa el blanco medido del de la película sin ruido, en densidad y por canal.
fn error_del_blanco(w: usize, h: usize, ruido: f64) -> [f64; 3] {
    let (limpia, sucia) = (medida(&pelicula(w, h, 0.0)), medida(&pelicula(w, h, ruido)));
    [0, 1, 2].map(|c| (limpia.white[c] / sucia.white[c]).log10())
}

#[test]
fn t056_el_ruido_del_azul_no_mueve_el_blanco() {
    // El ruido que hacía falta en la tira: el extremo del azul, 0,27 de densidad más allá del cielo típico.
    let e = error_del_blanco(3000, 2000, 0.0005);
    assert!(e.iter().all(|v| v.abs() < 0.08), "el blanco se separa de la película sin ruido, en densidad: {e:.3?}");
}

#[test]
fn t056_un_escaneo_pequeno_se_mide_como_siempre() {
    // Lo que cabe entero no se promedia: la medida es la de Lightcraft, al bit (la de antes).
    let (w, h) = (900, 600);
    let s = pelicula(w, h, 0.0005);
    let suya = lightcraft_pipeline::negative::measure(&s.working(), DEFAULT_BORDER, true).unwrap();
    assert_eq!(medida(&s), suya);
}
