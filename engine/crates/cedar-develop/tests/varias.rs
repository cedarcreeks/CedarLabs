//! T085: sumar a varias fotos, cada una desde lo suyo, e igualar la exposición por los datos de la toma. Criterio escrito antes del
//! código (`docs/PENDIENTES.md`).

use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

use cedar_develop::apagadas::{self, APAGABLES};
use cedar_develop::metadatos::Toma;
use cedar_develop::varias::{self, Cambiada, SUMABLES};
use cedar_develop::{Develop, Document, Material, Session, inspector};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_profile;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use lightcraft_develop::WbMode;
use lightcraft_develop::controls::{self, CONTROLS};
use proptest::prelude::*;
use serde_json::{Value, json};

#[path = "comun/prueba.rs"]
#[allow(dead_code)]
mod prueba;

const MATERIALES: [Material; 4] =
    [Material::Digital, Material::NegativeColour, Material::NegativeBw, Material::PositiveColour];

/// Un documento con cada control del inspector en `t[i]` de su rango (−1, el mínimo; 1, el máximo).
fn al_azar(m: Material, t: &[f64]) -> Develop {
    let mut d = Develop::neutral().with_material(m).unwrap();
    let suyos = CONTROLS.iter().filter(|c| inspector::oculto(c.id, m).is_none());
    for (c, t) in suyos.zip(t.iter().cycle()) {
        let hacia = if *t < 0.0 { c.min } else { c.max };
        d.set(c.id, c.default + t.abs() * (hacia - c.default)).unwrap();
    }
    d
}

fn se_ve(d: &Develop, id: &str) -> f64 {
    inspector::presentado(id, d.visible().get(id).unwrap())
}

/// El documento con ese control por defecto: lo demás.
fn sin(d: &Develop, id: &str) -> Develop {
    let mut d = d.clone();
    d.set(id, controls::find(id).unwrap().default).unwrap();
    d
}

fn json_de(d: &Develop) -> String {
    Document::from(d.clone()).to_json()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// I1: su valor más lo pedido, en la escala del inspector, hasta el tope, que se dice; y nada más cambia. Restarlo lo devuelve.
    #[test]
    fn i1_cada_una_desde_lo_suyo(
        m in 0..4usize,
        t in prop::collection::vec(-1.0..1.0f64, 37),
        i in 0..SUMABLES.len(),
        cuanto in prop_oneof![Just(1.0 / 3.0), Just(-1.0), Just(5.0), Just(-20.0), -150.0..150.0f64],
    ) {
        let (d, (id, ..)) = (al_azar(MATERIALES[m], &t), SUMABLES[i]);
        if inspector::oculto(id, MATERIALES[m]).is_some() {
            prop_assert!(varias::sumar(&d, id, cuanto).is_err());
            return Ok(());
        }
        let c = controls::find(id).unwrap();
        let (min, max) = (inspector::presentado(id, c.min), inspector::presentado(id, c.max));
        let (antes, Cambiada { develop: r, tope }) = (se_ve(&d, id), varias::sumar(&d, id, cuanto).unwrap());
        let cabe = (min..=max).contains(&(antes + cuanto));
        prop_assert_eq!(tope, !cabe, "{} {} + {}", id, antes, cuanto);
        prop_assert!((se_ve(&r, id) - (antes + cuanto).clamp(min, max)).abs() < 1e-6, "{} {} + {}", id, antes, cuanto);
        prop_assert_eq!(json_de(&sin(&r, id)), json_de(&sin(&d, id)));
        if cabe {
            let v = varias::sumar(&r, id, -cuanto).unwrap();
            prop_assert!(!v.tope && (se_ve(&v.develop, id) - antes).abs() < 1e-6);
        }
    }

    /// I4: con secciones apagadas, lo que saldría de la misma foto con ellas a cero. Las que no toca siguen apagadas, con lo suyo.
    #[test]
    fn i4_lo_apagado_cuenta_como_cero(
        t in prop::collection::vec(-1.0..1.0f64, 37),
        i in 0..SUMABLES.len(),
        apaga in prop::collection::vec(any::<bool>(), APAGABLES.len()),
        cuanto in -30.0..30.0f64,
        luz in -3.0..3.0f64,
    ) {
        let lleno = al_azar(Material::Digital, &t);
        let si: Vec<&str> = inspector::secciones(Material::Digital)
            .iter()
            .map(|(s, _)| s.id)
            .filter(|s| APAGABLES.iter().zip(&apaga).any(|((a, _), si)| a == s && *si))
            .collect();
        let d = si.iter().fold(lleno.clone(), |d, s| apagadas::aplicar(&d, 300, 200, "section.off", s).unwrap());
        let (id, ..) = SUMABLES[i];
        for (id, r, cero) in [
            (id, varias::sumar(&d, id, cuanto).unwrap(), varias::sumar(&d.visible(), id, cuanto).unwrap()),
            (
                "light.exposure",
                varias::igualar_exposicion(&d, luz, &d, 0.0).unwrap(),
                varias::igualar_exposicion(&d.visible(), luz, &d.visible(), 0.0).unwrap(),
            ),
        ] {
            prop_assert_eq!(r.tope, cero.tope);
            prop_assert_eq!(json_de(&r.develop.visible()), json_de(&cero.develop));
            let suya = match id.split('.').next().unwrap() {
                "light" => "luz",
                "effects" => "presencia",
                _ => "color",
            };
            let siguen: BTreeSet<String> = si.iter().filter(|s| **s != suya).map(|s| s.to_string()).collect();
            let quedan: BTreeSet<String> = r.develop.sections_off.iter().filter(|s| *s != suya).cloned().collect();
            prop_assert_eq!(&quedan, &siguen);
            for (s, campos) in APAGABLES.iter().filter(|(s, _)| siguen.contains(*s)) {
                let (a, b) = (serde_json::to_value(&d.develop).unwrap(), serde_json::to_value(&r.develop.develop).unwrap());
                prop_assert!(campos.iter().all(|c| a.get(c) == b.get(c)), "{s} perdió lo suyo");
            }
        }
    }
}

/// Tres tercios son uno, y quitarlo deja la foto sin tocar: ni un resto que marque la sección como cambiada.
#[test]
fn i1_ida_y_vuelta_a_cero() {
    for (id, paso, grande) in SUMABLES {
        let cero = Develop::neutral();
        let mut d = cero.clone();
        for _ in 0..3 {
            d = varias::sumar(&d, id, paso).unwrap().develop;
        }
        assert!((se_ve(&d, id) - 3.0 * paso).abs() < 1e-8);
        for _ in 0..3 {
            d = varias::sumar(&d, id, -paso).unwrap().develop;
        }
        d = varias::sumar(&varias::sumar(&d, id, -grande).unwrap().develop, id, grande).unwrap().develop;
        assert_eq!(d.get(id).unwrap(), cero.get(id).unwrap(), "{id}");
        assert_eq!(varias::sumar(&cero, id, 0.0).unwrap(), Cambiada { develop: cero, tope: false });
    }
}

/// El balance «Tal cual» no lee la temperatura guardada: se suma desde el de la toma.
#[test]
fn i1_desde_el_balance_de_la_toma() {
    let mut d = Develop::neutral();
    (d.develop.wb.temp, d.develop.wb.tint) = (3200.0, 40.0);
    assert_eq!(d.develop.wb.mode, WbMode::AsShot);
    let r = varias::sumar(&d, "wb.temp", 5.0).unwrap().develop;
    assert!((se_ve(&r, "wb.temp") - 5.0).abs() < 1e-8 && r.get("wb.tint").unwrap() == 0.0);
    let r = varias::sumar(&d, "wb.tint", -5.0).unwrap().develop;
    assert!((se_ve(&r, "wb.tint") + 5.0).abs() < 1e-8 && r.get("wb.temp").unwrap() == 6500.0);
}

fn oraculo() -> Value {
    let ruta = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/oraculo_varias.json");
    serde_json::from_slice(&std::fs::read(ruta).unwrap()).unwrap()
}

fn con_valores(v: &Value) -> Develop {
    let mut d = Develop::neutral();
    for (id, v) in v.as_object().unwrap() {
        d.set(id, v.as_f64().unwrap()).unwrap();
    }
    d
}

fn iguales(d: &Develop, v: &Value) {
    for (id, v) in v.as_object().unwrap() {
        let (nuestro, suyo) = (d.get(id).unwrap(), v.as_f64().unwrap());
        assert!((nuestro - suyo).abs() < 1e-9, "{id}: {nuestro} y {suyo}");
    }
}

/// I2: los mismos valores que las dos órdenes de Lightcraft en su `Session`.
#[test]
fn i2_como_lightcraft() {
    let o = oraculo();
    let (sumar, igualar) = (o["sumar"].as_array().unwrap(), o["igualar"].as_array().unwrap());
    assert_eq!((sumar.len(), igualar.len()), (24, 25));
    let mut topes = 0;
    for c in sumar {
        for i in 0..2 {
            let d = con_valores(&c["antes"][i]);
            let r = varias::sumar(&d, c["control"].as_str().unwrap(), c["cuanto"].as_f64().unwrap()).unwrap();
            iguales(&r.develop, &c["despues"][i]);
            topes += r.tope as usize;
        }
    }
    assert!(topes > 3, "pocos llegan al tope: {topes}");
    for c in igualar {
        let toma = |i: usize| {
            let t = &c["tomas"][i];
            let v = t[0].as_str().unwrap();
            let s = v.strip_prefix("1/").map_or_else(|| v.parse().unwrap(), |n| 1.0 / n.parse::<f64>().unwrap());
            Toma { exposicion: Some(s), f: t[1].as_f64(), iso: Some(t[2].as_u64().unwrap() as u32) }
        };
        let (activa, otra) = (con_valores(&c["antes"][0]), con_valores(&c["antes"][1]));
        let r = varias::igualar_exposicion(&otra, toma(1).luz().unwrap(), &activa, toma(0).luz().unwrap()).unwrap();
        iguales(&r.develop, &c["despues"][1]);
        iguales(&activa, &c["despues"][0]);
        let e = r.develop.get("light.exposure").unwrap();
        assert_eq!(r.tope, e.abs() == 5.0, "{c}");
    }
}

/// La escena de prueba con su luz por `pasos` (en luz de verdad, no en códigos), a 16 bits.
fn escena(pasos: f64) -> Session {
    let q = |x: f64| {
        let v = prueba::srgb_decodificar(x.clamp(0.0, 1.0)) * 0.1 * pasos.exp2();
        assert!(v < 1.0, "quemada: no se puede igualar");
        (prueba::srgb_codificar(v) * 65535.0).round() as u16
    };
    let datos = prueba::pixeles().iter().flat_map(|p| [q(p[0]), q(p[1]), q(p[2]), u16::MAX]).collect();
    let (width, height) = (prueba::ANCHO as u32, prueba::ALTO as u32);
    let buf = RenderBuffer { width, height, channels: 4, data: RenderData::U16(datos) };
    Session::from_bytes(&encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap()
}

fn foto(s: &Session, d: &Develop, lado: u32) -> Vec<u8> {
    let req = RenderRequest { max_side: lado, bits: 8, clip_overlay: false };
    let r = s.render(&Document::from(d.clone()), req, &AtomicBool::new(false)).unwrap();
    match r.buffer.data {
        RenderData::U8(v) => v,
        RenderData::U16(_) => panic!("se pidieron 8 bits"),
    }
}

/// I3: la misma escena con más y menos luz sale igual después, y antes no lo era.
#[test]
fn i3_la_misma_escena_con_otra_luz() {
    let mut referencia = Develop::neutral();
    for (id, v) in [("light.exposure", 0.4), ("light.contrast", 25.0), ("color.vibrance", 20.0)] {
        referencia.set(id, v).unwrap();
    }
    let objetivo = foto(&escena(0.0), &referencia, 384);
    for pasos in [-3.0, -1.5, -0.4, 0.7, 2.0, 3.0] {
        // Las demás ya comparten el revelado (Sincronizar): sólo difieren en la luz de la toma.
        let s = escena(pasos);
        let r = varias::igualar_exposicion(&referencia, 7.25 + pasos, &referencia, 7.25).unwrap();
        assert!(!r.tope);
        let lejos = |d: &Develop| {
            let v = foto(&s, d, 384);
            v.iter().zip(&objetivo).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
        };
        let (antes, despues) = (lejos(&referencia), lejos(&r.develop));
        assert!(despues <= 1 && antes > 10, "{pasos} pasos: de {antes} a {despues} niveles");
    }
}

/// Lo que no se puede, dicho; y los datos de la toma que faltan o no pueden ser.
#[test]
fn lo_que_no_se_puede() {
    let d = Develop::neutral();
    for (id, cuanto) in
        [("geometry.vertical", 5.0), ("nada", 1.0), ("light.exposure", f64::NAN), ("wb.temp", f64::INFINITY)]
    {
        assert!(varias::sumar(&d, id, cuanto).is_err(), "{id} + {cuanto}");
    }
    for m in [Material::NegativeColour, Material::NegativeBw] {
        let n = d.clone().with_material(m).unwrap();
        for (a, b) in [(&n, &d), (&d, &n)] {
            let e = varias::igualar_exposicion(a, 1.0, b, 2.0).unwrap_err().to_string();
            assert!(e.contains("negativo"), "{e}");
        }
    }
    assert!(varias::igualar_exposicion(&d, f64::NAN, &d, 1.0).is_err());
    assert!(varias::igualar_exposicion(&d, 1.0, &d, f64::INFINITY).is_err());
    let bien = Toma { exposicion: Some(0.01), f: Some(4.0), iso: Some(100) };
    assert!((bien.luz().unwrap() - (0.0625f64).log2()).abs() < 1e-12);
    for mal in [
        Toma { exposicion: None, ..bien },
        Toma { f: None, ..bien },
        Toma { iso: None, ..bien },
        Toma { exposicion: Some(0.0), ..bien },
        Toma { exposicion: Some(-1.0), ..bien },
        Toma { f: Some(0.0), ..bien },
        Toma { f: Some(-4.0), ..bien },
        Toma { iso: Some(0), ..bien },
    ] {
        assert_eq!(mal.luz(), None, "{mal:?}");
    }
}

/// Los datos salen del fichero sin revelarlo: el JPEG de prueba, 1/250 s a f/8 y 400 ISO; uno sin EXIF, nada.
#[test]
fn los_datos_de_la_toma() {
    let de = |f: &str| {
        let ruta = format!("{}/../../fixtures/{f}", env!("CARGO_MANIFEST_DIR"));
        Toma::leer(&std::fs::read(ruta).unwrap())
    };
    let t = de("meta_camara.jpg");
    assert!((t.exposicion.unwrap() - 0.004).abs() < 1e-9 && t.f == Some(8.0) && t.iso == Some(400), "{t:?}");
    assert_eq!(de("gris_16.png"), Toma::default());
    assert_eq!(Toma::leer(b""), Toma::default());
}

/// Cada sumable está en el inspector, con el nombre de allí, y sus dos pasos: un tercio y uno la exposición, 5 y 20 los demás.
#[test]
fn los_que_se_suman() {
    let v: Value = serde_json::from_str(&varias::sumables_json()).unwrap();
    assert_eq!(v.as_array().unwrap().len(), SUMABLES.len());
    assert_eq!(v[0], json!({"id": "light.exposure", "nombre": "Exposición", "paso": 1.0 / 3.0, "grande": 1.0}));
    let ajustes = cedar_develop::por_defecto();
    for (id, paso, grande) in SUMABLES {
        let pasos = if id == "light.exposure" { (1.0 / 3.0, 1.0) } else { (5.0, 20.0) };
        assert!((paso, grande) == pasos && controls::get(&ajustes, id).is_some(), "{id}");
    }
}
