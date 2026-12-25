//! T035: lo del original de la marca de recorte se guarda entre vistas, por geometría y tamaño. El juez es una sesión recién
//! abierta, que no tiene nada guardado: en secuencias al azar de ajustes, geometría, tamaños y vueltas atrás, la vista con
//! marca sale igual, byte a byte. Y se cuenta lo que se calcula: mover un ajuste no vuelve a contar el original.

#[path = "comun/prueba.rs"]
#[allow(dead_code)]
mod prueba;

use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Session, recorte};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use serde_json::json;

/// Un gris con manchas y píxeles sueltos en blanco y en negro, sin simetrías.
fn foto() -> Vec<u8> {
    prueba::tiff_rgb(|i| {
        let (x, y) = (i % prueba::ANCHO, i / prueba::ANCHO);
        if (20..50).contains(&x) && (10..30).contains(&y) || x % 7 == 3 && y % 5 == 1 {
            [1.0; 3]
        } else if x % 11 == 2 && y % 13 == 4 || (90..130).contains(&x) && (60..95).contains(&y) {
            [0.0; 3]
        } else {
            [0.05 + 0.9 * x as f64 / prueba::ANCHO as f64; 3]
        }
    })
}

fn con_marca(s: &Session, d: &Develop, lado: u32) -> (u32, u32, Vec<u8>) {
    let r = s.render(
        &Document::from(d.clone()),
        RenderRequest { max_side: lado, bits: 8, clip_overlay: true },
        &AtomicBool::new(false),
    );
    let b = r.unwrap().buffer;
    let RenderData::U8(v) = b.data else { panic!("8 bits") };
    (b.width, b.height, v)
}

/// Un generador fijo (xorshift): la misma muestra en cada corrida.
struct Azar(u64);

impl Azar {
    fn hasta(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    fn entre(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.hasta(1001) as f64 / 1000.0
    }
}

fn paso(d: &Develop, (w, h): (u32, u32), a: &mut Azar) -> (&'static str, Develop) {
    let mut n = d.clone();
    let mut orden = |o: &str, p: serde_json::Value| n = recorte::aplicar(&n, w, h, o, &p).unwrap();
    let que = match a.hasta(9) {
        0..=2 => {
            let ev = a.entre(-3.0, 3.0);
            n.set("light.exposure", ev).unwrap();
            "exposición"
        }
        3 => {
            let g = a.entre(-8.0, 8.0);
            n.set("crop.angle", g).unwrap();
            "giro"
        }
        4 => {
            let v = a.entre(-40.0, 40.0);
            orden("develop.set", json!({"control": "optics.distortion", "value": v}));
            "distorsión"
        }
        5 => {
            let v = a.entre(-30.0, 30.0);
            orden("develop.set", json!({"control": "geometry.vertical", "value": v}));
            "perspectiva"
        }
        6 => {
            orden("photo.flipHorizontal", json!({}));
            "volteo"
        }
        7 => {
            orden("photo.rotateRight", json!({}));
            "cuarto de vuelta"
        }
        _ => {
            n.develop.crop = Develop::neutral().develop.crop;
            "sin recorte"
        }
    };
    (que, n)
}

/// M1: la vista con marca de una sesión con lo guardado es la de una recién abierta.
#[test]
fn la_marca_guardada_es_la_de_una_sesion_recien_abierta() {
    let tiff = foto();
    let mut huellas = Vec::new();
    for semilla in 1..=8u64 {
        let s = Session::from_bytes(&tiff).unwrap();
        let img = s.engine().image();
        let medida = (img.width, img.height);
        let mut a = Azar(semilla.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut historia = vec![Develop::neutral()];
        let mut lado = 160;
        for i in 0..16 {
            let antes = historia.last().unwrap().clone();
            let (que, d) = match a.hasta(6) {
                0 => {
                    lado = [0, 160, 220, 90][a.hasta(4) as usize];
                    ("otro tamaño", antes)
                }
                1 => ("vuelta atrás", historia[a.hasta(historia.len() as u64) as usize].clone()),
                _ => paso(&antes, medida, &mut a),
            };
            let (w, h, v) = con_marca(&s, &d, lado);
            let (nw, nh, nueva) = con_marca(&Session::from_bytes(&tiff).unwrap(), &d, lado);
            assert_eq!((w, h), (nw, nh), "semilla {semilla}, paso {i} ({que}): el tamaño");
            let distintos = v.iter().zip(&nueva).filter(|(a, b)| a != b).count();
            assert_eq!(distintos, 0, "semilla {semilla}, paso {i} ({que}, {lado} px): bytes distintos");
            huellas.push(format!(
                "{semilla} {i} {que} {lado} {w}x{h} {}",
                v.iter().fold(0u64, |s, &b| s.wrapping_mul(1_099_511_628_211) ^ b as u64)
            ));
            historia.push(d);
        }
    }
    if let Ok(r) = std::env::var("VOLCAR") {
        std::fs::write(r, huellas.join("\n")).unwrap();
    }
}

/// M4: mover un ajuste, con dos tamaños alternados, no vuelve a contar el original; mover la geometría, sí. Se guardan dos
/// tamaños como mucho, a un byte por píxel de la vista, y se suelta el que hace más que no se usa.
#[test]
fn solo_se_cuenta_el_original_si_cambia_la_geometria_o_el_tamano() {
    let s = Session::from_bytes(&foto()).unwrap();
    let mut d = Develop::neutral();
    let mira = |d: &Develop, lado: u32| {
        let (w, h, _) = con_marca(&s, d, lado);
        (s.stats().source_marks, s.stats().source_marks_bytes, (w * h) as usize)
    };
    for angulo in [0.0, 3.0] {
        d.set("crop.angle", angulo).unwrap();
        let antes = s.stats().source_marks;
        let (_, _, grande) = mira(&d, 0);
        let (_, _, chica) = mira(&d, 160);
        for ev in [-1.0, 0.5, 2.0] {
            d.set("light.exposure", ev).unwrap();
            for lado in [0, 160] {
                let (contadas, bytes, _) = mira(&d, lado);
                assert_eq!(contadas, antes + 2, "a {angulo}°, con la exposición a {ev} y {lado} px");
                assert_eq!(bytes, grande + chica, "a {angulo}°: lo guardado");
            }
        }
    }
    // cada ángulo se cuenta, y no se queda con el de antes
    let (antes, bytes, _) = mira(&d, 160);
    for (i, angulo) in [3.5, 4.0, 4.5].into_iter().enumerate() {
        d.set("crop.angle", angulo).unwrap();
        assert_eq!(mira(&d, 160).0, antes + 1 + i as u64, "al girar a {angulo}°");
    }
    assert_eq!(s.stats().source_marks_bytes, bytes, "moviendo la geometría se acumula");
    // un tercer tamaño suelta el que hace más que no se usa: el de 160 px, porque el entero se vuelve a mirar
    mira(&d, 0);
    let (antes, _, _) = mira(&d, 160);
    assert_eq!(mira(&d, 0).0, antes, "el entero no estaba guardado");
    assert_eq!(mira(&d, 90).0, antes + 1);
    assert_eq!(mira(&d, 0).0, antes + 1, "se ha soltado el que se acababa de usar");
    assert_eq!(mira(&d, 90).0, antes + 1, "el tercer tamaño no se guarda");
    assert_eq!(mira(&d, 160).0, antes + 2, "se guardan tres tamaños");
}

/// En una foto vertical, dos tamaños pueden tener el mismo ancho por el redondeo.
#[test]
fn dos_tamanos_con_el_mismo_ancho_no_se_confunden() {
    let tiff = foto();
    let s = Session::from_bytes(&tiff).unwrap();
    let img = s.engine().image();
    let d = recorte::aplicar(&Develop::neutral(), img.width, img.height, "photo.rotateRight", &json!({})).unwrap();
    let vistas: Vec<_> = [160, 161].into_iter().map(|lado| (lado, con_marca(&s, &d, lado))).collect();
    assert_eq!(vistas[0].1.0, vistas[1].1.0, "el caso pide el mismo ancho");
    assert_ne!(vistas[0].1.1, vistas[1].1.1, "y otro alto");
    for (lado, v) in vistas {
        assert!(v == con_marca(&Session::from_bytes(&tiff).unwrap(), &d, lado), "a {lado} px, otra marca");
    }
}
