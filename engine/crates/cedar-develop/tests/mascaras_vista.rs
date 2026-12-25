//! T069: lo que hace una máscara en la imagen. Criterios escritos antes (`docs/PENDIENTES.md`): un ajuste local cambia la
//! foto sólo donde llega la máscara (fuera, los mismos bits); entre la GPU y la CPU, un nivel de 8 bits como mucho; y
//! funciona sobre un negativo, que se invierte antes.

#[path = "comun/prueba.rs"]
#[allow(dead_code)]
mod prueba;

use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Material, Session, StandardSpace, mascaras};
use cedar_engine::codec::{self, ExportFormat};
use cedar_engine::image::Pixels;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;
use prueba::{ALTO, ANCHO};
use serde_json::{Value, json};

fn vista(s: &Session, d: &Develop) -> Vec<u8> {
    let r = s
        .render(
            &Document::from(d.clone()),
            RenderRequest { max_side: 0, bits: 8, clip_overlay: false },
            &AtomicBool::new(false),
        )
        .unwrap();
    assert_eq!((r.buffer.width, r.buffer.height, r.buffer.channels), (ANCHO as u32, ALTO as u32, 4));
    let RenderData::U8(v) = r.buffer.data else { panic!("la vista no es de 8 bits") };
    v
}

/// `d` con una máscara de la forma `p` y los ajustes `a`.
fn con(d: &Develop, p: Value, a: Value) -> Develop {
    let (w, h) = (ANCHO as u32, ALTO as u32);
    let (d, m) = mascaras::aplicar(d, w, h, None, "mask.add", &p).unwrap();
    mascaras::aplicar(&d, w, h, m, "mask.adjust", &json!({"values": a})).unwrap().0
}

/// Los píxeles que cambian: (cuántos dentro de la zona, cuántos fuera), y los de cada una.
fn cambios(a: &[u8], b: &[u8], dentro: impl Fn(f64, f64) -> bool) -> [(usize, usize); 2] {
    let mut n = [(0, 0); 2];
    for (i, (p, q)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
        let (x, y) = ((i % ANCHO) as f64 + 0.5, (i / ANCHO) as f64 + 0.5);
        let z = &mut n[usize::from(!dentro(x / ANCHO as f64, y / ALTO as f64))];
        z.0 += usize::from(p != q);
        z.1 += 1;
    }
    n
}

/// Una forma y la zona fuera de la cual su cobertura es cero.
type Caso = (&'static str, Value, fn(f64, f64) -> bool);

fn formas() -> Vec<Caso> {
    let l = ALTO as f64 / ANCHO as f64;
    assert!((l - 2.0 / 3.0).abs() < 1e-9, "las zonas de abajo son para una foto de 3:2");
    vec![
        ("lineal", json!({"kind": "linear", "start": [0.2, 0.5], "end": [0.5, 0.5]}), |x, _| x < 0.5),
        ("radial", json!({"kind": "radial", "center": [0.5, 0.5], "rx": 0.2, "ry": 0.1, "angle": 0.0}), |x, y| {
            ((x - 0.5) / 0.2).powi(2) + ((y - 0.5) * 2.0 / 3.0 / 0.1).powi(2) < 1.0
        }),
        (
            "radial girada",
            json!({"kind": "radial", "center": [0.5, 0.5], "rx": 0.2, "ry": 0.1, "angle": 90.0}),
            |x, y| ((x - 0.5) / 0.1).powi(2) + ((y - 0.5) * 2.0 / 3.0 / 0.2).powi(2) < 1.0,
        ),
    ]
}

#[test]
fn m2_cada_ajuste_local_cambia_la_foto_solo_donde_llega_la_mascara() {
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let base = vista(&s, &Develop::neutral());
    let ajustes = [
        ("exposure", 1.0),
        ("contrast", 60.0),
        ("highlights", -80.0),
        ("shadows", 80.0),
        ("whites", 60.0),
        ("blacks", -60.0),
        ("temp", 60.0),
        ("tint", 60.0),
        ("texture", 80.0),
        ("clarity", 80.0),
        ("dehaze", 60.0),
        ("hue", 60.0),
        ("saturation", -80.0),
        ("sharpness", 100.0),
        ("noise", 100.0),
        ("defringe", 100.0),
        ("color_sat", 80.0),
    ];
    let mut mal = Vec::new();
    for (forma, p, zona) in formas() {
        for (a, v) in ajustes {
            let r = vista(&s, &con(&Develop::neutral(), p.clone(), json!({a: v})));
            let [(dentro, n), (fuera, _)] = cambios(&base, &r, zona);
            // Cuánto tiene que mover dentro: el enfoque, el ruido y las franjas sólo tocan los bordes de la foto de prueba; los
            // blancos y los negros, un extremo del tono, que se mira aparte (abajo).
            let pide = match a {
                "whites" | "blacks" => 1,
                "sharpness" | "noise" | "defringe" => n / 200,
                _ => n * 3 / 10,
            };
            println!("{forma} {a}: {dentro} de {n} dentro (pide {pide}) y {fuera} fuera");
            if fuera != 0 || dentro < pide.max(1) {
                mal.push(format!("{forma} {a}: {dentro} de {n} dentro (pide {pide}) y {fuera} fuera"));
            }
        }
    }
    assert!(mal.is_empty(), "{mal:#?}");
}

/// Los blancos y los negros de una máscara no son los de toda la foto (allí van en la curva): suben o bajan la luz desde
/// medio paso por encima del gris medio y desde paso y medio por debajo (`local_tone_delta` de Lightcraft). Lo que queda del
/// otro lado no se mueve, y lo que está bien dentro, sí.
#[test]
fn m2_los_blancos_y_los_negros_de_una_mascara_solo_tocan_su_extremo_del_tono() {
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let base = vista(&s, &Develop::neutral());
    // los pasos de cada píxel sobre el gris medio
    let pasos: Vec<f64> = prueba::pixeles()
        .iter()
        .map(|p| {
            let l = p.map(|v| prueba::srgb_decodificar(v.clamp(0.0, 1.0)));
            ((0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]).max(1e-6) / 0.18).log2()
        })
        .collect();
    // toda la foto con cobertura 1: un degradado que empieza a bajar pasado el borde derecho
    let p = json!({"kind": "linear", "start": [1.5, 0.5], "end": [2.0, 0.5]});
    for (a, v, quieto, toca) in [("whites", 60.0, -20.0..0.45, 1.0..2.0), ("blacks", -60.0, -1.45..20.0, -5.0..-3.0)] {
        let r = vista(&s, &con(&Develop::neutral(), p.clone(), json!({a: v})));
        let mueve: Vec<bool> = base.chunks(4).zip(r.chunks(4)).map(|(p, q)| p != q).collect();
        let cuenta = |z: &std::ops::Range<f64>| {
            let de: Vec<bool> = pasos.iter().zip(&mueve).filter(|(l, _)| z.contains(l)).map(|(_, m)| *m).collect();
            (de.iter().filter(|m| **m).count(), de.len())
        };
        let ((q, nq), (t, nt)) = (cuenta(&quieto), cuenta(&toca));
        println!("{a}: {q} de {nq} donde no llega, {t} de {nt} donde sí");
        assert!(nq > 1000 && nt > 1000, "{a}: la foto de prueba no tiene esos tonos");
        assert!(q == 0 && t * 10 >= nt * 9, "{a}: {q} de {nq} donde no llega, {t} de {nt} donde sí");
    }
}

/// Las cinco formas, y dos a la vez, por la GPU y por la CPU.
#[test]
fn t069_la_vista_con_mascaras_por_la_gpu_es_la_de_la_cpu() {
    let (g, c) = (Session::from_bytes(&prueba::tiff()).unwrap(), Session::from_bytes(&prueba::tiff()).unwrap());
    g.set_gpu(true);
    let mut casos: Vec<(&str, Value)> = formas().into_iter().map(|(n, p, _)| (n, p)).collect();
    casos.push(("luminancia", json!({"kind": "luminanceRange", "lo": 0.5, "hi": 0.8})));
    casos.push(("color", json!({"kind": "colorRange", "samples": [[0.7, 0.1, 0.1]], "refine": 60.0})));
    let mut docs: Vec<(String, Develop)> = Vec::new();
    for (n, p) in casos {
        docs.push((n.into(), con(&Develop::neutral(), p, json!({"exposure": 1.0, "clarity": 40.0, "temp": 30.0}))));
    }
    // un pincel que pinta y borra, y luego se cruza con un degradado
    let (w, h) = (ANCHO as u32, ALTO as u32);
    let (mut d, mut m) = (docs[0].1.clone(), None);
    for (orden, p) in [
        ("mask.add", json!({"kind": "brush"})),
        ("mask.brushStroke", json!({"points": [[0.6, 0.3], [0.9, 0.8]], "size": 0.08})),
        ("mask.brushStroke", json!({"points": [[0.7, 0.5]], "size": 0.05, "erase": true, "flow": 60.0})),
        ("mask.addComponent", json!({"kind": "linear", "op": "intersect", "start": [0.5, 0.2], "end": [0.5, 0.9]})),
        ("mask.adjust", json!({"values": {"saturation": -80.0, "shadows": 50.0}})),
        ("mask.refine", json!({"value": 40.0})),
    ] {
        (d, m) = mascaras::aplicar(&d, w, h, m, orden, &p).unwrap();
    }
    docs.push(("pincel y degradado".into(), d));
    for (n, d) in &docs {
        // ida y vuelta por el JSON del documento: lo que se guarda es lo que se dibuja
        assert_eq!(
            &Develop::from_json(&Document::from(d.clone()).to_json()).unwrap(),
            d,
            "{n}: el documento no vuelve igual"
        );
        let antes = g.stats().gpu_renders;
        let (a, b) = (vista(&g, d), vista(&c, d));
        let st = g.stats();
        assert_eq!(st.gpu_renders, antes + 1, "{n}: la vista no fue por la GPU ({:?})", st.gpu_fallback);
        let dif: Vec<u8> = a.iter().zip(&b).map(|(p, q)| p.abs_diff(*q)).collect();
        let (media, max) =
            (dif.iter().map(|v| f64::from(*v)).sum::<f64>() / (dif.len() * 3 / 4) as f64, dif.iter().max().unwrap());
        println!("{n}: media {media:.3}, máximo {max}");
        assert!(*max <= 1, "{n}: media {media:.3}, máximo {max}");
        assert_ne!(vista(&c, &Develop::neutral()), b, "{n}: la máscara no hace nada");
    }
}

/// En un negativo, la máscara va sobre el positivo: subir la exposición aclara, y fuera no toca nada.
#[test]
fn t069_en_un_negativo_la_mascara_aclara_el_positivo() {
    for (m, bytes) in
        [(Material::NegativeBw, prueba::tiff_negativo_bn()), (Material::NegativeColour, prueba::tiff_negativo_color())]
    {
        let s = Session::from_bytes(&bytes).unwrap();
        let d = s.measure_negative(&Develop::neutral().with_material(m).unwrap(), 0.05).unwrap();
        let (_, p, zona) = formas().remove(1);
        let (a, b) = (vista(&s, &d), vista(&s, &con(&d, p, json!({"exposure": 1.0}))));
        let [(dentro, n), (fuera, _)] = cambios(&a, &b, zona);
        let suma = |v: &[u8]| v.chunks(4).map(|p| u64::from(p[1])).sum::<u64>();
        assert!(
            fuera == 0 && dentro * 10 > n * 3 && suma(&b) > suma(&a),
            "{m:?}: {dentro} de {n} dentro, {fuera} fuera"
        );
    }
}

/// Lo exportado lleva la máscara igual que la vista, y una foto sin ellas (o con una oculta) sale con los bits de antes.
#[test]
fn t069_lo_exportado_lleva_la_mascara_y_sin_ella_no_cambia_un_bit() {
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let no = AtomicBool::new(false);
    let dir = std::env::temp_dir().join(format!("cedar_mascaras_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let exporta = |d: &Develop, n: &str| {
        let f = dir.join(n);
        s.export_in(&Document::from(d.clone()), &f, ExportFormat::Tiff16, Some(StandardSpace::DisplayP3), &no).unwrap();
        let i = codec::decode(&std::fs::read(&f).unwrap()).unwrap().0;
        let Pixels::U16(v) = i.pixels else { panic!("un TIFF de 16 bits que no lo es") };
        (v, i.channels as usize)
    };
    let d = con(&Develop::neutral(), formas().remove(1).1, json!({"exposure": 1.0, "saturation": 50.0}));
    let (w, h) = (ANCHO as u32, ALTO as u32);
    let oculta = mascaras::aplicar(&d, w, h, Some(1), "mask.visible", &json!({"visible": false})).unwrap().0;
    let (neutro, con_mascara, sin_ver) =
        (exporta(&Develop::neutral(), "a.tif"), exporta(&d, "b.tif"), exporta(&oculta, "c.tif"));
    assert_eq!(neutro, sin_ver, "una máscara oculta cambia la exportación");
    assert_eq!(vista(&s, &Develop::neutral()), vista(&s, &oculta), "una máscara oculta cambia la vista");
    assert_ne!(neutro, con_mascara, "la exportación no lleva la máscara");
    // la vista y lo exportado, en el mismo espacio (Display P3), a un nivel de 8 bits
    let v = vista(&s, &d);
    let max = v
        .chunks(4)
        .zip(con_mascara.0.chunks(con_mascara.1))
        .flat_map(|(p, q)| (0..3).map(move |c| (f64::from(p[c]) - f64::from(q[c]) / 257.0).abs()))
        .fold(0.0, f64::max);
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(max <= 1.0, "la vista y lo exportado se separan {max:.2} niveles");
}

/// Lo que la app enseña en una máscara (T069, M2): en cada material, los deslizadores que mueven la foto y ninguno que no la
/// mueva; y con el tratamiento en blanco y negro, los que dicen que sólo actúan en color no la mueven. El panel lo da el motor
/// (`mascaras::controles_json`); aquí se mide revelando. Un nivel no es mover: es lo que baila el redondeo de un gris.
#[test]
fn el_panel_de_una_mascara_ensena_los_ajustes_que_actuan_y_solo_esos() {
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let mut mal = Vec::new();
    for material in ["digital", "positive_colour", "negative_colour", "negative_bw", "digital en gris"] {
        let m = Material::parse(material.trim_end_matches(" en gris")).unwrap();
        let base = match material {
            "negative_bw" => {
                Develop::neutral().with_interpretation(cedar_develop::Interpretation::negative_bw()).unwrap()
            }
            "negative_colour" => {
                Develop::neutral().with_interpretation(cedar_develop::Interpretation::negative_colour()).unwrap()
            }
            "digital en gris" => Develop::neutral().with_bw(true).unwrap(),
            _ => Develop::neutral(),
        };
        let gris = material.ends_with("en gris");
        let panel: Vec<Value> = serde_json::from_str(&mascaras::controles_json(m)).unwrap();
        let ensena = |id: &str| {
            panel.iter().any(|c| c["id"] == format!("mascara.{id}") && !(gris && c["soloColor"].is_string()))
        };
        // toda la foto dentro de la máscara
        let p = json!({"kind": "linear", "start": [1.5, 0.5], "end": [2.0, 0.5]});
        let antes = vista(&s, &con(&base, p.clone(), json!({})));
        for c in mascaras::CONTROLES {
            // el tono del tinte sólo se ve con su saturación
            let previo = if c.id == "color_hue" { json!({"color_sat": 60.0}) } else { json!({}) };
            let sin =
                if c.id == "color_hue" { vista(&s, &con(&base, p.clone(), previo.clone())) } else { antes.clone() };
            // y a un tercio del rango: los extremos del tono son el mismo que el de partida
            let mueve = [c.min, c.max, c.min + (c.max - c.min) / 3.0].iter().any(|v| {
                let mut a = previo.clone();
                a[c.id] = json!(v);
                let r = vista(&s, &con(&base, p.clone(), a));
                let d = sin.iter().zip(&r).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                println!("{material} {} = {v}: hasta {d} niveles", c.id);
                d > 1
            });
            if mueve != ensena(c.id) {
                mal.push(format!("{material} {}: mueve la foto {mueve}, se enseña {}", c.id, !mueve));
            }
        }
        for c in &panel {
            assert_eq!(c["defecto"], 0.0, "{c}");
            assert!(c["nombre"].as_str().is_some_and(|n| !n.is_empty()), "{c}");
        }
    }
    assert!(mal.is_empty(), "{mal:#?}");
}

/// El rango que enseña cada deslizador es el que guarda la orden: el extremo se queda como está y lo que pase de él, en él.
#[test]
fn el_rango_de_cada_deslizador_es_el_que_guarda_la_orden() {
    for c in mascaras::CONTROLES {
        for (pide, guarda) in [(c.min, c.min), (c.max, c.max), (c.min - 1000.0, c.min), (c.max + 1000.0, c.max)] {
            let d = con(&Develop::neutral(), json!({"kind": "radial"}), json!({c.id: pide}));
            let v = serde_json::to_value(d.develop.masks[0].adjust).unwrap();
            assert_eq!(v.get(c.id).and_then(Value::as_f64).unwrap_or(0.0), guarda, "{} pidiendo {pide}", c.id);
        }
    }
}
