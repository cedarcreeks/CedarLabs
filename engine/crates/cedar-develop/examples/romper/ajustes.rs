//! Órdenes de edición al azar, con valores corrientes y disparatados, una detrás de otra sobre la misma foto.
//!
//! Después de cada una se mira lo que no puede fallar nunca: que lo aceptado se pueda guardar y volver a abrir igual, y que se pueda
//! revelar. Lo rechazado, con su motivo, no cambia nada.

use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Material, Session};
use cedar_develop::{apagadas, color_punto, copiar, curva, lineas, manos, mascaras, presets, recorte};
use cedar_engine::pipeline::RenderRequest;
use lightcraft_develop::controls::CONTROLS;
use serde_json::{Value, json};

use crate::Azar;

pub fn sesiones(bien: &[Vec<u8>]) -> Vec<Session> {
    bien.iter().map(|b| Session::from_bytes(b).unwrap()).collect()
}

/// Un número: casi siempre de la foto (0 a 1), y a veces de los que no espera nadie.
fn num(a: &mut Azar) -> f64 {
    match a.hasta(12) {
        0 => *a.de(&[0.0, -0.0, 1.0, -1.0, 0.5, 2.0, 100.0, -100.0, 360.0, 45.0, 90.0]),
        1 => *a.de(&[
            1e-300,
            1e-9,
            1e9,
            -1e9,
            1e300,
            -1e300,
            f64::MAX,
            f64::MIN,
            f64::MIN_POSITIVE,
            65_536.0,
            4_294_967_296.0,
        ]),
        2 => a.uno() * 400.0 - 200.0,
        3 => a.uno() * 4.0 - 2.0,
        _ => a.uno(),
    }
}
/// Lo mismo, y a veces lo que un JSON no puede llevar pero una llamada sí.
fn num_c(a: &mut Azar) -> f64 {
    if a.hasta(40) == 0 { *a.de(&[f64::NAN, f64::INFINITY, f64::NEG_INFINITY]) } else { num(a) }
}
fn punto(a: &mut Azar) -> [f64; 2] {
    [num(a), num(a)]
}
fn valor(a: &mut Azar) -> Value {
    match a.hasta(14) {
        0 => Value::Null,
        1 => json!("x"),
        2 => json!([]),
        3 => json!({}),
        4 => json!(true),
        _ => json!(num(a)),
    }
}
fn puntos(a: &mut Azar) -> Vec<[f64; 2]> {
    let n = *a.de(&[0, 1, 2, 3, 8, 40, 400]);
    (0..n).map(|_| punto(a)).collect()
}

fn forma(a: &mut Azar) -> Value {
    let k = *a.de(&["linear", "radial", "brush", "luminanceRange", "colorRange", "sky", "subject", "nada"]);
    let mut v = json!({"kind": k});
    for c in ["start", "end", "center"] {
        if a.hasta(2) == 0 {
            v[c] = json!(punto(a));
        }
    }
    for c in ["rx", "ry", "angle", "feather", "lo", "hi", "smooth", "range"] {
        if a.hasta(3) == 0 {
            v[c] = valor(a);
        }
    }
    if a.hasta(4) == 0 {
        v["strokes"] =
            json!([{"points": puntos(a), "size": num(a), "feather": num(a), "flow": num(a), "density": num(a)}]);
    }
    if a.hasta(4) == 0 {
        v["samples"] = json!([{"l": num(a), "a": num(a), "b": num(a)}, punto(a), [num(a), num(a), num(a)]]);
    }
    v
}

const LOCALES: [&str; 14] = [
    "exposure",
    "contrast",
    "highlights",
    "shadows",
    "whites",
    "blacks",
    "temp",
    "tint",
    "saturation",
    "texture",
    "clarity",
    "dehaze",
    "sharpness",
    "noise",
];

fn mascara(a: &mut Azar) -> (&'static str, Value) {
    let o = *a.de(mascaras::ORDENES);
    let mut p =
        json!({"id": a.hasta(5), "index": a.hasta(4), "to": a.hasta(6), "name": a.de(&["Uno", "", "🎞️\u{0}", "x"])});
    p["shape"] = forma(a);
    p["op"] = json!(a.de(&["add", "subtract", "intersect", "otra"]));
    p["values"] = Value::Object((0..1 + a.hasta(4)).map(|_| (a.de(&LOCALES).to_string(), valor(a))).collect());
    p["points"] = json!(puntos(a));
    for c in [
        "size", "feather", "flow", "density", "amount", "smooth", "contrast", "shift", "x0", "y0", "x1", "y1", "dx",
        "dy",
    ] {
        if a.hasta(2) == 0 {
            p[c] = valor(a);
        }
    }
    for c in ["continue", "connect", "erase", "autoMask", "invert", "visible", "delete"] {
        if a.hasta(3) == 0 {
            p[c] = json!(a.hasta(2) == 0);
        }
    }
    if a.hasta(3) == 0 {
        p["pressure"] = json!((0..a.hasta(9)).map(|_| num(a)).collect::<Vec<_>>());
    }
    (o, p)
}

fn recorte_de(a: &mut Azar) -> (&'static str, Value) {
    let o = *a.de(&[
        "crop.set",
        "crop.drag",
        "crop.box",
        "crop.straighten",
        "crop.aspect",
        "crop.rotateAspect",
        "crop.reset",
        "photo.rotateLeft",
        "photo.rotateRight",
        "photo.flipHorizontal",
        "photo.flipVertical",
        "develop.set",
        "develop.merge",
        "geometry.guides",
        "nada",
    ]);
    let raros = [json!("16:9"), json!("0:0"), json!("libre"), json!(num(a)), json!([num(a), num(a)])];
    let aspecto = a.de(&raros).clone();
    let p = json!({
        "rect": [num(a), num(a), num(a), num(a)], "angle": num(a), "handle": a.de(&["n", "ne", "move", "sw", "x"]), "x": num(a), "y": num(a),
        "dx": num(a), "dy": num(a), "from": punto(a), "to": punto(a), "aspect": aspecto,
        "x0": num(a), "y0": num(a), "x1": num(a), "y1": num(a), "line": [num(a), num(a), num(a), num(a)],
        "control": a.de(CONTROLS).id, "value": num(a),
        "geometry": {"vertical": num(a), "horizontal": num(a), "rotate": num(a), "aspect": num(a), "scale": num(a), "offset_x": num(a), "offset_y": num(a)},
        "guides": (0..a.hasta(7)).map(|_| json!([num(a), num(a), num(a), num(a)])).collect::<Vec<_>>(),
        "lines": (0..a.hasta(7)).map(|_| json!([num(a), num(a), num(a), num(a)])).collect::<Vec<_>>(),
        "constrain": a.hasta(2) == 0,
    });
    (o, p)
}

/// Una orden al azar sobre `d`. `None`, rechazada.
fn orden(s: &Session, d: &Develop, activa: &mut Option<u32>, a: &mut Azar) -> (String, Option<Develop>) {
    let i = s.info();
    let (w, h) = (i.width, i.height);
    match a.hasta(26) {
        0..=3 => {
            let c = a.de(CONTROLS);
            let v = if a.hasta(4) == 0 { num_c(a) } else { c.min + a.uno() * (c.max - c.min) };
            let mut n = d.clone();
            (format!("{} = {v}", c.id), n.set(c.id, v).ok().map(|()| n))
        }
        4..=8 => {
            let (o, p) = mascara(a);
            let r = mascaras::aplicar(d, w, h, *activa, o, &p);
            if let Ok((_, e)) = &r {
                *activa = *e;
            }
            (format!("{o} {p}"), r.ok().map(|r| r.0))
        }
        9 => {
            let (p, q) = (
                puntos(a),
                json!({"size": num(a), "feather": num(a), "flow": num(a), "autoMask": a.hasta(2) == 0, "name": "P"}),
            );
            let r = manos::pintar(d, w, h, *activa, &p, &q);
            if let Ok((_, e)) = &r {
                *activa = *e;
            }
            (format!("pintar {p:?} {q}"), r.ok().map(|r| r.0))
        }
        10 => {
            let g = manos::Agarre { mascara: a.hasta(5) as u32, parte: a.hasta(3), asa: a.hasta(7) as u8 };
            let t = manos::Arrastre {
                desde: punto(a),
                hasta: [num_c(a), num_c(a)],
                alt: a.hasta(2) == 0,
                mayusculas: a.hasta(2) == 0,
                fino: a.hasta(2) == 0,
            };
            (format!("arrastrar {g:?} {t:?}"), manos::arrastrar(d, w, h, g, t).ok())
        }
        11..=14 => {
            let (o, p) = recorte_de(a);
            (format!("{o} {p}"), recorte::aplicar(d, w, h, o, &p).ok())
        }
        15 => {
            let p = match a.hasta(3) {
                0 => json!({"dibujar": [punto(a), punto(a)]}),
                1 => json!({"mover": {"linea": a.hasta(5), "extremo": a.hasta(3)}, "a": punto(a)}),
                _ => json!({"quitar": a.hasta(5)}),
            };
            (format!("guía {p}"), lineas::gesto(d, w, h, &p).ok())
        }
        16 | 17 => {
            let o = *a.de(&["develop.curve", "curve.reset", "curve.applyPreset", "nada"]);
            let p = json!({"channel": a.de(&["master", "red", "green", "blue", "rgb", "x"]), "points": puntos(a), "name": a.de(&["Linear", "Medium Contrast", ""])});
            (format!("{o} {p}"), curva::aplicar(d, o, &p).ok())
        }
        18 => {
            let o = *a.de(&["pointColor.pick", "pointColor.delete", "develop.targeted", "nada"]);
            let p = json!({"lum": num(a), "chroma": num(a), "hue": num(a), "index": a.hasta(9), "target": a.de(&["hue", "sat", "lum", "x"]), "delta": num(a)});
            (format!("{o} {p}"), color_punto::aplicar(d, o, &p).ok())
        }
        19 => {
            let (o, id) = (
                *a.de(&["section.off", "section.on", "section.reset"]),
                *a.de(&["luz", "color", "curva", "mezcla", "efectos", "detalle", "geometria", "x"]),
            );
            (format!("{o} {id}"), apagadas::aplicar(d, w, h, o, id).ok())
        }
        20 | 21 => {
            let (p, c) = (a.de(&presets::PRESETS), if a.hasta(3) == 0 { num_c(a) } else { a.uno() * 200.0 });
            (format!("preset {} al {c}", p.id), d.with_preset(p.id, c).ok())
        }
        22 => {
            let m =
                *a.de(&[Material::Digital, Material::NegativeBw, Material::NegativeColour, Material::PositiveColour]);
            (format!("material {m:?}"), d.with_material(m).ok())
        }
        23 => {
            let p: Vec<[f64; 2]> = puntos(a).into_iter().take(12).collect();
            let radio = num_c(a);
            (format!("retocar {p:?} con {radio}"), s.retouch(d, &p, radio).ok())
        }
        24 => match a.hasta(7) {
            0 => ("auto luz".into(), s.auto_light(d).ok()),
            1 => ("auto balance".into(), s.auto_balance(d).ok()),
            2 => ("auto mezcla".into(), s.auto_bw_mix(d).ok()),
            3 => ("enderezar solo".into(), s.auto_enderezar(d).ok().map(|r| r.0)),
            4 => {
                let b = num_c(a);
                (format!("medir el negativo, {b}"), s.measure_negative(d, b).ok())
            }
            5 => {
                let (x, y) = (num_c(a), num_c(a));
                (format!("base en {x}, {y}"), s.pick_negative_base(d, x, y).ok())
            }
            _ => {
                let p = json!({"mode": a.de(&["auto", "level", "vertical", "full", "guided", "off", "x"])});
                let r = s.perspectiva(d, &p);
                (format!("perspectiva {p}"), r.ok().and(None))
            }
        },
        _ => {
            let todos: Vec<_> = copiar::GRUPOS.iter().map(|g| g.group).filter(|_| a.hasta(2) == 0).collect();
            let c = num_c(a);
            let r = copiar::paste_at(&Develop::neutral(), d, &todos, c);
            (format!("pegar {todos:?} al {c}"), r.ok().map(|p| p.develop))
        }
    }
}

pub fn caso(abiertas: &[Session], mut a: Azar) -> Result<(), String> {
    let s = &abiertas[a.hasta(abiertas.len())];
    let donde = std::env::var_os("ROMPER_DONDE").is_some();
    let (mut d, mut activa, no) = (Develop::neutral(), None, AtomicBool::new(false));
    for _ in 0..2 + a.hasta(12) {
        let (que, r) = orden(s, &d, &mut activa, &mut a);
        if donde {
            eprintln!("{} {}", if r.is_some() { "sí" } else { "no" }, que.chars().take(1500).collect::<String>());
        }
        let Some(n) = r else { continue };
        let doc = Document::from(n.clone());
        let otra = Document::from_json(&doc.to_json())
            .map_err(|e| format!("MAL se acepta, se guarda y no se vuelve a abrir: {e}"))?;
        if otra != doc {
            return Err("MAL se guarda y vuelve distinto".into());
        }
        d = n;
        let lado = *a.de(&[16, 60, 120, 200]);
        let v = s.render_view(&doc, RenderRequest { max_side: lado, bits: 8, clip_overlay: a.hasta(5) == 0 }, &no);
        v.map_err(|e| format!("MAL se acepta y no se revela: {e}"))?;
    }
    let doc = Document::from(d.clone());
    let _v = s
        .render_view(&doc, RenderRequest { max_side: 120, bits: 8, clip_overlay: false }, &no)
        .map_err(|e| e.to_string())?;
    s.read_point(&d, a.uno(), a.uno()).map_err(|e| format!("MAL no se lee un punto: {e}"))?;
    s.histogram(&doc).map_err(|e| format!("MAL sin histograma: {e}"))?;
    if matches!(d.interpretation.material, Material::NegativeBw | Material::NegativeColour) {
        s.film_density(&d, a.uno(), a.uno()).map_err(|e| format!("MAL la densidad: {e}"))?;
    }
    s.render(&doc, RenderRequest { max_side: 0, bits: 16, clip_overlay: false }, &no)
        .map_err(|e| format!("MAL entera no: {e}"))?;
    Ok(())
}
