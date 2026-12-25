//! T071 (DT144): los ajustes de máscara de Lightroom y de Camera Raw. Criterio escrito antes (`docs/PENDIENTES.md`, T071): F1, los
//! valores que lee Lightcraft; F2, nada se pierde en silencio; F5, un preset de revelado no se toma por uno de máscara; F6, un
//! fichero roto es un error.

#[path = "comun/lightcraft.rs"]
#[allow(dead_code)]
mod lightcraft;

use std::collections::BTreeMap;

use cedar_develop::lightroom::{LOCALES, leer};
use cedar_develop::mascaras::CONTROLES;
use serde_json::{Value, json};

fn oraculo() -> Vec<Value> {
    let v: Value = serde_json::from_str(include_str!("../../../fixtures/oraculo_locales.json")).unwrap();
    assert_eq!(v["lightcraft"], cedar_develop::LIGHTCRAFT_REV, "la tabla es de otra versión de Lightcraft");
    v["ficheros"].as_array().unwrap().clone()
}

fn xmp(atributos: &str) -> Vec<u8> {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" {atributos}/></rdf:RDF></x:xmpmeta>"#
    )
    .into_bytes()
}

#[test]
fn la_tabla_es_la_de_lightcraft() {
    let t = lightcraft::fuente("crates/engine/src/crs_masks.rs");
    let i = t.find("const LOCAL: ").unwrap();
    let suyas: Vec<(String, String, f64)> = t[i..i + t[i..].find("];").unwrap()]
        .lines()
        .filter_map(|l| l.trim().strip_prefix("(\"")?.strip_suffix("),"))
        .map(|l| {
            let c: Vec<&str> = l.split(['"', ',', ' ']).filter(|s| !s.is_empty()).collect();
            (c[0].into(), c[1].into(), c[2].parse().unwrap())
        })
        .collect();
    let nuestras: Vec<_> = LOCALES.iter().map(|(a, b, k)| (a.to_string(), b.to_string(), *k)).collect();
    assert_eq!((suyas.len(), suyas), (22, nuestras));
}

/// F1 y F2.
#[test]
fn se_lee_lo_que_lee_lightcraft_y_lo_demas_se_dice() {
    let (mut locales, mut de_revelado, mut dichos) = (0, 0, 0);
    for f in oraculo() {
        let fichero = f["fichero"].as_str().unwrap();
        let r = leer(fichero, f["texto"].as_str().unwrap().as_bytes());
        let suyo = &f["leido"];
        if suyo.is_null() {
            // Un preset de revelado que además lleva campos locales: es lo que dice ser, y los locales se dicen.
            let r = r.unwrap();
            assert!(!r.de_mascara && r.ajustes == json!({"light": {"exposure": 0.5}}), "{fichero}: {r:?}");
            assert!(f["texto"].as_str().unwrap().contains("crs:Local") == !r.perdido.is_empty(), "{fichero}: {r:?}");
            de_revelado += 1;
            continue;
        }
        let v = |k: &str| suyo["ajustes"][k].as_f64().unwrap();
        // Lo que aquí hay de lo suyo, sin los ceros; y su tinte sin saturación (o con ella negativa), que no se ve.
        let esperado: BTreeMap<&str, f64> = CONTROLES
            .iter()
            .map(|c| (c.id, if c.id == "color_sat" { v(c.id).max(0.0) } else { v(c.id) }))
            .filter(|(k, x)| *x != 0.0 && (*k != "color_hue" || v("color_sat") > 0.0))
            .collect();
        let suyos_sin_sitio = suyo["guarda"].as_array().unwrap().len() + usize::from(v("moire") != 0.0);
        if esperado.is_empty() {
            assert!(r.is_err(), "{fichero}: {r:?}");
            continue;
        }
        let r = r.unwrap_or_else(|e| panic!("{fichero}: {e}"));
        let leido: BTreeMap<&str, f64> =
            r.ajustes.as_object().unwrap().iter().map(|(k, x)| (k.as_str(), x.as_f64().unwrap())).collect();
        assert!(r.de_mascara && leido == esperado, "{fichero}: {leido:?} frente a {esperado:?}");
        assert_eq!(r.nombre, suyo["nombre"].as_str().unwrap(), "{fichero}");
        assert_eq!(r.grupo.as_deref().unwrap_or(""), suyo["grupo"].as_str().unwrap(), "{fichero}");
        // Los suyos sin sitio aquí, con su nombre: dos de ellos se llaman igual («Saturación de la curva»).
        assert!(
            (suyos_sin_sitio == 0) == r.perdido.is_empty(),
            "{fichero}: {:?} frente a {}",
            r.perdido,
            suyo["guarda"]
        );
        assert!(
            r.perdido.len() <= suyos_sin_sitio && r.perdido.len() + 1 >= suyos_sin_sitio,
            "{fichero}: {:?} frente a {}",
            r.perdido,
            suyo["guarda"]
        );
        assert_eq!(r.perdido.iter().any(|p| p == "Muaré"), v("moire") != 0.0, "{fichero}: {:?}", r.perdido);
        dichos += r.perdido.len();
        locales += 1;
    }
    assert!(locales >= 195 && de_revelado == 40 && dichos > 300, "{locales}, {de_revelado}, {dichos}");
}

/// F5, y lo que no ajusta nada.
#[test]
fn de_que_es_cada_uno() {
    let tipo = |a: &str| leer("x.xmp", &xmp(a)).map(|p| (p.de_mascara, p.ajustes, p.perdido));
    let mascara = Ok((true, json!({"exposure": 1.0}), vec![]));
    assert_eq!(tipo(r#"crs:PresetType="Local" crs:LocalExposure2012="0.25""#), mascara);
    assert_eq!(tipo(r#"crs:LocalExposure2012="0.25" crs:ProcessVersion="15.4""#), mascara);
    // Sin tipo y con ajustes de toda la foto, es de toda la foto.
    let foto = tipo(r#"crs:LocalExposure2012="0.25" crs:Exposure2012="+1.00""#).unwrap();
    assert_eq!((foto.0, foto.1), (false, json!({"light": {"exposure": 1.0}})));
    assert!(foto.2.iter().any(|p| p.contains("LocalExposure2012")), "{:?}", foto.2);
    // El proceso de 2012 manda sobre el de antes; fuera de rango, el tope.
    let r = tipo(r#"crs:LocalClarity="0.5" crs:LocalClarity2012="-0.25" crs:LocalContrast="0.3" crs:LocalTint="7""#)
        .unwrap();
    assert_eq!(r.1, json!({"clarity": -25.0, "contrast": 30.0, "tint": 100.0}));
    // Un tinte sin saturación no se ve; el 100 de la saturación de la curva es «sin tocar».
    let r = tipo(r#"crs:LocalToningHue="240" crs:LocalCurveRefineSaturation="100" crs:LocalHue="0.1""#).unwrap();
    assert_eq!((r.1, r.2), (json!({"hue": 10.0}), vec![]));
    for (a, dice) in [
        (r#"crs:PresetType="Local" crs:LocalExposure2012="0""#, "no ajusta nada"),
        (r#"crs:PresetType="Local""#, "no ajusta nada"),
        (
            r#"crs:PresetType="Local" crs:LocalGrain="0.2" crs:LocalMoire="0.1""#,
            "sólo lleva lo que CedarLabs no tiene: Grano, Muaré",
        ),
        (r#"crs:PresetType="Look""#, "no lleva ajustes de revelado"),
    ] {
        let e = leer("Cielo.xmp", &xmp(a)).unwrap_err().to_string();
        assert!(e.contains(dice) && e.contains("«Cielo»"), "{a}: {e}");
    }
    let lua =
        |v: &str| format!("s = {{ title = \"10 ----- PIEL ----- 10\", type = \"LocalizedAdjustmentPreset\", {v} }}");
    for v in ["", "value = {}", "value = { exposure2012 = 0, }"] {
        let e = leer("a.lrtemplate", lua(v).as_bytes()).unwrap_err().to_string();
        assert!(e.contains("no ajusta nada"), "{e}");
    }
}

/// F6: ficheros con bytes cambiados, quitados o repetidos. Un error o unos ajustes en su rango, nunca un pánico.
#[test]
fn un_fichero_roto_es_un_error() {
    let mut semilla = 6u32;
    let mut azar = |n: usize| {
        semilla = semilla.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (semilla >> 8) as usize % n
    };
    let (mut bien, mut mal) = (0, 0);
    let ficheros = oraculo();
    for i in 0..20_000 {
        let f = &ficheros[i % ficheros.len()];
        let mut b = f["texto"].as_str().unwrap().as_bytes().to_vec();
        for _ in 0..=azar(4) {
            let (i, n) = (azar(b.len()), 1 + azar(40));
            let j = (i + n).min(b.len());
            match azar(4) {
                0 => b[i] = azar(256) as u8,
                1 => drop(b.drain(i..j)),
                2 => b.truncate(i.max(1)),
                _ => {
                    let trozo = b[i..j].to_vec();
                    b.splice(i..i, trozo);
                }
            }
            if b.is_empty() {
                b.push(b' ');
            }
        }
        match leer(f["fichero"].as_str().unwrap(), &b) {
            Ok(p) if p.de_mascara => {
                assert_eq!(Value::Object(cedar_develop::mascaras::ajustes(&p.ajustes).unwrap()), p.ajustes);
                bien += 1;
            }
            Ok(_) => {}
            Err(_) => mal += 1,
        }
    }
    assert!(bien > 1_000 && mal > 1_000, "{bien} y {mal}");
}
