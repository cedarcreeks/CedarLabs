//! I13.1, C1 («ningún control ficticio»): el balance de blancos por su id mueve el revelado, como en Lightcraft.
//!
//! Con el modo «Tal cual» (el de por defecto) el motor no lee `wb.temp` ni `wb.tint`; el `develop.set` de Lightcraft
//! pasa el modo a «Personalizado» al fijarlos, partiendo del balance que se ve. Hasta el 17-dic, `Develop::set` no lo
//! hacía y los dos controles no movían nada (lo destapó la exploración de C1 en `CedarChecks`).

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Session};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;

fn ruta(n: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(n)
}

fn render16(s: &Session, d: &Develop) -> Vec<u16> {
    let no = AtomicBool::new(false);
    let r = s
        .render(&Document::from(d.clone()), RenderRequest { max_side: 0, bits: 16, clip_overlay: false }, &no)
        .unwrap();
    let RenderData::U16(v) = r.buffer.data else { panic!("16 bits") };
    v
}

/// La media de cada canal (R, G, B) de un render RGBA.
fn medias(v: &[u16]) -> [f64; 3] {
    let n = (v.len() / 4) as f64;
    let mut m = [0.0; 3];
    for p in v.as_chunks::<4>().0 {
        for c in 0..3 {
            m[c] += p[c] as f64 / n;
        }
    }
    m
}

fn con(id: &str, v: f64) -> Develop {
    let mut d = Develop::neutral();
    d.set(id, v).unwrap();
    d
}

#[test]
fn bajar_la_temperatura_enfria_y_subirla_calienta() {
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let [r0, _, b0] = medias(&render16(&s, &Develop::neutral()));
    let [rf, _, bf] = medias(&render16(&s, &con("wb.temp", 4000.0)));
    let [rc, _, bc] = medias(&render16(&s, &con("wb.temp", 10000.0)));
    // Como en Lightroom: la temperatura dice qué luz había; decir que era más cálida corrige hacia el azul.
    assert!(bf - rf > b0 - r0 + 500.0, "a 4000 K no enfría: B−R {:.0} frente a {:.0}", bf - rf, b0 - r0);
    assert!(bc - rc < b0 - r0 - 500.0, "a 10000 K no calienta: B−R {:.0} frente a {:.0}", bc - rc, b0 - r0);
}

#[test]
fn el_matiz_positivo_va_hacia_el_magenta() {
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let [r0, g0, b0] = medias(&render16(&s, &Develop::neutral()));
    let [r, g, b] = medias(&render16(&s, &con("wb.tint", 50.0)));
    assert!(g - (r + b) / 2.0 < g0 - (r0 + b0) / 2.0 - 500.0, "+50 de matiz no resta verde");
}

#[test]
fn el_balance_tal_cual_fijado_a_mano_no_cambia_nada() {
    // En una imagen no raw, «tal cual» es 6500 K y 0 de matiz: fijarlos ahí deja el revelado idéntico.
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let neutro = render16(&s, &Develop::neutral());
    assert!(render16(&s, &con("wb.temp", 6500.0)) == neutro, "6500 K no es el «tal cual»");
    assert!(render16(&s, &con("wb.tint", 0.0)) == neutro, "0 de matiz no es el «tal cual»");
}

#[test]
fn fijar_el_matiz_conserva_la_temperatura_y_al_reves() {
    let mut d = Develop::neutral();
    d.set("wb.temp", 4200.0).unwrap();
    d.set("wb.tint", 12.0).unwrap();
    assert_eq!((d.get("wb.temp").unwrap(), d.get("wb.tint").unwrap()), (4200.0, 12.0));
    // Y el documento, de ida y vuelta, se revela igual.
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let json = serde_json::to_string(&d).unwrap();
    let vuelta: Develop = serde_json::from_str(&json).unwrap();
    assert!(render16(&s, &vuelta) == render16(&s, &d), "el balance no sobrevive al documento");
}
