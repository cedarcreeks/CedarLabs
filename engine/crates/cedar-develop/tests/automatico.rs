//! Lo que la foto se pone sola (T079): «Auto» en la luz, el balance automático, su cuentagotas y la mezcla del blanco y negro.
//! El criterio está escrito antes del código en `docs/PENDIENTES.md`, T079 (A1–A7).

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use cedar_develop::automatico::{balance_original, balance_parcial};
use cedar_develop::documento::{Interpretation, Material};
use cedar_develop::sesion::Session;
use cedar_develop::{Develop, Document, ORACULO_REV};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_profile;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use lightcraft_develop::{DevelopSettings, WbMode};
use lightcraft_pipeline::{SourceInfo, local};
use serde_json::Value;

#[path = "comun/encuadres.rs"]
mod encuadres;

fn ruta(f: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures")).join(f)
}

fn codificar(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

fn decodificar(v: f64) -> f64 {
    if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// Una foto de `w` × `h` con el color lineal (sRGB) de `f` en cada píxel: un TIFF de 16 bits, como el que entra.
fn foto(w: usize, h: usize, f: impl Fn(usize, usize) -> [f64; 3]) -> Session {
    let q = |x: f64| (codificar(x) * 65535.0).round() as u16;
    let mut datos = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            datos.extend(f(x, y).map(q));
            datos.push(u16::MAX);
        }
    }
    let buf = RenderBuffer { width: w as u32, height: h as u32, channels: 4, data: RenderData::U16(datos) };
    Session::from_bytes(&encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap()
}

/// Azar fijo, normal de media 0 y desviación 1.
struct Azar(u64);

impl Azar {
    fn uno(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn normal(&mut self) -> f64 {
        (0..12).map(|_| self.uno()).sum::<f64>() - 6.0
    }
}

/// El color (sRGB lineal) de un gris de luz 1 visto con una luz de `t` K y `matiz`: lo que la corrección con ese balance deja
/// neutro.
fn dominante(t: f64, matiz: f64) -> [f64; 3] {
    let mut s = cedar_develop::por_defecto();
    s.wb.mode = WbMode::Custom;
    (s.wb.temp, s.wb.tint) = (t, matiz);
    let m = local::wb_matrix_for(&SourceInfo::default(), &s).expect("una matriz").map(|f| f.map(f64::from));
    let c = resolver(m, [1.0; 3]);
    // de Rec.2020 a sRGB, lineales los dos (ITU-R BT.2087)
    let a =
        [[1.660_491, -0.587_641, -0.072_850], [-0.124_550, 1.132_900, -0.008_349], [-0.018_151, -0.100_579, 1.118_730]];
    let p = a.map(|f| f[0] * c[0] + f[1] * c[1] + f[2] * c[2]);
    let y = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
    p.map(|v| v / y)
}

fn resolver(m: [[f64; 3]; 3], b: [f64; 3]) -> [f64; 3] {
    let det = |m: [[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(m);
    std::array::from_fn(|c| {
        let mut n = m;
        for f in 0..3 {
            n[f][c] = b[f];
        }
        det(n) / d
    })
}

/// La media de cada canal, lineal, en un cuadro del revelado (fracciones de la vista).
fn revelado(s: &Session, d: &Develop, (x0, y0, x1, y1): (f64, f64, f64, f64)) -> [f64; 3] {
    let r = s
        .render(
            &Document::from(d.clone()),
            RenderRequest { max_side: 0, bits: 16, clip_overlay: false },
            &AtomicBool::new(false),
        )
        .unwrap()
        .buffer;
    let RenderData::U16(v) = &r.data else { panic!("16 bits") };
    let (w, h) = (r.width as f64, r.height as f64);
    let (mut suma, mut n) = ([0.0; 3], 0.0);
    for y in (y0 * h) as usize..(y1 * h) as usize {
        for x in (x0 * w) as usize..(x1 * w) as usize {
            let i = (y * r.width as usize + x) * 4;
            for c in 0..3 {
                suma[c] += decodificar(v[i + c] as f64 / 65535.0);
            }
            n += 1.0;
        }
    }
    suma.map(|v| v / n)
}

/// Cuánto se separan los canales: 0, gris.
fn color(p: [f64; 3]) -> f64 {
    let (mayor, menor) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
    mayor / menor - 1.0
}

fn wb(d: &Develop) -> (f64, f64) {
    (d.develop.wb.temp, d.develop.wb.tint)
}

fn cerca(a: (f64, f64), b: (f64, f64), k: f64, m: f64) -> bool {
    (a.0 - b.0).abs() <= k && (a.1 - b.1).abs() <= m
}

/// Una escena con de todo: tonos de 0,01 a 0,8 y colores suaves por bandas, con una dominante.
fn escena(x: f64, y: f64, luz: [f64; 3]) -> [f64; 3] {
    let v = 0.01 + 0.79 * x * x;
    let k = (y * 8.0) as usize % 4;
    let c = [[1.0, 1.0, 1.0], [1.1, 0.95, 0.8], [0.85, 1.0, 1.15], [0.9, 1.08, 0.9]][k];
    std::array::from_fn(|i| v * c[i] * luz[i])
}

// ---------------------------------------------------------------- A1: lo mismo que Lightcraft

/// Cuánta foto está quemada en algún canal, leída del fichero sin pasar por el revelado.
fn quemado(f: &std::path::Path) -> f64 {
    let (img, _) = cedar_engine::codec::decode(&std::fs::read(f).unwrap()).unwrap();
    let (n, tope) = (img.channels as usize, if img.depth().bits() == 8 { 253u32 } else { 64_880 });
    let v: Vec<u32> = match &img.pixels {
        cedar_engine::image::Pixels::U8(p) => p.iter().map(|&v| v.into()).collect(),
        cedar_engine::image::Pixels::U16(p) => p.iter().map(|&v| v.into()).collect(),
    };
    let colores = if n >= 3 { 3 } else { 1 };
    v.chunks_exact(n).filter(|p| p[..colores].iter().any(|&v| v >= tope)).count() as f64 / (v.len() / n) as f64
}

/// El criterio escrito antes era «lo mismo que su `Session`, a 0,03 EV, 60 K, 1 de matiz y 2 de mezcla», y falló en dos de las
/// once fotos (`verticales_m4`, 0,14 EV, y `perspectiva`, 0,07). Causa, medida: sus órdenes no miran la foto, sino una miniatura
/// de 512 px que hace su decodificador; sus mismas cuentas sobre su fuente entera dan lo de aquí. Así que se pide más donde los dos
/// miden lo mismo (`entera`: 0,01 EV, 2 K, 1 y 1) y, frente a la orden, lo escrito más lo que cambia **a ella** su miniatura.
///
/// Y desde A9, en una foto con algo quemado el balance ya no es el suyo: ahí se pide que corrija **más** que él (su error es quedarse
/// corto) y por poco, que es poco lo quemado; cuánto, con respuesta conocida, en A9.
#[test]
fn a1_lo_mismo_que_las_ordenes_de_lightcraft() {
    let t: Value = serde_json::from_str(&std::fs::read_to_string(ruta("oraculo_automatico.json")).unwrap()).unwrap();
    assert_eq!(t["lightcraft"], ORACULO_REV, "la tabla es de otra rev de Lightcraft");
    let casos = t["casos"].as_array().unwrap();
    assert_eq!(casos.len(), 33);
    let n = |v: &Value| v.as_f64().unwrap();
    let mut peor = [0f64; 4];
    let (mut mal, mut enteras, mut con_su_tolerancia) = (Vec::new(), 0, 0);
    let mut quemadas = std::collections::BTreeSet::new();
    for caso in casos {
        let s = Session::open(&ruta(caso["foto"].as_str().unwrap())).unwrap();
        let inicial: DevelopSettings = serde_json::from_value(caso["inicial"].clone()).unwrap();
        let d = Develop { develop: inicial, ..Develop::neutral() };
        let (a, b, m) = (s.auto_light(&d).unwrap(), s.auto_balance(&d).unwrap(), s.auto_bw_mix(&d).unwrap());

        // los otros siete, el modo y el tratamiento, iguales
        let v = serde_json::to_value(&a.develop).unwrap();
        for k in ["contrast", "highlights", "shadows", "whites", "blacks"] {
            assert_eq!(v["light"][k], caso["auto"]["light"][k], "{k}");
        }
        assert_eq!((&v["color"]["vibrance"], &v["wb"]), (&caso["auto"]["color"]["vibrance"], &caso["auto"]["wb"]));
        assert_eq!(b.develop.wb.mode, WbMode::Auto);
        let mezcla = serde_json::to_value(&m.develop).unwrap();
        assert_eq!(mezcla["treatment"], caso["mezcla"]["treatment"]);

        const BANDAS: [&str; 8] = ["red", "orange", "yellow", "green", "aqua", "blue", "purple", "magenta"];
        let lejos = |x: &[f64], y: &[f64]| x.iter().zip(y).map(|(p, q)| (p - q).abs()).fold(0.0, f64::max);
        let nuestro = [
            vec![a.develop.light.exposure],
            vec![wb(&b).0],
            vec![wb(&b).1],
            BANDAS.map(|k| n(&mezcla["bw_mix"][k])).to_vec(),
        ];
        let suyo = [
            vec![n(&caso["auto"]["light"]["exposure"])],
            vec![n(&caso["balance"]["wb"]["temp"])],
            vec![n(&caso["balance"]["wb"]["tint"])],
            BANDAS.map(|k| n(&caso["mezcla"]["bw_mix"][k])).to_vec(),
        ];
        let e = &caso["entera"];
        let entero = [
            vec![n(&e["exposicion"])],
            vec![n(&e["balance"][0])],
            vec![n(&e["balance"][1])],
            e["mezcla"].as_array().unwrap().iter().map(n).collect(),
        ];
        let quemada = quemado(&ruta(caso["foto"].as_str().unwrap()));
        if quemada > 0.0 {
            quemadas.insert(caso["foto"].as_str().unwrap());
        }
        let que = ["exposición", "temperatura", "matiz", "mezcla"];
        // (una con orientación EXIF llega girada a la suya)
        let (w, lados) = (s.working(), e["ancho"].as_u64().unwrap() as usize);
        let es_entera = lados == w.width || lados == w.height;
        enteras += es_entera as usize;
        for i in 0..4 {
            let nombre = format!("{} desde {}, {}", caso["foto"], caso["inicial"], que[i]);
            if quemada > 0.0 && (i == 1 || i == 2) {
                let (mio, su) = (nuestro[1][0], entero[1][0]);
                if i == 1 && !((6500.0 - mio).abs() >= (6500.0 - su).abs() && (mio - su).abs() < 100.0) {
                    mal.push(format!(
                        "{nombre}, con un {quemada:.4} quemado: {mio} y su cuenta con la foto entera {su}"
                    ));
                }
                continue;
            }
            if es_entera {
                let dif = lejos(&nuestro[i], &entero[i]);
                peor[i] = peor[i].max(dif);
                if dif > [0.01, 2.0, 1.0, 1.0][i] + 1e-9 {
                    mal.push(format!("{nombre}: {:?} y su cuenta con la foto entera {:?}", nuestro[i], entero[i]));
                }
            }
            let (dif, miniatura) = (lejos(&nuestro[i], &suyo[i]), lejos(&entero[i], &suyo[i]));
            let tope = [0.03, 60.0, 1.0, 2.0][i];
            con_su_tolerancia += (dif <= tope + 1e-9) as usize;
            if dif > tope.max(miniatura + [0.01, 2.0, 1.0, 1.0][i]) + 1e-9 {
                mal.push(format!("{nombre}: {:?} y su orden {:?}", nuestro[i], suyo[i]));
            }
        }
    }
    println!(
        "A1: con la foto entera ({enteras} casos), a {peor:?}; con sus órdenes, {con_su_tolerancia} en lo escrito, sin \
         contar el balance de las que tienen algo quemado: {quemadas:?}"
    );
    assert_eq!(enteras, 30);
    // si las hubiera en todas, el balance no se compararía en ninguna
    assert_eq!(quemadas.len(), 6, "{quemadas:?}");
    assert!(mal.is_empty(), "{} diferencias:\n{}", mal.len(), mal.join("\n"));
}

// ---------------------------------------------------------------- A2: el cuentagotas, con respuesta conocida

const LUCES: [(f64, f64); 7] =
    [(3000.0, 0.0), (4000.0, -40.0), (5000.0, 40.0), (6500.0, 25.0), (8000.0, -25.0), (12000.0, 0.0), (12000.0, 40.0)];

/// Una foto con un cuadro gris de luz `v` en el centro, bajo una luz; `ruido` se suma a cada píxel (relativo).
fn con_gris(v: f64, luz: [f64; 3], mut ruido: impl FnMut(usize, usize) -> [f64; 3]) -> Session {
    let (w, h) = (600, 400);
    let mut p = vec![[0.0; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f64 / w as f64, y as f64 / h as f64);
            let dentro = (0.4..0.6).contains(&fx) && (0.4..0.6).contains(&fy);
            let c = if dentro { luz.map(|l| v * l) } else { escena(fx, fy, luz).map(|q| q * 0.5) };
            let r = ruido(x, y);
            p[y * w + x] = std::array::from_fn(|i| (c[i] * r[i]).max(0.0));
        }
    }
    foto(w, h, |x, y| p[y * w + x])
}

#[test]
fn a2_un_gris_con_una_dominante_conocida_sale_gris() {
    let mut peor = 0f64;
    for (t, matiz) in LUCES {
        let luz = dominante(t, matiz);
        assert!(luz.iter().all(|v| *v > 0.0), "la luz {t} K {matiz} no cabe en sRGB: {luz:?}");
        let techo = 0.97 / luz.iter().cloned().fold(0.0, f64::max);
        for v in [0.02, 0.18, 0.8f64.min(techo)] {
            let s = con_gris(v, luz, |_, _| [1.0; 3]);
            let cuadro = (0.45, 0.45, 0.55, 0.55);
            let antes = color(revelado(&s, &Develop::neutral(), cuadro));
            let b = s.pick_balance(&Develop::neutral(), 0.5, 0.5).unwrap();
            let queda = color(revelado(&s, &b.documento, cuadro));
            peor = peor.max(queda);
            assert!(antes > 0.05, "{t} K {matiz}: sin dominante no se prueba nada ({antes})");
            assert!(
                queda <= 0.005,
                "{t} K {matiz}, gris {v}: queda {queda:.4} de color (había {antes:.3}); {:?}",
                wb(&b.documento)
            );
            assert_eq!(b.resto, None);
        }
    }
    println!("A2: lo peor, {:.2} %", peor * 100.0);
}

#[test]
fn a2_con_grano_y_con_motas() {
    let mut peor = 0f64;
    for (t, matiz) in [(3500.0, 10.0), (9000.0, -20.0)] {
        let luz = dominante(t, matiz);
        let mut azar = Azar(7);
        let grano = con_gris(0.18, luz, |_, _| std::array::from_fn(|_| 1.0 + 0.1 * azar.normal()));
        let mut azar = Azar(11);
        // pelusas azules y motas cálidas, claras y oscuras
        let mota = |q: f64| match q {
            _ if q < 0.05 => Some([2.0, 2.6, 3.6]),
            _ if q < 0.10 => Some([0.3, 0.15, 0.05]),
            _ => None,
        };
        let motas = con_gris(0.18, luz, |_, _| mota(azar.uno()).unwrap_or([1.0; 3]));
        let mut azar = Azar(13);
        let las_dos = con_gris(0.18, luz, |_, _| {
            let g = std::array::from_fn(|_| 1.0 + 0.1 * azar.normal());
            mota(azar.uno()).unwrap_or(g)
        });
        // pinchado cerca del borde de otra cosa, roja: con un radio de 8, ocupa un tercio de lo que se lee
        let al_lado = con_gris(0.18, luz, |x, _| if x >= 303 { [2.5, 0.4, 0.3] } else { [1.0; 3] });
        let limpia = con_gris(0.18, luz, |_, _| [1.0; 3]);
        for (que, s) in
            [("grano", &grano), ("motas", &motas), ("grano y motas", &las_dos), ("otra cosa al lado", &al_lado)]
        {
            let b = s.pick_balance(&Develop::neutral(), 0.5, 0.5).unwrap();
            let queda = color(revelado(&limpia, &b.documento, (0.45, 0.45, 0.55, 0.55)));
            peor = peor.max(queda);
            assert!(queda <= 0.015, "{que}, {t} K {matiz}: queda {queda:.4}");
        }
    }
    println!("A2 con grano y motas: lo peor, {:.2} %", peor * 100.0);
}

// ---------------------------------------------------------------- A3: donde no se puede, se dice

#[test]
fn a3_en_lo_quemado_y_en_lo_negro_no_se_adivina() {
    let s = foto(600, 200, |x, _| match x / 200 {
        0 => [1.0, 1.0, 0.9],
        1 => [0.001, 0.0012, 0.0008],
        _ => [0.2, 0.18, 0.15],
    });
    let d = Develop::neutral();
    let quemado = s.pick_balance(&d, 0.16, 0.5).unwrap_err().to_string();
    assert!(quemado.contains("quemada"), "{quemado}");
    let negro = s.pick_balance(&d, 0.5, 0.5).unwrap_err().to_string();
    assert!(negro.contains("casi negro"), "{negro}");
    assert!(s.pick_balance(&d, 0.84, 0.5).is_ok(), "al lado, un gris normal");
    for (x, y) in [(-0.01, 0.5), (0.5, 1.01), (f64::NAN, 0.5)] {
        assert!(s.pick_balance(&d, x, y).is_err(), "({x}, {y})");
    }
    // las esquinas de la vista son de la foto
    assert!(s.pick_balance(&d, 1.0, 1.0).is_ok());
}

#[test]
fn a3_si_la_dominante_no_cabe_se_corrige_hasta_el_tope_y_se_dice() {
    let s = foto(300, 200, |_, _| [0.5, 0.05, 0.02]);
    let b = s.pick_balance(&Develop::neutral(), 0.5, 0.5).unwrap();
    let cuadro = (0.3, 0.3, 0.7, 0.7);
    let resto = b.resto.expect("queda color y no lo dice");
    assert!(resto > 0.03 && resto < 1.0, "{resto}");
    let (antes, despues) =
        (color(revelado(&s, &Develop::neutral(), cuadro)), color(revelado(&s, &b.documento, cuadro)));
    assert!(despues < antes, "no corrige: {antes:.2} → {despues:.2}");
    assert!((2000.0..=50000.0).contains(&wb(&b.documento).0) && wb(&b.documento).1.abs() <= 150.0);
}

// ---------------------------------------------------------------- T095: lo que mide el cuentagotas

/// Un botón gris de 13 píxeles en un abrigo rojo, en una foto de 2.000: el cuadro de siempre (21) coge sobre todo abrigo.
#[test]
fn t095_con_un_cuadro_pequeno_se_lee_un_boton() {
    let (w, h) = (2000, 1400);
    let luz = dominante(4200.0, 10.0);
    let boton = |x: usize, y: usize| x.abs_diff(w / 2) <= 6 && y.abs_diff(h / 2) <= 6;
    let s = foto(
        w,
        h,
        |x, y| {
            if boton(x, y) { luz.map(|c| 0.25 * c) } else { [0.30 * luz[0], 0.03 * luz[1], 0.04 * luz[2]] }
        },
    );
    let cuadro = (0.4985, 0.4985, 0.5015, 0.5015);
    let queda = |parte| {
        let b = s.pick_balance_sized(&Develop::neutral(), 0.5, 0.5, parte).unwrap();
        color(revelado(&s, &b.documento, cuadro))
    };
    let (pequeno, siempre) = (queda(0.005), queda(0.0));
    assert!(pequeno <= 0.01, "el botón no sale gris con el cuadro pequeño: {pequeno}");
    assert!(siempre > 0.1, "con el de siempre ya salía ({siempre}): la prueba no prueba nada");
    assert_eq!(
        s.pick_balance(&Develop::neutral(), 0.5, 0.5).unwrap().documento,
        s.pick_balance_sized(&Develop::neutral(), 0.5, 0.5, 0.0).unwrap().documento
    );
}

/// Con grano, un cuadro mayor lee mejor: el error de treinta lecturas en una pared gris.
#[test]
fn t095_con_un_cuadro_grande_el_grano_pesa_menos() {
    let mut semilla = 7u64;
    let mut azar = move || {
        semilla = semilla.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (semilla >> 33) as f64 / (1u64 << 31) as f64 - 0.5
    };
    let (w, h) = (1600, 1000);
    let p: Vec<[f64; 3]> = (0..w * h).map(|_| [0.2 + 0.2 * azar(), 0.2 + 0.2 * azar(), 0.2 + 0.2 * azar()]).collect();
    let s = foto(w, h, |x, y| p[y * w + x]);
    let error = |parte: f64| {
        let k = |i: usize| {
            let (x, y) = (0.1 + 0.8 * (i % 6) as f64 / 5.0, 0.1 + 0.8 * (i / 6) as f64 / 4.0);
            let b = s.pick_balance_sized(&Develop::neutral(), x, y, parte).unwrap();
            (wb(&b.documento).0 / 6500.0).ln().abs().max(wb(&b.documento).1.abs() / 150.0)
        };
        (0..30).map(k).sum::<f64>() / 30.0
    };
    let (chico, grande) = (error(0.005), error(0.04));
    assert!(grande * 3.0 < chico, "con 5 veces más lado, el error pasa de {chico:.4} a {grande:.4}");
}

#[test]
fn t095_el_cuadro_dice_lo_que_mide_y_no_admite_otros() {
    for (w, h, parte, lado) in [
        (300, 200, 0.0, 17),
        (8000, 20, 0.0, 65),
        (2000, 1400, 0.0, 21),
        (1400, 2000, 0.0, 21),
        (2560, 100, 0.002, 5),
        (2560, 100, 0.04, 103),
        (300, 200, 0.002, 5),
        (2000, 1400, 0.005, 11),
    ] {
        let s = foto(w, h, |_, _| [0.2; 3]);
        assert_eq!(s.balance_side(parte).unwrap(), lado, "{w} × {h} con {parte}");
    }
    let s = foto(300, 200, |_, _| [0.2; 3]);
    for mala in [0.0019, 0.041, -0.01, 1.0, f64::NAN, f64::INFINITY] {
        assert!(
            s.balance_side(mala).is_err() && s.pick_balance_sized(&Develop::neutral(), 0.5, 0.5, mala).is_err(),
            "{mala}"
        );
    }
}

// ---------------------------------------------------------------- A4: sólo lo de dentro del recorte

#[test]
fn a4_un_marco_recortado_no_cuenta() {
    let luz = dominante(4500.0, 15.0);
    let (w, h) = (800, 600);
    let sola = foto(w, h, |x, y| escena(x as f64 / w as f64, y as f64 / h as f64, luz));
    // la misma foto con 100 px de película sin exponer (casi negra y de otro color) alrededor
    let (mw, mh) = (w + 200, h + 200);
    let marco = foto(mw, mh, |x, y| {
        if (100..100 + w).contains(&x) && (100..100 + h).contains(&y) {
            escena((x - 100) as f64 / w as f64, (y - 100) as f64 / h as f64, luz)
        } else {
            [0.02, 0.03, 0.06]
        }
    });
    let mut recortada = Develop::neutral();
    let r = &mut recortada.develop.crop.geometry.rect;
    (r.x0, r.x1) = (100.0 / mw as f64, 900.0 / mw as f64);
    (r.y0, r.y1) = (100.0 / mh as f64, 700.0 / mh as f64);
    let ev = |s: &Session, d: &Develop| s.auto_light(d).unwrap().get("light.exposure").unwrap();
    let n = Develop::neutral();
    let (a, b, entera) = (ev(&sola, &n), ev(&marco, &recortada), ev(&marco, &n));
    assert!((a - b).abs() <= 0.03, "exposición: sola {a}, recortada {b}");
    assert!((a - entera).abs() > 0.1, "el marco no cambia nada y la prueba no prueba: {a} y {entera}");
    let (a, b) = (sola.auto_balance(&n).unwrap(), marco.auto_balance(&recortada).unwrap());
    assert!(cerca(wb(&a), wb(&b), 60.0, 1.0), "balance: sola {:?}, recortada {:?}", wb(&a), wb(&b));
}

// ---------------------------------------------------------------- A5: el mismo sitio, por cualquier encuadre

#[test]
fn a5_el_mismo_sitio_da_lo_mismo_con_cualquier_encuadre() {
    // Dos mitades con luces distintas: pinchar en la otra se notaría.
    let (a, b) = (dominante(4000.0, 20.0), dominante(9000.0, -20.0));
    let (w, h) = (900, 600);
    let s = foto(w, h, |x, y| {
        let (fx, fy) = (x as f64 / w as f64, y as f64 / h as f64);
        let luz = if fx + 0.3 * fy < 0.65 { a } else { b };
        luz.map(|l| 0.2 * l)
    });
    let directo = |x, y| s.pick_balance(&Develop::neutral(), x, y).unwrap().documento;
    let (en_a, en_b) = (directo(0.3, 0.4), directo(0.7, 0.6));
    assert!(!cerca(wb(&en_a), wb(&en_b), 1000.0, 10.0));
    for k in 0..encuadres::CASOS {
        let (nombre, d) = encuadres::encuadre(k);
        let frame = lightcraft_pipeline::frame_for(&s.working(), &SourceInfo::default(), &d.effective(), true);
        let a_vista = frame.for_mask(true).mask_to_out(1, 1);
        let mut vistos = 0;
        for (punto, espera) in [((0.35, 0.45), &en_a), ((0.42, 0.35), &en_a), ((0.7, 0.6), &en_b), ((0.65, 0.4), &en_b)]
        {
            // del original a la foto ya girada, y de ahí a la vista
            let (x, y) = match d.develop.orientation {
                lightcraft_geom::Orientation::Rotate90 => (1.0 - punto.1, punto.0),
                lightcraft_geom::Orientation::Rotate270 => (punto.1, 1.0 - punto.0),
                _ => punto,
            };
            let Some(v) = a_vista(lightcraft_geom::Point::new(x, y)) else { continue };
            if !((0.0..=1.0).contains(&v.x) && (0.0..=1.0).contains(&v.y)) {
                continue;
            }
            vistos += 1;
            let r = s.pick_balance(&d, v.x, v.y).unwrap().documento;
            assert!(cerca(wb(&r), wb(espera), 30.0, 1.0), "{nombre}, {punto:?}: {:?} y no {:?}", wb(&r), wb(espera));
            assert_eq!(r.develop.crop, d.develop.crop, "{nombre}: el encuadre no se toca");
        }
        assert!(vistos >= 2, "{nombre}: sólo {vistos} puntos a la vista");
    }
}

// ---------------------------------------------------------------- A6: dos veces es una, y sólo lo que se enseña

#[test]
fn a6_dos_veces_es_una() {
    for f in ["srgb_8.png", "geometria/manchas.png"] {
        let s = Session::open(&ruta(f)).unwrap();
        let d = Develop::neutral();
        let una = s.auto_light(&d).unwrap();
        assert_ne!(una, d);
        assert_eq!(s.auto_light(&una).unwrap(), una, "{f}: Auto");
        let una = s.auto_balance(&una).unwrap();
        assert_eq!(s.auto_balance(&una).unwrap(), una, "{f}: balance");
        let una = s.auto_bw_mix(&d).unwrap();
        assert_eq!(s.auto_bw_mix(&una).unwrap(), una, "{f}: mezcla");
    }
    let s = con_gris(0.18, dominante(4200.0, 12.0), |_, _| [1.0; 3]);
    let una = s.pick_balance(&Develop::neutral(), 0.5, 0.5).unwrap();
    assert_eq!(s.pick_balance(&una.documento, 0.5, 0.5).unwrap(), una, "el cuentagotas");
}

#[test]
fn a6_auto_solo_toca_lo_suyo() {
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let mut d = Develop::neutral();
    for (id, v) in [("effects.clarity", 20.0), ("wb.temp", 5000.0), ("curve.lights", 10.0)] {
        d.set(id, v).unwrap();
    }
    let a = s.auto_light(&d).unwrap();
    let mut vuelta = a.clone();
    (vuelta.develop.light, vuelta.develop.color) = (d.develop.light, d.develop.color);
    assert_eq!(vuelta, d, "Auto ha tocado algo más que la luz y la intensidad del color");
    let mut b = s.auto_balance(&d).unwrap();
    b.develop.wb = d.develop.wb;
    assert_eq!(b, d, "el balance ha tocado algo más");
}

/// A9: una zona quemada es blanca porque no cabía, no porque sea gris: con una ventana en la cuarta parte de la foto, el balance
/// automático es el de la foto sin la ventana.
#[test]
fn a9_una_ventana_quemada_no_cuenta_en_el_balance() {
    for (t, matiz) in [(3400.0, 0.0), (4500.0, 20.0), (9000.0, -15.0)] {
        let luz = dominante(t, matiz);
        let sin = foto(300, 240, |x, y| escena(x as f64 / 300.0, y as f64 / 240.0, luz));
        let con =
            foto(400, 240, |x, y| if x < 300 { escena(x as f64 / 300.0, y as f64 / 240.0, luz) } else { [1.0; 3] });
        let d = Develop::neutral();
        let (a, b) = (wb(&con.auto_balance(&d).unwrap()), wb(&sin.auto_balance(&d).unwrap()));
        println!("luz de {t} K y {matiz}: con la ventana {a:?}, sin ella {b:?}");
        assert!(cerca(a, b, 60.0, 1.0), "luz de {t} K y {matiz}: con la ventana {a:?}, sin ella {b:?}");
    }
}

fn negativo(f: &str, m: Material) -> (Session, Develop) {
    let s = Session::open(&ruta(f)).unwrap();
    let d = Develop::neutral().with_interpretation(Interpretation::of(m)).unwrap();
    let d = s.measure_negative(&d, 0.08).unwrap();
    (s, d)
}

/// Medido el 24-dic con doce copias de un laboratorio: en un negativo, «Auto» aleja (T079). Ahí no se ofrece, y se dice.
#[test]
fn en_un_negativo_no_hay_auto_y_se_dice_por_que() {
    // en uno en blanco y negro no hay ni técnico ni punto gris a los que mandar a nadie
    for (f, m, color) in
        [("negativo_color_16.tif", Material::NegativeColour, true), ("negativo_bn_16.tif", Material::NegativeBw, false)]
    {
        let (s, d) = negativo(f, m);
        for r in [s.auto_light(&d), s.auto_balance(&d)] {
            let e = r.unwrap_err().to_string();
            assert!(e.contains("lo pone su conversión") || e.contains("los pone su conversión"), "{e}");
            assert_eq!(e.contains("Corregir como un laboratorio"), color, "{e}");
        }
    }
    // en una diapositiva, sí
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let d = Develop::neutral().with_interpretation(Interpretation::of(Material::PositiveColour)).unwrap();
    assert!(s.auto_light(&d).is_ok() && s.auto_balance(&d).is_ok());
}

#[test]
fn a6_en_un_negativo_en_blanco_y_negro_no_hay_color_que_mover() {
    let (s, d) = negativo("negativo_bn_16.tif", Material::NegativeBw);
    for (que, r) in [
        ("el cuentagotas", s.pick_balance(&d, 0.5, 0.5).map(|_| ())),
        ("la mezcla", s.auto_bw_mix(&d).map(|_| ())),
        ("volver", balance_original(&d).map(|_| ())),
    ] {
        assert!(r.is_err(), "{que} en un negativo B/N");
    }
}

#[test]
fn volver_al_balance_de_la_camara_y_la_intensidad() {
    let s = con_gris(0.18, dominante(4000.0, 20.0), |_, _| [1.0; 3]);
    let mut d = Develop::neutral();
    d.set("light.exposure", 0.4).unwrap();
    let todo = s.pick_balance(&d, 0.5, 0.5).unwrap().documento;
    assert_eq!(balance_original(&todo).unwrap(), d);
    assert_eq!(balance_parcial(&d, &todo, 1.0).unwrap(), todo);
    assert_eq!(balance_parcial(&d, &todo, 0.0).unwrap(), d);
    let cuadro = (0.45, 0.45, 0.55, 0.55);
    let quedan: Vec<f64> = [0.0, 0.25, 0.5, 0.75, 1.0]
        .iter()
        .map(|q| color(revelado(&s, &balance_parcial(&d, &todo, *q).unwrap(), cuadro)))
        .collect();
    assert!(quedan.windows(2).all(|p| p[1] < p[0]), "a más intensidad, menos color: {quedan:?}");
    // a la mitad, más o menos la mitad (en mired, un paso igual se ve igual)
    let mitad = quedan[2] / quedan[0];
    assert!((0.35..0.6).contains(&mitad), "{mitad}");
    let mut lejos = Develop::neutral();
    lejos.set("wb.temp", 3000.0).unwrap();
    let t = wb(&balance_parcial(&Develop::neutral(), &lejos, 0.5).unwrap()).0;
    let en_mired = 2e6 / (1e6 / 6500.0 + 1e6 / 3000.0);
    assert!((t - en_mired).abs() < 1.0, "a la mitad, {t} K, y son {en_mired:.0} K (4.750 si se mezclan los kelvin)");
    for q in [-0.1, 1.1, f64::NAN] {
        assert!(balance_parcial(&d, &todo, q).is_err());
    }
}

// ---------------------------------------------------------------- en una película

/// En una película, el borde del escaneo es la montura o película sin exponer: lo que haya en esa franja no cambia nada. En una foto
/// digital el borde es foto, y sí.
#[test]
fn en_una_pelicula_el_borde_no_cuenta() {
    let (w, h) = (600, 400);
    let con_borde = |borde: [f64; 3]| {
        foto(w, h, |x, y| {
            let dentro = (40..w - 40).contains(&x) && (28..h - 28).contains(&y);
            if dentro { escena(x as f64 / w as f64, y as f64 / h as f64, [1.0, 0.8, 0.6]) } else { borde }
        })
    };
    let (negro, claro) = (con_borde([0.004; 3]), con_borde([0.5, 0.6, 0.7]));
    let medidas = |s: &Session, m: Material| {
        let d = Develop::neutral().with_interpretation(Interpretation::of(m)).unwrap();
        (s.auto_light(&d).unwrap(), s.auto_balance(&d).unwrap(), s.auto_bw_mix(&d).unwrap())
    };
    assert_eq!(medidas(&negro, Material::PositiveColour), medidas(&claro, Material::PositiveColour));
    assert_ne!(medidas(&negro, Material::Digital).0, medidas(&claro, Material::Digital).0);
}

/// La mezcla del blanco y negro y el cuentagotas, en un negativo color, leen el positivo: el escaneo es naranja de punta a punta.
#[test]
fn en_un_negativo_color_se_lee_el_positivo() {
    let (s, d) = negativo("negativo_color_16.tif", Material::NegativeColour);
    let m = s.auto_bw_mix(&d).unwrap();
    assert_eq!((&m.interpretation, &m.develop.negative), (&d.interpretation, &d.develop.negative));
    // el mismo positivo, ya hecho, como una foto cualquiera
    let mut crudo = d.clone();
    crudo.develop.negative = Default::default();
    crudo.interpretation = Interpretation::of(Material::PositiveColour);
    let naranja = s.auto_bw_mix(&crudo).unwrap();
    assert_ne!(m.develop.bw_mix, naranja.develop.bw_mix, "mide el escaneo y no el positivo");
    // lo que se pincha sale gris
    let mut vistos = 0;
    for (x, y) in [(0.3, 0.3), (0.5, 0.5), (0.7, 0.4), (0.4, 0.7)] {
        let Ok(b) = s.pick_balance(&d, x, y) else { continue };
        if b.resto.is_some() {
            continue;
        }
        vistos += 1;
        // el mismo cuadro que lee, 17 × 17
        let (w, h) = (s.working().width as f64, s.working().height as f64);
        let cuadro = (x - 8.0 / w, y - 8.0 / h, x + 9.0 / w, y + 9.0 / h);
        let (antes, queda) = (color(revelado(&s, &d, cuadro)), color(revelado(&s, &b.documento, cuadro)));
        println!("negativo color, ({x}, {y}): de {antes:.3} a {queda:.3}");
        assert!(queda < 0.06 && queda <= antes, "({x}, {y}): de {antes:.3} a {queda:.3}");
    }
    assert!(vistos >= 2, "sólo {vistos}");
}

// ---------------------------------------------------------------- T100: la luz y el balance, en una orden

/// K1: con una dominante, el balance y después la luz; sin ella, sólo la luz. El umbral, a los dos lados.
#[test]
fn t100_el_balance_solo_si_hay_dominante() {
    let (mut movidas, mut quietas) = (0, 0);
    // de casi nada a mucho, hacia el azul, el rojo, el verde y el magenta
    for luz in [
        [1.0, 1.0, 1.0],
        [1.005, 1.0, 0.99],
        [1.02, 1.0, 0.98],
        [1.03, 1.0, 0.96],
        [1.05, 1.0, 0.93],
        [1.3, 1.0, 0.7],
        [0.8, 1.0, 1.3],
        [1.0, 0.97, 1.0],
        [0.98, 1.0, 0.98],
        [1.0, 0.9, 1.0],
    ] {
        let s = foto(300, 200, |x, y| escena(x as f64 / 300.0, y as f64 / 200.0, luz));
        // también partiendo de un balance ya puesto, y con el color apagado
        let mut puesto = Develop::neutral();
        puesto.set("wb.temp", 5000.0).unwrap();
        let apagado = aplicar_apagado(&puesto);
        for d in [Develop::neutral(), puesto, apagado] {
            let b = s.auto_balance(&d).unwrap();
            let antes = if d.sections_off.is_empty() { wb(&d) } else { (6500.0, 0.0) };
            let hay = (1e6 / wb(&b).0 - 1e6 / antes.0).abs() >= 8.0 || (wb(&b).1 - antes.1).abs() >= 4.0;
            let a = s.auto_fix(&d).unwrap();
            assert_eq!(a, s.auto_light(if hay { &b } else { &d }).unwrap(), "{luz:?}: hay {hay}");
            if hay {
                movidas += 1
            } else {
                quietas += 1
            }
            if !hay {
                // (con «Color» apagado, el que se ve es el de la cámara)
                assert_eq!(wb(&a), antes, "{luz:?}: ha tocado el balance sin dominante");
                if d.sections_off.is_empty() {
                    assert_eq!(a.develop.wb, d.develop.wb, "{luz:?}: ha tocado el balance sin dominante");
                }
            }
            assert_eq!(s.auto_fix(&a).unwrap(), a, "{luz:?}: dos veces no es una");
        }
    }
    assert!(movidas >= 10 && quietas >= 1, "{movidas} con dominante y {quietas} sin ella");

    // El umbral, por los dos lados: del balance que saldría, apartado un poco menos y un poco más.
    let s = foto(300, 200, |x, y| escena(x as f64 / 300.0, y as f64 / 200.0, [1.3, 1.0, 0.7]));
    let suyo = wb(&s.auto_balance(&Develop::neutral()).unwrap());
    for (mired, matiz, hay) in [
        (7.5, 0.0, false),
        (-7.5, 0.0, false),
        (8.5, 0.0, true),
        (-8.5, 0.0, true),
        (0.0, 3.0, false),
        (0.0, -3.0, false),
        (0.0, 5.0, true),
        (0.0, -5.0, true),
        (7.0, 3.0, false),
    ] {
        let mut d = Develop::neutral();
        d.set("wb.temp", 1e6 / (1e6 / suyo.0 + mired)).unwrap();
        d.set("wb.tint", suyo.1 + matiz).unwrap();
        let a = s.auto_fix(&d).unwrap();
        assert_eq!(wb(&a) != wb(&d), hay, "a {mired} mired y {matiz} de matiz del suyo");
        assert_eq!(a.develop.wb.mode == WbMode::Auto, hay);
    }
}

fn aplicar_apagado(d: &Develop) -> Develop {
    let mut d = d.clone();
    d.sections_off.insert("color".into());
    d
}

/// K2: su `auto_fix` sobre la foto entera, en las que no tienen nada quemado.
#[test]
fn t100_lo_mismo_que_auto_fix_de_lightcraft() {
    let mut n = 0;
    for f in [
        "srgb_8.png",
        "p3_16.tif",
        "srgb_q90.jpg",
        "geometria/manchas.png",
        "geometria/perspectiva.png",
        "geometria/horizonte_m6.png",
        "geometria/horizonte_p3.png",
        "geometria/verticales_m4.png",
    ] {
        if quemado(&ruta(f)) > 0.0 {
            continue;
        }
        let s = Session::open(&ruta(f)).unwrap();
        for t in [None, Some(4000.0), Some(9000.0)] {
            let mut d = Develop::neutral();
            if let Some(t) = t {
                d.set("wb.temp", t).unwrap();
            }
            let suyo = lightcraft_pipeline::auto::auto_fix(
                &s.working(),
                &lightcraft_pipeline::SourceInfo::default(),
                &d.develop,
            );
            assert_eq!(s.auto_fix(&d).unwrap().develop, suyo, "{f} desde {t:?}");
            n += 1;
        }
    }
    assert!(n >= 6, "sólo {n} casos: las demás tienen algo quemado");
}

/// K3 y K4: una dominante que no cabe en los topes tampoco se mueve la segunda vez; y en un negativo, no.
#[test]
fn t100_fuera_de_los_topes_y_en_un_negativo() {
    let mut en_el_tope = 0;
    for luz in [
        [1.0, 0.25, 0.02],
        [1.0, 0.5, 0.05],
        [1.0, 0.4, 0.1],
        [1.0, 0.3, 0.2],
        [0.1, 0.4, 1.0],
        [0.3, 1.0, 0.3],
        [1.0, 0.3, 1.0],
    ] {
        let s = foto(300, 200, |x, y| escena(x as f64 / 300.0, y as f64 / 200.0, luz));
        let una = s.auto_fix(&Develop::neutral()).unwrap();
        println!("{luz:?}: {:?}", wb(&una));
        en_el_tope += (wb(&una).0 == 2000.0 || wb(&una).0 == 50000.0 || wb(&una).1.abs() == 150.0) as usize;
        assert_eq!(s.auto_fix(&una).unwrap(), una, "{luz:?}");
    }
    assert!(en_el_tope > 0, "ninguna dominante llega a los topes");
    for (f, m) in [("negativo_color_16.tif", Material::NegativeColour), ("negativo_bn_16.tif", Material::NegativeBw)] {
        let (s, d) = negativo(f, m);
        assert_eq!(s.auto_fix(&d).unwrap_err().to_string(), s.auto_light(&d).unwrap_err().to_string(), "{f}");
    }
}

// ---------------------------------------------------------------- A7: el tiempo

#[test]
#[ignore = "mide tiempos: a solas y en release"]
fn a7_a_12_mp_no_se_hace_esperar() {
    let luz = dominante(4500.0, 10.0);
    let (w, h) = (4000, 3000);
    let s = foto(w, h, |x, y| escena(x as f64 / w as f64, y as f64 / h as f64, luz));
    let d = Develop::neutral();
    let medir = |f: &dyn Fn()| {
        f();
        let t = Instant::now();
        f();
        t.elapsed().as_secs_f64() * 1000.0
    };
    let tiempos = [
        ("cuentagotas", medir(&|| drop(s.pick_balance(&d, 0.4, 0.3).unwrap())), 100.0),
        ("Auto", medir(&|| drop(s.auto_light(&d).unwrap())), 300.0),
        ("balance", medir(&|| drop(s.auto_balance(&d).unwrap())), 300.0),
        ("mezcla", medir(&|| drop(s.auto_bw_mix(&d).unwrap())), 300.0),
        ("luz y balance", medir(&|| drop(s.auto_fix(&d).unwrap())), 300.0),
    ];
    for (que, ms, tope) in tiempos {
        println!("A7: {que}, {ms:.0} ms");
        assert!(ms <= tope, "{que}: {ms:.0} ms, más de {tope}");
    }
}
