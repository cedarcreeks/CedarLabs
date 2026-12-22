//! Demostración del negativo B/N (I10): una foto positiva → el negativo que daría un escáner → el positivo de CedarLabs.
//!
//! La foto se toma como la escena: su luminancia lineal es la exposición. El negativo sigue la recta de la película
//! (γ 0,65, `D_min` 0,25, la base a 0,9 en el escaneo), con un margen de película sin exponer y algo de grano, y se escribe
//! como un TIFF gris de 16 bits y gamma 2,2. Después se revela por la sesión de CedarLabs como lo haría la app: medir y
//! convertir con los ajustes por defecto (Monochrome).
//!
//! Uso: cargo run --release -p cedar-develop --example demo_negativo -- FOTO X Y ANCHO ALTO CARPETA

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cedar_develop::{DEFAULT_BORDER, Develop, Document, Interpretation, Session};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::gray_profile;
use cedar_engine::image::Pixels;
use cedar_engine::pipeline;
use cedar_engine::tone::{RenderBuffer, RenderData};

fn srgb_decode(v: f64) -> f64 {
    if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let foto = PathBuf::from(&a[1]);
    let n = |i: usize| a[i].parse::<usize>().expect("número");
    let (x0, y0, w, h) = (n(2), n(3), n(4), n(5));
    let dir = PathBuf::from(&a[6]);
    std::fs::create_dir_all(&dir).unwrap();

    let s = pipeline::Session::open(&foto).unwrap();
    let img = s.image();
    let Pixels::U8(px) = &img.pixels else { panic!("una foto de 8 bits") };
    let (iw, c) = (img.width as usize, img.channels as usize);
    // La escena: luminancia lineal de la foto (Rec. 709), con un margen del 5 % de película sin exponer alrededor.
    let (mw, mh) = (w / 20, h / 20);
    let (tw, th) = (w + 2 * mw, h + 2 * mh);
    let mut y_escena = vec![None; tw * th];
    for y in 0..h {
        for x in 0..w {
            let i = ((y0 + y) * iw + x0 + x) * c;
            let rgb = [0, 1, 2].map(|k| srgb_decode(px[i + k.min(c - 1)] as f64 / 255.0));
            y_escena[(y + mh) * tw + x + mw] = Some(0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]);
        }
    }
    // La exposición mínima de la película (H₀): el 0,2 % más oscuro de la escena.
    let mut orden: Vec<f64> = y_escena.iter().flatten().copied().collect();
    orden.sort_by(|p, q| p.partial_cmp(q).unwrap());
    let h0 = orden[orden.len() / 500].max(1e-4);
    let (gamma, d_min, base) = (0.65, 0.25, 0.9);
    let mut semilla = 0x2545_F491_4F6C_DD1Du64;
    let mut grano = || {
        semilla ^= semilla << 13;
        semilla ^= semilla >> 7;
        semilla ^= semilla << 17;
        ((semilla >> 11) as f64 / (1u64 << 53) as f64 - 0.5) * 0.012
    };
    let negativo: Vec<u16> = y_escena
        .iter()
        .map(|e| {
            let d = match e {
                None => d_min,
                Some(v) => d_min + gamma * (v.max(h0) / h0).log10() + grano(),
            };
            let t = (base * 10f64.powf(-(d - d_min))).clamp(0.0, 1.0);
            (t.powf(1.0 / 2.2) * 65535.0).round() as u16
        })
        .collect();
    let buf = RenderBuffer { width: tw as u32, height: th as u32, channels: 1, data: RenderData::U16(negativo) };
    let icc = gray_profile("Escáner gris gamma 2,2 (demostración)", [2.2, 1.0, 0.0, 0.0, 0.0]);
    let tiff = encode(&buf, &icc, ExportFormat::Tiff16).unwrap();
    let ruta_neg = dir.join("1_negativo_escaneado.tif");
    std::fs::write(&ruta_neg, &tiff).unwrap();

    // CedarLabs: abrir, elegir «negativo B/N», medir y revelar con los ajustes por defecto.
    let sesion = Session::open(&ruta_neg).unwrap();
    let doc = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    let medido = sesion.measure_negative(&doc, DEFAULT_BORDER).unwrap();
    let m = medido.interpretation.negative.as_ref().unwrap().measured.unwrap();
    println!("medida: base {:.4}, negro {:.4}, blanco {:.4} (luz lineal)", m.base[1], m.black[1], m.white[1]);
    let no = AtomicBool::new(false);
    let ruta_pos = dir.join("2_positivo_cedarlabs.tif");
    let rep = sesion.export(&Document::from(medido.clone()), &ruta_pos, ExportFormat::Tiff16, &no).unwrap();
    println!("positivo: {} ({})", ruta_pos.display(), rep.profile);
    // Lo mismo con algo más de contraste y luz en el revelado, para enseñar que el revelado va aparte.
    let mut retocado = medido;
    retocado.set("negative.contrast", 15.0).unwrap();
    retocado.set("negative.exposure", 0.3).unwrap();
    let ruta_ret = dir.join("3_positivo_con_mas_contraste.tif");
    sesion.export(&Document::from(retocado), &ruta_ret, ExportFormat::Tiff16, &no).unwrap();
    println!("retocado: {}", ruta_ret.display());
}
