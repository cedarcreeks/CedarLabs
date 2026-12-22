//! El motor de verdad para ajustar un preset desde fuera (T042, el preset Noritsu): abre los negativos, mide cada uno como
//! la app, y por cada línea de la entrada, `[[foto, {ajustes parciales}], …]` (JSON), escribe las vistas reveladas con esos
//! ajustes puestos como los pone un preset al 100 %. La salida, en binario: ancho y alto (u32) y los píxeles RGB en u16, de
//! 0 a 65535, por vista y en el orden pedido. Quien ajusta, en `datos/referencia_noritsu_2026-12-22/`.
//!
//! Con `digital:` delante, el fichero es una imagen positiva (una carta de color) y no se convierte; con `bn:`, un negativo
//! de blanco y negro. La clave `controles` de unos ajustes, `{id: valor}`, mueve controles de la app (los `negative.…`).
//!
//! Uso: cargo run --release -p cedar-develop --example ajusta_preset -- LADO F1.tif digital:CARTA.png …

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cedar_develop::{DEFAULT_BORDER, Develop, Document, Interpretation, Session};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use lightcraft_develop::Preset;
use rayon::prelude::*;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let max_side = a[1].parse().unwrap();
    let c41 = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    let bn = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    let fotos: Vec<(Session, Develop)> = a[2..]
        .iter()
        .map(|f| {
            let (digital, es_bn) = (f.strip_prefix("digital:"), f.strip_prefix("bn:"));
            let s = Session::open(&PathBuf::from(digital.or(es_bn).unwrap_or(f))).unwrap();
            s.set_gpu(false);
            let d = match digital {
                Some(_) => Develop::neutral(),
                None => s.measure_negative(if es_bn.is_some() { &bn } else { &c41 }, DEFAULT_BORDER).unwrap(),
            };
            (s, d)
        })
        .collect();
    let mut out = std::io::stdout().lock();
    for linea in std::io::stdin().lock().lines() {
        let pedidos: Vec<(usize, serde_json::Value)> = serde_json::from_str(&linea.unwrap()).unwrap();
        let vistas: Vec<Vec<u8>> = pedidos
            .into_par_iter()
            .map(|(i, mut settings)| {
                let controles = settings.as_object_mut().and_then(|o| o.remove("controles"));
                let (s, d) = &fotos[i];
                let p = Preset {
                    id: "x".into(),
                    name: "x".into(),
                    group: "x".into(),
                    settings,
                    favorite: false,
                    builtin: true,
                };
                let mut d = Develop { develop: p.apply_on(&d.develop, &d.develop, 1.0), ..d.clone() };
                if let Some(c) = controles.as_ref().and_then(|c| c.as_object()) {
                    if d.interpretation.negative.is_some() {
                        d = d.with_negative_advanced(true).unwrap();
                    }
                    c.iter().for_each(|(id, v)| d.set(id, v.as_f64().unwrap()).unwrap());
                }
                d.validate().unwrap();
                let req = RenderRequest { max_side, bits: 16, clip_overlay: false };
                let r = s.render(&Document::from(d), req, &AtomicBool::new(false)).unwrap();
                let RenderData::U16(v) = &r.buffer.data else { panic!("se pidieron 16 bits") };
                let (w, h) = (r.buffer.width as usize, r.buffer.height as usize);
                let canales = v.len() / (w * h);
                let mut b = Vec::with_capacity(8 + w * h * 6);
                b.extend((w as u32).to_le_bytes());
                b.extend((h as u32).to_le_bytes());
                for px in v.chunks_exact(canales) {
                    px[..3].iter().for_each(|c| b.extend(c.to_le_bytes()));
                }
                b
            })
            .collect();
        vistas.iter().for_each(|v| out.write_all(v).unwrap());
        out.flush().unwrap();
    }
}
