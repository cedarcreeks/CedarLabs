//! T069, M5: los rangos de luminancia y de color. Criterio escrito antes (`docs/PENDIENTES.md`). El juez es la máscara que el
//! revelado enseña (`Overlay::Mask` en blanco y negro), y la fórmula de la luminancia, hecha aquí a mano.

#[path = "comun/encuadres.rs"]
mod encuadres;
#[path = "comun/prueba.rs"]
#[allow(dead_code)]
mod prueba;

use cedar_develop::{Develop, Session, mascaras, rangos};
use encuadres::{CASOS, encuadre};
use lightcraft_develop::MaskShape;
use lightcraft_pipeline::{MaskView, Overlay, RenderRequest, SourceInfo};
use prueba::{ALTO, ANCHO, tiff_rgb};
use serde_json::{Value, json};

const TAM: (u32, u32) = (ANCHO as u32, ALTO as u32);
/// Los colores de la carta, en sRGB lineal: ocho a lo ancho en la mitad de arriba. Debajo, ocho grises de paso y medio.
const COLORES: [[f64; 3]; 8] = [
    [0.40, 0.05, 0.05],
    [0.05, 0.30, 0.06],
    [0.04, 0.08, 0.45],
    [0.45, 0.35, 0.04],
    [0.05, 0.30, 0.35],
    [0.35, 0.06, 0.30],
    [0.50, 0.25, 0.12],
    [0.20, 0.20, 0.20],
];
fn gris(k: usize) -> f64 {
    0.9 * 2f64.powf(-1.2 * k as f64)
}

fn carta() -> Session {
    let t = tiff_rgb(|i| {
        let (x, y) = (i % ANCHO, i / ANCHO);
        let k = x * 8 / ANCHO;
        if y < ALTO / 2 { COLORES[k] } else { [gris(k); 3] }
    });
    Session::from_bytes(&t).unwrap()
}

/// La cobertura de la máscara `id` en la vista, como la enseña el revelado: de 0 a 255, y su tamaño.
fn cobertura(s: &Session, d: &Develop, id: u32) -> (usize, usize, Vec<u8>) {
    let encima = Overlay::Mask { id: id as u16, view: MaskView::WhiteOnBlack, color: [255; 3], opacity: 100 };
    let req = RenderRequest { overlay: encima, ..RenderRequest::fit(768, 768) };
    let r = lightcraft_pipeline::render(&s.working_for(d), &SourceInfo::default(), &d.effective(), &req).image;
    (r.width, r.height, r.data.iter().map(|p| p[0]).collect())
}

fn en(c: &(usize, usize, Vec<u8>), p: [f64; 2]) -> f64 {
    let (x, y) = ((p[0] * c.0 as f64) as usize, (p[1] * c.1 as f64) as usize);
    f64::from(c.2[y.min(c.1 - 1) * c.0 + x.min(c.0 - 1)]) / 255.0
}

fn suave(a: f64, b: f64, v: f64) -> f64 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// La parte de luminancia de la primera máscara.
fn luminancia(d: &Develop) -> (f64, f64, f64, f64) {
    match d.develop.masks[0].components[0].shape {
        MaskShape::LuminanceRange { lo, hi, lo_feather, hi_feather } => (lo, hi, lo_feather, hi_feather),
        ref s => panic!("{s:?}"),
    }
}
fn muestras(d: &Develop) -> Vec<[f64; 3]> {
    match &d.develop.masks[0].components[0].shape {
        MaskShape::ColorRange { samples, .. } => samples.clone(),
        s => panic!("{s:?}"),
    }
}

/// R1: la cobertura es la de la fórmula, con los tonos calculados a mano, también con la exposición movida.
#[test]
fn m5_la_cobertura_es_la_de_la_formula() {
    let s = carta();
    for ev in [0.0, 1.0, -1.5] {
        let mut d = Develop::neutral();
        d.develop.light.exposure = ev;
        let (d, id) =
            mascaras::aplicar(&d, TAM.0, TAM.1, None, "mask.add", &json!({"kind": "luminanceRange"})).unwrap();
        let id = id.unwrap();
        for (desde, hasta, suavidad) in
            [(60.0, 100.0, 20.0), (35.0, 55.0, 40.0), (0.0, 42.0, 10.0), (48.0, 52.0, 100.0)]
        {
            let mut d = d.clone();
            for (c, v) in [("desde", 0.0), ("hasta", hasta), ("desde", desde), ("suavidad", suavidad)] {
                d = rangos::ajustar(&d, id, 0, c, v).unwrap();
            }
            let c = cobertura(&s, &d, id);
            let mut medios = 0;
            for k in 0..8 {
                let y = (((gris(k) / 0.18).log2() + ev + 8.0) / 12.0).clamp(0.0, 1.0);
                let f = suavidad / 200.0;
                let debe =
                    suave(desde / 100.0 - f, desde / 100.0, y) * (1.0 - suave(hasta / 100.0, hasta / 100.0 + f, y));
                let da = en(&c, [(k as f64 + 0.5) / 8.0, 0.75]);
                assert!((da - debe).abs() <= 2.0 / 255.0, "gris {k}, {ev} EV, {desde}–{hasta}: {da}, no {debe}");
                medios += usize::from((0.05..0.95).contains(&debe));
            }
            assert!(medios > 0 || suavidad < 30.0, "el caso no mira la rampa");
        }
    }
}

/// R2: lo que se pincha queda dentro, y lo que no se parece, fuera; en los siete encuadres y con la exposición movida.
#[test]
fn m5_lo_pinchado_queda_dentro() {
    let s = carta();
    let mut mirados = 0;
    for n in 0..CASOS {
        for ev in [0.0, 1.3] {
            let (nombre, mut d) = encuadre(n);
            d.develop.light.exposure = ev;
            // qué trozo de la carta hay en cada punto de la vista, y sólo lejos de los bordes de los trozos
            let trozo = |p: [f64; 2]| {
                let f =
                    lightcraft_pipeline::frame_for(&s.working_for(&d), &SourceInfo::default(), &d.effective(), true);
                let e = 0.02;
                let sitio = |p: [f64; 2]| {
                    let q = f.for_mask(true).out_to_mask(1, 1).apply(lightcraft_geom::Point::new(p[0], p[1]));
                    let q = a_la_foto(&d, [q.x, q.y]);
                    ((0.0..1.0).contains(&q[0]) && (0.0..1.0).contains(&q[1]))
                        .then(|| ((q[0] * 8.0) as usize, usize::from(q[1] >= 0.5)))
                };
                let t = sitio(p)?;
                [[-e, -e], [e, -e], [-e, e], [e, e]]
                    .iter()
                    .all(|o| sitio([p[0] + o[0], p[1] + o[1]]) == Some(t))
                    .then_some(t)
            };
            let puntos: Vec<([f64; 2], (usize, usize))> = (0..400)
                .map(|i| [(i % 20) as f64 / 20.0 + 0.025, (i / 20) as f64 / 20.0 + 0.025])
                .filter_map(|p| Some((p, trozo(p)?)))
                .collect();
            assert!(puntos.len() > 40, "{nombre}: sólo {} puntos limpios", puntos.len());
            for (i, (p, t)) in puntos.iter().enumerate().filter(|(i, _)| i % 9 == 0) {
                for clase in ["colorRange", "luminanceRange"] {
                    let (d2, id) = s.pick_range(&d, None, p[0], p[1], &json!({"clase": clase, "name": "R"})).unwrap();
                    let id = id.unwrap();
                    let c = cobertura(&s, &d2, id);
                    assert!(en(&c, *p) >= 0.99, "{nombre}, {clase}, punto {i} {p:?}: {}", en(&c, *p));
                    for (q, u) in &puntos {
                        let v = en(&c, *q);
                        if u == t {
                            assert!(v >= 0.99, "{nombre}, {clase}: el mismo trozo en {q:?} da {v}");
                        } else if if clase == "colorRange" {
                            t.1 + u.1 < 2 && !grises(*t, *u)
                        } else {
                            t.1 + u.1 == 2 && t.0.abs_diff(u.0) >= 2
                        } {
                            assert!(v <= 0.01, "{nombre}, {clase}: {u:?} con {t:?} pinchado da {v}");
                        }
                    }
                    mirados += 1;
                }
            }
        }
    }
    assert!(mirados > 100, "{mirados}");
}

/// El último color de la carta es un gris: se parece a los de abajo.
fn grises(t: (usize, usize), u: (usize, usize)) -> bool {
    [t, u].iter().all(|t| t.1 == 1 || t.0 == 7)
}

/// De la foto girada y volteada (coordenadas de una máscara) a la carta.
fn a_la_foto(d: &Develop, q: [f64; 2]) -> [f64; 2] {
    let (volteo, giros) = d.develop.orientation.to_parts();
    let mut q = if volteo { [1.0 - q[0], q[1]] } else { q };
    for _ in 0..giros {
        q = [q[1], 1.0 - q[0]];
    }
    q
}

/// R3: ⇧ añade colores hasta cinco, y ensancha la luminancia; sin ⇧, se empieza de nuevo.
#[test]
fn m5_mayusculas_suma() {
    let s = carta();
    let sitio = |k: usize| [(k as f64 + 0.5) / 8.0, 0.25];
    let otra = json!({"parte": 0, "suma": true});
    let pincha = |d: &Develop, a, p: [f64; 2], q: &Value| s.pick_range(d, a, p[0], p[1], q);
    let (mut d, id) =
        pincha(&Develop::neutral(), None, sitio(0), &json!({"clase": "colorRange", "name": "Color 1"})).unwrap();
    assert_eq!((d.develop.masks[0].name.as_str(), id, muestras(&d).len()), ("Color 1", Some(1), 1));
    for k in 1..5 {
        d = pincha(&d, id, sitio(k), &otra).unwrap().0;
        let c = cobertura(&s, &d, 1);
        for j in 0..8 {
            let v = en(&c, sitio(j));
            assert!(if j <= k { v >= 0.99 } else { v <= 0.01 }, "con {} colores, el {j} da {v}", k + 1);
        }
    }
    let e = pincha(&d, id, sitio(5), &otra).unwrap_err().to_string();
    assert!(e.contains("5 colores"), "{e}");
    let (d, _) = pincha(&d, id, sitio(6), &json!({"parte": 0})).unwrap();
    assert_eq!((muestras(&d).len(), d.develop.masks.len()), (1, 1), "sin ⇧, sólo el último");
    assert!(en(&cobertura(&s, &d, 1), sitio(0)) <= 0.01);

    let g = |k: usize| [(k as f64 + 0.5) / 8.0, 0.75];
    let (d, id) = pincha(&Develop::neutral(), None, g(3), &json!({"clase": "luminanceRange"})).unwrap();
    let (lo, hi, lf, hf) = luminancia(&d);
    let y = ((gris(3) / 0.18).log2() + 8.0) / 12.0;
    assert!(
        (lo - (y - 0.05)).abs() < 1e-3 && (hi - (y + 0.05)).abs() < 1e-3 && (lf, hf) == (0.1, 0.1),
        "{lo}–{hi}, y {y}"
    );
    let (d, _) = pincha(&d, id, g(1), &otra).unwrap();
    let y1 = ((gris(1) / 0.18).log2() + 8.0) / 12.0;
    let (lo2, hi2, ..) = luminancia(&d);
    assert!(lo2 == lo && (hi2 - y1).abs() < 1e-3, "{lo2}–{hi2}, hasta {y1}");
    let (d, _) = pincha(&d, id, g(6), &otra).unwrap();
    let (lo3, hi3, ..) = luminancia(&d);
    let y6 = ((gris(6) / 0.18).log2() + 8.0) / 12.0;
    assert!(hi3 == hi2 && (lo3 - y6).abs() < 1e-3, "{lo3}–{hi3}, desde {y6}");
    // en uno nuevo no hay nada a lo que sumar: ⇧ no lo junta con el de partida
    let (nuevo, _) =
        pincha(&Develop::neutral(), None, g(3), &json!({"clase": "luminanceRange", "suma": true})).unwrap();
    assert_eq!(luminancia(&nuevo), (lo, hi, lf, hf));
    // lo que ya está dentro no lo mueve
    let (d, _) = pincha(&d, id, g(4), &otra).unwrap();
    assert_eq!((luminancia(&d).0, luminancia(&d).1), (lo3, hi3));
}

/// R4 y R5: los deslizadores, sus topes, y un rango como parte de otra máscara.
#[test]
fn m5_deslizadores_y_partes() {
    let s = carta();
    let nueva = |k: &str| {
        mascaras::aplicar(&Develop::neutral(), TAM.0, TAM.1, None, "mask.add", &json!({"kind": k})).unwrap().0
    };
    let d = nueva("luminanceRange");
    let pon = |d: &Develop, c: &str, v: f64| rangos::ajustar(d, 1, 0, c, v).unwrap();
    assert_eq!(luminancia(&pon(&d, "desde", 30.0)), (0.3, 1.0, 0.1, 0.1));
    assert_eq!(luminancia(&pon(&d, "hasta", 70.0)), (0.6, 0.7, 0.1, 0.1));
    assert_eq!(luminancia(&pon(&d, "hasta", 20.0)), (0.6, 0.61, 0.1, 0.1), "«hasta» se para en «desde»");
    let e = pon(&d, "hasta", 80.0);
    assert_eq!(luminancia(&pon(&e, "desde", 95.0)), (0.79, 0.8, 0.1, 0.1), "«desde» se para en «hasta»");
    assert_eq!(luminancia(&pon(&d, "suavidad", 50.0)), (0.6, 1.0, 0.25, 0.25));
    assert_eq!(luminancia(&pon(&d, "suavidad", 400.0)), (0.6, 1.0, 0.5, 0.5));
    let v = |d: &Develop| -> Value {
        serde_json::from_str::<Value>(&mascaras::lista_json(d)).unwrap()[0]["partes"][0]["rango"].clone()
    };
    assert_eq!(v(&d), json!({"desde": 60.0, "hasta": 100.0, "suavidad": 20.0}));
    let c = nueva("colorRange");
    assert_eq!(v(&c), json!({"amplitud": 50.0, "muestras": 0}));
    assert_eq!(v(&rangos::ajustar(&c, 1, 0, "amplitud", 80.0).unwrap()), json!({"amplitud": 80.0, "muestras": 0}));
    assert_eq!(v(&nueva("linear")), Value::Null);
    for (d, id, k, campo, x) in [
        (&d, 1, 0, "amplitud", 1.0),
        (&c, 1, 0, "desde", 1.0),
        (&d, 2, 0, "desde", 1.0),
        (&d, 1, 1, "desde", 1.0),
        (&d, 1, 0, "desde", f64::NAN),
        (&nueva("linear"), 1, 0, "desde", 1.0),
    ] {
        assert!(rangos::ajustar(d, id, k, campo, x).is_err(), "{id}, {k}, {campo}, {x}");
    }

    // un degradado que sólo llega a los grises claros: el rango, cruzado, y lo de fuera de cada uno, fuera
    let (d, id) = mascaras::aplicar(
        &Develop::neutral(),
        TAM.0,
        TAM.1,
        None,
        "mask.add",
        &json!({"kind": "linear", "start": [0.5, 0.0], "end": [0.55, 0.0]}),
    )
    .unwrap();
    let g = |k: usize| [(k as f64 + 0.5) / 8.0, 0.75];
    for (op, dentro) in
        [("intersect", [false, true, false]), ("subtract", [true, false, false]), ("add", [true, true, false])]
    {
        let (e, sigue) = s.pick_range(&d, id, g(2)[0], g(2)[1], &json!({"clase": "luminanceRange", "op": op})).unwrap();
        assert_eq!((sigue, e.develop.masks.len(), e.develop.masks[0].components.len()), (id, 1, 2));
        let c = cobertura(&s, &e, 1);
        for (k, si) in [0, 2, 6].into_iter().zip(dentro) {
            let v = en(&c, g(k));
            assert!(if si { v >= 0.99 } else { v <= 0.01 }, "{op}, gris {k}: {v}");
        }
        // y el cuentagotas, en esa parte y no en la primera
        let (f, _) = s.pick_range(&e, id, g(0)[0], g(0)[1], &json!({"parte": 1})).unwrap();
        assert_eq!(f.develop.masks[0].components[0], e.develop.masks[0].components[0]);
        assert_ne!(f.develop.masks[0].components[1], e.develop.masks[0].components[1]);
    }
    for (a, x, q) in [
        (id, 1.2, json!({"clase": "colorRange"})),
        (id, f64::NAN, json!({"clase": "colorRange"})),
        (id, 0.5, json!({"clase": "linear"})),
        (id, 0.5, json!({})),
        (id, 0.5, json!({"parte": 0})),
        (id, 0.5, json!({"parte": 3})),
        (None, 0.5, json!({"parte": 0})),
        (None, 0.5, json!({"clase": "colorRange", "op": "add"})),
    ] {
        assert!(s.pick_range(&d, a, x, 0.5, &q).is_err(), "{a:?}, {x}, {q}");
    }
    // los bordes de la vista son de la foto
    for p in [[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
        s.pick_range(&d, id, p[0], p[1], &json!({"clase": "colorRange"})).unwrap();
    }
}
