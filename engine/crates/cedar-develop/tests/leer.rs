//! T086: leer la foto. Lo que hay bajo el puntero contra la foto exportada, la densidad de un negativo contra la que se le puso, y
//! la forma de onda y el vectorscopio contra imágenes de respuesta conocida. El criterio (L1–L5), en `docs/PENDIENTES.md`.

#[path = "comun/encuadres.rs"]
#[allow(dead_code)]
mod encuadres;
#[path = "comun/grano.rs"]
#[allow(dead_code)]
mod grano;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use cedar_develop::leer::{self, Punto};
use cedar_develop::salida::{ExportOptions, Resize};
use cedar_develop::{DEFAULT_BORDER, Develop, Document, Interpretation, Material, Session, StandardSpace};
use cedar_develop::{inspector, mascaras};
use cedar_engine::codec::{ExportFormat, decode, encode};
use cedar_engine::icc::{srgb_linear_profile, srgb_profile};
use cedar_engine::image::Pixels;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use lightcraft_color::perceptual::srgb_to_cielab;
use lightcraft_develop::controls::CONTROLS;
use lightcraft_geom::{Orientation, Rect};
use lightcraft_raster::scope::{ColumnGrid, ScopeSpace, Vectorscope};
use proptest::prelude::*;
use rayon::prelude::*;

fn no() -> AtomicBool {
    AtomicBool::new(false)
}

fn doc(d: &Develop) -> Document {
    Document::from(d.clone())
}

/// La vista que enseña la app. Quien llama la guarda: sin ella no hay qué leer.
fn vista(s: &Session, d: &Develop, lado: u32) -> Arc<RenderBuffer> {
    s.render_view(&doc(d), RenderRequest { max_side: lado, bits: 8, clip_overlay: false }, &no()).unwrap().buffer
}

/// La foto exportada entera a sRGB de 8 bits: ancho, alto y píxeles.
fn exportada(s: &Session, d: &Develop) -> (usize, usize, Vec<[u8; 3]>) {
    exportada_a(s, d, None)
}

/// La misma, con tanto de lado largo como mucho.
fn exportada_a(s: &Session, d: &Develop, lado: Option<u32>) -> (usize, usize, Vec<[u8; 3]>) {
    let resize = lado.map(|l| Resize { value: l as f32, ..Resize::default() });
    let o = ExportOptions { resize, ..ExportOptions::default() };
    let e = s.encode_with_options(&doc(d), ExportFormat::Tiff8, Some(StandardSpace::Srgb), &o, None, &no()).unwrap();
    let (i, _) = decode(e.bytes()).unwrap();
    let Pixels::U8(v) = &i.pixels else { panic!("8 bits") };
    (i.width as usize, i.height as usize, v.as_chunks::<3>().0.to_vec())
}

/// Un fichero sRGB de 16 bits con el color codificado de cada punto.
fn foto(w: usize, h: usize, f: impl Fn(usize, usize) -> [f64; 3]) -> Session {
    fichero(w, h, &srgb_profile(), f)
}

fn fichero(w: usize, h: usize, perfil: &[u8], f: impl Fn(usize, usize) -> [f64; 3]) -> Session {
    let v = (0..w * h)
        .flat_map(|i| {
            let c = f(i % w, i / w).map(|v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16);
            [c[0], c[1], c[2], u16::MAX]
        })
        .collect();
    let b = RenderBuffer { width: w as u32, height: h as u32, channels: 4, data: RenderData::U16(v) };
    Session::from_bytes(&encode(&b, perfil, ExportFormat::Tiff16).unwrap()).unwrap()
}

/// Un número entre 0 y 1 que depende sólo de `i`.
fn azar(i: u64) -> f64 {
    let mut z = i.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

/// Parches lisos de colores al azar, también los puros.
fn parches() -> Session {
    foto(900, 600, |x, y| {
        let k = (y / 60 * 15 + x / 60) as u64;
        if k < 8 { [k & 1, k >> 1 & 1, k >> 2].map(|b| b as f64) } else { [0, 1, 2].map(|c| azar(k * 3 + c)) }
    })
}

/// La media de los `2r + 1` píxeles de lado de alrededor de un punto de la exportada, si ahí es lisa.
fn liso((w, h, px): &(usize, usize, Vec<[u8; 3]>), x: f64, y: f64, r: usize) -> Option<[f64; 3]> {
    let (cx, cy) = ((x * *w as f64) as usize, (y * *h as f64) as usize);
    if cx < r || cy < r || cx + r >= *w || cy + r >= *h {
        return None;
    }
    let mut suma = [0.0; 3];
    let centro = px[cy * w + cx];
    for j in cy - r..=cy + r {
        for i in cx - r..=cx + r {
            let p = px[j * w + i];
            if (0..3).any(|c| p[c].abs_diff(centro[c]) > 1) {
                return None;
            }
            (0..3).for_each(|c| suma[c] += f64::from(p[c]));
        }
    }
    Some(suma.map(|s| s / ((2 * r + 1) * (2 * r + 1)) as f64))
}

/// L1. En lo liso, el valor es el de la foto exportada, con cualquier encuadre y a cualquier tamaño de vista.
#[test]
fn l1_lo_que_se_lee_es_lo_que_se_exporta() {
    let s = parches();
    let (mut leidos, mut peor, mut peor_lab) = (0, 0.0f64, 0.0f32);
    for k in 0..encuadres::CASOS {
        let (nombre, mut d) = encuadres::encuadre(k);
        if k % 2 == 1 {
            d.set("light.exposure", 0.4).unwrap();
            d.set("color.saturation", 25.0).unwrap();
        }
        let e = exportada(&s, &d);
        for lado in [450, 900] {
            let _v = vista(&s, &d, lado);
            for i in 0..400 {
                let (x, y) = (azar(i * 2 + 7_000), azar(i * 2 + 7_001));
                let Some(c) = liso(&e, x, y, 7) else { continue };
                let p = s.read_point(&d, x, y).unwrap();
                let lejos = (0..3).map(|j| (f64::from(p.srgb[j]) - c[j]).abs()).fold(0.0, f64::max);
                let suyo = srgb_to_cielab(c.map(|v| (v / 255.0) as f32));
                let lab = (0..3).map(|j| (p.lab[j] - suyo[j]).abs()).fold(0.0, f32::max);
                assert!(
                    lejos <= 1.0 + 1e-9,
                    "{nombre} a {lado} en ({x:.3}, {y:.3}): {:?} y la exportada {c:?}",
                    p.srgb
                );
                assert!(lab <= 0.6, "{nombre} a {lado}: Lab {:?} y la exportada {suyo:?} (sRGB {c:?})", p.lab);
                (leidos, peor, peor_lab) = (leidos + 1, peor.max(lejos), peor_lab.max(lab));
            }
        }
    }
    assert!(leidos > 1500, "sólo {leidos} puntos lisos");
    println!("L1: {leidos} puntos, peor {peor:.2} niveles y {peor_lab:.2} en Lab");
}

/// L1. Sin una vista limpia de esa foto no hay valores: ni con la marca de recorte, ni de otro revelado, ni cuando ya no se enseña.
#[test]
fn l1_sin_la_vista_limpia_no_lee() {
    let s = parches();
    let d = Develop::neutral();
    let lee = |d: &Develop| s.read_point(d, 0.5, 0.5);
    assert!(lee(&d).is_err(), "aún no se ha enseñado nada");
    let marcada = s.render_view(&doc(&d), RenderRequest { max_side: 300, bits: 8, clip_overlay: true }, &no()).unwrap();
    let m = lee(&d).unwrap_err().to_string();
    assert!(m.contains("sin marcas encima"), "{m}");
    drop(marcada);
    let v = vista(&s, &d, 300);
    assert!(lee(&d).is_ok());
    let mut otro = d.clone();
    otro.set("light.exposure", 1.0).unwrap();
    assert!(lee(&otro).is_err(), "es la vista de otro revelado");
    assert!(s.read_point(&d, 1.01, 0.5).is_err() && s.read_point(&d, 0.5, f64::NAN).is_err());
    drop(v);
    assert!(lee(&d).is_err(), "ya no la enseña nadie: la sesión no se la ha quedado");
}

const BASE: [f64; 3] = [0.40, 0.147, 0.062];

/// Un negativo de 16 bits en luz lineal: el borde sin exponer y parches con la densidad que se les pone, distinta por canal.
fn negativo(base: [f64; 3], d: impl Fn(usize) -> [f64; 3]) -> Session {
    fichero(840, 600, &srgb_linear_profile(), |x, y| {
        let borde = !(60..780).contains(&x) || !(60..540).contains(&y);
        let d = if borde { [0.0; 3] } else { d((y - 60) / 60 * 12 + (x - 60) / 60) };
        [0, 1, 2].map(|c| base[c] * 10f64.powf(-d[c]))
    })
}

/// Los de color: de 0 a 2,5, desordenados.
fn denso(k: usize) -> [f64; 3] {
    [0, 1, 2].map(|c| if k == 40 { 0.03 } else { 2.5 * ((k * (7 + 4 * c) + 13 * c) % 96) as f64 / 95.0 })
}

/// El color del escaneo en cada punto de la vista, sacado de revelar el mismo escaneo como si fuera una foto, con el mismo encuadre: lo
/// lleva a su sitio el revelado y no el código que se prueba.
fn escaneo_a_la_vista(s: &Session, d: &Develop) -> (usize, usize, Vec<[f64; 3]>) {
    let mut foto = Develop::neutral();
    (foto.develop.orientation, foto.develop.crop) = (d.develop.orientation, d.develop.crop);
    let r = s.render(&doc(&foto), RenderRequest { max_side: 0, bits: 16, clip_overlay: false }, &no()).unwrap();
    let (w, h) = (r.buffer.width as usize, r.buffer.height as usize);
    let RenderData::U16(v) = r.buffer.data else { panic!("16 bits") };
    let m = lightcraft_color::DISPLAY_P3.to_space(&lightcraft_color::SRGB);
    let lineal = |v: u16| {
        let v = f64::from(v) / 65535.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    (w, h, v.as_chunks::<4>().0.iter().map(|p| m.apply([p[0], p[1], p[2]].map(lineal))).collect())
}

/// L2. La densidad es la que se le puso a la película, con cualquier recorte, giro, volteo y enderezado, y no cambia con los ajustes.
#[test]
fn l2_la_densidad_es_la_de_la_pelicula() {
    let s = negativo(BASE, denso);
    let neg = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    let neg = s.measure_negative(&neg, DEFAULT_BORDER).unwrap();
    let giros = [
        Orientation::Normal,
        Orientation::FlipH,
        Orientation::Rotate180,
        Orientation::FlipV,
        Orientation::Transpose,
        Orientation::Rotate90,
        Orientation::Transverse,
        Orientation::Rotate270,
    ];
    let (mut leidos, mut peor) = (0, 0.0f64);
    for (i, giro) in giros.into_iter().enumerate() {
        for (angulo, volteo) in [(0.0, false), (4.0, true)] {
            let mut d = neg.clone();
            d.develop.orientation = giro;
            d.develop.crop.flip_h = volteo;
            d.develop.crop.flip_v = i % 3 == 0;
            if i % 2 == 1 || angulo != 0.0 {
                d.develop.crop.geometry.rect = Rect::new(0.12, 0.15, 0.9, 0.85);
                d.develop.crop.geometry.angle = angulo;
            }
            let (w, h, px) = escaneo_a_la_vista(&s, &d);
            let mut otro = d.clone();
            otro.set("light.exposure", -1.5).unwrap();
            otro.set("color.saturation", 60.0).unwrap();
            for j in 0..300 {
                let (x, y) = (azar(j * 2 + 90), azar(j * 2 + 91));
                let (cx, cy) = ((x * w as f64) as usize, (y * h as f64) as usize);
                let (r, c) = (8, px[cy * w + cx]);
                let lisa = cx >= r && cy >= r && cx + r < w && cy + r < h && {
                    let mut alrededor = (cy - r..=cy + r).flat_map(|b| (cx - r..=cx + r).map(move |a| b * w + a));
                    alrededor.all(|i| (0..3).all(|k| (px[i][k] - c[k]).abs() <= 0.004 * c[k] + 2e-6))
                };
                if !lisa {
                    continue;
                }
                let v = s.film_density(&d, x, y).unwrap().expect("la base se ve en el borde");
                assert!(!v.elegida);
                for k in 0..3 {
                    let puesta = (BASE[k] / c[k]).log10();
                    let lejos = (v.sobre_base[k] - puesta).abs();
                    assert!(
                        lejos <= 0.01,
                        "{giro:?}, {angulo}°, canal {k} en ({x:.2}, {y:.2}): {:.4} y es {puesta:.4}",
                        v.sobre_base[k]
                    );
                    peor = peor.max(lejos);
                }
                assert_eq!(v.sin_imagen, v.sobre_base.iter().all(|d| *d < 0.05), "{v:?}");
                assert_eq!(
                    s.film_density(&otro, x, y).unwrap(),
                    Some(v),
                    "la densidad es del negativo, no del positivo"
                );
                leidos += 1;
            }
        }
    }
    assert!(leidos > 1200, "sólo {leidos} puntos lisos");
    println!("L2: {leidos} puntos, peor {peor:.4}");
}

/// L2. Donde se elige la base, 0; y en el parche casi sin exponer y en el borde, «sin imagen», pero no donde sólo un canal tiene poca.
#[test]
fn l2_la_base_elegida_da_cero_y_se_sabe_donde_no_hay_imagen() {
    let s = negativo(BASE, |k| if k == 3 { [0.02, 0.6, 0.02] } else { denso(k) });
    let neg = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    let parche = |k: usize| ((60 + k % 12 * 60 + 30) as f64 / 840.0, (60 + k / 12 * 60 + 30) as f64 / 600.0);
    let lee = |d: &Develop, (x, y): (f64, f64)| s.film_density(d, x, y).unwrap().unwrap();
    assert!(lee(&neg, (0.5, 0.05)).sin_imagen && lee(&neg, parche(40)).sin_imagen);
    assert!(!lee(&neg, parche(3)).sin_imagen, "el verde tiene imagen");
    for en in [(0.5, 0.05), parche(17), parche(40)] {
        let d = s.pick_negative_base(&neg, en.0, en.1).unwrap();
        let v = lee(&d, en);
        assert!(v.elegida && v.sin_imagen, "{v:?}");
        assert!(v.sobre_base.iter().all(|d| d.abs() < 1e-12), "{v:?}");
    }
    let foto = Develop::neutral();
    assert!(s.film_density(&foto, 0.5, 0.5).is_err(), "no es un negativo");
}

/// L2. En blanco y negro la base se ve en el borde aunque por fuera haya luz desnuda y montura; sin borde, se dice que no se sabe.
#[test]
fn l2_la_base_de_un_negativo_en_blanco_y_negro() {
    let bn = |fuera: usize, borde: usize| {
        fichero(840, 600, &srgb_linear_profile(), move |x, y| {
            let b = fuera + borde;
            let l = if y < fuera / 2 {
                1e-4
            } else if y < fuera {
                0.94
            } else if x < borde || y < b || x >= 840 - borde || y >= 600 - borde {
                0.40
            } else {
                0.40 * 10f64.powf(-0.15 - 1.5 * azar((y / 40 * 21 + x / 40) as u64))
            };
            [l * (1.0 + 0.01 * (azar((y * 840 + x) as u64) - 0.5)); 3]
        })
    };
    let neg = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    for fuera in [0, 40] {
        let s = bn(fuera, 30);
        // en el centro de un cuadro: de 40 píxeles
        for (x, y) in [(260.0 / 840.0, 260.0 / 600.0), (580.0 / 840.0, 460.0 / 600.0)] {
            let v = s.film_density(&neg, x, y).unwrap().unwrap_or_else(|| panic!("no ve la base con {fuera} px fuera"));
            let k = ((y * 600.0) as usize / 40 * 21 + (x * 840.0) as usize / 40) as u64;
            let puesta = 0.15 + 1.5 * azar(k);
            assert!((v.sobre_base[1] - puesta).abs() <= 0.02, "{v:?} y es {puesta:.3}");
        }
    }
    assert_eq!(bn(0, 0).film_density(&neg, 0.5, 0.5).unwrap(), None, "sin borde, no se inventa una base");
}

/// La media de cada columna de un canal, de 0 a 255.
fn medias(g: &ColumnGrid) -> Vec<f64> {
    (0..g.columns)
        .map(|c| {
            let (n, suma) = (0..g.levels).fold((0.0, 0.0), |(n, s), f| {
                let v = f64::from(g.counts[f * g.columns + c]);
                (n + v, s + v * (g.levels - 1 - f) as f64)
            });
            suma / n
        })
        .collect()
}

/// L3. Una rampa sale en diagonal, igual en los tres canales; con las sombras azuladas, sólo se separan ahí.
#[test]
fn l3_la_forma_de_onda_de_una_rampa() {
    let gris = foto(1024, 200, |x, _| [x as f64 / 1023.0; 3]);
    let tinte = foto(1024, 200, |x, _| {
        let v = x as f64 / 1023.0;
        [v, v, v + 0.12 * (1.0 - v / 0.4).max(0.0)]
    });
    let d = Develop::neutral();
    let _v = (vista(&gris, &d, 0), vista(&tinte, &d, 0));
    let (a, b) = (gris.waveform(&d).unwrap(), tinte.waveform(&d).unwrap());
    let (r, g, z) = (medias(&a.red), medias(&a.green), medias(&a.blue));
    for c in 0..256 {
        let puesta = (c as f64 + 0.5) / 256.0 * 255.0;
        for m in [r[c], g[c], z[c]] {
            assert!((m - puesta).abs() <= 1.5, "columna {c}: {m:.1} y es {puesta:.1}");
        }
        let (separa, abierta) =
            (medias(&b.blue)[c] - medias(&b.red)[c], 0.12 * 255.0 * (1.0 - c as f64 / 256.0 / 0.4).max(0.0));
        assert!((separa - abierta).abs() <= 2.0, "columna {c}: se separan {separa:.1} y es {abierta:.1}");
    }
}

/// L3. En el vectorscopio, un gris en el centro y los seis colores puros en su sitio.
#[test]
fn l3_el_vectorscopio_de_las_barras() {
    let colores =
        [[1, 0, 0], [1, 0, 1], [0, 0, 1], [0, 1, 1], [0, 1, 0], [1, 1, 0], [0, 0, 0]].map(|c| c.map(f64::from));
    let guias = leer::guias();
    let mut sitios: Vec<[f64; 2]> =
        guias["colores"].as_array().unwrap().iter().map(|c| serde_json::from_value(c["en"].clone()).unwrap()).collect();
    sitios.push([0.5, 0.5]);
    assert_eq!(guias["colores"][0]["nombre"], "R");
    let d = Develop::neutral();
    for (color, sitio) in colores.into_iter().zip(sitios) {
        let s = foto(400, 200, |_, _| if color == [0.0; 3] { [0.42; 3] } else { color });
        let v = vista(&s, &d, 0);
        let n = Vectorscope::SIZE;
        let i = s.vectorscope(&d).unwrap().counts.iter().enumerate().max_by_key(|c| c.1).unwrap().0;
        let (x, y) = ((i % n) as f64, (i / n) as f64);
        let lejos = (x + 0.5 - sitio[0] * n as f64).abs().max((y + 0.5 - sitio[1] * n as f64).abs());
        assert!(lejos <= 2.0, "{color:?} cae en ({x}, {y}) y su marca está en {sitio:?}");
        // y el punto bajo el puntero, en el mismo sitio
        let p: Punto = s.read_point(&d, 0.5, 0.5).unwrap();
        let q = [f64::from(p.vector[0]), f64::from(p.vector[1])];
        assert!((q[0] - sitio[0]).abs().max((q[1] - sitio[1]).abs()) * n as f64 <= 2.0, "{p:?}, {sitio:?}");
        drop(v);
    }
    assert!(ScopeSpace::SRGB.is_srgb());
    // la línea de la piel va hacia el rojo y el amarillo: arriba a la izquierda del centro
    let piel: [f64; 2] = serde_json::from_value(guias["piel"].clone()).unwrap();
    assert!(piel[0] < 0.25 && piel[1] < 0.15, "{piel:?}");
}

/// T095. El histograma en L*a*b*: un gris en el 0 de a* y b*, una dominante a su lado, y en una foto cualquiera las cuentas de cada
/// casilla son las de los píxeles de la vista, contados aquí uno a uno con el L*a*b* que se lee bajo el puntero.
#[test]
fn t095_el_histograma_en_lab() {
    let d = Develop::neutral();
    let pico = |v: &[u32]| v.iter().enumerate().max_by_key(|c| c.1).unwrap().0 as i32;
    // un gris, y dos con una dominante: amarilla, que se ve en b*, y magenta, en a*
    let casos =
        [([0.5; 3], [Some(0), Some(0)]), ([0.5, 0.5, 0.42], [None, Some(1)]), ([0.5, 0.42, 0.5], [Some(1), None])];
    for (color, hacia) in casos {
        let s = foto(300, 200, |_, _| color);
        let _v = vista(&s, &d, 0);
        let h = s.lab_histogram(&d).unwrap();
        let p = s.read_point(&d, 0.5, 0.5).unwrap().lab;
        let picos = [pico(&h.l), pico(&h.a) - 128, pico(&h.b) - 128];
        for (c, q) in picos.iter().enumerate() {
            assert!(
                (f64::from(*q) - f64::from(p[c])).abs() <= 1.0,
                "{color:?}: los picos {picos:?}, y bajo el puntero {p:?}"
            );
        }
        for (q, hacia) in picos[1..].iter().zip(hacia) {
            let bien = hacia.is_none_or(|h| if h == 0 { q.abs() <= 1 } else { q * h >= 4 });
            assert!(bien, "{color:?}: los picos en {picos:?}");
        }
        assert_eq!((h.total, h.l.iter().sum::<u32>()), (60_000, 60_000));
        // y es el del revelado, no el del original
        let mut otro = Develop::neutral();
        otro.set("light.exposure", 1.0).unwrap();
        let _w = vista(&s, &otro, 0);
        let (l, bajo) = (pico(&s.lab_histogram(&otro).unwrap().l), s.read_point(&otro, 0.5, 0.5).unwrap().lab[0]);
        assert!(l > picos[0] + 5 && (l as f32 - bajo).abs() <= 1.0, "con un EV más, el pico en {l} y se lee {bajo}");
    }
    // una rampa: cada casilla de L*, los píxeles que tocan
    let s = foto(1000, 100, |x, _| [x as f64 / 999.0; 3]);
    let _v = vista(&s, &d, 0);
    let h = s.lab_histogram(&d).unwrap();
    let mut esperado = [0i64; 101];
    for x in 0..1000 {
        let v = x as f64 / 999.0;
        let y = if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let l = if y <= 216.0 / 24389.0 { y * 24389.0 / 27.0 } else { 116.0 * y.cbrt() - 16.0 };
        esperado[l.round() as usize] += 100;
    }
    // en 8 bits un valor puede caer en la casilla de al lado: se compara lo acumulado
    let (mut suma, mut esperada) = (0i64, 0i64);
    for (l, (n, e)) in h.l.iter().zip(esperado).enumerate() {
        (suma, esperada) = (suma + i64::from(*n), esperada + e);
        assert!((suma - esperada).abs() <= 600, "hasta L* {l}: {suma} píxeles, y son {esperada}");
    }
    assert!(h.a[126..=130].iter().sum::<u32>() == h.total && h.b[126..=130].iter().sum::<u32>() == h.total);
}

/// L3. La media de cada columna es la de la foto exportada, en una foto y en un negativo con grano; con la vista puesta y sin ella.
/// Con la exportada al tamaño de la vista, todas; con la exportada entera, todas menos las que tienen un filo de la carta: reducir un
/// negativo mezcla ahí la película clara y la densa antes de invertir, y sale otro color también en la vista.
#[test]
fn l3_las_columnas_son_las_de_la_exportada() {
    let neg = Interpretation::negative_colour();
    let casos = [
        (parches(), Develop::neutral()),
        (grano::negativo(0.02), Develop::neutral().with_interpretation(neg).unwrap()),
    ];
    for (n, (s, d)) in casos.into_iter().enumerate() {
        let d = if n == 1 { s.measure_negative(&d, DEFAULT_BORDER).unwrap() } else { d };
        let entera = exportada(&s, &d);
        // lo que se muestrea: la vista o, sin ella, un revelado de 1.024 de lado
        for (enseñada, lado) in [(true, 1200), (false, 1024)] {
            let _v = enseñada.then(|| vista(&s, &d, lado));
            let o = s.waveform(&d).unwrap();
            let suya = exportada_a(&s, &d, Some(lado));
            let (vw, vh) = (suya.0, suya.1);
            let paso = ((vw * vh) as f64 / 400_000.0).sqrt().ceil() as usize;
            for (tamaño, (w, _, px)) in [("al de la vista", &suya), ("entera", &entera)] {
                for (c, g) in [&o.red, &o.green, &o.blue].into_iter().enumerate() {
                    let filo = |k: usize| {
                        let filos = [32.0, 64.0, 96.0, 128.0, 160.0, 192.0, 224.0, 12.8, 243.2];
                        n == 1 && tamaño == "entera" && filos.iter().any(|f| (k as f64 + 0.5 - f).abs() <= 1.0)
                    };
                    let mut suyas = vec![(0.0, 0.0); g.columns];
                    for (i, p) in px.iter().enumerate() {
                        let s = &mut suyas[i % w * vw / w / paso * g.columns / vw.div_ceil(paso)];
                        *s = (s.0 + f64::from(p[c]), s.1 + 1.0);
                    }
                    let lejos = suyas.iter().zip(medias(g)).map(|(s, m)| (s.0 / s.1 - m).abs()).enumerate();
                    let (k, peor) = lejos.filter(|(k, _)| !filo(*k)).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                    println!("L3: caso {n}, vista de {lado}, exportada {tamaño}, canal {c}: {peor:.2} en la {k}");
                    assert!(
                        peor <= 2.0,
                        "caso {n}, vista de {lado}, exportada {tamaño}, canal {c}: {peor:.2} en la columna {k}"
                    );
                }
            }
        }
    }
}

/// El dibujo de la forma de onda enseña lo que hay: cada canal en su tercio, los claros arriba.
#[test]
fn los_dibujos_ponen_cada_cosa_en_su_sitio() {
    let s = foto(600, 200, |x, _| if x < 300 { [0.9, 0.5, 0.1] } else { [0.9, 0.5, 0.7] });
    let d = Develop::neutral();
    let _v = vista(&s, &d, 0);
    let b = leer::dibujar_onda(&s.waveform(&d).unwrap());
    let RenderData::U8(v) = &b.data else { panic!("8 bits") };
    let (w, h) = (b.width as usize, b.height as usize);
    let luz = |x: usize, y: usize| v[(y * w + x) * 4..][..3].iter().map(|c| u32::from(*c)).sum::<u32>();
    let canales: Vec<[f64; 2]> = serde_json::from_value(leer::guias()["canales"].clone()).unwrap();
    for (c, valores) in [[0.9, 0.9], [0.5, 0.5], [0.1, 0.7]].into_iter().enumerate() {
        for (lado, valor) in valores.into_iter().enumerate() {
            let x =
                ((canales[c][0] + (canales[c][1] - canales[c][0]) * (0.25 + 0.5 * lado as f64)) * w as f64) as usize;
            let y = (0..h).max_by_key(|y| luz(x, *y)).unwrap();
            let leido = 1.0 - (y as f64 + 0.5) / h as f64;
            assert!((leido - valor).abs() < 0.01, "canal {c}, lado {lado}: {leido:.3} y es {valor}");
        }
    }
    let hueco = ((canales[0][1] + canales[1][0]) / 2.0 * w as f64) as usize;
    assert!((0..h).all(|y| luz(hueco, y) == 78), "entre canal y canal, el fondo");
    let b = leer::dibujar_vectorscopio(&s.vectorscope(&d).unwrap());
    let RenderData::U8(v) = &b.data else { panic!("8 bits") };
    let pintados = v.as_chunks::<4>().0.iter().filter(|p| p[..3] != [26, 26, 26]).count();
    assert!((2..=8).contains(&pintados), "dos colores, dos manchas pequeñas: {pintados}");
}

/// L1. Con claridad, textura y neblina, que miran alrededor para decidir cada punto, y en una foto sin nada liso: lo que se lee es
/// la media de los nueve píxeles de la exportada, y no la del punto suelto ni la de una ventana que no ve lo de fuera. La neblina,
/// también la de una máscara, se mide en la foto entera (de un trozo se iba 3 niveles).
#[test]
fn l1_con_lo_que_mira_alrededor_y_sin_nada_liso() {
    let s = foto(900, 600, |x, y| {
        let grande = 0.25 + 0.5 * azar((y / 75 * 12 + x / 75) as u64);
        [0, 1, 2].map(|c| grande + 0.16 * (azar((y * 900 + x) as u64 * 3 + c) - 0.5))
    });
    let puesto = |l: &[(&str, f64)]| {
        let mut d = Develop::neutral();
        l.iter().for_each(|(id, v)| d.set(id, *v).unwrap());
        d
    };
    let forma = serde_json::json!({"kind": "radial", "center": [0.5, 0.5], "rx": 0.7, "ry": 0.7, "angle": 0.0});
    let en_mascara = |id: &str| {
        let (d, m) = mascaras::aplicar(&Develop::neutral(), 900, 600, None, "mask.add", &forma).unwrap();
        let valores = serde_json::json!({"values": {id: 80.0}});
        mascaras::aplicar(&d, 900, 600, m, "mask.adjust", &valores).unwrap().0
    };
    for (nombre, d) in [
        ("claridad y textura", puesto(&[("effects.clarity", 80.0), ("effects.texture", 60.0)])),
        ("neblina", puesto(&[("effects.dehaze", 40.0)])),
        ("neblina en una máscara", en_mascara("dehaze")),
        ("claridad en una máscara", en_mascara("clarity")),
    ] {
        let _v = vista(&s, &d, 900);
        let (w, h, px) = exportada(&s, &d);
        let (mut peor, mut suelto) = (0.0f64, 0.0f64);
        for i in 0..80 {
            let (cx, cy) = (1 + (azar(i * 2 + 31) * 897.0) as usize, 1 + (azar(i * 2 + 32) * 597.0) as usize);
            let p = s.read_point(&d, (cx as f64 + 0.5) / w as f64, (cy as f64 + 0.5) / h as f64).unwrap();
            for c in 0..3 {
                let nueve = (cy - 1..=cy + 1).flat_map(|b| (cx - 1..=cx + 1).map(move |a| b * w + a));
                let media = nueve.map(|k| f64::from(px[k][c])).sum::<f64>() / 9.0;
                peor = peor.max((f64::from(p.srgb[c]) - media).abs());
                suelto = suelto.max((f64::from(px[cy * w + cx][c]) - media).abs());
            }
        }
        println!("L1, sin nada liso, {nombre}: peor {peor:.2} niveles; un píxel suelto se va hasta {suelto:.1}");
        assert!(suelto > 10.0, "{nombre}: la foto no distingue un píxel de sus nueve: {suelto:.1}");
        assert!(peor <= 1.0 + 1e-9, "{nombre}: {peor:.2} niveles de la exportada");
    }
}

/// L1. Con cualquier control del inspector movido, por arriba y por abajo, se lee lo que se exporta: es lo que dice cuáles hay que
/// leer de la foto entera, y lo que avisa si uno nuevo lo necesita.
#[test]
fn l1_con_cada_control_se_lee_lo_que_se_exporta() {
    let s = foto(900, 600, |x, y| {
        let grande = 0.25 + 0.5 * azar((y / 75 * 12 + x / 75) as u64);
        [0, 1, 2].map(|c| grande + 0.16 * (azar((y * 900 + x) as u64 * 3 + c) - 0.5))
    });
    let mut casos = vec![];
    for c in CONTROLS {
        if inspector::oculto(c.id, Material::Digital).is_some() || c.id.starts_with("negative.") {
            continue;
        }
        for hacia in [c.min, c.max] {
            let mut d = Develop::neutral();
            // Los que afinan otro no hacen nada con ese otro a cero.
            let de_quien = [
                ("detail.sharpen", "detail.sharpenAmount", 60.0),
                ("detail.nrColor", "detail.nrColor", 60.0),
                ("detail.nr", "detail.nrLuminance", 60.0),
                ("grain.", "grain.amount", 50.0),
                ("vignette.", "vignette.amount", -50.0),
            ];
            if let Some((_, cantidad, v)) = de_quien.iter().find(|(p, ..)| c.id.starts_with(p)) {
                d.set(cantidad, *v).unwrap();
            }
            let v = c.default + 0.7 * (hacia - c.default);
            if v != c.default {
                d.set(c.id, v).unwrap();
                casos.push((format!("{} a {v}", c.id), d));
            }
        }
    }
    assert!(casos.len() > 200, "sólo {} casos", casos.len());
    let peores: Vec<(f64, &str)> = casos
        .par_iter()
        .map(|(nombre, d)| {
            let _v = vista(&s, d, 900);
            let (w, h, px) = exportada(&s, d);
            let mut peor = 0.0f64;
            for i in 0..15 {
                let de = |i: u64, n: usize| 1 + (azar(i) * (n - 3) as f64) as usize;
                let (cx, cy) = (de(i * 2 + 31, w), de(i * 2 + 32, h));
                let p = s.read_point(d, (cx as f64 + 0.5) / w as f64, (cy as f64 + 0.5) / h as f64).unwrap();
                for c in 0..3 {
                    let nueve = (cy - 1..=cy + 1).flat_map(|b| (cx - 1..=cx + 1).map(move |a| b * w + a));
                    let media = nueve.map(|k| f64::from(px[k][c])).sum::<f64>() / 9.0;
                    peor = peor.max((f64::from(p.srgb[c]) - media).abs());
                }
            }
            (peor, nombre.as_str())
        })
        .collect();
    let mut malos: Vec<_> = peores.iter().filter(|(p, _)| *p > 1.0 + 1e-9).collect();
    malos.sort_by(|a, b| b.0.total_cmp(&a.0));
    assert!(malos.is_empty(), "{malos:?}");
    let peor = peores.iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    println!("L1, control a control: {} casos, el peor {:.2} ({})", casos.len(), peor.0, peor.1);
}

/// L1. El Lab sale de lo que se midió, no de los tres números redondeados que se enseñan al lado.
#[test]
fn l1_el_lab_no_hereda_el_redondeo() {
    let (mut peor, mut redondeado) = (0.0f32, 0.0f32);
    for k in 0..12 {
        let c = [0, 1, 2].map(|j| ((40.0 + 170.0 * azar(k * 3 + j)).floor() + 0.45) / 255.0);
        let s = foto(64, 64, |_, _| c);
        let d = Develop::neutral();
        let _v = vista(&s, &d, 0);
        let p = s.read_point(&d, 0.5, 0.5).unwrap();
        let lejos = |de: [f64; 3]| {
            let suyo = srgb_to_cielab(de.map(|v| v as f32));
            (0..3).map(|j| (p.lab[j] - suyo[j]).abs()).fold(0.0, f32::max)
        };
        peor = peor.max(lejos(c));
        redondeado = redondeado.max(lejos(p.srgb.map(|v| f64::from(v) / 255.0)));
    }
    println!("L1, Lab: peor {peor:.3}; con los 8 bits, {redondeado:.3}");
    assert!(peor <= 0.05 && redondeado > 0.1, "{peor:.3} y {redondeado:.3}");
}

/// L1. Con una sección apagada se lee lo que se ve, no lo que la sección haría encendida.
#[test]
fn l1_una_seccion_apagada_no_cuenta() {
    let s = parches();
    let neutro = Develop::neutral();
    let mut d = neutro.clone();
    d.set("light.exposure", 1.0).unwrap();
    let encendida = d.clone();
    d.sections_off.insert("luz".into());
    let _v = (vista(&s, &neutro, 300), vista(&s, &d, 300), vista(&s, &encendida, 300));
    let lee = |d: &Develop| s.read_point(d, 0.25, 0.55).unwrap();
    assert_eq!(lee(&d), lee(&neutro));
    assert_ne!(lee(&encendida), lee(&neutro));
}

/// L2. Una base elegida que ya no se usa (se quitó «Avanzado») no cuenta, y vuelve a contar al ponerlo.
#[test]
fn l2_la_base_elegida_solo_cuenta_en_avanzado() {
    let s = negativo(BASE, denso);
    let neg = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    let elegida = s.pick_negative_base(&neg, (60 + 5 * 60 + 30) as f64 / 840.0, 90.0 / 600.0).unwrap();
    let quitada = elegida.with_negative_advanced(false).unwrap();
    let lee = |d: &Develop| s.film_density(d, 0.5, 0.05).unwrap().unwrap();
    assert!(lee(&elegida).elegida && lee(&elegida) != lee(&neg));
    assert_eq!(lee(&quitada), lee(&neg), "sin «Avanzado», la que se ve en el borde");
}

/// L2. La base que se guarda de una pregunta a otra es la de ese encuadre y ese material: preguntar antes por otro no la cambia.
#[test]
fn l2_la_base_guardada_es_la_de_esta_pregunta() {
    // El borde a 0,40 y un trozo de película más claro dentro: con él en el recorte, lo del borde no es la base.
    let sesion = || {
        fichero(840, 600, &srgb_linear_profile(), |x, y| {
            let borde = !(30..810).contains(&x) || !(30..570).contains(&y);
            let l = if borde {
                0.40
            } else if (600..760).contains(&x) && (200..400).contains(&y) {
                0.62
            } else {
                0.40 * 10f64.powf(-0.15 - 1.5 * azar((y / 40 * 21 + x / 40) as u64))
            };
            [l, l * 0.98, l * 0.95].map(|l| l * (1.0 + 0.01 * (azar((y * 840 + x) as u64) - 0.5)))
        })
    };
    let entera = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    let mut sin_lo_claro = entera.clone();
    sin_lo_claro.develop.crop.geometry.rect = Rect::new(0.0, 0.0, 0.6, 1.0);
    let sola = |d: &Develop| sesion().film_density(d, 0.3, 0.5).unwrap();
    let (a, b) = (sola(&entera), sola(&sin_lo_claro));
    assert!(a.is_none() && b.is_some(), "{a:?} y {b:?}");
    let s = sesion();
    for d in [&entera, &sin_lo_claro, &entera, &sin_lo_claro] {
        assert_eq!(s.film_density(d, 0.3, 0.5).unwrap(), sola(d));
    }
}

/// Una línea clara de una sola columna de la muestra se ve en la forma de onda, caiga en la casilla del dibujo que caiga.
#[test]
fn la_forma_de_onda_no_se_salta_columnas() {
    let d = Develop::neutral();
    for columna in [40, 41, 200, 201] {
        let s = foto(256, 128, |x, _| if x == columna { [1.0; 3] } else { [0.0; 3] });
        let _v = vista(&s, &d, 0);
        let b = leer::dibujar_onda(&s.waveform(&d).unwrap());
        let RenderData::U8(v) = &b.data else { panic!("8 bits") };
        let fila = |y: usize| {
            (0..leer::ONDA.1).filter(|x| v[(y * b.width as usize + x) * 4..][..3] != [26, 26, 26]).collect::<Vec<_>>()
        };
        assert_eq!(fila(0), [columna / 2], "arriba, sólo la línea");
    }
}

/// Las guías caen donde el dibujo: los nombres en el sitio de su color, y los bordes de cada canal en los suyos. Y las manchas
/// del vectorscopio llevan el color de lo que hay en ellas.
#[test]
fn las_guias_y_los_colores_casan_con_los_dibujos() {
    let d = Develop::neutral();
    let g = leer::guias();
    let puros =
        [("R", [1, 0, 0]), ("Mg", [1, 0, 1]), ("B", [0, 0, 1]), ("Cy", [0, 1, 1]), ("G", [0, 1, 0]), ("Yl", [1, 1, 0])];
    for (nombre, c) in puros {
        let s = foto(64, 64, |_, _| c.map(f64::from));
        let _v = vista(&s, &d, 0);
        let b = leer::dibujar_vectorscopio(&s.vectorscope(&d).unwrap());
        let RenderData::U8(v) = &b.data else { panic!("8 bits") };
        let lado = b.width as usize;
        let (i, px) = v.as_chunks::<4>().0.iter().enumerate().find(|(_, p)| p[..3] != [26, 26, 26]).unwrap();
        let (x, y) = ((i % lado) as f64 / lado as f64, (i / lado) as f64 / lado as f64);
        let guia = g["colores"].as_array().unwrap().iter().find(|q| q["nombre"] == nombre).unwrap();
        let en: [f64; 2] = serde_json::from_value(guia["en"].clone()).unwrap();
        assert!(
            (en[0] - x).abs() < 0.03 && (en[1] - y).abs() < 0.03,
            "{nombre}: la guía en {en:?} y la mancha en ({x:.3}, {y:.3})"
        );
        for j in 0..3 {
            for k in 0..3 {
                assert!(c[j] <= c[k] || px[j] > px[k] + 40, "{nombre} se pinta {px:?}");
            }
        }
    }
    let s = foto(256, 128, |_, _| [0.5; 3]);
    let _v = vista(&s, &d, 0);
    let b = leer::dibujar_onda(&s.waveform(&d).unwrap());
    let RenderData::U8(v) = &b.data else { panic!("8 bits") };
    let w = b.width as usize;
    let hay = |x: usize| (0..b.height as usize).any(|y| v[(y * w + x) * 4..][..3] != [26, 26, 26]);
    let canales: Vec<[f64; 2]> = serde_json::from_value(g["canales"].clone()).unwrap();
    for x in 0..w {
        let en = (x as f64 + 0.5) / w as f64;
        assert_eq!(hay(x), canales.iter().any(|c| c[0] < en && en < c[1]), "columna {x} de {w}");
    }
}

/// L2. Sin película a la vista no se inventa una base: ni en un escaneo negro ni por una línea clara suelta, que es un filo.
#[test]
fn l2_ni_la_montura_ni_un_filo_son_la_base() {
    let neg = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    let negro = fichero(840, 600, &srgb_linear_profile(), |_, _| [1e-4; 3]);
    assert_eq!(negro.film_density(&neg, 0.5, 0.5).unwrap(), None, "todo montura");
    let filo = fichero(840, 600, &srgb_linear_profile(), |x, y| {
        [if y == 12 { 0.6 } else { 0.40 * 10f64.powf(-0.15 - 1.5 * azar((y / 40 * 21 + x / 40) as u64)) }; 3]
    });
    assert_eq!(filo.film_density(&neg, 0.5, 0.5).unwrap(), None, "un filo de una línea");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// Leer no cambia nada ni depende de lo que se haya leído antes: el mismo punto da siempre lo mismo.
    #[test]
    fn leer_dos_veces_da_lo_mismo(x in 0.0..=1.0f64, y in 0.0..=1.0f64, ev in -2.0..2.0f64) {
        let s = negativo(BASE, denso);
        let mut d = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
        d.set("light.exposure", ev).unwrap();
        let _v = vista(&s, &d, 200);
        let antes = (s.read_point(&d, x, y).unwrap(), s.film_density(&d, x, y).unwrap());
        s.read_point(&d, 1.0 - x, y).unwrap();
        let mut otra = d.clone();
        otra.develop.orientation = Orientation::Rotate90;
        s.film_density(&otra, x, y).unwrap();
        prop_assert_eq!(antes, (s.read_point(&d, x, y).unwrap(), s.film_density(&d, x, y).unwrap()));
    }
}

/// L5. Los datos de la toma del JPEG de prueba, los que lee `exifread` (24-dic); y dónde se hizo, no se dice.
#[test]
fn l5_los_datos_de_la_toma() {
    let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/meta_camara.jpg")).unwrap();
    let f = Session::from_bytes(&bytes).unwrap().metadatos().ficha();
    let texto = |v: &Option<String>| v.clone().unwrap_or_default();
    assert_eq!((texto(&f.camara), texto(&f.objetivo)), ("Nikon FM2".into(), "Nikkor 50mm f/1.8".into()));
    assert_eq!((f.focal, f.exposicion, f.f, f.iso), (Some(50.0), Some(1.0 / 250.0), Some(8.0), Some(400)));
    assert_eq!((texto(&f.fecha), texto(&f.autor)), ("2026-06-21T19:05:30".into(), "Laboratorio Cedar".into()));
    assert_eq!(texto(&f.derechos), "© 2026 Laboratorio Cedar");
    // Lo que no trae, vacío: ni un cero ni un «no».
    assert_eq!((f.focal_35, f.compensacion, f.programa, f.flash), (None, None, None, None));
    assert!(f.ubicacion);
    let json = serde_json::to_string(&f).unwrap();
    assert!(!json.contains("40.4") && !json.contains("40,4"), "{json}");
}
