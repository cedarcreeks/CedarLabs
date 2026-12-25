//! T071 (E1), DT141: poner en una máscara unos ajustes guardados es moverlos a mano, uno a uno, después de dejarla a cero.

#[path = "comun/prueba.rs"]
#[allow(dead_code)]
mod prueba;

use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Session, mascaras};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use prueba::{ALTO, ANCHO};
use serde_json::{Map, Value, json};

const W: u32 = ANCHO as u32;
const H: u32 = ALTO as u32;

fn orden(d: &Develop, m: Option<u32>, o: &str, p: Value) -> (Develop, Option<u32>) {
    mascaras::aplicar(d, W, H, m, o, &p).unwrap_or_else(|e| panic!("{o} {p}: {e}"))
}

/// Dos máscaras; la segunda, con ajustes puestos, una cantidad que no es la de partida y algo que ningún deslizador enseña.
fn con_dos() -> (Develop, u32, u32) {
    let (d, a) = orden(&Develop::neutral(), None, "mask.add", json!({"kind": "linear"}));
    let (d, a) = orden(&d, a, "mask.adjust", json!({"values": {"exposure": -1.0, "color_sat": 30.0}}));
    let (d, b) = orden(&d, a, "mask.add", json!({"kind": "radial", "center": [0.4, 0.5], "rx": 0.3, "ry": 0.2}));
    let puestos = json!({"clarity": 40.0, "hue": -20.0, "amount": 70.0, "moire": 12.0});
    let (d, b) = orden(&d, b, "mask.adjust", json!({"values": puestos}));
    (d, a.unwrap(), b.unwrap())
}

/// Unos ajustes al azar: cada uno está o no, y si está, en todo su recorrido.
fn al_azar(n: &mut u64) -> Map<String, Value> {
    let mut dado = || {
        *n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (*n >> 33) as f64 / (1u64 << 31) as f64
    };
    let mut o = Map::new();
    for c in mascaras::CONTROLES {
        if dado() < 0.5 {
            let x = c.min + dado() * (c.max - c.min);
            o.insert(c.id.into(), json!((x / c.paso).round() * c.paso + 0.0)); // sin el −0
        }
    }
    o
}

fn vista(s: &Session, d: &Develop) -> Vec<u8> {
    let r = s
        .render(
            &Document::from(d.clone()),
            RenderRequest { max_side: 0, bits: 8, clip_overlay: false },
            &AtomicBool::new(false),
        )
        .unwrap();
    let RenderData::U8(v) = r.buffer.data else { panic!("la vista no es de 8 bits") };
    v
}

#[test]
fn t071_ponerlos_es_moverlos_a_mano() {
    let (d, a, b) = con_dos();
    let antes = d.develop.masks.clone();
    let mut n = 7;
    for vez in 0..200 {
        let v = al_azar(&mut n);
        let (puestos, elegida) = orden(&d, Some(a), "mask.applyEffect", json!({"id": b, "values": v}));
        assert_eq!(elegida, Some(a), "la elegida no cambia");
        // A mano: todos los deslizadores a cero y, después, uno a uno.
        let ceros: Map<String, Value> = mascaras::CONTROLES.iter().map(|c| (c.id.to_string(), json!(0.0))).collect();
        let (mut mano, _) = orden(&d, Some(b), "mask.adjust", json!({"values": ceros}));
        for (k, x) in &v {
            (mano, _) = orden(&mano, Some(b), "mask.adjust", json!({"values": {k: x}}));
        }
        assert_eq!(puestos.to_json(), mano.to_json(), "{vez}: {v:?}");
        let m = &puestos.develop.masks;
        assert_eq!(m[0], antes[0], "la otra máscara no se toca");
        assert_eq!(
            (&m[1].components, &m[1].name, m[1].adjust.amount, m[1].adjust.moire),
            (&antes[1].components, &antes[1].name, 70.0, 12.0)
        );
        // Y otra vez encima, lo mismo.
        let (otra, _) = orden(&puestos, Some(a), "mask.applyEffect", json!({"id": b, "values": v}));
        assert_eq!(otra.to_json(), puestos.to_json(), "{vez}: dos veces no es una");
    }
}

/// En otra foto y en otra forma, la misma vista que a mano, bit a bit.
#[test]
fn t071_la_misma_vista_en_otra_foto() {
    let p = std::env::temp_dir().join(format!("cedar-ajustes-mascara-{}.tif", std::process::id()));
    std::fs::write(&p, prueba::tiff()).unwrap();
    let s = Session::open(&p).unwrap();
    std::fs::remove_file(&p).ok();
    let v = json!({"exposure": -1.2, "saturation": 25.0, "clarity": 30.0, "color_hue": 210.0, "color_sat": 20.0});
    let (d, m) =
        orden(&Develop::neutral(), None, "mask.add", json!({"kind": "linear", "start": [0.2, 0.5], "end": [0.7, 0.5]}));
    let (puestos, _) = orden(&d, m, "mask.applyEffect", json!({"values": v}));
    let mut mano = d.clone();
    for (k, x) in v.as_object().unwrap() {
        (mano, _) = orden(&mano, m, "mask.adjust", json!({"values": {k: x}}));
    }
    let (sin, con, a_mano) = (vista(&s, &d), vista(&s, &puestos), vista(&s, &mano));
    assert_ne!(sin, con, "los ajustes no se ven");
    assert!(con == a_mano, "no es la vista de ponerlos a mano");
}

#[test]
fn t071_lo_que_se_guarda() {
    let g = |v: Value| mascaras::ajustes(&v);
    assert_eq!(
        Value::Object(
            g(json!({"exposure": -1.5, "contrast": 0.0, "hue": 400.0, "color_sat": -3.0, "temp": 12})).unwrap()
        ),
        json!({"exposure": -1.5, "hue": 100.0, "temp": 12.0}),
        "fuera los ceros, y cada uno en su recorrido"
    );
    assert!(g(json!({})).unwrap().is_empty());
    for (malo, dice) in [
        (json!({"exposicion": 1.0}), "exposicion"),
        (json!({"amount": 50.0}), "amount"),
        (json!({"exposure": "1"}), "exposure"),
        (json!({"exposure": null}), "exposure"),
        (json!([1.0]), "objeto"),
        (json!(3), "objeto"),
    ] {
        let e = g(malo.clone()).unwrap_err().to_string();
        assert!(e.contains(dice), "{malo}: {e}");
    }
    let (d, a, _) = con_dos();
    let mal = |p: Value| mascaras::aplicar(&d, W, H, Some(a), "mask.applyEffect", &p).is_err();
    assert!(mal(json!({"id": a})) && mal(json!({"id": 99, "values": {}})) && mal(json!({"values": {"nada": 1.0}})));
}

/// (E5) Subir y bajar: cambia el orden y nada más, y por los extremos no se sale.
#[test]
fn t071_subir_y_bajar() {
    let (d, a, b) = con_dos();
    let (d, c) = orden(&d, Some(a), "mask.add", json!({"kind": "linear"}));
    let c = c.unwrap();
    let ids = |d: &Develop| d.develop.masks.iter().map(|m| m.id).collect::<Vec<_>>();
    let mueve = |d: &Develop, id: u32, delta: i64| orden(d, Some(a), "mask.move", json!({"id": id, "delta": delta}));
    assert_eq!(ids(&d), [a, b, c]);
    let (e, elegida) = mueve(&d, c, -1);
    assert_eq!((ids(&e), elegida), (vec![a, c, b], Some(a)));
    assert_eq!(ids(&mueve(&e, a, 1).0), [c, a, b]);
    assert_eq!(mueve(&e, c, 1).0.to_json(), d.to_json(), "ida y vuelta");
    assert_eq!(mueve(&d, a, -1).0.to_json(), d.to_json());
    assert_eq!(mueve(&d, c, 1).0.to_json(), d.to_json());
}

/// Qué ajustes hacen que el orden de dos máscaras que se cruzan cambie la foto.
#[test]
fn t071_donde_importa_el_orden() {
    let p = std::env::temp_dir().join(format!("cedar-orden-mascaras-{}.tif", std::process::id()));
    std::fs::write(&p, prueba::tiff()).unwrap();
    let s = Session::open(&p).unwrap();
    std::fs::remove_file(&p).ok();
    let pos = |a: &str, b: &str| json!({"kind": "linear", "start": [0.5, a.parse::<f64>().unwrap()], "end": [0.5, b.parse::<f64>().unwrap()]});
    let mut cambian = Vec::new();
    for c in mascaras::CONTROLES {
        let de = |f: f64| {
            let mut v = Map::new();
            v.insert(c.id.into(), json!(c.min + f * (c.max - c.min)));
            if c.id == "color_hue" {
                v.insert("color_sat".into(), json!(80.0));
            }
            v
        };
        let (d, a) = orden(&Develop::neutral(), None, "mask.add", pos("0.2", "0.9"));
        let (d, a) = orden(&d, a, "mask.applyEffect", json!({"values": de(0.9)}));
        let (d, _) = orden(&d, a, "mask.add", pos("0.9", "0.1"));
        let (d, _) = orden(&d, None, "mask.applyEffect", json!({"id": d.develop.masks[1].id, "values": de(0.6)}));
        let (e, _) = orden(&d, None, "mask.move", json!({"id": a.unwrap(), "delta": 1}));
        let (x, y) = (vista(&s, &d), vista(&s, &e));
        let peor = x.iter().zip(&y).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        println!("{}: {peor}", c.id);
        if peor > 1 {
            cambian.push(c.id);
        }
    }
    assert_eq!(cambian, ["color_hue", "color_sat"], "sólo el tinte: el de la última tapa el de las demás");
}
