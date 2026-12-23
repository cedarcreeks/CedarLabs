//! «Smart Dust» (0.5, DT085) contra su respuesta conocida: un negativo sintético con motas y pelusas puestas en sitios
//! sabidos, escrito como lo daría un escáner y abierto por la sesión entera. El mismo negativo sin ellas es el oráculo de lo
//! que ha de quedar. Lo medido con película de verdad está en `docs/RESEARCH.md` y se repite con `examples/repara.rs`.

use std::sync::atomic::AtomicBool;

use cedar_develop::retoque::Mota;
use cedar_develop::{Develop, Document, Interpretation, Material, Session, recorte};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_linear_profile;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use proptest::prelude::*;

const W: usize = 900;
const H: usize = 600;

/// Algo que tapa la luz: su trazo, su radio y lo que sube la densidad de cada canal.
#[derive(Clone, Debug)]
struct Cosa {
    trazo: Vec<(f64, f64)>,
    radio: f64,
    sube: [f64; 3],
    /// Entre estas partes del trazo (0–1) sube sólo un cuarto: una pelusa desenfocada a ratos.
    tenue: Option<(f64, f64)>,
}

fn mota(x: f64, y: f64, radio: f64, sube: f64) -> Cosa {
    Cosa { trazo: vec![(x, y)], radio, sube: [sube; 3], tenue: None }
}

/// La distancia al trazo y por dónde va de él (0–1).
fn al_trazo(p: (f64, f64), t: &[(f64, f64)]) -> (f64, f64) {
    if t.len() == 1 {
        return ((p.0 - t[0].0).hypot(p.1 - t[0].1), 0.0);
    }
    let n = (t.len() - 1) as f64;
    t.windows(2)
        .enumerate()
        .map(|(i, s)| {
            let (dx, dy) = (s[1].0 - s[0].0, s[1].1 - s[0].1);
            let k = (((p.0 - s[0].0) * dx + (p.1 - s[0].1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            ((p.0 - s[0].0 - k * dx).hypot(p.1 - s[0].1 - k * dy), (i as f64 + k) / n)
        })
        .fold((f64::MAX, 0.0), |m, q| if q.0 < m.0 { q } else { m })
}

/// El escaneo: la máscara naranja, una rampa suave, el grano de cada capa y encima las cosas.
fn escaneo(cosas: &[Cosa]) -> Session {
    let mut azar = 0x9e37_79b9_7f4a_7c15u64;
    let mut ruido = move || {
        let mut s = 0.0;
        for _ in 0..4 {
            azar ^= azar << 13;
            azar ^= azar >> 7;
            azar ^= azar << 17;
            s += (azar >> 11) as f64 / (1u64 << 53) as f64 - 0.5;
        }
        s * 0.02
    };
    let mut v = Vec::with_capacity(W * H * 4);
    for y in 0..H {
        for x in 0..W {
            let rampa = 0.3 + 0.7 * x as f64 / W as f64 + 0.2 * y as f64 / H as f64;
            let mut d = [0.25, 0.6, 0.9].map(|b| b + rampa + ruido());
            for c in cosas {
                let (l, por) = al_trazo((x as f64, y as f64), &c.trazo);
                let a = (c.radio + 0.5 - l).clamp(0.0, 1.0);
                let a = if c.tenue.is_some_and(|(de, a)| por > de && por < a) { a * 0.25 } else { a };
                (0..3).for_each(|k| d[k] += a * c.sube[k]);
            }
            v.extend(d.map(|d| (65535.0 * 10f64.powf(-d)).round() as u16));
            v.push(u16::MAX);
        }
    }
    let b = RenderBuffer { width: W as u32, height: H as u32, channels: 4, data: RenderData::U16(v) };
    Session::from_bytes(&encode(&b, &srgb_linear_profile(), ExportFormat::Tiff16).unwrap()).unwrap()
}

fn negativo(s: &Session) -> Develop {
    let d = Develop { interpretation: Interpretation::of(Material::NegativeColour), ..Develop::neutral() };
    s.measure_negative(&d, 0.05).unwrap()
}

/// La vista de 16 bits, en RGB (a 8 lleva tramado, y dos iguales no lo serían).
fn vista(s: &Session, d: &Develop) -> (usize, usize, Vec<u16>) {
    let r = RenderRequest { max_side: 0, bits: 16, clip_overlay: false };
    let r = s.render(&Document::from(d.clone()), r, &AtomicBool::new(false)).unwrap();
    let RenderData::U16(v) = r.buffer.data else { panic!("16 bits") };
    let rgb = v.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    (r.buffer.width as usize, r.buffer.height as usize, rgb)
}

/// El centro de una mota en píxeles de una vista de `w` × `h`.
fn centro(m: &Mota, w: usize, h: usize) -> (f64, f64) {
    let p = m.vista[m.vista.len() / 2];
    (p[0] * w as f64, p[1] * h as f64)
}

/// Seis motas: de las que apenas se ven (0,2) a las casi opacas (0,8).
fn seis() -> Vec<Cosa> {
    [(120.0, 100.0, 2.5, 0.25), (300.0, 420.0, 3.0, 0.3), (450.0, 200.0, 4.0, 0.5), (640.0, 480.0, 2.0, 0.3)]
        .into_iter()
        .chain([(760.0, 130.0, 5.0, 0.8), (210.0, 280.0, 3.0, 0.2)])
        .map(|(x, y, r, s)| mota(x, y, r, s))
        .collect()
}

#[test]
fn encuentra_las_motas_y_nada_mas() {
    let limpio = escaneo(&[]);
    let sucio = escaneo(&seis());
    let d = negativo(&limpio);
    assert_eq!(limpio.find_dust(&d, 50.0).unwrap(), vec![], "sin motas no se propone nada");
    let m = sucio.find_dust(&d, 50.0).unwrap();
    assert_eq!(m.len(), 6, "{m:?}");
    for c in seis() {
        let p = c.trazo[0];
        let q = m.iter().find(|q| {
            let q = centro(q, W, H);
            (q.0 - p.0).hypot(q.1 - p.1) < 2.0
        });
        let q = q.unwrap_or_else(|| panic!("no se propone la de {p:?}: {m:?}"));
        let r = q.radio_vista * W as f64;
        assert!(r > c.radio && r < 2.5 * c.radio + 5.0, "la de {p:?}, de radio {}, sale con {r}", c.radio);
    }
    assert!(m.windows(2).all(|w| w[0].nota >= w[1].nota), "de la que más lo parece a la que menos");
}

#[test]
fn con_menos_sensibilidad_no_salen_mas() {
    let s = escaneo(&seis());
    let d = negativo(&s);
    let n: Vec<usize> = [0.0, 25.0, 50.0, 100.0].iter().map(|v| s.find_dust(&d, *v).unwrap().len()).collect();
    assert!(n.windows(2).all(|w| w[0] <= w[1]), "{n:?}");
}

/// Un punto de luz de la foto tiene la misma forma que una mota, pero no su color: en el negativo, el rojo sube menos que
/// el verde. El color lo aparta mucho de una mota igual, y con la sensibilidad baja no se propone. Con la de por defecto, uno
/// perfecto y aislado sobre un fondo liso (una estrella) sí sale: por eso se revisan antes de quitarlas (DT085).
#[test]
fn el_color_aparta_un_punto_de_luz_de_una_mota() {
    let luz = Cosa { sube: [0.3, 0.45, 0.45], ..mota(450.0, 300.0, 3.0, 0.0) };
    let s = escaneo(&[luz, mota(200.0, 200.0, 3.0, 0.4)]);
    let d = negativo(&s);
    let todas = s.find_dust(&d, 100.0).unwrap();
    let nota = |x: f64| todas.iter().find(|m| (centro(m, W, H).0 - x).abs() < 2.0).map(|m| m.nota);
    let polvo = nota(200.0).expect("la mota se propone");
    assert!(nota(450.0).is_some_and(|n| n < polvo - 5.0), "{todas:?}");
    let pocas = s.find_dust(&d, 0.0).unwrap();
    assert_eq!(pocas.len(), 1, "{pocas:?}");
    assert!((centro(&pocas[0], W, H).0 - 200.0).abs() < 2.0);
}

#[test]
fn quitarlas_deja_la_foto_como_si_no_hubieran_estado() {
    let limpio = escaneo(&[]);
    let sucio = escaneo(&seis());
    let d = negativo(&limpio);
    let motas = sucio.find_dust(&d, 50.0).unwrap();
    let r = sucio.remove_dust(&d, &motas).unwrap();
    assert_eq!(r.develop.spots.len(), 6);
    // con sitio de sobra alrededor, todas se copian de él; rellenar es para cuando no lo hay
    for s in &r.develop.spots {
        assert!(s.mode == lightcraft_develop::SpotMode::Remove && s.source_offset.is_some(), "{s:?}");
    }
    let ((w, h, buena), (_, _, mala), (_, _, queda)) = (vista(&limpio, &d), vista(&sucio, &d), vista(&sucio, &r));
    let en = |x: usize, y: usize| {
        motas.iter().any(|m| {
            let p = centro(m, w, h);
            (x as f64 + 0.5 - p.0).hypot(y as f64 + 0.5 - p.1) <= m.radio_vista * w as f64 + 1.0
        })
    };
    let (mut fuera, mut antes, mut despues, mut n) = (0, 0f64, 0f64, 0f64);
    let mut peor = 0f64;
    for i in 0..w * h {
        let (x, y) = (i % w, i / w);
        for k in 3 * i..3 * i + 3 {
            if !en(x, y) {
                fuera += usize::from(queda[k] != mala[k]);
                continue;
            }
            let (a, b) = ((mala[k] as f64 - buena[k] as f64) / 65535.0, (queda[k] as f64 - buena[k] as f64) / 65535.0);
            (antes, despues, n) = (antes + a * a, despues + b * b, n + 1.0);
            peor = peor.max(b.abs());
        }
    }
    assert_eq!(fuera, 0, "fuera de los retoques no cambia ni un píxel");
    let (antes, despues) = ((antes / n).sqrt(), (despues / n).sqrt());
    assert!(despues < 0.15 * antes, "de {antes} queda {despues}");
    assert!(peor < 0.15, "queda un punto a {peor}");
    // y ya no hay nada que proponer
    assert_eq!(sucio.find_dust(&r, 50.0).unwrap(), vec![]);
}

fn pelusa() -> Cosa {
    let trazo = (0..=40).map(|i| (250.0 + 7.0 * i as f64, 300.0 + 60.0 * (i as f64 / 9.0).sin())).collect();
    Cosa { trazo, radio: 1.5, sube: [0.4; 3], tenue: None }
}

/// Una pelusa que se desenfoca a mitad queda partida en dos trozos: se propone entera y una sola vez.
#[test]
fn una_pelusa_partida_se_quita_entera() {
    for tenue in [None, Some((0.4, 0.6))] {
        let c = Cosa { tenue, ..pelusa() };
        let s = escaneo(std::slice::from_ref(&c));
        let d = negativo(&s);
        let m = s.find_dust(&d, 50.0).unwrap();
        assert_eq!(m.len(), 1, "{tenue:?}: {} propuestas", m.len());
        let t: Vec<(f64, f64)> = m[0].vista.iter().map(|p| (p[0] * W as f64, p[1] * H as f64)).collect();
        for p in &c.trazo {
            let l = al_trazo(*p, &t).0;
            assert!(l + c.radio < m[0].radio_vista * W as f64 + 2.0, "{tenue:?}: {p:?} queda a {l} del trazo");
        }
    }
}

#[test]
fn un_clic_quita_la_mota_que_tiene_debajo_y_un_arrastre_lo_marcado() {
    let s = escaneo(&[mota(450.0, 200.0, 4.0, 0.5), pelusa()]);
    let d = negativo(&s);
    let (w, h) = (W as f64, H as f64);
    // a dos píxeles de su centro: el retoque se centra en ella y la cubre
    let r = s.retouch(&d, &[[452.0 / w, 201.0 / h]], 6.0 / w).unwrap();
    let p = r.develop.spots[0].points[0];
    assert!((p.x * w - 450.5).hypot(p.y * h - 200.5) < 1.5, "{p:?}");
    // en una pelusa, el trazo entero
    let r = s.retouch(&d, &[[250.0 / w, 301.0 / h]], 6.0 / w).unwrap();
    assert!(r.develop.spots[0].points.len() > 40, "{} puntos", r.develop.spots[0].points.len());
    // donde no hay nada, el círculo que se marcó
    let r = s.retouch(&d, &[[0.8, 0.8]], 9.0 / w).unwrap();
    let e = &r.develop.spots[0];
    assert_eq!(e.points.len(), 1);
    assert!(
        (e.points[0].x - 0.8).abs() < 1e-9 && (e.points[0].y - 0.8).abs() < 1e-9 && (e.size * w - 9.0).abs() < 1e-6
    );
    // y arrastrando, el trazo tal cual, aunque pase por una mota
    let trazo = [[440.0 / w, 200.0 / h], [450.0 / w, 200.0 / h], [470.0 / w, 210.0 / h]];
    let r = s.retouch(&d, &trazo, 6.0 / w).unwrap();
    assert_eq!(r.develop.spots[0].points.len(), 3);
}

/// Con dos motas al alcance del clic, la más cercana.
#[test]
fn un_clic_quita_la_mas_cercana() {
    let s = escaneo(&[mota(440.0, 200.0, 3.0, 0.5), mota(456.0, 200.0, 3.0, 0.5)]);
    let d = negativo(&s);
    for (clic, cual) in [(446.0, 440.5), (450.0, 456.5)] {
        let r = s.retouch(&d, &[[clic / W as f64, 200.0 / H as f64]], 14.0 / W as f64).unwrap();
        let x = r.develop.spots[0].points[0].x * W as f64;
        assert!((x - cual).abs() < 1.5, "con el clic en {clic}, la de {x}");
    }
}

/// Lo que queda fuera del recorte no se propone: no se vería.
#[test]
fn fuera_del_recorte_no_se_propone() {
    let s = escaneo(&[mota(200.0, 200.0, 3.0, 0.5), mota(700.0, 400.0, 3.0, 0.5)]);
    let p = serde_json::json!({"rect": [0.5, 0.0, 1.0, 1.0]});
    let d = recorte::aplicar(&negativo(&s), W as u32, H as u32, "crop.set", &p).unwrap();
    let m = s.find_dust(&d, 50.0).unwrap();
    assert_eq!(m.len(), 1, "{m:?}");
    assert!((m[0].vista[0][0] - (700.5 / W as f64 - 0.5) * 2.0).abs() < 2e-3, "{m:?}");
    // la que asoma, con el centro dos píxeles fuera, sí: se ve la otra mitad
    let p = serde_json::json!({"rect": [702.5 / W as f64, 0.0, 1.0, 1.0]});
    let d = recorte::aplicar(&negativo(&s), W as u32, H as u32, "crop.set", &p).unwrap();
    let m = s.find_dust(&d, 50.0).unwrap();
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(m[0].vista[0][0] < 0.0, "{m:?}");
}

/// Junto a un borde de la foto se copia del mismo lado: del otro, quedaría un parche. El borde va en diagonal: a lo largo de
/// él hay de dónde copiar, y en espejo se cae al otro lado.
#[test]
fn junto_a_un_borde_se_copia_del_mismo_lado() {
    // al otro lado del borde, 0,5 más denso en los tres canales: un trazo muy ancho, que no es una mota. El borde pasa por
    // (450, 200) desplazado 9 px en perpendicular.
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let (x, y) = (450.0 + 159.0 * q, 200.0 - 159.0 * q);
    let pared = Cosa {
        trazo: vec![(x - 900.0 * q, y - 900.0 * q), (x + 900.0 * q, y + 900.0 * q)],
        radio: 150.0,
        sube: [0.5; 3],
        tenue: None,
    };
    let sucia = mota(450.0, 200.0, 4.0, 0.5);
    let (limpio, sucio) = (escaneo(std::slice::from_ref(&pared)), escaneo(&[pared, sucia]));
    let d = negativo(&limpio);
    let r = sucio.retouch(&d, &[[450.5 / W as f64, 200.5 / H as f64]], 7.0 / W as f64).unwrap();
    let ((_, _, buena), (_, _, queda)) = (vista(&limpio, &d), vista(&sucio, &r));
    let peor = (0..W * H * 3).map(|k| queda[k].abs_diff(buena[k])).max().unwrap();
    assert!(peor < 9000, "queda un punto a {peor}");
}

/// Una cuadrícula algo desordenada de sitios, a unos 30 píxeles unos de otros.
fn cuadricula(n: usize) -> Vec<(f64, f64)> {
    let azar = |i: usize| ((i * 7919 + 13) % 101) as f64 / 101.0 - 0.5;
    (0..n)
        .map(|i| (120.0 + 30.0 * (i % 12) as f64 + 6.0 * azar(i), 120.0 + 30.0 * (i / 12) as f64 + 6.0 * azar(i + 57)))
        .collect()
}

/// Con muchas motas juntas, ninguna se tapa con otra: lo que se copia no toca ningún otro retoque.
#[test]
fn no_se_copia_de_otra_mota() {
    let motas: Vec<Cosa> = cuadricula(96).into_iter().map(|(x, y)| mota(x, y, 2.0, 0.3)).collect();
    let s = escaneo(&motas);
    let d = negativo(&s);
    let m = s.find_dust(&d, 50.0).unwrap();
    assert!(m.len() >= 90, "{} de 96", m.len());
    let r = s.remove_dust(&d, &m).unwrap();
    let spots = &r.develop.spots;
    let mut copian = 0;
    for (i, a) in spots.iter().enumerate() {
        let Some(o) = a.source_offset else { continue };
        copian += 1;
        let (x, y) = ((a.points[0].x + o.x) * W as f64, (a.points[0].y + o.y) * H as f64);
        for (j, b) in spots.iter().enumerate() {
            let l = (b.points[0].x * W as f64 - x).hypot(b.points[0].y * H as f64 - y);
            // un píxel de holgura: el origen va en píxeles enteros
            assert!(l + 1.0 > (a.size + b.size) * W as f64, "la {i} copia de la {j}: a {l} píxeles");
        }
    }
    assert!(copian >= 80, "sólo {copian} tienen de dónde copiar");
}

/// Entre muchos puntos de luz de la foto, se copia de un hueco y no de uno de ellos: el contorno no los ve, el interior sí.
#[test]
fn no_se_copia_un_detalle_de_la_foto() {
    let luz = |(x, y): (f64, f64)| Cosa { sube: [0.3, 0.45, 0.45], ..mota(x, y, 2.0, 0.0) };
    let s = escaneo(&cuadricula(144).into_iter().map(luz).collect::<Vec<_>>());
    let d = negativo(&s);
    let mut r = d.clone();
    // en los huecos, a mano y donde no hay nada que tapar: tiene que quedar igual que estaba
    for (x, y) in cuadricula(120).into_iter().step_by(7) {
        let p = [(x + 15.5) / W as f64, (y + 15.5) / H as f64];
        r = s.retouch(&r, &[p, [p[0] + 1e-4, p[1]]], 6.0 / W as f64).unwrap();
    }
    assert!(r.develop.spots.len() > 15);
    let ((_, _, buena), (_, _, queda)) = (vista(&s, &d), vista(&s, &r));
    let peor = (0..W * H * 3).map(|k| queda[k].abs_diff(buena[k])).max().unwrap();
    assert!(peor < 9000, "se ha copiado un punto: queda a {peor}");
}

/// De dónde copia cada retoque, en píxeles del escaneo, y su radio.
fn origenes(d: &Develop) -> Vec<((f64, f64), f64)> {
    d.develop
        .spots
        .iter()
        .filter_map(|s| {
            let o = s.source_offset?;
            Some((((s.points[0].x + o.x) * W as f64, (s.points[0].y + o.y) * H as f64), s.size * W as f64))
        })
        .collect()
}

/// Aunque lo de al lado sea lo que más se parece, no se copia de lo ya retocado: en vertical el fondo es el mismo, y ahí están
/// los otros dos retoques, donde no hay nada que delate que lo son.
#[test]
fn no_se_copia_de_lo_ya_retocado() {
    let s = escaneo(&[]);
    let mut d = negativo(&s);
    let r = 8.0;
    for y in [(180.0, 280.0), (320.0, 420.0)] {
        let p = |y: f64| [450.5 / W as f64, y / H as f64];
        d = s.retouch(&d, &[p(y.0), p(0.5 * (y.0 + y.1)), p(y.1)], r / W as f64).unwrap();
    }
    let d = s
        .retouch(&d, &[[450.5 / W as f64, 300.5 / H as f64], [450.6 / W as f64, 300.5 / H as f64]], r / W as f64)
        .unwrap();
    let ((x, y), _) = *origenes(&d).last().unwrap();
    let cerca = |(a, b): (f64, f64)| (x - 450.5).hypot(y - y.clamp(a, b));
    let l = cerca((180.0, 280.0)).min(cerca((320.0, 420.0)));
    assert!(l + 1.0 > 2.0 * r, "copia de ({x:.0}, {y:.0}), a {l:.1} píxeles de un retoque de radio {r}");
}

/// Lo que se copia es liso también por dentro: donde el contorno casa y en medio hay un punto de la foto, no.
#[test]
fn no_se_copia_un_punto_por_su_contorno() {
    let r = 12.0;
    let sitios: Vec<(f64, f64)> = (0..12).map(|i| (120.0 + 130.0 * (i % 6) as f64, [160.0, 440.0][i / 6])).collect();
    // en vertical, justo en medio de lo que se copiaría en los anillos primero y tercero
    let luces: Vec<(f64, f64)> =
        sitios.iter().flat_map(|&(x, y)| [-48.0, -26.0, 26.0, 48.0].map(|dy| (x, y + dy))).collect();
    let s = escaneo(
        &luces.iter().map(|&(x, y)| Cosa { sube: [0.3, 0.45, 0.45], ..mota(x, y, 1.5, 0.0) }).collect::<Vec<_>>(),
    );
    let mut d = negativo(&s);
    for (x, y) in &sitios {
        let p = [(x + 0.5) / W as f64, (y + 0.5) / H as f64];
        d = s.retouch(&d, &[p, [p[0] + 1e-4, p[1]]], r / W as f64).unwrap();
    }
    let o = origenes(&d);
    assert!(o.len() >= 10, "{}", o.len());
    for ((x, y), _) in o {
        let l = luces.iter().map(|q| (q.0 + 0.5 - x).hypot(q.1 + 0.5 - y)).fold(f64::MAX, f64::min);
        assert!(l > r, "copia de ({x:.0}, {y:.0}) y hay un punto a {l:.1}");
    }
}

#[test]
fn lo_que_no_vale_es_un_error_que_lo_dice() {
    let s = escaneo(&[mota(450.0, 200.0, 4.0, 0.5)]);
    let digital = Develop::neutral();
    let e = s.find_dust(&digital, 50.0).unwrap_err().to_string();
    assert!(e.contains("película"), "{e}");
    // a mano, sí: el polvo del sensor
    assert_eq!(s.retouch(&digital, &[[0.5, 0.5]], 0.01).unwrap().develop.spots.len(), 1);
    let d = negativo(&s);
    assert!(s.find_dust(&d, f64::NAN).is_err());
    assert!(s.retouch(&d, &[], 0.01).is_err());
    assert!(s.retouch(&d, &[[f64::NAN, 0.5]], 0.01).is_err());
    assert!(s.retouch(&d, &[[0.5, 0.5]], 0.0).is_err());
    let r = s.retouch(&d, &[[0.5, 0.5]], 0.01).unwrap();
    let r = s.retouch(&r, &[[0.2, 0.5]], 0.01).unwrap();
    let uno = cedar_develop::retoque::sin(&r, Some(0)).unwrap();
    assert_eq!(uno.develop.spots, r.develop.spots[1..]);
    assert_eq!(cedar_develop::retoque::sin(&r, None).unwrap(), d);
    assert!(cedar_develop::retoque::sin(&r, Some(2)).is_err());
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, failure_persistence: None, ..ProptestConfig::default() })]

    /// Con cualquier giro, volteo, recorte y ángulo: lo que se propone cae donde la mota se ve; el retoque la cubre en la vista; lo
    /// que queda fuera del recorte no se propone; y `retouches` dice dónde está cada uno.
    #[test]
    fn va_donde_se_ve(
        x in 60.0f64..840.0, y in 60.0f64..540.0, radio in 2.0f64..5.0, sube in 0.25f64..0.7,
        giros in 0usize..4, volteo in any::<bool>(), recorta in any::<bool>(), angulo in -12.0f64..12.0,
    ) {
        let s = escaneo(&[mota(x, y, radio, sube)]);
        let mut d = negativo(&s);
        let orden = |d: &Develop, o: &str| recorte::aplicar(d, W as u32, H as u32, o, &serde_json::json!({})).unwrap();
        for _ in 0..giros {
            d = orden(&d, "photo.rotateRight");
        }
        if volteo {
            d = orden(&d, "photo.flipHorizontal");
        }
        if recorta {
            let p = serde_json::json!({"rect": [0.1, 0.2, 0.7, 0.9], "angle": angulo});
            d = recorte::aplicar(&d, W as u32, H as u32, "crop.set", &p).unwrap();
        }
        // dónde se ve la mota: el punto donde más cambia la vista al ponerla
        let ((w, h, buena), (_, _, mala)) = (vista(&escaneo(&[]), &d), vista(&s, &d));
        let cambia: Vec<(f64, f64)> = (0..w * h)
            .filter(|i| (0..3).any(|k| buena[3 * i + k].abs_diff(mala[3 * i + k]) > 2000))
            .map(|i| ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5))
            .collect();
        let m = s.find_dust(&d, 50.0).unwrap();
        if cambia.is_empty() {
            // fuera del recorte (o, en su borde, sin que se vea)
            prop_assert!(m.len() <= 1);
            return Ok(());
        }
        if cambia.len() < 10 {
            return Ok(()); // cortada por el borde del recorte
        }
        prop_assert_eq!(m.len(), 1);
        let c = centro(&m[0], w, h);
        let r = m[0].radio_vista * w as f64;
        for p in &cambia {
            prop_assert!((p.0 - c.0).hypot(p.1 - c.1) <= r, "{p:?} queda fuera del retoque de centro {c:?} y radio {r}");
        }
        let q = s.remove_dust(&d, &m).unwrap();
        let v = s.retouches(&q).unwrap();
        prop_assert_eq!(v.len(), 1);
        prop_assert!((v[0].vista[0][0] - m[0].vista[0][0]).abs() < 1e-9 && (v[0].radio_vista - m[0].radio_vista).abs() < 1e-9);
        let (_, _, queda) = vista(&s, &q);
        let peor = (0..w * h * 3).map(|k| queda[k].abs_diff(buena[k])).max().unwrap();
        prop_assert!(peor < 9000, "queda un punto a {peor}");
        // lo que se marca en la vista queda donde se marcó y de su tamaño
        let trazo = [[0.3, 0.35], [0.4, 0.5]];
        let v = s.retouches(&s.retouch(&d, &trazo, 0.02).unwrap()).unwrap();
        for (a, b) in v[0].vista.iter().flatten().zip(trazo.iter().flatten()) {
            prop_assert!((a - b).abs() < 1e-9, "{v:?}");
        }
        prop_assert!((v[0].radio_vista - 0.02).abs() < 1e-9, "{v:?}");
    }
}
