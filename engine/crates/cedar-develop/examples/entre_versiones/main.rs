//! La misma foto con dos versiones de Lightcraft (T073, criterio L1): los documentos se escriben una vez con el código viejo y se
//! revelan con los dos árboles; `scripts/entre_versiones.py` enfrenta los píxeles.
//!
//! ```text
//! entre_versiones documentos SEMILLA AZAR FOTO…  > docs.jsonl   (con el árbol viejo)
//! entre_versiones revelar docs.jsonl cpu|cpu8|gpu LADO          (con los dos: tramas por la salida estándar)
//! entre_versiones medidas FOTO…                                 (lo que miden las órdenes automáticas, en JSON)
//! ```
//!
//! Una trama es una línea JSON con su descripción y su tamaño, y detrás los píxeles: RGB de 16 bits por la CPU («cpu»), RGBX de 8 por ella («cpu8»)
//! y por la GPU.

use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::atomic::AtomicBool;

use cedar_develop::{DEFAULT_BORDER, Develop, Document, Material, Session, inspector, presets};
use cedar_develop::{color_punto, curva, mascaras, recorte};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use lightcraft_develop::controls::CONTROLS;
use serde_json::{Value, json};

struct Azar(u64);

impl Azar {
    fn n(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn hasta(&mut self, n: usize) -> usize {
        (self.n() % n.max(1) as u64) as usize
    }
    fn uno(&mut self) -> f64 {
        (self.n() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn entre(&mut self, a: f64, b: f64) -> f64 {
        a + self.uno() * (b - a)
    }
    fn de<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.hasta(v.len())]
    }
}

/// Los documentos de partida de una foto: tal cual, y la conversión medida que le toque por su nombre.
fn partidas(s: &Session, foto: &str) -> Vec<(&'static str, Develop)> {
    let nombre = Path::new(foto).file_name().unwrap().to_string_lossy().to_lowercase();
    let negativo = |m: Material| s.measure_negative(&Develop::neutral().with_material(m).unwrap(), DEFAULT_BORDER);
    let mut v = vec![];
    if nombre.starts_with("bn_") || nombre.contains("negativo_bn") {
        v.push(("negativo B/N", negativo(Material::NegativeBw).unwrap()));
    } else if nombre.starts_with("dia_") || nombre.contains("negativo_color") {
        let d = negativo(Material::NegativeColour).unwrap();
        if let Ok(c) = s.with_lab_print(&d) {
            v.push(("negativo color, copia de laboratorio", c));
        }
        v.push(("negativo color", d));
    } else {
        v.push(("digital", Develop::neutral()));
        let positiva = Develop::neutral().with_material(Material::PositiveColour).unwrap();
        v.push(("diapositiva", s.measure_slide(&positiva, DEFAULT_BORDER).unwrap_or(positiva)));
    }
    v
}

fn curva_de(a: &mut Azar) -> Value {
    let n = 1 + a.hasta(4);
    let mut p: Vec<[f64; 2]> = vec![[0.0, a.entre(0.0, 0.1)], [1.0, a.entre(0.85, 1.0)]];
    p.extend((1..=n).map(|i| {
        let x = i as f64 / (n + 1) as f64;
        [x, (x + a.entre(-0.15, 0.15)).clamp(0.0, 1.0)]
    }));
    p.sort_by(|x, y| x[0].total_cmp(&y[0]));
    json!({"channel": a.de(&["master", "red", "green", "blue"]), "points": p})
}

fn trazo(a: &mut Azar) -> Value {
    let n = 2 + a.hasta(40);
    let (x0, y0, x1, y1) = (a.uno(), a.uno(), a.uno(), a.uno());
    let puntos: Vec<[f64; 2]> = (0..n)
        .map(|i| i as f64 / (n - 1) as f64)
        .map(|t| [x0 + (x1 - x0) * t, (y0 + (y1 - y0) * t + 0.05 * (t * 9.0).sin()).clamp(0.0, 1.0)])
        .collect();
    let mut p = json!({
        "points": puntos, "size": a.entre(0.01, 0.2), "feather": a.entre(0.0, 100.0), "flow": a.entre(10.0, 100.0),
        "density": a.entre(30.0, 100.0), "erase": a.hasta(6) == 0, "autoMask": a.hasta(4) == 0,
    });
    if a.hasta(3) == 0 {
        p["pressure"] = json!((0..n).map(|_| a.entre(0.1, 1.0)).collect::<Vec<_>>());
    }
    p
}

fn forma(a: &mut Azar) -> Value {
    match a.hasta(4) {
        0 => json!({"kind": "linear", "start": [a.uno(), a.uno()], "end": [a.uno(), a.uno()]}),
        1 => json!({"kind": "radial", "center": [a.uno(), a.uno()], "rx": a.entre(0.05, 0.5), "ry": a.entre(0.05, 0.5),
            "angle": a.entre(-90.0, 90.0), "feather": a.entre(0.0, 100.0)}),
        2 => {
            let lo = a.entre(0.0, 0.6);
            json!({"kind": "luminanceRange", "lo": lo, "hi": lo + a.entre(0.1, 0.4), "loFeather": a.entre(0.0, 0.3), "hiFeather": a.entre(0.0, 0.3)})
        }
        _ => json!({"kind": "colorRange", "refine": a.entre(5.0, 100.0),
            "samples": [[a.entre(0.2, 0.8), a.entre(-0.1, 0.1), a.entre(-0.1, 0.1)]]}),
    }
}

/// Una máscara con sus partes y sus ajustes. Lo que una orden no acepta se deja sin poner.
fn mascara(d: &Develop, w: u32, h: u32, a: &mut Azar) -> Develop {
    let (mut d, mut id) = (d.clone(), None);
    let mut haz = |d: &mut Develop, o: &str, p: Value| {
        if let Ok((n, e)) = mascaras::aplicar(d, w, h, id, o, &p) {
            (*d, id) = (n, e);
        }
    };
    if a.hasta(2) == 0 {
        haz(&mut d, "mask.add", forma(a));
    }
    for _ in 0..a.hasta(4) {
        haz(&mut d, "mask.brushStroke", trazo(a));
    }
    if a.hasta(3) == 0 {
        let mut p = forma(a);
        p["op"] = json!(a.de(&["add", "subtract", "intersect"]));
        haz(&mut d, "mask.addComponent", p);
    }
    if a.hasta(4) == 0 {
        haz(&mut d, "mask.invert", json!({}));
    }
    if a.hasta(4) == 0 {
        haz(&mut d, "mask.refine", json!({"value": a.entre(10.0, 100.0)}));
    }
    let v: serde_json::Map<String, Value> = (0..1 + a.hasta(4))
        .map(|_| *a.de(mascaras::CONTROLES))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|c| (c.id.to_string(), json!(a.entre(c.min, c.max) * 0.6)))
        .collect();
    haz(&mut d, "mask.adjust", json!({"values": v}));
    d
}

fn mover(d: &mut Develop, cuantos: usize, fuerza: f64, a: &mut Azar) {
    for _ in 0..cuantos {
        let c = a.de(CONTROLS);
        let hacia = a.entre(c.min, c.max);
        // los que no son de su material no se ponen
        let _ = d.set(c.id, c.default + (hacia - c.default) * fuerza);
    }
}

fn al_azar(base: &Develop, w: u32, h: u32, a: &mut Azar) -> Develop {
    let mut d = base.clone();
    if a.hasta(4) == 0 {
        d = d.with_profile(a.de(inspector::PERFILES).id).unwrap_or(d);
    }
    if a.hasta(5) == 0 {
        d = d.with_bw(true).unwrap_or(d);
    }
    let cuantos = 5 + a.hasta(35);
    let fuerza = *a.de(&[0.2, 0.5, 1.0]);
    mover(&mut d, cuantos, fuerza, a);
    for _ in 0..a.hasta(3) {
        d = curva::aplicar(&d, "develop.curve", &curva_de(a)).unwrap_or(d);
    }
    for _ in 0..a.hasta(3) {
        let p = json!({"lum": a.entre(0.2, 0.9), "chroma": a.entre(0.02, 0.2), "hue": a.entre(0.0, 360.0)});
        d = color_punto::aplicar(&d, "pointColor.pick", &p).unwrap_or(d);
        let i = d.develop.point_colors.len().saturating_sub(1);
        for campo in ["hue", "sat", "lum", "variance", "range"] {
            let _ = d.set(&format!("pointColor.{i}.{campo}"), a.entre(-60.0, 60.0));
        }
    }
    for _ in 0..a.hasta(4) {
        d = mascara(&d, w, h, a);
    }
    if a.hasta(4) == 0 {
        let p = json!({"angle": a.entre(-8.0, 8.0), "aspect": a.de(&["1:1", "3:2", "16:9"])});
        d = recorte::aplicar(&d, w, h, "crop.set", &p).unwrap_or(d);
    }
    if a.hasta(5) == 0 {
        d = d.with_preset(presets::todos().nth(a.hasta(47)).unwrap().id, 100.0).unwrap_or(d);
    }
    d
}

fn documentos(semilla: u64, cuantos: usize, fotos: &[String]) {
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for (f, foto) in fotos.iter().enumerate() {
        let s = Session::open(Path::new(foto)).unwrap();
        let (w, h) = (s.info().width, s.info().height);
        let mut poner = |que: String, d: &Develop| {
            assert!(d.validate().is_ok(), "{que}");
            let j = json!({"foto": foto, "que": que, "doc": d.to_json()});
            writeln!(out, "{j}").unwrap();
        };
        for (p, (nombre, base)) in partidas(&s, foto).into_iter().enumerate() {
            let mut a = Azar(semilla.wrapping_mul(1_000_003).wrapping_add((f * 16 + p) as u64));
            // con todo algo movido, para que actúe lo que depende de otro control
            let mut movido = base.clone();
            for c in CONTROLS.iter().filter(|c| !c.id.starts_with("crop.")) {
                let _ = movido.set(c.id, c.default + (a.entre(c.min, c.max) - c.default) * 0.25);
            }
            poner(format!("{nombre}: tal cual"), &base);
            poner(format!("{nombre}: todo movido"), &movido);
            for (de, d0) in [("", &base), (" con todo movido", &movido)] {
                for c in CONTROLS {
                    for (que, v) in [("al máximo", c.max), ("al mínimo", c.min)] {
                        let mut d = d0.clone();
                        if v != c.default && d.set(c.id, v).is_ok() && d != *d0 {
                            poner(format!("{nombre}: {} {que}{de}", c.id), &d);
                        }
                    }
                }
            }
            for perfil in inspector::PERFILES {
                for bn in [false, true] {
                    let d = base.with_profile(perfil.id).and_then(|d| if bn { d.with_bw(true) } else { Ok(d) });
                    if let Ok(d) = d {
                        poner(format!("{nombre}: perfil {}{}", perfil.id, if bn { " en B/N" } else { "" }), &d);
                    }
                }
            }
            if let Ok(d) = movido.with_bw(true) {
                poner(format!("{nombre}: todo movido, en B/N"), &d);
            }
            for x in presets::todos() {
                poner(format!("{nombre}: preset {}", x.id), &base.with_preset(x.id, 100.0).unwrap());
            }
            for k in 0..cuantos {
                poner(format!("{nombre}: al azar {k}"), &al_azar(&base, w, h, &mut a));
            }
        }
    }
}

fn revelar(lista: &str, motor: &str, lado: u32) {
    let (gpu, bits) = (motor == "gpu", if motor == "cpu" { 16 } else { 8 });
    let mut out = std::io::BufWriter::with_capacity(1 << 20, std::io::stdout().lock());
    let no = AtomicBool::new(false);
    let mut abierta: Option<(String, Session)> = None;
    for l in std::io::BufReader::new(std::fs::File::open(lista).unwrap()).lines() {
        let l: Value = serde_json::from_str(&l.unwrap()).unwrap();
        let foto = l["foto"].as_str().unwrap();
        if abierta.as_ref().is_none_or(|(f, _)| f != foto) {
            let s = Session::open(Path::new(foto)).unwrap();
            s.set_gpu(gpu);
            abierta = Some((foto.into(), s));
        }
        let s = &abierta.as_ref().unwrap().1;
        let doc = Document::from_json(l["doc"].as_str().unwrap()).unwrap();
        let req = RenderRequest { max_side: lado, bits, clip_overlay: false };
        let v = s.render_view(&doc, req, &no).unwrap();
        let datos: Vec<u8> = match &v.buffer.data {
            RenderData::U8(v) => v.clone(),
            RenderData::U16(v) => v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        };
        let motor = if gpu { s.stats().gpu_fallback } else { None };
        let c = json!({"foto": foto, "que": l["que"], "ancho": v.buffer.width, "alto": v.buffer.height, "bytes": datos.len(), "cpu": motor});
        writeln!(out, "{c}").unwrap();
        out.write_all(&datos).unwrap();
    }
}

/// Lo que miden las órdenes automáticas: no revela nada, pero una foto nueva saldría distinta.
fn medidas(fotos: &[String]) {
    for foto in fotos {
        let s = Session::open(Path::new(foto)).unwrap();
        for (nombre, d) in partidas(&s, foto) {
            let j = |r: cedar_engine::Result<Develop>| r.map_or_else(|e| json!(e.to_string()), |d| json!(d.to_json()));
            let v = json!({
                "foto": foto, "que": nombre, "medida": d.to_json(), "luz": j(s.auto_light(&d)), "balance": j(s.auto_balance(&d)),
                "mezcla": j(d.with_bw(true).and_then(|d| s.auto_bw_mix(&d))), "enderezar": j(s.auto_enderezar(&d).map(|r| r.0)),
                "polvo": s.find_dust(&d, 50.0).map_or(-1, |v| v.len() as i64),
            });
            println!("{v}");
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("documentos") => documentos(a[1].parse().unwrap(), a[2].parse().unwrap(), &a[3..]),
        Some("revelar") => revelar(&a[1], &a[2], a[3].parse().unwrap()),
        Some("medidas") => medidas(&a[1..]),
        _ => panic!("documentos | revelar | medidas"),
    }
}
