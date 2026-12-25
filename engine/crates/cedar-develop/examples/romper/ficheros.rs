//! Ficheros rotos: cortados, con bytes cambiados, con cabeceras que mienten.

use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Session};
use cedar_engine::pipeline::RenderRequest;

use crate::Azar;

/// Dónde se cambia: la mitad de las veces en la cabecera, que es donde están los tamaños.
fn sitio(a: &mut Azar, n: usize) -> usize {
    match a.hasta(4) {
        0 | 1 => a.hasta(n.min(600)),
        2 => n - 1 - a.hasta(n.min(600)),
        _ => a.hasta(n),
    }
}

pub fn romper(bien: &[Vec<u8>], mut a: Azar) -> (usize, String, Vec<u8>) {
    let cual = a.hasta(bien.len());
    let mut v = bien[cual].clone();
    let mut que = Vec::new();
    for _ in 0..1 + a.hasta(3) {
        if v.is_empty() {
            break;
        }
        let i = sitio(&mut a, v.len());
        match a.hasta(8) {
            0 => {
                v.truncate(i);
                que.push(format!("cortado en {i}"));
            }
            1 => {
                for _ in 0..1 + a.hasta(8) {
                    let i = sitio(&mut a, v.len());
                    v[i] = a.n() as u8;
                }
                que.push("bytes al azar".into());
            }
            2 => {
                v[i] ^= 1 << a.hasta(8);
                que.push(format!("un bit en {i}"));
            }
            3 | 4 => {
                let raros = [
                    0,
                    1,
                    0x7F,
                    0x80,
                    0xFF,
                    0x7FFF,
                    0x8000,
                    0xFFFF,
                    0x7FFF_FFFF,
                    0x8000_0000,
                    0xFFFF_FFFF,
                    65_500,
                    1 << 20,
                ];
                let x: u32 = raros[a.hasta(raros.len())];
                let largo = if a.hasta(2) == 0 { 2 } else { 4 };
                let b = if a.hasta(2) == 0 { x.to_le_bytes().to_vec() } else { x.to_be_bytes()[4 - largo..].to_vec() };
                let j = i & !1;
                let k = largo.min(v.len() - j);
                v[j..j + k].copy_from_slice(&b[..k]);
                que.push(format!("{x} de {largo} bytes en {j}"));
            }
            5 => {
                let hasta = (i + 1 + a.hasta(400)).min(v.len());
                v.drain(i..hasta);
                que.push(format!("sin {i}..{hasta}"));
            }
            6 => {
                let hasta = (i + 1 + a.hasta(400)).min(v.len());
                let trozo = v[i..hasta].to_vec();
                v.splice(i..i, trozo);
                que.push(format!("repetido {i}..{hasta}"));
            }
            _ => {
                let otro = &bien[a.hasta(bien.len())];
                let j = a.hasta(otro.len());
                v.truncate(i);
                v.extend_from_slice(&otro[j..]);
                que.push(format!("hasta {i} y sigue otro desde {j}"));
            }
        }
    }
    if v.starts_with(b"\x89PNG\r\n\x1a\n") {
        sumas_png(&mut v);
    }
    (cual, que.join(", "), v)
}

/// Rehace las sumas de control de un PNG: sin esto, casi todos se quedan en ellas y no se prueba lo que viene después.
fn sumas_png(v: &mut [u8]) {
    let mut i = 8;
    while let Some(b) = v.get(i..i + 4) {
        let n = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
        let Some(fin) = i.checked_add(8 + n).filter(|f| f + 4 <= v.len()) else { return };
        let mut c = u32::MAX;
        for &b in &v[i + 4..fin] {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        v[fin..fin + 4].copy_from_slice(&(!c).to_be_bytes());
        i = fin + 4;
    }
}

/// Lo que se hace con un fichero al abrirlo en la app: su información, una vista, un punto, el histograma y una exportación.
pub fn usar(v: &[u8]) -> Result<(), String> {
    let s = Session::from_bytes(v).map_err(|e| format!("abrir: {}", e))?;
    let i = s.info();
    let d = Develop::neutral();
    let doc = Document::from(d.clone());
    let no = AtomicBool::new(false);
    let r = |e: cedar_engine::Error| format!("usar: {}", e);
    let _enseñada =
        s.render_view(&doc, RenderRequest { max_side: 256, bits: 8, clip_overlay: false }, &no).map_err(r)?;
    s.read_point(&d, 0.5, 0.5).map_err(r)?;
    s.histogram(&doc).map_err(r)?;
    if (i.width as u64) * (i.height as u64) < 4_000_000 {
        s.render(&doc, RenderRequest { max_side: 0, bits: 16, clip_overlay: false }, &no).map_err(r)?;
    }
    Ok(())
}
