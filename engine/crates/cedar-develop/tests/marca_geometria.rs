//! I13.5, G5: el mapa de lo no capturado (DT024) y la marca de recorte (`J`) con geometría. Cada píxel del original
//! cuenta en el píxel de la vista donde cae su centro, por la misma transformación que el revelado (orientación, volteos,
//! recorte, giro, perspectiva y óptica, el `Frame` de Lightcraft); a un píxel de la vista donde no cae ningún centro (al
//! ampliar) le toca el del original bajo el suyo; y fuera de la foto no hay nada que marcar.
//!
//! El juez, escrito antes de medir: con un recorte alineado a píxeles, lo del original (magenta) es la ventana del mapa
//! entero, punto a punto salvo un píxel de borde; voltear y girar la foto un cuarto de vuelta lo llevan con ella, sin margen;
//! con giro, perspectiva o distorsión (lo que no tiene un mapa «entero» con que compararse), cada píxel de la vista marca lo
//! que lee según el `out_to_mask` de Lightcraft (el camino inverso, que el código no usa para contar).
//!
//! Corregido tras la primera medida, con su causa medida: lo del revelado (rojo y azul) no se compara con el mapa entero,
//! porque la vista de 8 bits lleva un tramado que depende del píxel de salida (la vista volteada difiere en 1 del espejo de
//! la sin voltear en el 26 % de los canales; a 16 bits, en ninguno): se juzga por su regla sobre la vista de la misma
//! geometría. Y «fuera de la foto» es a más de medio píxel de la vista (unos 2 px del original a 3:1), no a 1 px: un píxel
//! de la vista cuyo centro cae a 1,2 px fuera aún cubre píxeles del borde.

#[path = "comun/prueba.rs"]
#[allow(dead_code)]
mod prueba;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cedar_develop::sesion::capture;
use cedar_develop::{Develop, Document, Session, recorte};
use cedar_engine::image::Pixels;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use lightcraft_geom::{Orientation, Point};
use lightcraft_pipeline::geometry::Frame;
use serde_json::json;

fn ruta(n: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(n)
}

fn con_exposicion(ev: f64) -> Develop {
    let mut d = Develop::neutral();
    d.set("light.exposure", ev).unwrap();
    d
}

/// La vista de 8 bits sin marca.
fn vista(s: &Session, d: &Develop, lado: u32) -> Vec<u8> {
    let r = s.render(
        &Document::from(d.clone()),
        RenderRequest { max_side: lado, bits: 8, clip_overlay: false },
        &AtomicBool::new(false),
    );
    let RenderData::U8(v) = r.unwrap().buffer.data else { panic!("8 bits") };
    v
}

/// Lo del original del código (`Some(alto)`), o `None` si no es del original.
fn del_original(c: u8) -> Option<bool> {
    match c {
        capture::SOURCE_HIGH => Some(true),
        capture::SOURCE_LOW => Some(false),
        _ => None,
    }
}

/// Un código que no es del original sigue la regla del revelado sobre su vista: rojo con un canal a 255, azul con uno a 0.
fn regla_del_revelado(c: u8, px: &[u8]) -> bool {
    let esperado = if px[..3].contains(&255) {
        capture::RENDER_HIGH
    } else if px[..3].contains(&0) {
        capture::RENDER_LOW
    } else {
        capture::OK
    };
    c == esperado
}

fn orden(d: &Develop, w: u32, h: u32, o: &str, p: serde_json::Value) -> Develop {
    recorte::aplicar(d, w, h, o, &p).unwrap_or_else(|e| panic!("{o} {p}: {e}"))
}

/// Con un recorte alineado a píxeles y la vista a resolución completa, el mapa es la ventana del mapa sin recortar.
#[test]
fn g5_un_recorte_alineado_es_la_ventana_del_mapa_entero() {
    let s = Session::open(&ruta("p3_16.tif")).unwrap();
    let (w, h) = (s.engine().image().width, s.engine().image().height);
    // p3_16.tif lleva un marco de 1 px y un bloque de 15 × 15 en cada esquina recortados en el original, y lo que el
    // revelado a −3 EV lleva a 0 está a menos de 8 px del borde (medido: 906 píxeles, ninguno más adentro): la ventana deja
    // fuera sólo el marco, para que salgan los cinco códigos.
    let (x0, y0, x1, y1) = (1, 1, w - 1, h - 1);
    let mut vistos = [0usize; 5];
    for ev in [1.5, -3.0] {
        let base = con_exposicion(ev);
        let entero = s.capture_map(&Document::from(base.clone()), 0).unwrap();
        assert_eq!((entero.width, entero.height), (w, h));
        let rect =
            json!({"rect": [x0 as f64 / w as f64, y0 as f64 / h as f64, x1 as f64 / w as f64, y1 as f64 / h as f64]});
        let d = orden(&base, w, h, "crop.set", rect);
        let m = s.capture_map(&Document::from(d.clone()), 0).unwrap();
        let (mw, mh) = (m.width as usize, m.height as usize);
        assert_eq!((mw, mh), ((x1 - x0) as usize, (y1 - y0) as usize), "{ev} EV: el tamaño del recorte");
        let v = vista(&s, &d, 0);
        for ry in 1..mh - 1 {
            for rx in 1..mw - 1 {
                let (a, b) = (m.codes[ry * mw + rx], entero.codes[(y0 as usize + ry) * w as usize + x0 as usize + rx]);
                assert_eq!(
                    del_original(a),
                    del_original(b),
                    "{ev} EV, píxel ({rx}, {ry}) del recorte: {a} frente a {b}"
                );
                let r = ry * mw + rx;
                assert!(
                    del_original(a).is_some() || regla_del_revelado(a, &v[r * 4..r * 4 + 4]),
                    "{ev} EV, ({rx}, {ry}): {a}"
                );
                vistos[a as usize] += 1;
            }
        }
        let mut contados = [0u64; 5];
        m.codes.iter().for_each(|&c| contados[c as usize] += 1);
        assert_eq!(contados, m.counts, "{ev} EV: las cuentas del mapa recortado");
    }
    assert!(vistos.iter().all(|&n| n > 0), "algún código no sale dentro del recorte: {vistos:?}");
}

/// Voltear y girar la foto un cuarto de vuelta llevan el mapa con ella, píxel a píxel.
#[test]
fn g5_voltear_y_girar_la_foto_lleva_el_mapa_con_ella() {
    orientaciones_llevan_el_mapa(&Session::open(&ruta("p3_16.tif")).unwrap(), con_exposicion(1.5));
}

/// Lo mismo en una foto sin simetrías: lo recortado de p3_16 (el marco y las cuatro esquinas) es simétrico de arriba abajo y
/// de izquierda a derecha, y un volteo cambiado por el otro pasaba (el mutante `volteo_al_reves` sobrevivió).
#[test]
fn g5_voltear_y_girar_una_foto_sin_simetrias() {
    let tiff = prueba::tiff_rgb(|i| {
        let (x, y) = (i % prueba::ANCHO, i / prueba::ANCHO);
        if (20..50).contains(&x) && (10..30).contains(&y) || x % 7 == 3 && y % 5 == 1 {
            [1.0; 3]
        } else if x % 11 == 2 && y % 13 == 4 || (300..310).contains(&x) && (200..240).contains(&y) {
            [0.0; 3]
        } else {
            [0.18; 3]
        }
    });
    orientaciones_llevan_el_mapa(&Session::from_bytes(&tiff).unwrap(), Develop::neutral());
}

/// Cada orientación lleva lo del original de cada píxel a su sitio, al píxel; lo del revelado sigue su regla sobre su vista.
fn orientaciones_llevan_el_mapa(s: &Session, base: Develop) {
    let (w, h) = (s.engine().image().width as usize, s.engine().image().height as usize);
    let entero = s.capture_map(&Document::from(base.clone()), 0).unwrap();
    // (órdenes, orientación de la foto, ancho de la vista, dónde va el píxel (x, y) del original). Los volteos de las órdenes
    // van en la geometría; una orientación espejada (la de un EXIF 2, 4, 5 o 7) va en la orientación, por otro camino.
    type Destino = fn(usize, usize, usize, usize) -> (usize, usize);
    let casos: [(&[&str], Orientation, usize, Destino); 9] = [
        (&["photo.flipHorizontal"], Orientation::Normal, w, |x, y, w, _| (w - 1 - x, y)),
        (&["photo.flipVertical"], Orientation::Normal, w, |x, y, _, h| (x, h - 1 - y)),
        (&["photo.rotateRight"], Orientation::Normal, h, |x, y, _, h| (h - 1 - y, x)),
        (&["photo.rotateLeft"], Orientation::Normal, h, |x, y, w, _| (y, w - 1 - x)),
        // girar a la derecha y voltear lo que se ve: la traspuesta
        (&["photo.rotateRight", "photo.flipHorizontal"], Orientation::Normal, h, |x, y, _, _| (y, x)),
        (&[], Orientation::FlipH, w, |x, y, w, _| (w - 1 - x, y)),
        (&[], Orientation::FlipV, w, |x, y, _, h| (x, h - 1 - y)),
        (&[], Orientation::Transpose, h, |x, y, _, _| (y, x)),
        (&[], Orientation::Transverse, h, |x, y, w, h| (h - 1 - y, w - 1 - x)),
    ];
    for (ordenes, orientacion, ancho, destino) in casos {
        let mut d = base.clone();
        d.develop.orientation = orientacion;
        for o in ordenes {
            d = orden(&d, w as u32, h as u32, o, json!({}));
        }
        let m = s.capture_map(&Document::from(d.clone()), 0).unwrap();
        assert_eq!(
            (m.width as usize, m.height as usize),
            (ancho, w * h / ancho),
            "{ordenes:?} {orientacion:?}: el tamaño"
        );
        let v = vista(s, &d, 0);
        for y in 0..h {
            for x in 0..w {
                let c = del_original(entero.codes[y * w + x]);
                let (dx, dy) = destino(x, y, w, h);
                let i = dy * ancho + dx;
                assert_eq!(
                    del_original(m.codes[i]),
                    c,
                    "{ordenes:?} {orientacion:?}, píxel ({x}, {y}) en ({dx}, {dy})"
                );
                assert!(
                    c.is_some() || regla_del_revelado(m.codes[i], &v[i * 4..i * 4 + 4]),
                    "{ordenes:?} {orientacion:?}, ({x}, {y})"
                );
            }
        }
    }
}

/// Con giro, perspectiva o distorsión, en una vista reducida (unos 3 píxeles del original por píxel): (a) si el píxel del
/// original bajo el centro de un píxel de la vista está recortado arriba, ese píxel es magenta; (b) un píxel magenta tiene un
/// píxel recortado del original cerca de lo que lee; (c) fuera de la foto, nada; y la marca pinta exactamente el mapa.
#[test]
fn g5_con_giro_perspectiva_o_distorsion_cada_pixel_marca_lo_que_lee() {
    cada_pixel_marca_lo_que_lee(&Session::open(&ruta("p3_16.tif")).unwrap());
}

/// Lo mismo sobre píxeles recortados sueltos (uno de cada 7 × 7, sobre un gris): en p3_16 lo recortado va en bloques, y
/// un vecino recortado tapa un píxel suelto que la cuenta no viera.
#[test]
fn g5_los_pixeles_recortados_sueltos_tambien_se_ven() {
    let tiff = prueba::tiff_rgb(|i| {
        let (x, y) = (i % prueba::ANCHO, i / prueba::ANCHO);
        if x % 7 == 3 && y % 7 == 3 { [1.0; 3] } else { [0.18; 3] }
    });
    cada_pixel_marca_lo_que_lee(&Session::from_bytes(&tiff).unwrap());
}

fn cada_pixel_marca_lo_que_lee(s: &Session) {
    let img = s.engine().image();
    let (w, h, ch) = (img.width, img.height, img.channels as usize);
    let Pixels::U16(src) = &img.pixels else { panic!("la foto de prueba es de 16 bits") };
    let recortado = |x: i64, y: i64| {
        (0..w as i64).contains(&x) && (0..h as i64).contains(&y) && {
            let i = (y as usize * w as usize + x as usize) * ch;
            src[i..i + 3].contains(&65535)
        }
    };
    let base = con_exposicion(1.5);
    let restringido = orden(&base, w, h, "develop.merge", json!({"settings": {"geometry": {"constrain_crop": true}}}));
    let casos = [
        ("girada 7° con el recorte encajado", orden(&base, w, h, "crop.straighten", json!({"angle": 7.0}))),
        ("girada −4° sin encajar", {
            let mut d = base.clone();
            d.set("crop.angle", -4.0).unwrap();
            d
        }),
        (
            "perspectiva vertical 25",
            orden(&restringido, w, h, "develop.set", json!({"control": "geometry.vertical", "value": 25.0})),
        ),
        // Lightcraft escala la distorsión para llenar el marco (medido: la esquina de la vista cae dentro de la foto, a un
        // 0,7 % con −30 y a un 3,5 % con +30): no deja nada fuera, y lo de fuera lo prueba el giro sin encajar.
        ("distorsión −30", orden(&base, w, h, "develop.set", json!({"control": "optics.distortion", "value": -30.0}))),
        ("distorsión +30", orden(&base, w, h, "develop.set", json!({"control": "optics.distortion", "value": 30.0}))),
    ];
    // reducida (unos 3 píxeles del original por píxel) y a resolución completa (con giro, la cuadrícula de la vista cae
    // torcida sobre la del original: píxeles de la vista sin ningún centro y con dos)
    for (nombre, d, lado) in casos
        .iter()
        .flat_map(|(n, d)| [(n.to_string(), d.clone(), w.max(h) / 3), (format!("{n}, entera"), d.clone(), 0)])
    {
        let doc = Document::from(d.clone());
        let m = s.capture_map(&doc, lado).unwrap();
        let (mw, mh) = (m.width as usize, m.height as usize);
        let frame = Frame::with_lens(w as usize, h as usize, &d.effective(), true, None);
        let a_foto = frame.for_mask(true).out_to_mask(mw, mh);
        let paso = (w as f64 / mw as f64).max(h as f64 / mh as f64).max(1.0);
        let radio = (0.75 * paso + 1.5).ceil() as i64;
        let (mut magenta, mut fuera) = (0usize, 0usize);
        for ry in 0..mh {
            for rx in 0..mw {
                let n = a_foto.apply(Point::new(rx as f64 + 0.5, ry as f64 + 0.5));
                let (cx, cy) = (n.x * w as f64, n.y * h as f64);
                let codigo = m.codes[ry * mw + rx];
                let medio = 0.75 * paso;
                if cx < -medio || cy < -medio || cx > w as f64 + medio || cy > h as f64 + medio {
                    fuera += 1;
                    assert_eq!(codigo, capture::OK, "{nombre}: fuera de la foto, el píxel ({rx}, {ry}) marca {codigo}");
                    continue;
                }
                let (px, py) = (cx.floor() as i64, cy.floor() as i64);
                if recortado(px, py) {
                    assert_eq!(
                        codigo,
                        capture::SOURCE_HIGH,
                        "{nombre}: ({rx}, {ry}) lee ({px}, {py}), recortado, y marca {codigo}"
                    );
                }
                if codigo == capture::SOURCE_HIGH {
                    magenta += 1;
                    let cerca = (-radio..=radio).any(|dy| (-radio..=radio).any(|dx| recortado(px + dx, py + dy)));
                    assert!(
                        cerca,
                        "{nombre}: ({rx}, {ry}) es magenta y no hay nada recortado a {radio} px de ({px}, {py})"
                    );
                }
            }
        }
        assert!(magenta > 0, "{nombre}: ningún píxel magenta");
        if nombre.contains("sin encajar") {
            assert!(fuera > 0, "{nombre}: la prueba de lo de fuera no ve nada fuera");
        }
        // La marca de la vista pinta exactamente el mapa (el de la misma vista).
        let pedir = |marca: bool| {
            let r =
                s.render(&doc, RenderRequest { max_side: lado, bits: 8, clip_overlay: marca }, &AtomicBool::new(false));
            let RenderData::U8(v) = r.unwrap_or_else(|e| panic!("{nombre}: {e}")).buffer.data else { panic!("8 bits") };
            v
        };
        let (con, sin) = (pedir(true), pedir(false));
        for p in 0..mw * mh {
            let esperado = match m.codes[p] {
                capture::SOURCE_HIGH | capture::SOURCE_LOW => [255, 0, 255],
                capture::RENDER_HIGH => [255, 0, 0],
                capture::RENDER_LOW => [0, 0, 255],
                _ => [sin[p * 4], sin[p * 4 + 1], sin[p * 4 + 2]],
            };
            assert_eq!(con[p * 4..p * 4 + 3], esperado, "{nombre}: la marca del píxel {p}");
        }
    }
}

/// Con geometría y la vista reducida, lo bajo del original sigue pidiendo más de la mitad del píxel, como sin ella (un
/// píxel suelto en 0 puede ser ruido): los sueltos (uno de cada 7 × 7, sobre un gris) no marcan; un bloque de 48 × 48, sí.
#[test]
fn g5_abajo_pide_mas_de_la_mitad_tambien_con_geometria() {
    let (bx0, by0, bx1, by1) = (168usize, 104usize, 216usize, 152usize);
    let tiff = prueba::tiff_rgb(|i| {
        let (x, y) = (i % prueba::ANCHO, i / prueba::ANCHO);
        let bloque = (bx0..bx1).contains(&x) && (by0..by1).contains(&y);
        if bloque || (x % 7 == 3 && y % 7 == 3) { [0.0; 3] } else { [0.18; 3] }
    });
    let s = Session::from_bytes(&tiff).unwrap();
    let (w, h) = (prueba::ANCHO as u32, prueba::ALTO as u32);
    let base = Develop::neutral();
    let restringido = orden(&base, w, h, "develop.merge", json!({"settings": {"geometry": {"constrain_crop": true}}}));
    let casos = [
        ("girada 7°", orden(&base, w, h, "crop.straighten", json!({"angle": 7.0}))),
        (
            "perspectiva vertical 25",
            orden(&restringido, w, h, "develop.set", json!({"control": "geometry.vertical", "value": 25.0})),
        ),
        ("distorsión −30", orden(&base, w, h, "develop.set", json!({"control": "optics.distortion", "value": -30.0}))),
    ];
    for (nombre, d) in casos {
        let m = s.capture_map(&Document::from(d.clone()), w.max(h) / 3).unwrap();
        let (mw, mh) = (m.width as usize, m.height as usize);
        let paso = (w as f64 / mw as f64).max(h as f64 / mh as f64);
        let radio = (0.75 * paso + 1.5).ceil();
        let a_foto =
            Frame::with_lens(w as usize, h as usize, &d.effective(), true, None).for_mask(true).out_to_mask(mw, mh);
        let (mut dentro, mut fuera) = (0, 0);
        for ry in 0..mh {
            for rx in 0..mw {
                let p = a_foto.apply(Point::new(rx as f64 + 0.5, ry as f64 + 0.5));
                let (cx, cy) = (p.x * w as f64, p.y * h as f64);
                let c = m.codes[ry * mw + rx];
                let en = |x0: usize, x1: usize, y0: usize, y1: usize, r: f64| {
                    cx >= x0 as f64 - r && cx <= x1 as f64 + r && cy >= y0 as f64 - r && cy <= y1 as f64 + r
                };
                if en(bx0, bx1, by0, by1, -radio) {
                    assert_eq!(
                        c,
                        capture::SOURCE_LOW,
                        "{nombre}: ({rx}, {ry}) lee ({cx:.1}, {cy:.1}), dentro del bloque"
                    );
                    dentro += 1;
                } else if !en(bx0, bx1, by0, by1, radio) {
                    assert_ne!(c, capture::SOURCE_LOW, "{nombre}: ({rx}, {ry}) lee ({cx:.1}, {cy:.1}), entre sueltos");
                    fuera += 1;
                }
            }
        }
        assert!(dentro > 20 && fuera > 1000, "{nombre}: la prueba no mira bastante ({dentro} dentro, {fuera} fuera)");
    }
}

/// Con un recorte alineado y la vista a 3:1 justos, cada píxel de la vista es un bloque de 3 × 3 del original, como sin
/// geometría: con 5 de los 9 en 0 y el del centro sin recortar, es más de la mitad y marca abajo, en los dos caminos (el del
/// centro cuenta una vez: contado dos, serían 5 de 10).
#[test]
fn g5_con_un_recorte_alineado_la_mayoria_es_la_de_sin_geometria() {
    let (x0, y0) = (12usize, 6usize);
    let tiff = prueba::tiff_rgb(|i| {
        let (x, y) = (i % prueba::ANCHO, i / prueba::ANCHO);
        let (bx, by) = ((x + 3 - x0 % 3) % 3, (y + 3 - y0 % 3) % 3);
        if by == 0 || (by == 1 && bx != 1) { [0.0; 3] } else { [0.18; 3] }
    });
    let s = Session::from_bytes(&tiff).unwrap();
    let (w, h) = (prueba::ANCHO as u32, prueba::ALTO as u32);
    let sin = s.capture_map(&Document::from(Develop::neutral()), w / 3).unwrap();
    assert_eq!((sin.width, sin.height), (w / 3, h / 3));
    assert_eq!(sin.counts[capture::SOURCE_LOW as usize], (sin.width * sin.height) as u64, "sin geometría");
    let (x1, y1) = (w as usize - x0, h as usize - y0);
    let rect =
        json!({"rect": [x0 as f64 / w as f64, y0 as f64 / h as f64, x1 as f64 / w as f64, y1 as f64 / h as f64]});
    let d = orden(&Develop::neutral(), w, h, "crop.set", rect);
    let m = s.capture_map(&Document::from(d), (w - 2 * x0 as u32) / 3).unwrap();
    assert_eq!((m.width, m.height), ((w - 2 * x0 as u32) / 3, (h - 2 * y0 as u32) / 3), "3:1 justos");
    let (mw, mh) = (m.width as usize, m.height as usize);
    for ry in 1..mh - 1 {
        for rx in 1..mw - 1 {
            assert_eq!(m.codes[ry * mw + rx], capture::SOURCE_LOW, "({rx}, {ry}): 5 de 9 en 0");
        }
    }
}
