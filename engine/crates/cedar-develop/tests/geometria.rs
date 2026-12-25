//! I13.5, G4 (DT048): enderezar y corregir la perspectiva solos, contra Lightcraft. Criterio escrito antes
//! (`docs/ROADMAP.md`): sus órdenes `crop.autoStraighten` y `geometry.upright` en su `Session` (el oráculo,
//! `oraculo_lightcraft geometria`) y aquí dan el mismo documento; y con fotos de inclinación conocida, el ángulo hallado
//! a ±0,1°.
//!
//! **El port**, al bit: sobre las 24 escenas de demostración de Lightcraft, cuya imagen sale de código
//! (`lightcraft_scenes`) y no de un decodificador, los dos lados analizan los mismos píxeles, y el documento, el ángulo,
//! la transformación y la nota son iguales sin tolerancia.
//!
//! **Las fotos de verdad, por la entrada de CedarLabs**: lo aprobado antes de comparar era «ninguna diferencia» en las que
//! no se reducen, y falló (94 diferencias, todas de 7,3e-8 o menos; notas, modos y ángulos redondeados, iguales). Causa,
//! medida: la imagen que entra no es la misma (`entrada::to_working`, la gestión de color de CedarLabs, frente a su
//! decodificador: la suma de la fuente difiere en 7e-6 relativo); repetido sin esa causa (las escenas), 0 diferencias.
//! Desde entonces, y dicho como cambio hecho después de ver el fallo (DT048): las notas, los modos y el ángulo que se
//! escribe en el recorte (redondeado a centésimas), iguales; el resto de números, a 1e-7. En la foto que se reduce
//! (`horizonte_grande_m45`, 3600 px: allí la reduce su decodificador de PNG y aquí Lanczos3), lo aprobado antes: el
//! ángulo a ±0,02° (un paso fino de su búsqueda del horizonte), el rectángulo y la transformación a ±1e-3.

use std::path::PathBuf;

use cedar_develop::geometria::{self, LADO_DE_ANALISIS, traducir};
use cedar_develop::sesion::Session;
use cedar_develop::{Develop, ORACULO_REV, recorte};
use lightcraft_develop::DevelopSettings;
use lightcraft_scenes::demo_library;
use serde_json::{Value, json};

fn ruta(f: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures")).join(f)
}

fn tabla() -> Value {
    let t = std::fs::read_to_string(ruta("oraculo_geometria.json")).expect("la tabla del oráculo");
    serde_json::from_str(&t).expect("json")
}

fn estado(d: &DevelopSettings) -> Value {
    let v = serde_json::to_value(d).expect("revelado");
    json!({"crop": v["crop"], "geometry": v["geometry"], "orientation": v["orientation"]})
}

/// El documento de partida de un caso: el revelado pedido, guardado como en `set_develop`.
fn doc_inicial(s: &Session, inicial: &Value) -> Develop {
    let w = s.working();
    let pedido: DevelopSettings = serde_json::from_value(inicial.clone()).expect("inicial");
    let d = recorte::guardar(w.width as u32, w.height as u32, &cedar_develop::por_defecto(), pedido);
    Develop { develop: d, ..Develop::neutral() }
}

/// Dos JSON iguales, o con los números a `tol` (los de la foto reducida).
fn casi(a: &Value, b: &Value, tol: f64) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() <= tol,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| casi(p, q, tol)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| casi(v, w, tol)))
        }
        _ => a == b,
    }
}

#[test]
fn g4_el_port_es_el_de_lightcraft_al_bit() {
    let t = tabla();
    assert_eq!(t["lightcraft"], ORACULO_REV, "la tabla es de otra rev de Lightcraft");
    let escenas = t["escenas"].as_array().expect("escenas");
    let biblioteca = demo_library();
    let mut diferencias = Vec::new();
    let (mut halladas, mut notas, mut transformaciones) = (0, 0, 0);
    for e in escenas {
        let sc = biblioteca.iter().find(|s| u64::from(s.id) == e["escena"].as_u64().unwrap()).expect("la escena");
        let (ancho, alto) = (sc.width, sc.height);
        let src = sc.render_fit(LADO_DE_ANALISIS);
        // la misma imagen que analizó su `Session`
        let suma: f64 = src.data.iter().map(|p| p[0] as f64 + p[1] as f64 + p[2] as f64).sum();
        let f = &e["fuente"];
        assert_eq!(
            (src.width as u64, src.height as u64, suma),
            (f["ancho"].as_u64().unwrap(), f["alto"].as_u64().unwrap(), f["suma"].as_f64().unwrap()),
            "{}: la imagen no es la suya",
            sc.name
        );
        let inicial = |v: &Value| {
            let pedido: DevelopSettings = serde_json::from_value(v.clone()).expect("inicial");
            Develop {
                develop: recorte::guardar(ancho, alto, &cedar_develop::por_defecto(), pedido),
                ..Develop::neutral()
            }
        };
        for a in e["auto"].as_array().unwrap() {
            let (d, angulo) = geometria::auto_enderezar(&inicial(&a["inicial"]), ancho, alto, &src).expect("auto");
            let suyo = a["resultado"]["angle"].as_f64();
            halladas += usize::from(suyo.is_some());
            if angulo != suyo || estado(&d.develop) != a["despues"] {
                diferencias.push(format!(
                    "{} auto {}: {angulo:?} frente a {suyo:?}\n  CedarLabs  {}\n  Lightcraft {}",
                    sc.name,
                    a["inicial"],
                    estado(&d.develop),
                    a["despues"]
                ));
            }
        }
        for u in e["upright"].as_array().unwrap() {
            let r = geometria::perspectiva(&inicial(&u["inicial"]), ancho, alto, &src, &json!({"mode": u["modo"]}))
                .expect("perspectiva");
            let j = r.to_json();
            let suyo = &u["resultado"];
            notas += usize::from(!j["note"].is_null());
            transformaciones +=
                usize::from(r.transformacion.is_some_and(|h| h != lightcraft_geom::Homography::IDENTITY));
            if j["mode"] != suyo["mode"]
                || j["note"] != suyo["note"]
                || j["transform"] != suyo["transform"]
                || estado(&r.doc.develop) != u["despues"]
            {
                diferencias.push(format!("{} upright {}: {j} frente a {suyo}", sc.name, u["modo"]));
            }
        }
    }
    assert!(diferencias.is_empty(), "{} diferencias:\n{}", diferencias.len(), diferencias.join("\n"));
    // lo que se juzgó: escenas con y sin ángulo, con y sin nota, con y sin corrección
    assert_eq!(escenas.len(), 24);
    assert!(halladas > 10 && halladas < 48, "{halladas} ángulos hallados de 48");
    assert!(
        notas > 10 && notas < 96 && transformaciones > 10 && transformaciones < 96,
        "{notas} notas, {transformaciones} correcciones de 96"
    );
}

#[test]
fn g4_en_las_fotos_de_verdad_el_auto_y_la_perspectiva_son_los_de_lightcraft() {
    let t = tabla();
    assert_eq!(t["lightcraft"], ORACULO_REV, "la tabla es de otra rev de Lightcraft");
    let casos = t["casos"].as_array().expect("casos");
    let mut diferencias = Vec::new();
    let (mut autos, mut halladas, mut descontados, mut correcciones, mut notas) = (0, 0, 0, 0, 0);
    for c in casos {
        let foto = c["foto"].as_str().unwrap();
        let s = Session::open(&ruta(foto)).expect(foto);
        let w = s.working();
        let analisis = geometria::fuente_de_analisis(&w);
        let reducida = w.width.max(w.height) > LADO_DE_ANALISIS;
        let tol = if reducida { 1e-3 } else { 1e-7 };
        let f = &c["fuente"];
        if (analisis.width as u64, analisis.height as u64)
            != (f["ancho"].as_u64().unwrap(), f["alto"].as_u64().unwrap())
        {
            diferencias.push(format!("{foto}: analiza {}×{} frente a {}", analisis.width, analisis.height, f));
        }
        let suma: f64 = analisis.data.iter().map(|p| p[0] as f64 + p[1] as f64 + p[2] as f64).sum();
        for a in c["auto"].as_array().unwrap() {
            autos += 1;
            let doc = doc_inicial(&s, &a["inicial"]);
            if estado(&doc.develop) != a["antes"] {
                diferencias.push(format!(
                    "{foto} {}: de partida {} frente a {}",
                    a["inicial"],
                    estado(&doc.develop),
                    a["antes"]
                ));
                continue;
            }
            let (d, angulo) = s.auto_enderezar(&doc).expect("auto");
            let suyo = a["resultado"]["angle"].as_f64();
            halladas += usize::from(suyo.is_some());
            // T075, aprobado antes de comparar: con un deslizador que ya inclina la foto, aquí el ángulo lo descuenta. Lo que en la
            // foto está a la inclinación que halló Lightcraft queda derecho en la vista, a menos del redondeo; lo demás, igual.
            if a["inicial"]["geometry"]["vertical"].is_number()
                && let Some(suyo) = suyo
            {
                descontados += 1;
                let i = s.engine().image();
                let falta = [false, true]
                    .map(|v| queda_torcido(&d, (i.width, i.height), -suyo, v).abs())
                    .into_iter()
                    .fold(90.0, f64::min);
                let sin_recorte = |v: &Value| {
                    let mut v = v.clone();
                    v["crop"]["geometry"] = Value::Null;
                    v
                };
                if falta > 0.0052 || sin_recorte(&estado(&d.develop)) != sin_recorte(&a["despues"]) {
                    diferencias
                        .push(format!("{foto} auto {}: queda a {falta:.4}°, con {angulo:?} y {suyo}", a["inicial"]));
                }
                continue;
            }
            let mismo_angulo = match (angulo, suyo) {
                (Some(x), Some(y)) if reducida => (x - y).abs() <= 0.02,
                // el que se escribe en el recorte, igual; el que devuelve la orden, a 1e-7
                (Some(x), Some(y)) => (x * 100.0).round() == (y * 100.0).round() && (x - y).abs() <= 1e-7,
                (None, None) => true,
                _ => false,
            };
            if !mismo_angulo || !casi(&estado(&d.develop), &a["despues"], tol) {
                diferencias.push(format!(
                    "{foto} auto {}: ángulo {angulo:?} frente a {suyo:?} (suma de la fuente {suma} frente a {})\n  CedarLabs  {}\n  Lightcraft {}",
                    a["inicial"],
                    f["suma"],
                    estado(&d.develop),
                    a["despues"]
                ));
            }
        }
        for u in c["upright"].as_array().unwrap() {
            correcciones += 1;
            let doc = doc_inicial(&s, &u["inicial"]);
            let r = s.perspectiva(&doc, &json!({"mode": u["modo"]})).expect("perspectiva");
            let j = r.to_json();
            notas += usize::from(!j["note"].is_null());
            let suyo = &u["resultado"];
            if j["mode"] != suyo["mode"] || j["note"] != suyo["note"] || !casi(&j["transform"], &suyo["transform"], tol)
            {
                diferencias.push(format!("{foto} upright {} {}: {j} frente a {suyo}", u["modo"], u["inicial"]));
            }
            if !casi(&estado(&r.doc.develop), &u["despues"], tol) {
                diferencias.push(format!(
                    "{foto} upright {} {}:\n  CedarLabs  {}\n  Lightcraft {}",
                    u["modo"],
                    u["inicial"],
                    estado(&r.doc.develop),
                    u["despues"]
                ));
            }
        }
    }
    assert!(diferencias.is_empty(), "{} diferencias:\n{}", diferencias.len(), diferencias.join("\n"));
    // la tabla que se juzgó, contada: si se regenera con otras fotos, se ve aquí
    assert_eq!((casos.len(), autos, halladas, descontados, correcciones, notas), (10, 40, 35, 9, 70, 33));
}

/// Fotos con una inclinación conocida (`engine/herramientas/fixtures_geometria.py`): el «Auto» la halla a ±0,1°, con el
/// signo del ángulo de recorte de Lightcraft (un horizonte que baja hacia la derecha pide un ángulo negativo). Más allá
/// de su tope de 5° (`straighten::MAX_DEGREES`, elegido sobre 113 fotos enderezadas a mano) no endereza (DT048).
#[test]
fn g4_el_auto_halla_la_inclinacion_conocida() {
    for (foto, esperado) in [
        ("geometria/horizonte_m45.png", Some(-4.5)),
        ("geometria/horizonte_p3.png", Some(3.0)),
        ("geometria/verticales_m4.png", Some(-4.0)),
        ("geometria/horizonte_grande_m45.png", Some(-4.5)),
        ("geometria/horizonte_m6.png", None),
    ] {
        let s = Session::open(&ruta(foto)).expect(foto);
        let doc = Develop::neutral();
        let (d, angulo) = s.auto_enderezar(&doc).expect("auto");
        match (angulo, esperado) {
            (Some(a), Some(e)) => {
                assert!((a - e).abs() <= 0.1, "{foto}: {a} frente a {e}");
                assert_eq!(
                    d.develop.crop.geometry.angle,
                    (a * 100.0).round() / 100.0,
                    "{foto}: el recorte lleva el ángulo"
                );
            }
            (None, None) => assert_eq!(d, doc, "{foto}: sin líneas, el documento no cambia"),
            _ => panic!("{foto}: {angulo:?} frente a {esperado:?}"),
        }
    }
}

/// Cuánto baja hacia la derecha, en grados y en la vista, lo que en la foto baja `grados`: una horizontal o, si no, una vertical.
fn queda_torcido(d: &Develop, (w, h): (u32, u32), grados: f64, vertical: bool) -> f64 {
    use lightcraft_geom::Point;
    use lightcraft_pipeline::geometry::Frame;
    let m = Frame::new(w as usize, h as usize, &d.develop, true);
    let r = d.develop.crop.geometry.rect_px(m.ow, m.oh);
    let (s, c) = grados.to_radians().sin_cos();
    let en = |t: f64| {
        let (x, y) = if vertical { (-s * t, c * t) } else { (c * t, s * t) };
        let n = Point::new(0.5 + x / m.ow, 0.5 + y / m.oh);
        let v = m.norm_to_out(1, 1).apply(m.corrected_to_transformed(n));
        (v.x * r.width(), v.y * r.height())
    };
    let (a, b) = (en(-200.0), en(200.0));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    if vertical { (-dx).atan2(dy).to_degrees() } else { dy.atan2(dx).to_degrees() }
}

/// T075: el «Auto» del recorte y un modo automático de la perspectiva no se suman, en ningún orden, tampoco con «Girar» puesto; repetir
/// el «Auto» no cambia nada; y repetir el modo («Actualizar») respeta lo que se movió después.
#[test]
fn t075_enderezar_dos_veces_no_tuerce() {
    let girada = |d: &Develop, g: f64, s: &Session| {
        let i = s.engine().image();
        recorte::aplicar(d, i.width, i.height, "develop.set", &json!({"control": "geometry.rotate", "value": g}))
            .unwrap()
    };
    let mut peor = 0f64;
    // la segunda, tumbada: su horizonte es una vertical igual de inclinada
    for (foto, orden, baja, vertical) in [
        ("geometria/horizonte_m45.png", None, 4.5, false),
        ("geometria/horizonte_m45.png", Some("photo.rotateRight"), 4.5, true),
        ("geometria/horizonte_p3.png", None, -3.0, false),
        ("geometria/verticales_m4.png", None, 4.0, true),
    ] {
        let s = Session::open(&ruta(foto)).expect(foto);
        let tam = (s.engine().image().width, s.engine().image().height);
        let n = Develop::neutral();
        let n = orden.map_or(n.clone(), |o| recorte::aplicar(&n, tam.0, tam.1, o, &json!({})).unwrap());
        let auto = |d: &Develop| {
            let (d, a) = s.auto_enderezar(d).expect("auto");
            assert!(a.is_some(), "{foto}: sin ángulo");
            d
        };
        let mut mira = |que: String, d: &Develop| {
            let t = queda_torcido(d, tam, baja, vertical);
            assert!(t.abs() < 0.05, "{foto}, {que}: queda a {t:.2}°");
            peor = peor.max(t.abs());
        };
        assert!((queda_torcido(&n, tam, baja, vertical) - baja).abs() < 1e-9, "la medida, sobre la foto sin tocar");
        mira("auto".into(), &auto(&n));
        for g in [6.0, -6.0] {
            mira(format!("girar {g} y auto"), &auto(&girada(&n, g, &s)));
        }
        for m in ["auto", "level", "vertical", "full"] {
            let modo = |d: &Develop| s.perspectiva(d, &json!({"mode": m})).expect("perspectiva").doc;
            mira(m.into(), &modo(&n));
            mira(format!("auto y {m}"), &modo(&auto(&n)));
            mira(format!("girar 6 y {m}"), &modo(&girada(&n, 6.0, &s)));
            let los_dos = auto(&modo(&n));
            mira(format!("{m} y auto"), &los_dos);
            assert_eq!(auto(&los_dos), los_dos, "{foto}, {m}: repetir el auto cambia algo");
            // lo que se mueve después de elegir el modo se queda al repetirlo
            let movida = girada(&modo(&n), 2.0, &s);
            let i = json!({"angle": 1.5});
            let movida = recorte::aplicar(&movida, tam.0, tam.1, "crop.straighten", &i).unwrap();
            assert_eq!(modo(&movida), movida, "{foto}, {m}: «Actualizar» no respeta lo movido después");
        }
    }
    println!("a {peor:.3}° como mucho");
}

/// Y con las verticales ya enderezadas, el «Auto» no las vuelve a torcer: dos líneas que convergen mucho (la foto, hacia arriba) dejan
/// derecha la vertical del centro y un poco inclinada la horizontal, y manda la que menos falta.
#[test]
fn t075_el_auto_no_toca_las_verticales_ya_derechas() {
    let foto = "geometria/verticales_m4.png";
    let s = Session::open(&ruta(foto)).expect(foto);
    let (w, h) = (s.engine().image().width, s.engine().image().height);
    let (sen, cos) = 4f64.to_radians().sin_cos();
    let en = |x: f64, y: f64| [0.5 + (x * cos - y * sen) / f64::from(w), 0.5 + (x * sen + y * cos) / f64::from(h)];
    let linea = |lado: f64| {
        let (a, b) = (en(lado * 250.0, -400.0), en(lado * 500.0, 400.0));
        json!([a[0], a[1], b[0], b[1]])
    };
    let guiada =
        recorte::aplicar(&Develop::neutral(), w, h, "geometry.guides", &json!({"guides": [linea(-1.0), linea(1.0)]}))
            .unwrap();
    let (horizontal, vertical) =
        (queda_torcido(&guiada, (w, h), 4.0, false), queda_torcido(&guiada, (w, h), 4.0, true));
    assert!(vertical.abs() < 0.01 && horizontal.abs() > 0.1, "horizontal {horizontal:.3}°, vertical {vertical:.3}°");
    let (d, _) = s.auto_enderezar(&guiada).unwrap();
    assert!(d.develop.crop.geometry.angle.abs() < 0.03, "gira {}°", d.develop.crop.geometry.angle);
}

/// Cada frase de Lightcraft que puede salir en una nota (las de `upright::Reject::message`, `fallback` y el resto) tiene
/// su traducción: una que faltara saldría en inglés en la app.
#[test]
fn g4_las_notas_salen_en_espanol() {
    for frase in [
        "too few straight lines",
        "the straight lines are too short",
        "the straight lines are all on one object",
        "the long lines lean different ways",
        "the lines meet inside the photo (a floor or a road, not a tilted camera)",
        "the lines lean too far to be a tilted camera (Vertical corrects them anyway)",
        "the lines are tilted too far to be a levelling fix (Level corrects them anyway)",
        "Straightened the vertical lines instead",
        "Levelled the photo instead",
        "two lines along what should be vertical",
        "two lines along what should be vertical and two along what should be horizontal",
        "a line along what should be level or upright",
        "one line along what should be upright",
        "one line along what should be level",
        "two lines along what should be vertical, or one line along what should be level",
    ] {
        assert_ne!(traducir(frase), frase, "sin traducir: {frase}");
    }
    // y las de la tabla del oráculo, enteras: ninguna nota en español lleva palabras suyas
    for c in tabla()["casos"].as_array().unwrap() {
        let s = Session::open(&ruta(c["foto"].as_str().unwrap())).unwrap();
        for u in c["upright"].as_array().unwrap() {
            let r = s.perspectiva(&doc_inicial(&s, &u["inicial"]), &json!({"mode": u["modo"]})).unwrap();
            if let Some(n) = r.nota {
                let es = n.en_espanol();
                for palabra in ["lines", "photo", "correction", "instead", "Guided"] {
                    assert!(!es.contains(palabra), "{es}");
                }
            }
        }
    }
}

/// Un modo que Lightcraft no conoce es un error, y no toca el documento.
#[test]
fn g4_un_modo_desconocido_es_un_error() {
    let s = Session::open(&ruta("geometria/perspectiva.png")).unwrap();
    assert!(s.perspectiva(&Develop::neutral(), &json!({"mode": "torcido"})).is_err());
    let r = s.perspectiva(&Develop::neutral(), &json!({})).unwrap();
    assert_eq!(r.modo, lightcraft_develop::Upright::Auto, "sin modo, el automático (como en Lightcraft)");
}

/// Los deslizadores de «Geometría» y «Restringir al recorte» (`develop.set` y `develop.merge`, por
/// `recorte::aplicar`): las secuencias del oráculo dan el mismo recorte, la misma geometría y la misma orientación tras
/// cada orden (sin píxeles: igualdad exacta), y ninguna falla, como allí.
#[test]
fn g4_los_deslizadores_de_geometria_son_los_de_lightcraft() {
    let t = tabla();
    let casos = t["deslizadores"].as_array().expect("deslizadores");
    let estado_completo = |d: &DevelopSettings| json!({"crop": d.crop, "orientation": d.orientation, "geometry": d.geometry, "masks": d.masks, "spots": d.spots, "red_eye": d.red_eye});
    let mut diferencias = Vec::new();
    let mut cuenta = std::collections::BTreeMap::<String, usize>::new();
    for (i, c) in casos.iter().enumerate() {
        let (ancho, alto) = (c["ancho"].as_u64().unwrap() as u32, c["alto"].as_u64().unwrap() as u32);
        let pedido: DevelopSettings = serde_json::from_value(c["inicial"].clone()).expect("inicial");
        let inicial = recorte::guardar(ancho, alto, &cedar_develop::por_defecto(), pedido);
        assert_eq!(estado_completo(&inicial), c["estado0"], "caso {i}: estado inicial");
        let mut doc = Develop { develop: inicial, ..Develop::neutral() };
        for (j, p) in c["pasos"].as_array().unwrap().iter().enumerate() {
            let orden = p["orden"].as_str().unwrap();
            *cuenta.entry(orden.to_string()).or_default() += 1;
            match recorte::aplicar(&doc, ancho, alto, orden, &p["params"]) {
                Ok(d) => doc = d,
                Err(e) => diferencias.push(format!("caso {i} paso {j} {orden} {}: error {e}", p["params"])),
            }
            if estado_completo(&doc.develop) != p["estado"] {
                diferencias.push(format!(
                    "caso {i} paso {j} {orden} {}:\n  CedarLabs  {}\n  Lightcraft {}",
                    p["params"],
                    estado_completo(&doc.develop),
                    p["estado"]
                ));
            }
        }
    }
    assert!(diferencias.is_empty(), "{} diferencias:\n{}", diferencias.len(), diferencias.join("\n"));
    assert_eq!(casos.len(), 96);
    assert!(cuenta["develop.set"] > 200 && cuenta["develop.merge"] > 50, "{cuenta:?}");
}

/// Lo que los deslizadores no aceptan: un control que no es de la geometría (va por el inspector), un valor fuera de su
/// rango (no se recorta en silencio) y un `develop.merge` de otra cosa que «Restringir al recorte». Ninguno toca el
/// documento.
#[test]
fn g4_los_deslizadores_rechazan_lo_que_no_es_suyo() {
    let doc = Develop::neutral();
    for (orden, p) in [
        ("develop.set", json!({"control": "light.exposure", "value": 1.0})),
        ("develop.set", json!({"control": "geometry.rotate", "value": 30.0})),
        ("develop.set", json!({"control": "geometry.vertical"})),
        ("develop.merge", json!({"settings": {"geometry": {"constrain_crop": true, "vertical": 5.0}}})),
        ("develop.merge", json!({"settings": {"light": {"exposure": 1.0}}})),
        ("develop.merge", json!({"settings": {"geometry": {"constrain_crop": "sí"}}})),
    ] {
        assert!(recorte::aplicar(&doc, 3000, 2000, orden, &p).is_err(), "{orden} {p}");
    }
    let d = recorte::aplicar(&doc, 3000, 2000, "develop.set", &json!({"control": "geometry.rotate", "value": 7.5}))
        .unwrap();
    assert_eq!(d.develop.geometry.rotate, 7.5);
    assert_eq!(recorte::ORDENES_GEOMETRIA, &["develop.set", "develop.merge", "geometry.guides"]);
    // T034: la óptica también (deforma, y con «Restringir» reencaja el recorte, como en Lightcraft)
    let d =
        recorte::aplicar(&doc, 3000, 2000, "develop.set", &json!({"control": "optics.caRed", "value": 20.0})).unwrap();
    assert_eq!(d.develop.optics.ca_red, 20.0);
}
