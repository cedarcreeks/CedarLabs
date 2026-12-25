//! T088: lo que se ve en vez de la foto al arrastrar un deslizador con ⌥ y al buscar motas. Lo pinta Lightcraft
//! (`visualize.rs`, con un solo parche que reparte su bucle entre los núcleos); aquí se juzga contra la foto revelada, contando a mano.

use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Session};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use serde_json::Value;

static NO: AtomicBool = AtomicBool::new(false);

fn sesion(ancho: u32, alto: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> Session {
    let data = (0..ancho * alto)
        .flat_map(|i| {
            let [r, g, b] = f(i % ancho, i / ancho);
            [r, g, b, 255]
        })
        .collect();
    let buf = RenderBuffer { width: ancho, height: alto, channels: 4, data: RenderData::U8(data) };
    Session::from_bytes(&encode(&buf, &cedar_engine::icc::srgb_profile(), ExportFormat::Tiff8).unwrap()).unwrap()
}

fn con(cambios: &[(&str, f64)]) -> Document {
    let mut d = Develop::neutral();
    for (id, v) in cambios {
        d.set(id, *v).unwrap();
    }
    d.into()
}

fn px(b: &RenderBuffer) -> Vec<[u8; 3]> {
    let RenderData::U8(v) = &b.data else { panic!("no es de 8 bits") };
    v.chunks(4).map(|p| [p[0], p[1], p[2]]).collect()
}

fn foto(s: &Session, doc: &Document) -> Vec<[u8; 3]> {
    px(&s.render(doc, RenderRequest { max_side: 0, bits: 8, clip_overlay: false }, &NO).unwrap().buffer)
}

/// (V1) Cada canal, encendido justo donde el de la foto llega a 255 (sobre negro), o apagado donde baja a 0 (sobre blanco): así se
/// distingue una luz quemada de un rojo saturado. Por la CPU y por la GPU, y sin tocar el histograma.
#[test]
fn se_ve_lo_que_se_quema_y_lo_que_se_pierde() {
    let s = sesion(256, 64, |x, y| {
        let v = x as f64;
        [v, v * (1.0 - f64::from(y % 16) / 40.0), v * (1.0 - f64::from(y / 16) / 6.0)].map(|c| c.round() as u8)
    });
    for gpu in [false, true] {
        s.set_gpu(gpu);
        for (id, v, alto) in [
            ("light.exposure", 1.5, true),
            ("light.whites", 100.0, true),
            ("light.highlights", 100.0, true),
            ("light.shadows", -100.0, false),
            ("light.blacks", -100.0, false),
        ] {
            let doc = con(&[("light.exposure", if alto { 1.5 } else { -1.5 }), (id, v)]);
            let (f, h) = (foto(&s, &doc), s.histogram(&doc).unwrap());
            let vista = px(&s.render_control(&doc, id, 0, &NO).unwrap().buffer);
            let limite = if alto { 255 } else { 0 };
            let (mut enteros, mut a_medias) = (0, 0);
            for (a, b) in f.iter().zip(&vista) {
                assert_eq!(*b, a.map(|c| if (c == limite) == alto { 255 } else { 0 }), "{id}, GPU {gpu}: foto {a:?}");
                let n = a.iter().filter(|c| **c == limite).count();
                enteros += usize::from(n == 3);
                a_medias += usize::from(n == 1 || n == 2);
            }
            println!("{id} GPU {gpu}: {enteros} recortados enteros y {a_medias} en parte, de {}", f.len());
            assert!(enteros > 0 && a_medias > 0 && enteros + a_medias < f.len(), "{id}: la foto no ejercita nada");
            assert_eq!(h, s.histogram(&doc).unwrap(), "{id}: mirar cambia el histograma");
        }
    }
}

/// Los que ofrece el inspector son los que tienen vista, y los demás se niegan.
#[test]
fn solo_los_que_dice_el_inspector() {
    let s = sesion(24, 24, |x, y| [(x * 10) as u8, (y * 10) as u8, 90]);
    let doc = con(&[]);
    let i: Value =
        serde_json::from_str(&cedar_develop::inspector::inspector_json(cedar_develop::Material::Digital)).unwrap();
    let mut con_vista = vec![];
    for c in i.as_array().unwrap().iter().flat_map(|s| s["controles"].as_array().unwrap()) {
        let id = c["id"].as_str().unwrap();
        let tiene = c["vista"].as_bool().unwrap();
        assert_eq!(s.render_control(&doc, id, 0, &NO).is_ok(), tiene, "{id}");
        if tiene {
            con_vista.push(id.to_string());
        }
    }
    for id in
        ["light.exposure", "light.highlights", "light.shadows", "light.whites", "light.blacks", "detail.sharpenMasking"]
    {
        assert!(con_vista.iter().any(|x| x == id), "falta {id}: {con_vista:?}");
    }
    assert!(!con_vista.iter().any(|x| x == "light.contrast"));
    assert!(s.render_control(&doc, "no.existe", 0, &NO).is_err());
    assert!(
        s.render_control(&Document::from(cedar_engine::edit::EditDocument::default()), "light.exposure", 0, &NO)
            .is_err()
    );
}

/// (V2) Blanco donde la foto se aparta de lo de alrededor más que lo que pide la sensibilidad: contado aquí con un desenfoque hecho a
/// mano sobre la foto revelada. Con más sensibilidad no se deja de ver ninguna, y un cielo que se aclara no es una mota.
#[test]
fn las_motas_salen_en_blanco() {
    const W: usize = 400;
    const H: usize = 300;
    // Cuatro motas de 5 px, de más a menos marcadas.
    let motas = [(60usize, 200usize, 90i32), (150, 60, 45), (240, 220, 20), (330, 120, 9)];
    let s = sesion(W as u32, H as u32, |x, y| {
        let encima = motas.iter().find(|m| (x as usize).abs_diff(m.0) <= 2 && (y as usize).abs_diff(m.1) <= 2);
        [(150 + (x / 10) as i32 - encima.map_or(0, |m| m.2)) as u8; 3]
    });
    let doc = con(&[]);
    let l: Vec<f64> = foto(&s, &doc)
        .iter()
        .map(|p| (0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2])) / 255.0)
        .collect();
    // El desenfoque: una campana de 0,006 veces el lado mayor, en las dos direcciones a la vez.
    let sigma = 0.006 * W as f64;
    let r = (4.0 * sigma).ceil() as isize;
    let alrededor = |i: usize| {
        let (x, y) = ((i % W) as isize, (i / W) as isize);
        let (mut suma, mut peso) = (0.0, 0.0);
        for dy in -r..=r {
            for dx in -r..=r {
                let k = (-((dx * dx + dy * dy) as f64) / (2.0 * sigma * sigma)).exp();
                let q = (y + dy).clamp(0, H as isize - 1) as usize * W + (x + dx).clamp(0, W as isize - 1) as usize;
                suma += k * l[q];
                peso += k;
            }
        }
        suma / peso
    };
    let se_aparta: Vec<f64> = (0..W * H).map(|i| (l[i] - alrededor(i)).abs()).collect();
    let mut antes = vec![false; W * H];
    let mut vistas = vec![];
    for sens in [0u8, 50, 80, 100] {
        let k = 1.0 - f64::from(sens) / 100.0;
        let pide = 0.01 + 0.2 * k * k;
        let v = px(&s.render_motas(&doc, sens, 0, &NO).unwrap().buffer);
        let mut juzgados = 0;
        for (i, p) in v.iter().enumerate() {
            assert!(*p == [0; 3] || *p == [255; 3], "no es en blanco y negro");
            // Cerca del límite, el desenfoque de Lightcraft (una aproximación) puede decir otra cosa: un 10 % de lo que se aparta.
            if (se_aparta[i] - pide).abs() > 0.001 + 0.1 * se_aparta[i] {
                juzgados += 1;
                assert_eq!(
                    p[0] == 255,
                    se_aparta[i] > pide,
                    "{sens}: píxel {} {}, se aparta {}",
                    i % W,
                    i / W,
                    se_aparta[i]
                );
            }
        }
        assert!(juzgados > W * H * 99 / 100, "{sens}: sólo {juzgados} píxeles juzgados");
        let blancos: Vec<bool> = v.iter().map(|p| p[0] == 255).collect();
        assert!(antes.iter().zip(&blancos).all(|(a, b)| !a || *b), "{sens}: se deja de ver algo");
        vistas.push(motas.iter().filter(|(x, y, _)| blancos[y * W + x]).count());
        antes = blancos;
    }
    assert!(vistas.windows(2).all(|p| p[0] <= p[1]) && vistas[3] == 4 && vistas[1] < 4, "motas vistas: {vistas:?}");
    assert!(s.render_motas(&doc, 101, 0, &NO).is_err());
}
