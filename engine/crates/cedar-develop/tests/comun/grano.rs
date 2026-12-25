//! La carta de colores con el grano plantado de las pruebas de los rangos (T072) y del color por punto (T081).

use cedar_develop::Session;
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_profile;
use cedar_engine::tone::{RenderBuffer, RenderData};

pub const W: usize = 2560;
pub const H: usize = 640;
/// Ocho colores a lo ancho, en sRGB lineal.
pub const COLORES: [[f64; 3]; 8] = [
    [0.40, 0.05, 0.05],
    [0.05, 0.30, 0.06],
    [0.04, 0.08, 0.45],
    [0.45, 0.35, 0.04],
    [0.05, 0.30, 0.35],
    [0.35, 0.06, 0.30],
    [0.50, 0.25, 0.12],
    [0.20, 0.20, 0.20],
];

/// La carta, con un grano de `sigma` (relativo, por canal y por píxel) encima.
pub fn carta(sigma: f64) -> Session {
    con_grano(sigma, |v, _| v)
}

/// La carta en un negativo color escaneado: cada canal, con su base y su contraste, y el margen sin exponer (la base).
pub fn negativo(sigma: f64) -> Session {
    con_grano(sigma, |v, (x, y, c)| {
        let margen = !(W / 20..W - W / 20).contains(&x) || !(H / 10..H - H / 10).contains(&y);
        let base = [0.75, 0.40, 0.22][c];
        if margen { base } else { base * (1.0 + v / 0.004).powf([-0.55, -0.62, -0.66][c]) }
    })
}

/// La carta con cada valor por `f` (y su sitio y su canal), y el grano después: el que ve el escáner.
pub fn con_grano(sigma: f64, f: impl Fn(f64, (usize, usize, usize)) -> f64) -> Session {
    con_grano_de(1, sigma, f)
}

/// Con el grano en motas de `lado` píxeles: el de una película escaneada fina ocupa varios.
pub fn con_grano_de(lado: usize, sigma: f64, f: impl Fn(f64, (usize, usize, usize)) -> f64) -> Session {
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut azar = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) as f64 / (1u64 << 53) as f64
    };
    let q = |v: f64| {
        let v = v.clamp(0.0, 1.0);
        let c = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (c * 65535.0).round() as u16
    };
    // la suma de doce uniformes, menos seis: una normal
    let motas: Vec<f64> =
        (0..(W / lado) * (H / lado) * 3).map(|_| (0..12).map(|_| azar()).sum::<f64>() - 6.0).collect();
    let mut datos = Vec::with_capacity(W * H * 4);
    for i in 0..W * H {
        for (c, v) in COLORES[i % W * 8 / W].into_iter().enumerate() {
            let g = motas[3 * ((i / W / lado) * (W / lado) + i % W / lado) + c];
            datos.push(q(f(v, (i % W, i / W, c)) * (1.0 + sigma * g)));
        }
        datos.push(u16::MAX);
    }
    let buf = RenderBuffer { width: W as u32, height: H as u32, channels: 4, data: RenderData::U16(datos) };
    Session::from_bytes(&encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap()
}

/// Una franja roja de `a` píxeles, sobre gris, en la mitad derecha; la izquierda, toda roja, para pinchar.
pub fn franja(x: usize, c: usize, a: usize) -> f64 {
    COLORES[if x < W / 2 || (3 * W / 4..3 * W / 4 + a).contains(&x) { 0 } else { 7 }][c]
}

pub fn sin_gpu() -> bool {
    let sin = std::env::var_os("CEDAR_SIN_GPU").is_some();
    if sin {
        eprintln!("saltado a sabiendas: CEDAR_SIN_GPU");
    }
    sin
}
