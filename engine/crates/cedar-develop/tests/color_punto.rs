//! T081: el color por punto y ajustar arrastrando sobre la foto. Criterio escrito antes (`docs/PENDIENTES.md`, P1–P9).
//!
//! Diferencias con Lightcraft aprobadas, escritas antes de comparar: arrastrar sobre un gris es un error que lo dice (allí mueve la
//! banda que dé el ruido), y el alcance se mide donde actúa el punto y lo demás sale más oscuro.

#[path = "comun/prueba.rs"]
#[allow(dead_code)]
mod prueba;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use cedar_develop::color_punto::{self, ARRASTRES, CONTROLES, Color, Etapa, MAXIMO};
use cedar_develop::documento::Material;
use cedar_develop::{Develop, Document, Interpretation, ORACULO_REV, Session, VIEW_SPACE};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_profile;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use lightcraft_color::perceptual::{lab_to_lch, oklab_from_2020, oklab_to_2020};
use lightcraft_develop::{DevelopSettings, PointColor, controls};
use serde_json::{Value, json};

static NO: AtomicBool = AtomicBool::new(false);

fn tabla() -> Value {
    let t = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/oraculo_color.json"))
        .expect("la tabla del oráculo");
    serde_json::from_str(&t).expect("json")
}

/// Los ajustes de la tabla, en el proceso de hoy (sin él serían del 1).
fn con(ajustes: &Value) -> Develop {
    let d: DevelopSettings = serde_json::from_value(ajustes.clone()).expect("ajustes");
    Develop {
        develop: DevelopSettings { process: lightcraft_develop::Process::V19.version(), ..d },
        ..Develop::neutral()
    }
}

/// La mayor diferencia entre los números de dos JSON de la misma forma (infinita si no lo son).
fn aparte(a: &Value, b: &Value) -> f64 {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap() - y.as_f64().unwrap()).abs(),
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            x.iter().zip(y).map(|(p, q)| aparte(p, q)).fold(0.0, f64::max)
        }
        (Value::Object(x), Value::Object(y)) if x.len() == y.len() => {
            x.iter().map(|(k, p)| y.get(k).map_or(f64::INFINITY, |q| aparte(p, q))).fold(0.0, f64::max)
        }
        _ if a == b => 0.0,
        _ => f64::INFINITY,
    }
}

#[test]
fn p1_las_ordenes_y_el_color_medido_son_los_de_lightcraft() {
    let t = tabla();
    assert_eq!(t["lightcraft"], ORACULO_REV, "la tabla es de otra rev de Lightcraft");
    let mut sesiones: BTreeMap<String, Session> = BTreeMap::new();
    let mut cuenta: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let (mut grises, mut topes, mut dos_bandas) = (0, 0, 0);
    let mut medidas: Vec<(f64, f64, String)> = Vec::new();
    let mut miniatura = 0.0f64;
    for (i, c) in t["casos"].as_array().unwrap().iter().enumerate() {
        let f = c["foto"].as_str().unwrap();
        let s = sesiones.entry(f.into()).or_insert_with(|| Session::open(&ruta(f)).unwrap());
        let mut doc = con(&c["inicial"]);
        for (j, paso) in c["pasos"].as_array().unwrap().iter().enumerate() {
            let (orden, p) = (paso["orden"].as_str().unwrap(), &paso["params"]);
            let quien = format!("caso {i} paso {j} {orden} {p}");
            let suyo_mal = paso["error"].as_bool().unwrap();
            let e = cuenta.entry(orden.to_string()).or_default();
            e.0 += 1;
            e.1 += usize::from(suyo_mal);
            // lo medido por nosotros en la misma foto, abierta con nuestro lector; en una de más de 512 px, contra su cuenta
            // sobre la foto entera, que es donde medimos (sus órdenes usan una miniatura)
            if let Ok(suyo) = serde_json::from_value::<BTreeMap<String, f64>>(paso["entera"].clone()) {
                let etapa = if orden == "pointColor.pick" { Etapa::Punto } else { Etapa::Mezclador };
                let v = s.color_at(&doc, p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap(), etapa).unwrap();
                let color = (v.luz - suyo["lum"]).abs().max((v.croma - suyo["chroma"]).abs());
                let giro = ((v.tono - suyo["hue"] + 180.0).rem_euclid(360.0) - 180.0).abs();
                miniatura = miniatura.max((v.luz - paso["medido"]["lum"].as_f64().unwrap()).abs());
                medidas.push((color, if suyo["chroma"] >= 0.02 { giro } else { 0.0 }, quien.clone()));
            }
            let mut params = p.clone();
            if let Some(m) = paso["medido"].as_object() {
                params.as_object_mut().unwrap().extend(m.clone());
            }
            let r = if orden == "develop.set" {
                let mut d = doc.clone();
                d.set(p["control"].as_str().unwrap(), p["value"].as_f64().unwrap()).map(|()| d)
            } else {
                color_punto::aplicar(&doc, orden, &params)
            };
            let gris = orden == "develop.targeted" && paso["medido"]["chroma"].as_f64().unwrap() < 0.01;
            if gris {
                // la diferencia aprobada: no se mueve y lo dice; se sigue desde lo que dejó Lightcraft
                assert!(r.unwrap_err().to_string().contains("gris"), "{quien}");
                grises += 1;
            } else {
                assert_eq!(r.is_err(), suyo_mal, "{quien}: {:?}", r.as_ref().err());
                if let Ok(d) = r {
                    let v = serde_json::to_value(&d.develop).unwrap();
                    let antes = serde_json::to_value(&doc.develop).unwrap();
                    for k in ["point_colors", "mixer", "bw_mix"] {
                        let toca = if paso[k].is_null() { &antes[k] } else { &paso[k] };
                        assert!(aparte(&v[k], toca) <= 1e-6, "{quien}: {k}\n CedarLabs  {}\n Lightcraft {toca}", v[k]);
                    }
                    if orden == "develop.targeted" {
                        let de = |v: &Value| -> Vec<f64> {
                            let t: BTreeMap<String, BTreeMap<String, f64>> =
                                serde_json::from_value(v["mixer"].clone()).unwrap();
                            let b: BTreeMap<String, f64> = serde_json::from_value(v["bw_mix"].clone()).unwrap();
                            t.into_values().flat_map(BTreeMap::into_values).chain(b.into_values()).collect()
                        };
                        let (a, b) = (de(&antes), de(&v));
                        dos_bandas += usize::from(a.iter().zip(&b).filter(|(x, y)| x != y).count() == 2);
                        topes += usize::from(b.iter().any(|v| v.abs() == 100.0));
                    }
                }
            }
            // y se sigue desde lo que dejó Lightcraft
            for (k, v) in
                [("point_colors", &paso["point_colors"]), ("mixer", &paso["mixer"]), ("bw_mix", &paso["bw_mix"])]
            {
                if !v.is_null() {
                    match k {
                        "point_colors" => doc.develop.point_colors = serde_json::from_value(v.clone()).unwrap(),
                        "mixer" => doc.develop.mixer = serde_json::from_value(v.clone()).unwrap(),
                        _ => doc.develop.bw_mix = serde_json::from_value(v.clone()).unwrap(),
                    }
                }
            }
        }
    }
    medidas.sort_by(|a, b| a.0.total_cmp(&b.0));
    let giro = medidas.iter().map(|m| m.1).fold(0.0, f64::max);
    let peor = medidas.last().unwrap();
    println!("{cuenta:?}; {grises} grises, {topes} en un tope, {dos_bandas} con dos bandas");
    println!("{} colores medidos: el peor a {:.6}, {giro:.4}° ({})", medidas.len(), peor.0, peor.2);
    println!("contra lo que miden sus órdenes, en la miniatura: a {miniatura:.6} de luz");
    assert!(peor.0 <= 1e-3 && giro <= 0.5, "el peor a {} y {giro}°: {}", peor.0, peor.2);
    // que la tabla juzga de verdad
    assert!(cuenta["pointColor.pick"].0 >= 300 && cuenta["pointColor.pick"].1 >= 10, "{cuenta:?}");
    assert!(cuenta["pointColor.delete"].0 >= 50 && cuenta["pointColor.delete"].1 >= 10, "{cuenta:?}");
    assert!(cuenta["develop.targeted"].0 >= 150 && grises >= 20 && topes >= 10 && dos_bandas >= 80, "{cuenta:?}");
}

fn ruta(f: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures")).join(f)
}

const LADO: usize = 32;
/// 12 tonos × 4 cromas y dos filas de grises, en OkLCh.
const COLUMNAS: usize = 12;
const FILAS: usize = 6;

fn casilla(i: usize) -> [f64; 3] {
    let (x, y) = (i % COLUMNAS, i / COLUMNAS);
    if y >= 4 {
        return [0.15 + 0.7 * (i - 4 * COLUMNAS) as f64 / (2 * COLUMNAS - 1) as f64, 0.0, 0.0];
    }
    [[0.45, 0.6, 0.6, 0.75][y], [0.05, 0.04, 0.09, 0.06][y], 30.0 * x as f64 + 7.5 * y as f64]
}

fn a_oklch(rec: [f32; 3]) -> [f64; 3] {
    let [l, c, h] = lab_to_lch(oklab_from_2020(rec));
    [l as f64, c as f64, (h as f64).to_degrees().rem_euclid(360.0)]
}

/// La carta: cada casilla, lisa.
fn carta() -> Session {
    let m = lightcraft_color::REC2020.to_space(&lightcraft_color::SRGB).to_f32();
    let colores: Vec<[u16; 3]> = (0..COLUMNAS * FILAS)
        .map(|i| {
            let [l, c, h] = casilla(i);
            let (s, k) = h.to_radians().sin_cos();
            let rec = oklab_to_2020([l as f32, (c * k) as f32, (c * s) as f32]);
            std::array::from_fn(|r| {
                let v: f64 = (0..3).map(|j| (m[r][j] * rec[j]) as f64).sum();
                assert!((0.0..=1.0).contains(&v), "la casilla {i} no cabe en sRGB");
                (prueba::srgb_codificar(v) * 65535.0).round() as u16
            })
        })
        .collect();
    let (w, h) = (COLUMNAS * LADO, FILAS * LADO);
    let datos = (0..w * h)
        .flat_map(|p| {
            let [r, g, b] = colores[(p / w / LADO) * COLUMNAS + p % w / LADO];
            [r, g, b, u16::MAX]
        })
        .collect();
    let buf = RenderBuffer { width: w as u32, height: h as u32, channels: 4, data: RenderData::U16(datos) };
    Session::from_bytes(&encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap()
}

/// El centro de una casilla en la vista, de 0 a 1.
fn centro(i: usize) -> (f64, f64) {
    ((((i % COLUMNAS) as f64) + 0.5) / COLUMNAS as f64, ((i / COLUMNAS) as f64 + 0.5) / FILAS as f64)
}

fn revelar16(s: &Session, d: &Develop) -> Vec<u16> {
    let req = RenderRequest { max_side: 0, bits: 16, clip_overlay: false };
    let RenderData::U16(v) = s.render(&Document::from(d.clone()), req, &NO).unwrap().buffer.data else { panic!() };
    v
}

fn revelar8(s: &Session, d: &Develop) -> Vec<u8> {
    let req = RenderRequest { max_side: 0, bits: 8, clip_overlay: false };
    let RenderData::U8(v) = s.render(&Document::from(d.clone()), req, &NO).unwrap().buffer.data else { panic!() };
    v
}

/// Lo que sale en cada casilla (su centro), en OkLCh.
fn casillas(v: &[u16]) -> Vec<[f64; 3]> {
    let m = VIEW_SPACE.rgb_space().to_space(&lightcraft_color::REC2020).to_f32();
    (0..COLUMNAS * FILAS)
        .map(|i| {
            let p = ((i / COLUMNAS * LADO + LADO / 2) * COLUMNAS * LADO + i % COLUMNAS * LADO + LADO / 2) * 4;
            let lin: [f64; 3] = std::array::from_fn(|c| prueba::srgb_decodificar(v[p + c] as f64 / 65535.0));
            a_oklch(std::array::from_fn(|r| (0..3).map(|j| m[r][j] as f64 * lin[j]).sum::<f64>() as f32))
        })
        .collect()
}

fn coger(s: &Session, d: &Develop, i: usize) -> Develop {
    let (x, y) = centro(i);
    let c = s.color_at(d, x, y, Etapa::Punto).unwrap();
    color_punto::aplicar(d, "pointColor.pick", &c.json()).unwrap()
}

fn poner(d: &Develop, i: usize, v: &[(&str, f64)]) -> Develop {
    let mut d = d.clone();
    for (campo, v) in v {
        d.set(&format!("pointColor.{i}.{campo}"), *v).unwrap();
    }
    d
}

fn giro(a: f64, b: f64) -> f64 {
    (a - b + 180.0).rem_euclid(360.0) - 180.0
}

#[test]
fn p2_coger_un_color_no_cambia_la_foto_y_p3_mueve_ese_y_no_los_demas() {
    let s = carta();
    let base = Develop::neutral();
    let antes = revelar16(&s, &base);
    let de = casillas(&antes);
    let mut quietas = 0;
    for i in (0..4 * COLUMNAS).step_by(5).chain([4 * COLUMNAS + 8]) {
        let d = coger(&s, &base, i);
        let p = d.develop.point_colors[0];
        let c = casilla(i);
        assert!((p.lum - c[0]).abs() < 2e-3 && (p.chroma - c[1]).abs() < 2e-3, "casilla {i}: cogió {p:?} de {c:?}");
        if c[1] > 0.0 {
            assert!(giro(p.hue, c[2]).abs() < 1.0, "casilla {i}: cogió {p:?} de {c:?}");
        }
        assert!(revelar16(&s, &d) == antes, "casilla {i}: coger un color cambió la foto");
        let movido = poner(&d, 0, &[("hueShift", 60.0), ("satShift", -50.0), ("lumShift", 40.0)]);
        let v = casillas(&revelar16(&s, &movido));
        // el cogido: 0,3 rad más de tono, la mitad de croma y 0,08 más de luz
        assert!((v[i][0] - de[i][0] - 0.08).abs() < 4e-3, "casilla {i}: la luz va de {} a {}", de[i][0], v[i][0]);
        assert!((v[i][1] - de[i][1] * 0.5).abs() < 2e-3, "casilla {i}: el croma va de {} a {}", de[i][1], v[i][1]);
        if c[1] > 0.0 {
            let g = giro(v[i][2], de[i][2]);
            assert!((g - 0.3f64.to_degrees()).abs() < 1.5, "casilla {i}: el tono gira {g}°");
        }
        // los demás: con el alcance de fábrica, un punto llega a ±(0,4 rad; 0,08 de croma; 0,25 de luz)
        for j in 0..COLUMNAS * FILAS {
            let k = casilla(j);
            let tono = c[1] < 0.02 || (k[1] > 0.005 && giro(k[2], c[2]).abs() < 23.0);
            if tono && (k[1] - c[1]).abs() < 0.081 && (k[0] - c[0]).abs() < 0.251 {
                continue;
            }
            quietas += 1;
            let lejos = (0..3).map(|n| (v[j][n] - de[j][n]).abs()).take(2).fold(0.0, f64::max);
            assert!(lejos < 2e-4, "casilla {i}: también movió la {j} ({k:?}), de {:?} a {:?}", de[j], v[j]);
            if c[1] >= 0.02 && k[1] == 0.0 {
                assert!(v[j][1] < 1e-3, "casilla {i}: tiñó el gris {j}");
            }
        }
    }
    println!("{quietas} casillas que no podían moverse");
    assert!(quietas > 300);
}

/// Lo que va detrás del color por punto, con un punto ya movido delante: la imagen acabada ya no tiene los colores que él ve.
fn detras() -> Vec<(&'static str, Value)> {
    vec![
        ("nada", json!({})),
        ("viveza y saturación", json!({"color": {"vibrance": 80.0, "saturation": 45.0}})),
        ("apagado", json!({"color": {"vibrance": -50.0, "saturation": -40.0}})),
        (
            "tonos",
            json!({"grading": {"global": {"hue": 220.0, "sat": 60.0, "lum": 0.0}, "highlights": {"hue": 40.0, "sat": 70.0, "lum": 10.0}}}),
        ),
        (
            "mezclador",
            json!({"mixer": {"blue": {"hue": 90.0, "sat": 60.0, "lum": 40.0}, "red": {"hue": -80.0, "sat": 0.0, "lum": 0.0}}}),
        ),
        (
            "otro punto delante",
            json!({"point_colors": [{"lum": 0.6, "chroma": 0.08, "hue": 60.0, "hue_shift": 100.0, "sat_shift": 60.0, "range": 90.0}]}),
        ),
        (
            "uno sin mover y otro delante",
            json!({"point_colors": [
            {"lum": 0.6, "chroma": 0.08, "hue": 200.0},
            {"lum": 0.6, "chroma": 0.08, "hue": 240.0, "hue_shift": -100.0, "range": 80.0}]}),
        ),
    ]
}

#[test]
fn p4_lo_que_se_ensena_como_alcanzado_es_lo_que_se_mueve() {
    let s = carta();
    let (mut apagados, mut movidos) = (0usize, 0usize);
    for (nombre, ajustes) in detras() {
        for (n, i) in [2usize, 9, 17, 31, 44, 4 * COLUMNAS + 10].into_iter().enumerate() {
            let sin = con(&ajustes);
            let d = coger(&s, &sin, i);
            let k = d.develop.point_colors.len() - 1;
            let d = poner(&d, k, &[("range", [50.0, 20.0, 90.0][n % 3]), ("hueRange", [50.0, 100.0][n % 2])]);
            let como_es = revelar8(&s, &d);
            // y con el punto ya movido se ve lo mismo: lo que alcanza, no lo que hace
            let movido = poner(&d, k, &[("hueShift", 100.0), ("lumShift", 100.0)]);
            let vista = |d: &Develop| {
                let r = s.render_alcance(&Document::from(d.clone()), k, 0, &NO).unwrap();
                let RenderData::U8(v) = r.buffer.data else { panic!() };
                v
            };
            let alcance = vista(&d);
            assert!(vista(&movido) == alcance, "{nombre}, casilla {i}: el alcance cambia al mover el punto");
            let mut cambio = vec![0u8; como_es.len() / 4];
            for m in [
                &[("hueShift", 100.0)][..],
                &[("satShift", -100.0)],
                &[("satShift", 100.0)],
                &[("lumShift", 100.0)],
                &[("lumShift", -100.0)],
                &[("variance", 100.0)],
            ] {
                let v = revelar8(&s, &poner(&d, k, m));
                for (c, (a, b)) in cambio.iter_mut().zip(como_es.chunks(4).zip(v.chunks(4))) {
                    *c = (0..3).map(|j| a[j].abs_diff(b[j])).max().unwrap().max(*c);
                }
            }
            for (p, c) in cambio.iter().enumerate() {
                let (a, b) = (&alcance[p * 4..p * 4 + 3], &como_es[p * 4..p * 4 + 3]);
                let gris = (0.229 * b[0] as f64 + 0.6917 * b[1] as f64 + 0.0793 * b[2] as f64) * 0.45;
                let apagado = a.iter().all(|v| (*v as f64 - gris).abs() <= 1.0);
                if apagado {
                    apagados += 1;
                    assert!(*c <= 1, "{nombre}, casilla {i}: el píxel {p} sale apagado y cambia {c} niveles");
                } else if *c > 8 {
                    movidos += 1;
                }
                assert!(*c <= 8 || !apagado, "{nombre}, casilla {i}: el píxel {p} cambia {c} niveles y sale apagado");
            }
            // lo cogido sale como es
            let (x, y) = centro(i);
            let p =
                ((y * (FILAS * LADO) as f64) as usize * COLUMNAS * LADO + (x * (COLUMNAS * LADO) as f64) as usize) * 4;
            assert_eq!(&alcance[p..p + 3], &como_es[p..p + 3], "{nombre}, casilla {i}");
        }
    }
    println!("{apagados} píxeles apagados y {movidos} que se mueven");
    assert!(apagados > 1_000_000 && movidos > 50_000);
}

#[test]
fn p5_caben_ocho_y_un_color_imposible_no_se_acepta() {
    let s = carta();
    let mut d = Develop::neutral();
    for i in 0..MAXIMO {
        d = coger(&s, &d, i);
    }
    let c = s.color_at(&d, 0.5, 0.5, Etapa::Punto).unwrap();
    let e = color_punto::aplicar(&d, "pointColor.pick", &c.json()).unwrap_err().to_string();
    assert!(e.contains("ya hay 8 colores cogidos"), "{e}");
    let ida = Document::from(d.clone()).to_json();
    assert_eq!(Document::from_json(&ida).unwrap(), Document::from(d.clone()));
    let mut mas = d.clone();
    mas.develop.point_colors.push(PointColor::default());
    assert!(Document::from_json(&Document::from(mas).to_json()).is_err(), "nueve colores");
    for (k, v) in [("lum", -0.1), ("chroma", -0.01), ("chroma", 3.0), ("hue", 400.0), ("hue", -1.0), ("lum", 9.0)] {
        let mut j: Value = serde_json::from_str(&ida).unwrap();
        j["develop"]["point_colors"][3][k] = v.into();
        assert!(Document::from_json(&j.to_string()).is_err(), "{k} = {v}");
    }
    for p in [json!({}), json!({"lum": 0.5, "chroma": 0.1}), json!({"lum": 0.5, "chroma": -0.1, "hue": 3.0})] {
        assert!(color_punto::aplicar(&Develop::neutral(), "pointColor.pick", &p).is_err(), "{p}");
    }
    for p in [json!({}), json!({"index": 8}), json!({"index": -1}), json!({"index": 0.5})] {
        assert!(color_punto::aplicar(&d, "pointColor.delete", &p).is_err(), "{p}");
    }
    // quitar uno deja los demás en su sitio
    let q = color_punto::aplicar(&d, "pointColor.delete", &json!({"index": 2})).unwrap();
    let (a, b) = (&d.develop.point_colors, &q.develop.point_colors);
    assert!(b.len() == 7 && b[..2] == a[..2] && b[2..] == a[3..]);
    assert!(color_punto::aplicar(&d, "pointColor.mover", &json!({})).is_err());
    for (x, y) in [(-0.1, 0.5), (0.5, 1.1), (f64::NAN, 0.5)] {
        assert!(s.color_at(&d, x, y, Etapa::Punto).is_err());
    }
    assert!(s.render_alcance(&Document::from(d), 8, 0, &NO).is_err());
}

#[test]
fn p6_que_se_ofrece_segun_el_material_y_el_blanco_y_negro() {
    let d = {
        let mut d = Develop::neutral();
        d.develop.point_colors = vec![PointColor { lum: 0.6, chroma: 0.1, hue: 30.0, ..Default::default() }];
        poner(&d, 0, &[("lumShift", 50.0)])
    };
    let v: Value = serde_json::from_str(&color_punto::vista_json(&d)).unwrap();
    let p = &v["puntos"][0];
    assert_eq!((v["maximo"].as_u64(), v["motivo"].is_null(), p["neutro"].as_bool()), (Some(8), true, Some(false)));
    // la muestra es el color cogido, y al lado cómo queda (más claro)
    let suma = |k: &str| p[k].as_array().unwrap().iter().map(|c| c.as_f64().unwrap()).sum::<f64>();
    assert!(suma("queda") > suma("color") + 0.1, "{p}");
    let c: Vec<f64> = serde_json::from_value(p["color"].clone()).unwrap();
    assert!(c[0] > c[1] && c[1] > c[2], "un naranja: {c:?}");
    // cada control es uno del motor, con su rango y sin repetir; y están todos los que tiene un punto
    let suyos: Vec<&str> = controls::INDEXED.iter().filter_map(|c| c.id.strip_prefix("pointColor.")).collect();
    let mut nuestros: Vec<&str> = CONTROLES.iter().map(|c| c.0).collect();
    nuestros.sort_unstable();
    let mut todos = suyos.clone();
    todos.sort_unstable();
    assert_eq!(nuestros, todos);
    for c in p["controles"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        let mut x = d.clone();
        for v in [c["min"].as_f64().unwrap(), c["max"].as_f64().unwrap()] {
            x.set(id, v).unwrap();
            assert_eq!(x.get(id).unwrap(), v);
        }
        assert!(x.set(id, c["max"].as_f64().unwrap() + 1.0).is_err());
    }
    let mut bn = d.clone();
    bn.develop.treatment = lightcraft_develop::Treatment::Bw;
    let v: Value = serde_json::from_str(&color_punto::vista_json(&bn)).unwrap();
    assert!(v["motivo"].as_str().unwrap().contains("blanco y negro"));
    let s = carta();
    assert!(s.render_alcance(&Document::from(bn.clone()), 0, 0, &NO).is_err());
    // y es verdad: en blanco y negro el punto no cambia nada
    let mut sin = bn.clone();
    sin.develop.point_colors.clear();
    assert!(revelar16(&s, &bn) == revelar16(&s, &sin));
    // en un negativo B/N no se ofrece ni se puede; en uno en color, sí
    let secciones = |m| -> Vec<Value> { serde_json::from_str(&cedar_develop::inspector::inspector_json(m)).unwrap() };
    let tiene = |m| secciones(m).iter().any(|s| s["id"] == "puntos" && s["porElRecorte"].is_null());
    assert!(tiene(Material::Digital) && tiene(Material::NegativeColour) && !tiene(Material::NegativeBw));
    let neg = Develop {
        interpretation: Interpretation { material: Material::NegativeBw, ..Develop::neutral().interpretation },
        ..Develop::neutral()
    };
    let c = json!({"lum": 0.5, "chroma": 0.1, "hue": 30.0, "target": "sat", "delta": 5.0});
    for orden in ["pointColor.pick", "develop.targeted"] {
        assert!(color_punto::aplicar(&neg, orden, &c).unwrap_err().to_string().contains("gris"), "{orden}");
    }
}

#[test]
fn p7_arrastrar_va_y_vuelve_y_dice_que_bandas_mueve() {
    let d = con(&json!({"mixer": {"red": {"hue": 10.0, "sat": -20.0, "lum": 5.0}}}));
    let mut veces = 0;
    for tono in (0..360).step_by(7) {
        let c = Color { luz: 0.6, croma: 0.1, tono: tono as f64 };
        for que in ARRASTRES {
            let b = color_punto::bandas(&d, que, c).unwrap();
            assert!((1..=2).contains(&b.len()) && b.iter().any(|(_, k)| *k == 1.0), "{tono}° {que}: {b:?}");
            assert!(b.iter().all(|(id, k)| id.ends_with(que) && (0.05..=1.0).contains(k)));
            let p = |delta: f64| {
                let mut v = c.json();
                v["target"] = que.into();
                v["delta"] = delta.into();
                v
            };
            let mas = color_punto::aplicar(&d, "develop.targeted", &p(30.0)).unwrap();
            for (id, k) in &b {
                assert!((mas.get(id).unwrap() - d.get(id).unwrap() - 30.0 * k).abs() < 1e-9, "{tono}° {id}");
            }
            let vuelta = color_punto::aplicar(&mas, "develop.targeted", &p(-30.0)).unwrap();
            for c in controls::CONTROLS.iter().filter(|c| c.id.starts_with("mixer.")) {
                assert!((vuelta.get(c.id).unwrap() - d.get(c.id).unwrap()).abs() < 1e-9, "{tono}° {}", c.id);
            }
            veces += 1;
        }
    }
    assert!(veces > 150);
    let gris = Color { luz: 0.6, croma: 0.004, tono: 30.0 };
    assert!(color_punto::bandas(&d, "sat", gris).unwrap_err().to_string().contains("gris"));
    assert!(color_punto::bandas(&d, "curve", Color { croma: 0.1, ..gris }).is_err());
}

#[test]
#[ignore = "mide tiempos: `cargo test --release -- --ignored --nocapture p8`"]
fn p8_lo_que_cuesta() {
    let (w, h) = (6000usize, 4000usize);
    let datos: Vec<u16> = (0..w * h)
        .flat_map(|i| [(i % w * 10) as u16, (i / w * 15) as u16, ((i * 7) % 65536) as u16, u16::MAX])
        .collect();
    let buf = RenderBuffer { width: w as u32, height: h as u32, channels: 4, data: RenderData::U16(datos) };
    let s = Session::from_bytes(&encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap();
    let p95 = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        (v[v.len() / 2], v[v.len() * 95 / 100])
    };
    let ms = |f: &mut dyn FnMut()| {
        let t = Instant::now();
        f();
        t.elapsed().as_secs_f64() * 1e3
    };
    let mut d = Develop::neutral();
    let coger = |s: &Session, d: &Develop, x: f64, y: f64| {
        let c = s.color_at(d, x, y, Etapa::Punto).unwrap();
        color_punto::aplicar(d, "pointColor.pick", &c.json()).unwrap()
    };
    let cogidas: Vec<f64> = (0..20)
        .map(|i| ms(&mut || drop(std::hint::black_box(coger(&s, &Develop::neutral(), i as f64 / 20.0, 0.4)))))
        .collect();
    for i in 0..MAXIMO {
        d = coger(&s, &d, (i as f64 + 0.5) / 8.0, 0.3);
    }
    let mover: Vec<f64> = (0..200)
        .map(|i| {
            ms(&mut || {
                let c = poner(&d, 7, &[("hueShift", i as f64 - 100.0)]);
                std::hint::black_box((Document::from(c.clone()).to_json(), color_punto::vista_json(&c)));
            })
        })
        .collect();
    let doc = Document::from(poner(&d, 0, &[("hueShift", 40.0)]));
    for lado in [800, 1600, 2560] {
        let alcance: Vec<f64> =
            (0..8).map(|_| ms(&mut || drop(s.render_alcance(&doc, 7, lado, &NO).unwrap()))).collect();
        println!("alcance a {lado}: {:?}", p95(alcance));
    }
    println!("24 Mpx, mediana y p95 en ms: coger {:?}, mover {:?}", p95(cogidas), p95(mover));
    // un paso de un deslizador en la vista de 2.560, por la GPU: sin puntos, con uno y con ocho
    s.set_gpu(true);
    for n in [0, 1, MAXIMO] {
        let mut base = d.clone();
        base.develop.point_colors.truncate(n);
        for (que, campo) in [("la exposición", None), ("el último punto", n.checked_sub(1))] {
            if que == "el último punto" && campo.is_none() {
                continue;
            }
            let base = (0..n).fold(base.clone(), |b, i| poner(&b, i, &[("satShift", 30.0)]));
            let pasos: Vec<f64> = (0..60)
                .map(|i| {
                    let mut b = base.clone();
                    match campo {
                        Some(k) => b = poner(&b, k, &[("hueShift", 5.0 + i as f64)]),
                        None => b.set("light.exposure", i as f64 / 100.0).unwrap(),
                    }
                    let doc = Document::from(b);
                    ms(&mut || {
                        drop(
                            s.render(&doc, RenderRequest { max_side: 2560, bits: 8, clip_overlay: false }, &NO)
                                .unwrap(),
                        )
                    })
                })
                .skip(5)
                .collect();
            println!("vista de 2.560 con {n} puntos, moviendo {que}: {:?}", p95(pasos));
        }
    }
    println!("GPU: {} vistas, {:?}", s.stats().gpu_renders, s.stats().gpu_fallback);
}
