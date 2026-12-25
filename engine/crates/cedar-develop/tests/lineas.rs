//! La perspectiva guiada (T034). Criterio escrito antes (`docs/PENDIENTES.md`): (G1) la orden es la de Lightcraft, al bit, con su
//! oráculo; (G2) lo que se dibuja sobre rectas que convergen queda recto; (G3) la línea está donde se dibujó; (G4) girar la foto
//! se lleva las líneas, y el revelado es el de antes, girado.

use cedar_develop::documento::Develop;
use cedar_develop::lineas::{Agarre, MAXIMO, gesto, tocar, vista};
use cedar_develop::recorte::{self, aplicar};
use lightcraft_develop::{DevelopSettings, Upright};
use lightcraft_geom::Point;
use lightcraft_pipeline::geometry::Frame;
use lightcraft_pipeline::upright::homography;
use serde_json::{Value, json};

/// Números al azar repetibles (xorshift64*).
struct Sorteo(u64);
impl Sorteo {
    fn u(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn entre(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.u()
    }
    fn uno<T: Copy>(&mut self, de: &[T]) -> T {
        de[(self.u() * de.len() as f64) as usize]
    }
}

/// Un revelado al azar: orientación, volteos, recorte con su ángulo y, si `perspectiva`, los deslizadores de «Geometría».
fn al_azar(r: &mut Sorteo, perspectiva: bool) -> Develop {
    let orientacion = r.uno(&["Normal", "Rotate90", "Rotate180", "Rotate270", "FlipH", "FlipV"]);
    let (x, y) = (r.entre(0.0, 0.3), r.entre(0.0, 0.3));
    let mut s = json!({
        "orientation": orientacion,
        "crop": {
            "flip_h": r.u() < 0.5, "flip_v": r.u() < 0.5,
            "geometry": {"rect": {"x0": x, "y0": y, "x1": x + r.entre(0.5, 0.7), "y1": y + r.entre(0.5, 0.7)}, "angle": r.entre(-15.0, 15.0)},
        },
    });
    if perspectiva {
        s["geometry"] = json!({
            "vertical": r.entre(-60.0, 60.0), "horizontal": r.entre(-60.0, 60.0), "rotate": r.entre(-8.0, 8.0),
            "aspect": r.entre(-40.0, 40.0), "scale": r.entre(80.0, 120.0), "offset_x": r.entre(-20.0, 20.0),
        });
    }
    let develop: DevelopSettings = serde_json::from_value(s).expect("revelado");
    Develop { develop, ..Develop::neutral() }
}

const TAMAÑOS: [(u32, u32); 3] = [(3000, 2000), (2000, 3000), (1200, 1801)];

/// Las líneas en la vista.
fn puestas(d: &Develop, (w, h): (u32, u32)) -> Vec<[[f64; 2]; 2]> {
    serde_json::from_value(vista(w, h, &d.develop)).expect("la perspectiva las coloca")
}

#[test]
fn g1_la_orden_es_la_de_lightcraft() {
    let t = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/oraculo_guiada.json"))
        .expect("tabla");
    let t: Value = serde_json::from_str(&t).expect("json");
    let estado = |d: &DevelopSettings| json!({"crop": d.crop, "orientation": d.orientation, "geometry": d.geometry, "masks": d.masks, "spots": d.spots, "red_eye": d.red_eye});
    let casos = t["casos"].as_array().expect("casos");
    let (mut guiadas, mut llenas) = (0, 0);
    for (i, c) in casos.iter().enumerate() {
        let (w, h) = (c["ancho"].as_u64().unwrap() as u32, c["alto"].as_u64().unwrap() as u32);
        let pedido: DevelopSettings = serde_json::from_value(c["inicial"].clone()).expect("inicial");
        let develop = recorte::guardar(w, h, &cedar_develop::por_defecto(), pedido);
        let mut doc = Develop { develop, ..Develop::neutral() };
        assert_eq!(estado(&doc.develop), c["estado0"], "caso {i}: estado inicial");
        for (j, p) in c["pasos"].as_array().unwrap().iter().enumerate() {
            let orden = p["orden"].as_str().unwrap();
            guiadas += usize::from(orden == "geometry.guides");
            doc = aplicar(&doc, w, h, orden, &p["params"]).unwrap_or_else(|e| panic!("caso {i} paso {j}: {e}"));
            assert_eq!(estado(&doc.develop), p["estado"], "caso {i} paso {j}: {orden} {}", p["params"]);
            llenas += usize::from(doc.develop.geometry.guides.len() == MAXIMO);
        }
    }
    assert!(
        casos.len() == 96 && guiadas > 250 && llenas > 80,
        "{} casos, {guiadas} órdenes, {llenas} llenas",
        casos.len()
    );
}

/// Lo que se inclina, en grados, el segmento de `a` a `b` de la foto enderezada (en píxeles), de la vertical o de la horizontal.
fn torcido(m: &Frame, l: (Point, Point), vertical: bool) -> f64 {
    let (a, b) = (m.corrected_to_transformed(l.0), m.corrected_to_transformed(l.1));
    let (dx, dy) = ((b.x - a.x) * m.ow, (b.y - a.y) * m.oh);
    let (lejos, cerca) = if vertical { (dx, dy) } else { (dy, dx) };
    lejos.abs().atan2(cerca.abs()).to_degrees()
}

#[test]
fn g2_lo_que_se_dibuja_queda_recto() {
    let mut r = Sorteo(0x0034_0002);
    let (mut antes, mut despues) = (0f64, 0f64);
    for i in 0..400 {
        let (w, h) = r.uno(&TAMAÑOS);
        // sin los deslizadores: van después de la guiada y la torcerían a propósito; el ángulo del recorte, también
        let mut d = al_azar(&mut r, false);
        let vertical = r.u() < 0.5;
        // dos rectas que convergen, a los dos lados de la vista
        let (abre, inclina) = (r.entre(0.02, 0.09), r.entre(-0.04, 0.04));
        let linea = |lado: f64, s: f64| {
            let (a, b) = ([lado, 0.15], [lado + s, 0.85]);
            if vertical { json!([a, b]) } else { json!([[a[1], a[0]], [b[1], b[0]]]) }
        };
        // el ángulo del recorte gira la foto en la vista: sin él, lo vertical de la vista es lo vertical de la foto
        d.develop.crop.geometry.angle = 0.0;
        for l in [linea(0.25, abre + inclina), linea(0.75, inclina - abre)] {
            d = gesto(&d, w, h, &json!({"dibujar": l})).unwrap();
        }
        assert_eq!((d.develop.geometry.upright, d.develop.geometry.guides.len()), (Upright::Guided, 2), "caso {i}");
        let sin = Frame::new(
            w as usize,
            h as usize,
            &DevelopSettings { orientation: d.develop.orientation, ..Default::default() },
            false,
        );
        let con = Frame::new(w as usize, h as usize, &d.develop, false);
        for l in &d.develop.geometry.guides {
            antes = antes.max(torcido(&sin, *l, vertical));
            let q = torcido(&con, *l, vertical);
            assert!(q < 0.01, "caso {i} ({w}×{h}, {:?}, vertical {vertical}): {q}°", d.develop.orientation);
            despues = despues.max(q);
        }
    }
    assert!(antes > 5.0, "las rectas tenían que estar torcidas: {antes}°");
    println!("antes, hasta {antes:.2}°; después, hasta {despues:.1e}°");
}

/// Lo mismo, donde lo ve la persona: en la vista recortada y con lo que ya tuviera puesto (el ángulo del recorte y los deslizadores
/// de la perspectiva, que van después de la guiada y la torcerían). Una línea a más de 45° en la foto cuenta como horizontal aunque
/// en la vista, muy inclinada, no lo parezca: pasa en unas pocas, y con las dos de la misma clase queda recta igual.
#[test]
fn g2_y_en_la_vista_con_angulo_y_deslizadores() {
    let mut r = Sorteo(0x0034_0012);
    let (mut peor, mut rectas, mut de_otra, mut mezcladas) = (0f64, 0, 0, 0);
    for i in 0..400 {
        let (w, h) = r.uno(&TAMAÑOS);
        let mut d = al_azar(&mut r, true);
        let vertical = r.u() < 0.5;
        let (abre, inclina) = (r.entre(0.02, 0.09), r.entre(-0.04, 0.04));
        let linea = |lado: f64, s: f64| {
            let (a, b) = ([lado, 0.3], [lado + s, 0.7]);
            if vertical { json!([a, b]) } else { json!([[a[1], a[0]], [b[1], b[0]]]) }
        };
        // la segunda, sobre lo que se ve con la primera ya puesta
        for l in [linea(0.3, abre + inclina), linea(0.7, inclina - abre)] {
            d = gesto(&d, w, h, &json!({"dibujar": l})).unwrap();
        }
        // las líneas se guardan sobre la foto ya puesta en pie
        let (ow, oh) = if d.develop.orientation.swaps_axes() { (h, w) } else { (w, h) };
        let clase: Vec<bool> = d
            .develop
            .geometry
            .guides
            .iter()
            .map(|(a, b)| ((b.x - a.x) * ow as f64).abs() <= ((b.y - a.y) * oh as f64).abs())
            .collect();
        if clase[0] != clase[1] {
            mezcladas += 1;
            continue;
        }
        let eje = usize::from(!clase[0]);
        for l in puestas(&d, (w, h)) {
            let q = (l[0][eje] - l[1][eje]).abs() / (l[0][1 - eje] - l[1][1 - eje]).abs();
            assert!(q < 1e-9, "caso {i} ({w}×{h}, vertical {vertical}, {:?}): {q} {l:?}", d.develop.orientation);
            peor = peor.max(q);
        }
        if clase[0] == vertical { rectas += 1 } else { de_otra += 1 }
    }
    println!(
        "en la vista: {rectas} rectas, {de_otra} rectas del otro lado, {mezcladas} de dos clases; pendiente de hasta {peor:.1e}"
    );
    assert!(rectas >= 380, "{rectas} de 400");
}

#[test]
fn g3_la_linea_esta_donde_se_dibujo() {
    let mut r = Sorteo(0x0034_0003);
    for i in 0..600 {
        let t @ (w, h) = r.uno(&TAMAÑOS);
        let d = al_azar(&mut r, true);
        let l = [[r.entre(0.05, 0.45), r.entre(0.05, 0.95)], [r.entre(0.55, 0.95), r.entre(0.05, 0.95)]];
        // la primera, donde se dibujó, medida con el revelado en el que se dibujó
        let g = gesto(&d, w, h, &json!({"dibujar": l})).unwrap();
        let sola = Develop {
            develop: DevelopSettings {
                geometry: lightcraft_develop::Geometry {
                    guides: g.develop.geometry.guides.clone(),
                    ..d.develop.geometry.clone()
                },
                ..d.develop.clone()
            },
            ..d.clone()
        };
        let v = puestas(&sola, t);
        for (a, b) in v[0].iter().flatten().zip(l.iter().flatten()) {
            assert!((a - b).abs() < 1e-9, "caso {i}: {v:?} y {l:?}");
        }
        // y con la foto ya enderezada, un clic en cada extremo, o en medio, coge lo que se ve
        let g = gesto(&g, w, h, &json!({"dibujar": [[0.1, r.entre(0.05, 0.45)], [0.2, r.entre(0.55, 0.95)]]})).unwrap();
        let (v, tam) = (puestas(&g, t), [900.0, 700.0]);
        for (linea, x) in v.iter().enumerate() {
            let largo = ((x[1][0] - x[0][0]) * tam[0]).hypot((x[1][1] - x[0][1]) * tam[1]);
            let otro = |p: [f64; 2]| {
                v[1 - linea].iter().any(|q| ((q[0] - p[0]) * tam[0]).hypot((q[1] - p[1]) * tam[1]) < 12.0)
            };
            for (e, p) in x.iter().enumerate() {
                if largo > 40.0 && !otro(*p) {
                    let cerca = [p[0] + 3.0 / tam[0], p[1] - 2.0 / tam[1]];
                    assert_eq!(
                        tocar(w, h, &g.develop, cerca, tam, 8.0),
                        Some(Agarre { linea, extremo: Some(e as u8) }),
                        "caso {i}"
                    );
                }
            }
        }
    }
}

#[test]
fn g3_se_coge_la_linea_y_no_el_vacio() {
    let d = Develop::neutral();
    let d = gesto(&d, 3000, 2000, &json!({"dibujar": [[0.2, 0.1], [0.2, 0.9]]})).unwrap();
    let d = gesto(&d, 3000, 2000, &json!({"dibujar": [[0.8, 0.1], [0.8, 0.9]]})).unwrap();
    let t = |x: f64, y: f64| tocar(3000, 2000, &d.develop, [x, y], [900.0, 600.0], 7.0);
    assert_eq!(t(0.205, 0.5), Some(Agarre { linea: 0, extremo: None }));
    assert_eq!(t(0.8, 0.5), Some(Agarre { linea: 1, extremo: None }));
    assert_eq!(t(0.8, 0.1), Some(Agarre { linea: 1, extremo: Some(0) }));
    assert_eq!(t(0.8, 0.905), Some(Agarre { linea: 1, extremo: Some(1) }), "un extremo manda sobre su línea");
    assert_eq!((t(0.5, 0.5), t(0.2, 0.95)), (None, None), "ni entre las dos, ni más allá del final");
}

/// Mover, quitar, lo que no llega a línea, y lo que se rechaza.
#[test]
fn g3_mover_y_quitar() {
    let mut r = Sorteo(0x0034_0005);
    for _ in 0..200 {
        let t @ (w, h) = r.uno(&TAMAÑOS);
        let mut d = al_azar(&mut r, true);
        for x in [0.2, 0.5, 0.8] {
            d = gesto(&d, w, h, &json!({"dibujar": [[x, 0.2], [x + 0.05, 0.8]]})).unwrap();
        }
        let antes = d.develop.geometry.guides.clone();
        let hasta = [r.entre(0.1, 0.9), r.entre(0.85, 1.0)];
        // el extremo va al puntero en la vista de cuando se cogió; después la foto se endereza con él
        let m = gesto(&d, w, h, &json!({"mover": {"linea": 1, "extremo": 1}, "a": hasta})).unwrap();
        let g = &m.develop.geometry.guides;
        assert_eq!((g[0], g[2], g[1].0), (antes[0], antes[2], antes[1].0), "lo demás no se mueve");
        let mut sola = d.clone();
        // sin tocar la perspectiva con la que se cogió: la de las líneas de antes
        let marco = Frame::new(w as usize, h as usize, &sola.develop, true);
        let v = marco.norm_to_out(1, 1).apply(marco.corrected_to_transformed(g[1].1));
        assert!((v.x - hasta[0]).abs() < 1e-9 && (v.y - hasta[1]).abs() < 1e-9, "{v:?} y {hasta:?}");
        sola = gesto(&m, w, h, &json!({"quitar": 1})).unwrap();
        assert_eq!(sola.develop.geometry.guides, vec![antes[0], antes[2]]);
        assert_eq!(puestas(&sola, t).len(), 2);
    }
    let d = gesto(&Develop::neutral(), 3000, 2000, &json!({"dibujar": [[0.2, 0.1], [0.2, 0.9]]})).unwrap();
    // un clic con pulso, y un extremo llevado encima del otro: como estaba
    assert_eq!(gesto(&d, 3000, 2000, &json!({"dibujar": [[0.5, 0.5], [0.51, 0.51]]})).unwrap(), d);
    assert_eq!(gesto(&d, 3000, 2000, &json!({"mover": {"linea": 0, "extremo": 0}, "a": [0.2, 0.895]})).unwrap(), d);
    for p in [
        json!({}),
        json!({"dibujar": [[0.1, 0.2]]}),
        json!({"dibujar": [[0.1, 0.2], [0.3, null]]}),
        json!({"mover": {"linea": 1, "extremo": 0}, "a": [0.5, 0.5]}),
        json!({"mover": {"linea": 0, "extremo": 2}, "a": [0.5, 0.5]}),
        json!({"mover": {"linea": 0}, "a": [0.5, 0.5]}),
        json!({"mover": {"linea": 0, "extremo": 1}}),
        json!({"quitar": 1}),
    ] {
        assert!(gesto(&d, 3000, 2000, &p).is_err(), "{p}");
    }
}

/// Un cuarto de vuelta (y su vuelta atrás) lleva las líneas con la foto: siguen sobre lo que marcaban. Con las líneas de un solo
/// tipo, la corrección es la de antes, girada, salvo una escala que no pasa del 1 %: Lightcraft vuelve a centrar la foto con una
/// derivada de paso 1e-4 (`recentre`), y no da lo mismo por un lado que por el otro. Con líneas de los dos tipos, su cuenta da
/// prioridad a lo vertical, y al girar cambia cuál lo es.
#[test]
fn g4_girar_la_foto_se_lleva_las_lineas() {
    let mut r = Sorteo(0x0034_0004);
    let (mut de_un_tipo, mut escala) = (0, 0f64);
    for i in 0..300 {
        let (w, h) = r.uno(&TAMAÑOS);
        let mut d = al_azar(&mut r, false);
        let tumbada = r.u() < 0.5;
        for _ in 0..1 + (r.u() * 4.0) as usize {
            let x = r.entre(0.1, 0.9);
            let (a, b) = ([x, r.entre(0.05, 0.3)], [x + r.entre(-0.08, 0.08), r.entre(0.7, 0.95)]);
            let l = if tumbada { json!([[a[1], a[0]], [b[1], b[0]]]) } else { json!([a, b]) };
            d = gesto(&d, w, h, &json!({"dibujar": l})).unwrap();
        }
        let marco = |x: &Develop| Frame::new(w as usize, h as usize, &x.develop, false);
        let corrige = |x: &Develop| homography(&x.develop.geometry, marco(x).ow, marco(x).oh);
        let (ow, oh) = (marco(&d).ow, marco(&d).oh);
        let puestas = &d.develop.geometry.guides;
        let verticales = puestas.iter().filter(|(a, b)| ((b.x - a.x) * ow).abs() <= ((b.y - a.y) * oh).abs()).count();
        let un_tipo = [0, puestas.len()].contains(&verticales);
        de_un_tipo += usize::from(un_tipo);
        for (orden, s, vuelta) in
            [("photo.rotateRight", 1.0, "photo.rotateLeft"), ("photo.rotateLeft", -1.0, "photo.rotateRight")]
        {
            let g = aplicar(&d, w, h, orden, &json!({})).unwrap();
            // las líneas van debajo del volteo: con uno solo, su foto gira al revés que lo que se ve (T074)
            let s = if d.develop.crop.flip_h != d.develop.crop.flip_v { -s } else { s };
            // dónde cae en la foto guardada, que no gira
            let guardado = |x: &Develop, q: Point| {
                let (x, y) = x.develop.orientation.inverse().map(q.x, q.y, 1.0, 1.0);
                Point::new(x, y)
            };
            for (x, y) in puestas.iter().zip(&g.develop.geometry.guides) {
                for (p, q) in [(x.0, y.0), (x.1, y.1)] {
                    assert!(
                        guardado(&d, p).dist(guardado(&g, q)) < 1e-12,
                        "caso {i} {orden}: la línea no va con la foto"
                    );
                }
            }
            if un_tipo {
                let girado = |p: Point| Point::new(-s * p.y, s * p.x);
                let (antes, ahora) = (corrige(&d), corrige(&g));
                let en = [(0.4, 0.1), (-0.3, 0.5), (0.2, -0.6), (-0.5, -0.2)].map(|(x, y)| {
                    let p = Point::new(x, y);
                    (girado(antes.apply(p)), ahora.apply(girado(p)))
                });
                let n = Point::new(0.0, 0.0);
                let k = en[0].1.dist(n) / en[0].0.dist(n);
                escala = escala.max((k - 1.0).abs());
                for (p, q) in en {
                    // cerca del horizonte de la corrección un punto se va muy lejos, y su redondeo crece con el cuadrado
                    let tope = 1e-9 * (1.0 + q.dist(n).powi(2));
                    assert!(Point::new(p.x * k, p.y * k).dist(q) < tope, "caso {i} {orden}: {p:?} y {q:?}, escala {k}");
                }
            }
            let otra = aplicar(&g, w, h, vuelta, &json!({})).unwrap();
            for (x, y) in puestas.iter().zip(&otra.develop.geometry.guides) {
                assert!(x.0.dist(y.0) < 1e-12 && x.1.dist(y.1) < 1e-12, "caso {i}: ida y vuelta");
            }
        }
    }
    assert!(de_un_tipo > 200 && escala < 0.01, "{de_un_tipo} de un solo tipo; escala, {escala:.1e}");
    println!("{de_un_tipo} de 300 con líneas de un solo tipo; la escala cambia {escala:.1e} como mucho");
}
