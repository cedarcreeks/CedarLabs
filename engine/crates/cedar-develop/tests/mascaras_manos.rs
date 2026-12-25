//! T069, M3: las manos sobre los degradados. Criterio escrito antes (`docs/PENDIENTES.md`): el gesto da la forma que se dibujó (a
//! un píxel de la vista como mucho) también con la foto girada, recortada y con perspectiva; y lo que se ve en rojo es la
//! cobertura que usa el revelado. El juez es esa cobertura (`shape_alpha` de Lightcraft), no la geometría que se prueba.

#[path = "comun/encuadres.rs"]
mod encuadres;
#[path = "comun/prueba.rs"]
#[allow(dead_code)]
mod prueba;

use std::sync::atomic::AtomicBool;

use cedar_develop::manos::{self, Agarre, Arrastre};
use cedar_develop::{Develop, Document, Session, mascaras};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use encuadres::{CASOS, encuadre};
use lightcraft_develop::MaskShape;
use lightcraft_pipeline::geometry::Frame;
use lightcraft_raster::{Plane, Rgb32f};
use proptest::prelude::*;
use serde_json::{Value, json};

const FOTO: (u32, u32) = (6000, 4000);

/// El tamaño de la vista de un encuadre, con 1000 píxeles de lado mayor.
fn vista(d: &Develop) -> (usize, usize) {
    let (w, h) = lightcraft_pipeline::native_output_size(FOTO.0 as usize, FOTO.1 as usize, &d.effective());
    let e = 1000.0 / w.max(h);
    ((w * e).round() as usize, (h * e).round() as usize)
}

/// La cobertura de la primera parte de la primera máscara en la vista, como la calcula el revelado.
fn cobertura(d: &Develop, (w, h): (usize, usize)) -> Plane {
    let m = &d.develop.masks[0];
    let f = Frame::new(FOTO.0 as usize, FOTO.1 as usize, &d.effective(), true);
    let nada = Rgb32f::new(1, 1);
    lightcraft_pipeline::masks::shape_alpha(
        &m.components[0].shape,
        &f.for_mask(m.on_photo),
        w,
        h,
        &nada,
        &Plane::new(1, 1),
        0.0,
        None,
    )
}

/// Dónde va una cobertura en su rampa, de 0 (todo el efecto) a 1 (nada): la inversa de `1 − smoothstep(t)`.
fn rampa(alfa: f64) -> f64 {
    0.5 - ((1.0 - 2.0 * (1.0 - alfa)).clamp(-1.0, 1.0).asin() / 3.0).sin()
}

/// La rampa en un punto de la vista (0–1), entre los cuatro píxeles de alrededor; `None` fuera.
fn lee(a: &Plane, p: [f64; 2]) -> Option<f64> {
    let (x, y) = (p[0] * a.width as f64 - 0.5, p[1] * a.height as f64 - 0.5);
    if x < 0.0 || y < 0.0 || x + 1.0 >= a.width as f64 || y + 1.0 >= a.height as f64 {
        return None;
    }
    let (i, j) = (x as usize, y as usize);
    let (u, v) = (x - i as f64, y - j as f64);
    let t = |i: usize, j: usize| rampa(f64::from(a.data[j * a.width + i]));
    Some((t(i, j) * (1.0 - u) + t(i + 1, j) * u) * (1.0 - v) + (t(i, j + 1) * (1.0 - u) + t(i + 1, j + 1) * u) * v)
}

/// La rampa en `en`, sacada de tres puntos de camino hacia `hacia`: en los extremos es plana y no se puede leer allí mismo.
fn extrapola(a: &Plane, en: [f64; 2], hacia: [f64; 2]) -> Option<f64> {
    let l = |f: f64| lee(a, [en[0] + (hacia[0] - en[0]) * f, en[1] + (hacia[1] - en[1]) * f]);
    Some(3.0 * l(0.08)? - 3.0 * l(0.16)? + l(0.24)?)
}

fn px(a: [f64; 2], b: [f64; 2], (w, h): (usize, usize)) -> f64 {
    ((a[0] - b[0]) * w as f64).hypot((a[1] - b[1]) * h as f64)
}

fn partes(d: &Develop) -> Value {
    manos::vista(FOTO.0, FOTO.1, &d.effective())[0]["partes"][0].clone()
}
fn asa(d: &Develop, k: u64) -> [f64; 2] {
    let p = partes(d);
    let a = p["asas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["asa"] == k)
        .unwrap_or_else(|| panic!("sin el asa {k}"))
        .clone();
    serde_json::from_value(a["en"].clone()).unwrap_or_else(|_| panic!("el asa {k} no tiene sitio"))
}
fn arrastre(desde: [f64; 2], hasta: [f64; 2]) -> Arrastre {
    Arrastre { desde, hasta, alt: false, mayusculas: false, fino: false }
}
fn dibuja(d: &Develop, clase: &str, p: Value, a: Arrastre) -> Develop {
    manos::dibujar(d, FOTO.0, FOTO.1, None, clase, &p, a).unwrap().0
}

/// Lo dibujado está donde lo pone el revelado: el principio y el final de un lineal, y el contorno entero de una elipse.
#[test]
fn m3_las_asas_y_las_lineas_caen_donde_el_revelado_pone_la_mascara() {
    let (mut peor, mut mirados) = (0.0f64, 0);
    let mut mal = Vec::new();
    for k in 0..CASOS {
        let (nombre, d) = encuadre(k);
        let tam = vista(&d);
        for (desde, hasta) in [([0.3, 0.3], [0.62, 0.7]), ([0.5, 0.75], [0.45, 0.3]), ([0.2, 0.5], [0.8, 0.52])] {
            // Un lineal: 0 en el principio y 1 en el final; y a lo largo de cada línea.
            let l = dibuja(&d, "linear", json!({}), arrastre(desde, hasta));
            let (c, largo) = (cobertura(&l, tam), px(desde, hasta, tam));
            let mut mira = |que: String, error: f64| {
                mirados += 1;
                peor = peor.max(error);
                if error > 1.0 {
                    mal.push(format!("{nombre}, {que}: {error:.2} px"));
                }
            };
            for (punto, hacia, valor) in [(asa(&l, 1), asa(&l, 2), 0.0), (asa(&l, 2), asa(&l, 1), 1.0)] {
                let t = extrapola(&c, punto, hacia).expect("dentro de la vista");
                mira(format!("lineal {desde:?}, extremo {valor}"), (t - valor).abs() * largo);
            }
            for linea in partes(&l)["lineas"].as_array().unwrap() {
                let fin = linea["final"] == true;
                let (de, a) = (asa(&l, if fin { 2 } else { 1 }), asa(&l, if fin { 1 } else { 2 }));
                for p in linea["puntos"].as_array().unwrap() {
                    let p: [f64; 2] = serde_json::from_value(p.clone()).unwrap();
                    if let Some(t) = extrapola(&c, p, [p[0] + a[0] - de[0], p[1] + a[1] - de[1]]) {
                        mira(
                            format!("línea {fin} de {desde:?}, en {p:?}"),
                            (t - f64::from(u8::from(fin))).abs() * largo,
                        );
                    }
                }
            }
            // Una elipse con todo el difuminado: su rampa llega a 1 justo en el contorno. Girada 25°, y alargada.
            let e = dibuja(&d, "radial", json!({"feather": 100.0, "angle": 25.0}), arrastre([0.5, 0.5], hasta));
            let (c, centro) = (cobertura(&e, tam), asa(&e, 0));
            let p = partes(&e);
            let contorno = p["lineas"].as_array().unwrap().iter().flat_map(|l| l["puntos"].as_array().unwrap());
            for q in contorno.chain(
                p["asas"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|a| (1..=4).contains(&a["asa"].as_u64().unwrap()))
                    .map(|a| &a["en"]),
            ) {
                let q: [f64; 2] = serde_json::from_value(q.clone()).unwrap();
                if let Some(t) = extrapola(&c, q, centro) {
                    mira(format!("elipse hasta {hasta:?}, en {q:?}"), (t - 1.0).abs() * px(q, centro, tam));
                }
            }
        }
    }
    println!("{mirados} puntos, el peor a {peor:.3} px");
    assert!(mirados > 3000, "sólo {mirados} puntos");
    assert!(mal.is_empty(), "{} de {mirados}:\n{}", mal.len(), mal[..mal.len().min(20)].join("\n"));
}

fn punto() -> impl Strategy<Value = [f64; 2]> {
    [0.05..0.95f64, 0.05..0.95f64]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    /// Dibujar: el lineal va de donde se pulsa al puntero; el radial, centrado donde se pulsa y con el puntero en la esquina.
    #[test]
    fn m3_dibujar_pone_la_forma_donde_va_el_puntero(k in 0..CASOS, a in punto(), b in punto()) {
        let d = encuadre(k).1;
        let tam = vista(&d);
        prop_assume!(px(a, b, tam) > 20.0);
        let l = dibuja(&d, "linear", json!({}), arrastre(a, b));
        prop_assert!(px(asa(&l, 1), a, tam) < 0.01 && px(asa(&l, 2), b, tam) < 0.01);
        // ⌥: el principio pasa al otro lado y donde se pulsó queda en medio
        let l = dibuja(&d, "linear", json!({}), Arrastre { alt: true, ..arrastre(a, b) });
        prop_assert!(px(asa(&l, 0), a, tam) < 0.01 && px(asa(&l, 2), b, tam) < 0.01);
        // ⇧: horizontal o vertical en la foto
        let l = dibuja(&d, "linear", json!({}), Arrastre { mayusculas: true, ..arrastre(a, b) });
        let MaskShape::Linear { start, end } = l.develop.masks[0].components[0].shape else { panic!() };
        prop_assert!((start.x == end.x) != (start.y == end.y));

        let radio = |d: &Develop| {
            let MaskShape::Radial { rx, ry, .. } = d.develop.masks[0].components[0].shape else { panic!() };
            (rx, ry)
        };
        let e = dibuja(&d, "radial", json!({}), arrastre(a, b));
        prop_assert!(px(asa(&e, 0), a, tam) < 0.01);
        let (c, lado, alto) = (asa(&e, 0), [asa(&e, 1), asa(&e, 3)], [asa(&e, 2), asa(&e, 4)]);
        // la esquina de la caja es la suma de los dos semiejes; con perspectiva los ejes no se suman: se mira la forma
        let (rx, ry) = radio(&e);
        if k < 4 && rx > 0.011 && ry > 0.011 {
            let cerca = lado.iter().flat_map(|l| alto.iter().map(move |h| [l[0] + h[0] - c[0], l[1] + h[1] - c[1]]))
                .map(|q| px(q, b, tam)).fold(f64::INFINITY, f64::min);
            prop_assert!(cerca < 0.05, "la esquina más cercana, a {} px del puntero", cerca);
        }
        let (rx, ry) = radio(&dibuja(&d, "radial", json!({}), Arrastre { mayusculas: true, ..arrastre(a, b) }));
        prop_assert!((rx - ry).abs() < 1e-12);
        let (tx, ty) = radio(&dibuja(&d, "radial", json!({}), Arrastre { alt: true, ..arrastre(a, b) }));
        let (rx, ry) = radio(&e);
        prop_assert!((tx - (rx / 2.0).max(0.01)).abs() < 1e-9 && (ty - (ry / 2.0).max(0.01)).abs() < 1e-9);
    }

    /// Arrastrar: el asa acaba bajo el puntero, y lo que no se toca se queda.
    #[test]
    fn m3_el_asa_acaba_bajo_el_puntero(k in 0..CASOS, a in punto(), b in punto(), q in punto(), f in 0.3..2.0f64, giro in -80.0..80.0f64) {
        let d = encuadre(k).1;
        let tam = vista(&d);
        prop_assume!(px(a, b, tam) > 40.0 && px(a, q, tam) > 40.0 && px(b, q, tam) > 5.0);
        let mueve = |d: &Develop, n: u8, de: [f64; 2], a: [f64; 2], alt: bool| {
            manos::arrastrar(d, FOTO.0, FOTO.1, Agarre { mascara: 1, parte: 0, asa: n }, Arrastre { alt, ..arrastre(de, a) }).unwrap()
        };
        let l = dibuja(&d, "linear", json!({}), arrastre(a, b));
        let r = mueve(&l, 1, a, q, false);
        prop_assert!(px(asa(&r, 1), q, tam) < 0.01 && px(asa(&r, 2), b, tam) < 0.01);
        let r = mueve(&l, 2, b, q, false);
        prop_assert!(px(asa(&r, 2), q, tam) < 0.01 && px(asa(&r, 1), a, tam) < 0.01);
        let r = mueve(&l, 0, asa(&l, 0), q, false);
        prop_assert!(px(asa(&r, 0), q, tam) < 0.01, "el centro, a {} px", px(asa(&r, 0), q, tam));

        let e = dibuja(&d, "radial", json!({"angle": giro}), arrastre(a, b));
        let r = mueve(&e, 0, a, q, false);
        prop_assert!(px(asa(&r, 0), q, tam) < 0.01);
        for n in 1..=4u8 {
            // el puntero, sobre la recta del centro al asa: con perspectiva sigue siendo una recta
            let h = asa(&e, u64::from(n));
            let p = [a[0] + (h[0] - a[0]) * f, a[1] + (h[1] - a[1]) * f];
            prop_assume!(px(p, a, tam) > 30.0);
            let r = mueve(&e, n, h, p, false);
            prop_assert!(px(asa(&r, u64::from(n)), p, tam) < 0.01, "asa {}, a {} px", n, px(asa(&r, u64::from(n)), p, tam));
            prop_assert!(px(asa(&r, 0), a, tam) < 0.01);
            // ⌥ guarda la proporción (o hace un círculo si casi lo era)
            let radios = |d: &Develop| {
                let MaskShape::Radial { rx, ry, .. } = d.develop.masks[0].components[0].shape else { panic!() };
                rx / ry
            };
            let (antes, luego) = (radios(&e), radios(&mueve(&e, n, h, p, true)));
            prop_assert!((luego / antes - 1.0).abs() < 1e-9 || (luego == 1.0 && (antes - 1.0).abs() < 0.0527), "{} y {}", antes, luego);
        }
        // girar: el asa 1 mira al puntero
        let r = mueve(&e, 5, asa(&e, 5), q, false);
        let (h, c) = (asa(&r, 1), asa(&r, 0));
        let (u, v) = ([(h[0] - c[0]) * tam.0 as f64, (h[1] - c[1]) * tam.1 as f64], [(q[0] - c[0]) * tam.0 as f64, (q[1] - c[1]) * tam.1 as f64]);
        let seno = (u[0] * v[1] - u[1] * v[0]) / (u[0].hypot(u[1]) * v[0].hypot(v[1]));
        prop_assert!(seno.abs() < 1e-3 && u[0] * v[0] + u[1] * v[1] > 0.0, "el asa no mira al puntero: {}", seno);
    }

    /// Las flechas (T069): el centro y los extremos van lo que pide el paso y hacia donde apunta; un lado, a lo largo de su eje y
    /// sin pegarse al círculo; y lo que no es pegarse, igual que con el ratón.
    #[test]
    fn un_paso_fino_mueve_lo_que_pide(k in 0..CASOS, a in punto(), b in punto(), rumbo in 0..4usize, diez in any::<bool>(), alt in any::<bool>(), casi in 0.955..1.045f64) {
        let d = encuadre(k).1;
        let tam = vista(&d);
        prop_assume!(px(a, b, tam) > 60.0);
        let n = if diez { 0.01 } else { 0.001 } * tam.0.max(tam.1) as f64;
        let (x, y) = [(n, 0.0), (-n, 0.0), (0.0, n), (0.0, -n)][rumbo];
        let da = |d: &Develop, asa: u8, de: [f64; 2], a: [f64; 2], fino: bool| {
            manos::arrastrar(d, FOTO.0, FOTO.1, Agarre { mascara: 1, parte: 0, asa }, Arrastre { alt, fino, ..arrastre(de, a) }).unwrap()
        };
        let a_pasos = |p: [f64; 2]| [p[0] + x / tam.0 as f64, p[1] + y / tam.1 as f64];
        let l = dibuja(&d, "linear", json!({}), arrastre(a, b));
        for asa_ in 0..=2u8 {
            let de = asa(&l, u64::from(asa_));
            let r = da(&l, asa_, de, a_pasos(de), true);
            // 0,01 px en 2.560: aquí la vista mide 1.000
            prop_assert!(px(asa(&r, u64::from(asa_)), a_pasos(de), tam) < 0.004, "asa {}", asa_);
            let raton = da(&l, asa_, de, a_pasos(de), false);
            prop_assert!((0..=2).all(|m| px(asa(&r, m), asa(&raton, m), tam) < 0.001), "asa {}: no es lo del ratón", asa_);
            prop_assert_eq!(&da(&l, asa_, de, de, true).develop, &l.develop);
        }
        // Casi un círculo, dentro del 5 % en que el ratón se pega.
        let mut e = dibuja(&d, "radial", json!({}), Arrastre { mayusculas: true, ..arrastre(a, b) });
        let radios = |d: &Develop| {
            let MaskShape::Radial { rx, ry, .. } = d.develop.masks[0].components[0].shape else { panic!() };
            (rx, ry)
        };
        if let MaskShape::Radial { ry, .. } = &mut e.develop.masks[0].components[0].shape { *ry *= casi; }
        let (rx, ry) = radios(&e);
        prop_assume!(rx.min(ry) > 0.02);
        for asa_ in 1..=4u8 {
            let de = asa(&e, u64::from(asa_));
            let (fx, fy) = radios(&da(&e, asa_, de, a_pasos(de), true));
            let (mx, my) = radios(&da(&e, asa_, de, a_pasos(de), false));
            let (suyo, raton, viejo) = if asa_ % 2 == 1 { ((fx, fy), (mx, my), (rx, ry)) } else { ((fy, fx), (my, mx), (ry, rx)) };
            prop_assert!((suyo.0 - raton.0).abs() < 1e-6, "el lado que se mueve: {:?} y {:?}", suyo, raton);
            let otro = if alt { viejo.1 * suyo.0 / viejo.0 } else { viejo.1 };
            prop_assert!((suyo.1 - otro).abs() < 1e-12, "el otro lado: {:?}, era {:?}", suyo, viejo);
            // a lo largo del eje, el asa va lo que pide el paso
            let c = asa(&e, 0);
            let u = [(de[0] - c[0]) * tam.0 as f64, (de[1] - c[1]) * tam.1 as f64];
            let largo = u[0].hypot(u[1]);
            let p = [de[0] + u[0] / largo * n / tam.0 as f64, de[1] + u[1] / largo * n / tam.1 as f64];
            let r = da(&e, asa_, de, p, true);
            prop_assert!(px(asa(&r, u64::from(asa_)), p, tam) < 0.004, "el lado {}", asa_);
            // y de través, en una foto sin encuadrar, no cambia nada: ni el último bit
            if k == 0 {
                let q = [de[0] - u[1] / largo * n / tam.0 as f64, de[1] + u[0] / largo * n / tam.1 as f64];
                prop_assert_eq!(&da(&e, asa_, de, q, true).develop, &e.develop, "el lado {}, de través", asa_);
            }
        }
    }

    /// Un clic coge lo que hay debajo: cada asa en su sitio, el interior de la elipse según el revelado, y nada fuera.
    #[test]
    fn m3_un_clic_coge_lo_que_hay_debajo(k in 0..CASOS, a in punto(), b in punto(), q in punto()) {
        let d = encuadre(k).1;
        let tam = vista(&d);
        prop_assume!(px(a, b, tam) > 120.0);
        let puntos = [tam.0 as f64, tam.1 as f64];
        let toca = |d: &Develop, activa: Option<u32>, p: [f64; 2]| manos::tocar(FOTO.0, FOTO.1, &d.effective(), activa, p, puntos, 10.0);
        let e = dibuja(&d, "radial", json!({"feather": 100.0}), arrastre(a, b));
        let asas: Vec<(u8, [f64; 2])> = (0..=5u8).map(|n| (n, asa(&e, u64::from(n)))).collect();
        for (n, p) in &asas {
            let solo = asas.iter().all(|(m, r)| m == n || px(*r, *p, tam) > 22.0);
            if solo && p.iter().all(|v| (0.0..=1.0).contains(v)) {
                prop_assert_eq!(toca(&e, Some(1), *p), Some(Agarre { mascara: 1, parte: 0, asa: *n }));
                // a 9 puntos aún se coge
                prop_assert_eq!(toca(&e, Some(1), [p[0] + 9.0 / puntos[0], p[1]]).map(|g| g.asa), Some(*n));
                // de una sin elegir, sólo su centro
                prop_assert_eq!(toca(&e, None, *p), (*n == 0).then_some(Agarre { mascara: 1, parte: 0, asa: 0 }));
            }
        }
        if asas.iter().all(|(_, p)| px(*p, q, tam) > 11.0) && let Some(t) = lee(&cobertura(&e, tam), q) && !(0.97..=1.0).contains(&t.min(0.9999)) {
            prop_assert_eq!(toca(&e, Some(1), q), (t < 0.97).then_some(Agarre { mascara: 1, parte: 0, asa: 0 }), "rampa {}", t);
        }
        // Un lineal elegido se coge desde cualquier sitio; sin elegir, no.
        let l = dibuja(&d, "linear", json!({}), arrastre(a, b));
        prop_assert!(toca(&l, Some(1), q).is_some());
        if [0, 1, 2].iter().all(|n| px(asa(&l, *n), q, tam) > 11.0) {
            prop_assert_eq!(toca(&l, Some(1), q).map(|g| g.asa), Some(0));
            prop_assert_eq!(toca(&l, None, q), None);
        }
    }
}

/// Lo mismo con números puestos a mano, en una foto de 3:2 sin encuadrar: la vista es la foto, y un lado largo es 1 de ancho y
/// 1,5 de alto.
#[test]
fn m3_los_valores_fijos_de_lightcraft() {
    let d = encuadre(0).1;
    let forma = |d: &Develop| d.develop.masks[0].components[0].shape.clone();
    let radial = |d: &Develop| {
        let MaskShape::Radial { center, rx, ry, .. } = forma(d) else { panic!() };
        [center.x, center.y, rx, ry]
    };
    let igual = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9);
    let mueve = |d: &Develop, asa: u8, de: [f64; 2], a: [f64; 2]| {
        manos::arrastrar(d, FOTO.0, FOTO.1, Agarre { mascara: 1, parte: 0, asa }, arrastre(de, a)).unwrap()
    };
    let toca = |d: &Develop, activa, p| manos::tocar(FOTO.0, FOTO.1, &d.effective(), activa, p, [1500.0, 1000.0], 10.0);
    let agarre = |mascara, asa| Some(Agarre { mascara, parte: 0, asa });

    // Con ⇧: el lado mayor manda en el círculo, y la dirección mayor en el lineal.
    let con = Arrastre { mayusculas: true, ..arrastre([0.5, 0.5], [0.6, 0.59]) };
    let e = dibuja(&d, "radial", json!({}), con);
    assert!(igual(&radial(&e), &[0.5, 0.5, 0.1, 0.1]), "{:?}", radial(&e));
    for (hasta, fin) in [([0.5, 0.3], [0.5, 0.2]), ([0.3, 0.8], [0.2, 0.8])] {
        let l = dibuja(&d, "linear", json!({}), Arrastre { mayusculas: true, ..arrastre([0.2, 0.2], hasta) });
        let MaskShape::Linear { start, end } = forma(&l) else { panic!() };
        assert!(igual(&[start.x, start.y, end.x, end.y], &[0.2, 0.2, fin[0], fin[1]]), "{start:?} {end:?}");
        // y se coge entero desde lejos
        assert_eq!(toca(&l, Some(1), [0.95, 0.95]), agarre(1, 0));
    }

    // El asa de girar sobresale 0,08 lados largos por la derecha.
    assert!(igual(&asa(&e, 5), &[0.68, 0.5]), "{:?}", asa(&e, 5));
    // Dentro de la elipse se coge; un poco fuera, no. A 45°, lejos de las asas.
    let a_45 = |r: f64| [0.5 + 0.1 * r * 0.5f64.sqrt(), 0.5 + 0.15 * r * 0.5f64.sqrt()];
    assert_eq!(toca(&e, Some(1), a_45(0.95)), agarre(1, 0));
    assert_eq!(toca(&e, Some(1), a_45(1.05)), None);

    // Un radio no baja de 0,01, y a menos de un 5 % del otro se hace un círculo.
    let o = dibuja(&d, "radial", json!({}), arrastre([0.5, 0.5], [0.6, 0.8]));
    assert!(igual(&radial(&o), &[0.5, 0.5, 0.1, 0.2]));
    for (x, rx, ry) in [(0.65, 0.15, 0.2), (0.688, 0.188, 0.2), (0.692, 0.192, 0.192), (0.5, 0.01, 0.2)] {
        let r = radial(&mueve(&o, 1, [0.6, 0.5], [x, 0.5]));
        assert!(igual(&r, &[0.5, 0.5, rx, ry]), "a {x}: {r:?}");
    }

    // Dos centros casi juntos: se coge el de la elegida, aunque el otro caiga justo debajo.
    let p = json!({"kind": "radial", "center": [0.504, 0.5], "rx": 0.1, "ry": 0.1});
    let dos = mascaras::aplicar(&e, FOTO.0, FOTO.1, Some(1), "mask.add", &p).unwrap().0;
    for (elegida, en) in [(1, [0.504, 0.5]), (2, [0.5, 0.5])] {
        assert_eq!(toca(&dos, Some(elegida), en), agarre(elegida, 0));
    }
}

/// Una máscara de antes (en el marco corregido) se coge donde se ve, y al soltarla está sobre la foto y bajo el puntero.
#[test]
fn m3_una_mascara_antigua_se_mueve_donde_se_ve() {
    for k in 0..CASOS {
        let (nombre, d) = encuadre(k);
        let tam = vista(&d);
        let mut l = dibuja(&d, "linear", json!({}), arrastre([0.3, 0.3], [0.6, 0.7]));
        l.develop.masks[0].on_photo = false;
        // Al pasar a la foto con una perspectiva, Lightcraft ajusta su final para que las bandas sigan donde estaban (no lo
        // mueve punto por punto: aquí, hasta 8 px): el final que toca es el que deja cualquier otra orden.
        let pasada = mascaras::aplicar(&l, FOTO.0, FOTO.1, Some(1), "mask.rename", &json!({"name": "otra"})).unwrap().0;
        let (antes, fin) = (asa(&l, 1), asa(&pasada, 2));
        let a = [0.4, 0.45];
        let r =
            manos::arrastrar(&l, FOTO.0, FOTO.1, Agarre { mascara: 1, parte: 0, asa: 1 }, arrastre(antes, a)).unwrap();
        assert!(r.develop.masks[0].on_photo, "{nombre}");
        assert!(px(asa(&r, 1), a, tam) < 0.01, "{nombre}: a {} px", px(asa(&r, 1), a, tam));
        assert!(px(asa(&r, 2), fin, tam) < 0.01, "{nombre}: el otro extremo se fue {} px", px(asa(&r, 2), fin, tam));
    }
}

/// Lo que no se puede coger, o no se dibuja con un arrastre, es un error y no otra cosa.
#[test]
fn m3_lo_que_no_se_puede_es_un_error() {
    let d = dibuja(&encuadre(0).1, "linear", json!({}), arrastre([0.3, 0.3], [0.6, 0.7]));
    for g in [
        Agarre { mascara: 9, parte: 0, asa: 0 },
        Agarre { mascara: 1, parte: 1, asa: 0 },
        Agarre { mascara: 1, parte: 0, asa: 5 },
    ] {
        assert!(manos::arrastrar(&d, FOTO.0, FOTO.1, g, arrastre([0.1, 0.1], [0.2, 0.2])).is_err(), "{g:?}");
    }
    assert!(manos::dibujar(&d, FOTO.0, FOTO.1, None, "brush", &json!({}), arrastre([0.1, 0.1], [0.2, 0.2])).is_err());
}

/// Lo que hay de un punto de la vista a una línea quebrada, en píxeles.
fn a_la_linea(p: [f64; 2], linea: &[[f64; 2]], (w, h): (usize, usize)) -> f64 {
    let e = |q: [f64; 2]| [q[0] * w as f64, q[1] * h as f64];
    let p = e(p);
    let tramo = |a: [f64; 2], b: [f64; 2]| {
        let (a, b) = (e(a), e(b));
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
        (a[0] + dx * t - p[0]).hypot(a[1] + dy * t - p[1])
    };
    linea.windows(2).map(|s| tramo(s[0], s[1])).fold(tramo(linea[0], linea[0]), f64::min)
}
fn pinta(d: &Develop, activa: Option<u32>, puntos: &[[f64; 2]], p: Value) -> (Develop, Option<u32>) {
    manos::pintar(d, FOTO.0, FOTO.1, activa, puntos, &p).unwrap()
}
fn trazos(d: &Develop, parte: usize) -> Vec<lightcraft_develop::BrushStroke> {
    let MaskShape::Brush { strokes } = &d.develop.masks[0].components[parte].shape else { panic!("no es un pincel") };
    strokes.clone()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 140, failure_persistence: None, ..ProptestConfig::default() })]

    /// Lo pintado cae dentro del círculo que enseña el cursor, con su borde: en cada píxel, la caída de un toque a esa distancia de
    /// la línea. Hay uno cada sexto de radio, así que entre dos la distancia al más cercano crece hasta un doceavo. Un píxel de
    /// margen por cada lado.
    #[test]
    fn m4_se_pinta_bajo_el_puntero(k in 0..CASOS, linea in prop::collection::vec(punto(), 1..5), tam_ in 0.01..0.12f64, borde in 0.0..100.0f64) {
        let d = encuadre(k).1;
        let tam = vista(&d);
        let (e, id) = pinta(&d, None, &linea, json!({"name": "Pincel 1", "size": tam_, "feather": borde, "flow": 100.0}));
        prop_assert_eq!((id, e.develop.masks[0].name.as_str()), (Some(1), "Pincel 1"));
        let r = manos::radio(FOTO.0, FOTO.1, &e.effective()) * tam.0 as f64 * tam_;
        let duro = r * (1.0 - borde / 100.0);
        let c = cobertura(&e, tam);
        for y in (0..tam.1).step_by(3) {
            for x in (0..tam.0).step_by(3) {
                let q = [(x as f64 + 0.5) / tam.0 as f64, (y as f64 + 0.5) / tam.1 as f64];
                let (l, a) = (a_la_linea(q, &linea, tam), c.data[y * tam.0 + x]);
                let toque = |l: f64| lightcraft_pipeline::masks::dab_alpha(l, r, duro);
                let (min, max) = (toque((l + 1.0).hypot(r / 12.0)), toque((l - 1.0).max(0.0)));
                prop_assert!(a >= min - 1e-3 && a <= max + 1e-3, "a {} px, con radio {} y duro {}: {} y no {}–{}", l, r, duro, a, min, max);
            }
        }
    }

    /// Un trazo que crece, como lo manda Lightcraft (`continue`), deja lo mismo que todos sus puntos de una vez; y borrar quita y
    /// no pone.
    #[test]
    fn m4_un_trazo_paso_a_paso_es_el_mismo(k in 0..CASOS, linea in prop::collection::vec(punto(), 2..6), otra in prop::collection::vec(punto(), 1..4)) {
        let d = encuadre(k).1;
        let tam = vista(&d);
        let p = json!({"size": 0.05, "feather": 40.0, "flow": 70.0, "density": 90.0});
        let (una, id) = pinta(&d, None, &otra, p.clone());
        let (de_una_vez, _) = pinta(&una, id, &linea, p.clone());
        let mut creciendo = una.clone();
        let hechos = trazos(&de_una_vez, 0)[1].points.clone();
        for n in 1..=hechos.len() {
            let mut q = p.clone();
            q["points"] = json!(hechos[..n].iter().map(|p| [p.x, p.y]).collect::<Vec<_>>());
            q["continue"] = json!(n > 1);
            creciendo = mascaras::aplicar(&creciendo, FOTO.0, FOTO.1, id, "mask.brushStroke", &q).unwrap().0;
        }
        prop_assert_eq!(&creciendo, &de_una_vez);
        let mut q = p.clone();
        q["erase"] = json!(true);
        let borrado = cobertura(&pinta(&de_una_vez, id, &otra, q).0, tam);
        let antes = cobertura(&de_una_vez, tam);
        prop_assert!(borrado.data.iter().zip(&antes.data).all(|(b, a)| b <= a));
        prop_assert!(borrado.data.iter().sum::<f32>() < antes.data.iter().sum::<f32>());
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 60, failure_persistence: None, ..ProptestConfig::default() })]

    /// Los toques que se guardan, a un sexto de radio, cubren casi lo mismo que uno en cada píxel por el que pasó el ratón (que es
    /// como se queda cuando lleva presión), con el pincel por defecto. Y no se mueven al seguir pintando.
    #[test]
    fn m4_los_toques_justos(k in 0..CASOS, x in 0.1..0.4f64, y in 0.3..0.7f64, largo in 0.2..0.5f64, alto in 0.0..0.25f64, vueltas in 1.0..12.0f64,
                             tam_ in 0.02..0.12f64) {
        let d = encuadre(k).1;
        let tam = vista(&d);
        let linea: Vec<[f64; 2]> = (0..200)
            .map(|i| f64::from(i) / 199.0)
            .map(|t| [x + largo * t, y + alto * (t * vueltas).sin()])
            .map(|q| [(q[0] * tam.0 as f64).round() / tam.0 as f64, (q[1] * tam.1 as f64).round() / tam.1 as f64])
            .collect();
        let p = json!({"size": tam_, "feather": 50.0, "flow": 60.0});
        let mut entera = p.clone();
        entera["pressure"] = json!([]);
        let (claro, _) = pinta(&d, None, &linea, p.clone());
        let (entero, _) = pinta(&d, None, &linea, entera);
        prop_assert_eq!(trazos(&entero, 0)[0].points.len(), 200);
        let hechos = trazos(&claro, 0)[0].points.clone();
        let medio = trazos(&pinta(&d, None, &linea[..linea.len() / 2], p).0, 0)[0].points.clone();
        prop_assert_eq!(&medio[..medio.len() - 1], &hechos[..medio.len() - 1]);
        let (a, b) = (cobertura(&claro, tam), cobertura(&entero, tam));
        let r = manos::radio(FOTO.0, FOTO.1, &d.effective()) * tam.0 as f64 * tam_;
        // en el borde del trazo la cobertura cambia de golpe: se juzga a lo que se ha podido mover, un 2 % del radio
        let hueco = (r * 0.02).ceil() as usize + 1;
        let mut peor = 0.0f32;
        for j in hueco..tam.1 - hueco {
            for i in hueco..tam.0 - hueco {
                let v = a.data[j * tam.0 + i];
                let cerca = (j - hueco..=j + hueco).flat_map(|m| (i - hueco..=i + hueco).map(move |n| (m, n)));
                let (mut min, mut max) = (f32::MAX, f32::MIN);
                if (v - b.data[j * tam.0 + i]).abs() > 0.02 {
                    cerca.for_each(|(m, n)| { let q = b.data[m * tam.0 + n]; min = min.min(q); max = max.max(q); });
                    peor = peor.max(min - v).max(v - max);
                }
            }
        }
        // medido en 1.000 trazos: 0,067 como mucho; a un cuarto de radio, 0,103
        prop_assert!(peor <= 0.075, "{} con {} toques", peor, hechos.len());
    }
}

/// Lo demás del pincel: ⇧ sigue desde el final del anterior; una parte nueva se suma o se resta sin tocar las que hay; una
/// máscara de antes pasa a la foto; y un trazo sin puntos, o en un sitio que no entiende, no hace nada.
#[test]
fn m4_unir_restar_y_lo_que_no_vale() {
    let d = encuadre(6).1;
    let p = json!({"size": 0.05, "feather": 40.0, "flow": 70.0});
    let (una, id) = pinta(&d, None, &[[0.2, 0.3], [0.4, 0.3]], p.clone());
    let con = |mas: Value| {
        let mut q = p.clone();
        q.as_object_mut().unwrap().extend(mas.as_object().unwrap().clone());
        q
    };
    let unida = trazos(&pinta(&una, id, &[[0.6, 0.6]], con(json!({"connect": true}))).0, 0);
    assert_eq!((unida.len(), unida[1].points.len()), (2, 2));
    assert_eq!(Some(&unida[1].points[0]), unida[0].points.last());

    let l = dibuja(&d, "linear", json!({}), arrastre([0.3, 0.3], [0.6, 0.7]));
    for op in ["subtract", "add", "intersect"] {
        let (r, sigue) = pinta(&l, Some(1), &[[0.5, 0.5]], con(json!({"op": op, "name": "no cambia"})));
        let m = &r.develop.masks[0];
        assert_eq!((r.develop.masks.len(), m.components.len(), sigue), (1, 2, Some(1)));
        assert_eq!((json!(m.components[1].op), &m.name), (json!(op), &l.develop.masks[0].name));
        assert_eq!(m.components[0], l.develop.masks[0].components[0]);
        // el siguiente trazo, ya sin `op`, va a la misma parte
        let (otra, _) = pinta(&r, Some(1), &[[0.6, 0.5]], p.clone());
        assert_eq!((otra.develop.masks[0].components.len(), trazos(&otra, 1).len()), (2, 2));
    }

    let mut vieja = una.clone();
    vieja.develop.masks[0].on_photo = false;
    let sitio = |d: &Develop| trazos(d, 0).last().unwrap().points[0];
    let en_la_vieja = pinta(&vieja, id, &[[0.5, 0.5]], p.clone()).0;
    assert!(en_la_vieja.develop.masks[0].on_photo);
    assert_eq!(sitio(&en_la_vieja), sitio(&pinta(&una, id, &[[0.5, 0.5]], p.clone()).0));
    // `id` y `continue` son de la orden de Lightcraft: aquí manda la elegida, y el trazo se suma siempre a los de antes
    let (otra, _) = pinta(&una, id, &[[0.5, 0.5]], con(json!({"id": 7, "continue": true})));
    assert_eq!((otra.develop.masks.len(), trazos(&otra, 0).len()), (1, 2));
    // la que ya no está cuenta como ninguna
    let (nueva, id2) = pinta(&una, Some(9), &[[0.5, 0.5]], con(json!({"name": "Pincel 2"})));
    assert_eq!((id2, nueva.develop.masks[1].name.as_str()), (Some(2), "Pincel 2"));
    assert!(manos::pintar(&d, FOTO.0, FOTO.1, None, &[], &p).is_err());
    assert!(manos::pintar(&d, FOTO.0, FOTO.1, id, &[[0.5, 0.5]], &json!({"pressure": [2, "x"]})).is_err());
}

fn colores_de_mas() -> usize {
    cedar_develop::sesion::COLORES_MASCARA.len()
}

/// La vista en rojo es la foto con la cobertura del revelado encima (a un nivel), por la CPU y por la GPU; y no cuenta como la
/// foto: el histograma sigue siendo el suyo.
#[test]
fn m3_en_rojo_se_ve_la_cobertura_que_usa_el_revelado() {
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let (w, h) = (prueba::ANCHO as u32, prueba::ALTO as u32);
    let mut d = Develop::neutral();
    d.develop.crop.geometry.angle = 6.0;
    d.develop.crop.geometry.rect =
        serde_json::from_value(json!({"x0": 0.15, "y0": 0.15, "x1": 0.85, "y1": 0.8})).unwrap();
    let p = json!({"kind": "radial", "center": [0.5, 0.5], "rx": 0.25, "ry": 0.15, "angle": 30.0});
    let (d, id) = mascaras::aplicar(&d, w, h, None, "mask.add", &p).unwrap();
    let doc = Document::from(d.clone());
    let no = AtomicBool::new(false);
    let u8s = |b: &RenderData| if let RenderData::U8(v) = b { v.clone() } else { panic!("la vista no es de 8 bits") };
    for gpu in [false, true] {
        s.set_gpu(gpu);
        let foto = s.render(&doc, RenderRequest { max_side: 0, bits: 8, clip_overlay: false }, &no).unwrap().buffer;
        let f = Frame::new(w as usize, h as usize, &d.effective(), true);
        let forma = &d.develop.masks[0].components[0].shape;
        let (ancho, alto) = (foto.width as usize, foto.height as usize);
        let c = lightcraft_pipeline::masks::shape_alpha(
            forma,
            &f.for_mask(true),
            ancho,
            alto,
            &Rgb32f::new(1, 1),
            &Plane::new(1, 1),
            0.0,
            None,
        );
        let limpia = u8s(&foto.data);
        // T071: el rojo de siempre y los otros cuatro de Lightcraft.
        let colores =
            [[230.0, 30.0, 40.0], [40.0, 200.0, 70.0], [40.0, 110.0, 240.0], [250.0, 210.0, 30.0], [255.0; 3]];
        for (n, color) in colores.into_iter().enumerate() {
            let pintada = s.render_mascara(&doc, id.unwrap(), n, 0, &no).unwrap().buffer;
            assert_eq!((foto.width, foto.height), (pintada.width, pintada.height));
            let (mut peor, mut tocados) = (0.0f64, 0);
            for (i, (a, b)) in limpia.chunks(4).zip(u8s(&pintada.data).chunks(4)).enumerate() {
                let k = f64::from(c.data[i]) * 0.5;
                tocados += usize::from(k > 0.0);
                for (j, suyo) in color.into_iter().enumerate() {
                    let v = f64::from(a[j]) + (suyo - f64::from(a[j])) * k;
                    peor = peor.max((v - f64::from(b[j])).abs());
                }
            }
            println!("GPU {gpu}, color {n}: {tocados} píxeles con máscara, el peor a {peor:.2} niveles");
            let bastan = tocados > ancho * alto / 10 && tocados < ancho * alto;
            assert!(peor <= 1.0 && bastan, "GPU {gpu}, color {n}: {peor}, {tocados}");
        }
    }
    assert!(s.render_mascara(&doc, 7, 0, 0, &no).is_err(), "una máscara que no está");
    assert!(s.render_mascara(&doc, id.unwrap(), colores_de_mas(), 0, &no).is_err(), "un color que no está");
}

/// Un pincel mínimo que salta de un lado a otro, o muy lejos de la foto, no llena la memoria ni la biblioteca: se rellena hasta un
/// tope y, desde ahí, van los puntos por los que pasó, que el revelado también une (T090). Antes eran 4.096 por salto, sin fin.
#[test]
fn un_trazo_disparatado_no_se_hace_eterno() {
    let salto = |i: usize| if i.is_multiple_of(2) { [0.0, 0.0] } else { [1.0, 1.0] };
    let cerca: Vec<[f64; 2]> = (0..400).map(salto).collect();
    let lejos: Vec<[f64; 2]> =
        (0..400usize).map(|i| [(i as f64 - 200.0) * 1e6, if i.is_multiple_of(3) { 1e300 } else { -45.0 }]).collect();
    for (que, puntos) in [("cerca", &cerca), ("lejos", &lejos)] {
        for tam in [1e-300, 0.0005, 0.05] {
            let (d, _) = manos::pintar(&Develop::neutral(), 6000, 4000, None, puntos, &json!({"size": tam})).unwrap();
            let MaskShape::Brush { strokes } = &d.develop.masks[0].components[0].shape else { panic!() };
            let p = &strokes[0].points;
            assert!(p.len() <= 20_400, "{que}, {tam}: {} puntos", p.len());
            assert!(p.iter().all(|q| q.x.abs() < 10.0 && q.y.abs() < 10.0), "{que}: puntos a la otra punta del mundo");
        }
    }
    // Todos los sitios por los que pasó siguen ahí, y en su orden.
    let (d, _) = manos::pintar(&Develop::neutral(), 6000, 4000, None, &cerca, &json!({"size": 0.0005})).unwrap();
    let MaskShape::Brush { strokes } = &d.develop.masks[0].components[0].shape else { panic!() };
    let esquinas = strokes[0].points.iter().filter(|q| (q.x - q.y).abs() < 1e-9 && (q.x == 0.0 || q.x == 1.0)).count();
    assert_eq!(esquinas, 400);
    for mal in [json!({"size": 0.0}), json!({"size": -1.0}), json!({"size": 1e9})] {
        assert!(manos::pintar(&Develop::neutral(), 6000, 4000, None, &cerca, &mal).is_err(), "{mal}");
    }
    assert!(manos::pintar(&Develop::neutral(), 6000, 4000, None, &[[f64::NAN, 0.0]], &json!({})).is_err());
}
