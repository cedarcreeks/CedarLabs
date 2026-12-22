//! El tamaño y el enfoque de salida de CedarLabs contra la tabla que escribe Lightcraft con sus propias funciones
//! (I13.4, X1 y X2; DT037): `engine/herramientas/oraculo_lightcraft`, en el commit fijado. Se exige 0 diferencias.

use cedar_develop::salida::{Resize, ResizeMode, SharpenAmount, SharpenFor, output_sharpen_u8, output_sharpen_u16};
use serde_json::Value;

fn oraculo() -> Value {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/oraculo_lightcraft.json");
    serde_json::from_str(&std::fs::read_to_string(&p).expect("la tabla del oráculo")).expect("json")
}

/// El commit de Lightcraft con el que se escribió la tabla es el que fija `Cargo.lock`: si se sube Lightcraft, la tabla se
/// regenera con su generador.
#[test]
fn la_tabla_es_del_lightcraft_fijado() {
    let lock =
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock")).unwrap();
    let t = oraculo();
    let sha = t["lightcraft"].as_str().unwrap();
    assert!(lock.contains(&format!("lightcraft?rev={sha}#{sha}")), "la tabla es de {sha} y Cargo.lock fija otro");
}

#[test]
fn el_tamaño_de_salida_es_el_de_lightcraft() {
    let t = oraculo();
    let casos = t["resize"].as_array().unwrap();
    assert!(casos.len() >= 5000, "{} casos", casos.len());
    let mut modos = std::collections::BTreeSet::new();
    let mut distintos = Vec::new();
    let mut ampliados = 0;
    for c in casos {
        let mode: ResizeMode = serde_json::from_value(c["mode"].clone()).unwrap();
        modos.insert(c["mode"].as_str().unwrap().to_string());
        let r = Resize {
            mode,
            value: c["value"].as_f64().unwrap() as f32,
            height: c["height"].as_u64().unwrap() as u32,
            dont_enlarge: c["dont_enlarge"].as_bool().unwrap(),
        };
        let (w, h) = (c["w"].as_f64().unwrap(), c["h"].as_f64().unwrap());
        let esperado = (c["out"][0].as_u64().unwrap() as usize, c["out"][1].as_u64().unwrap() as usize);
        let escala = c["scale"].as_f64().unwrap();
        if esperado.0 as f64 > w.max(1.0) {
            ampliados += 1;
        }
        if r.apply(w, h) != esperado || r.scale(w, h).to_bits() != escala.to_bits() {
            distintos.push(format!("{c} → {:?} {}", r.apply(w, h), r.scale(w, h)));
        }
    }
    assert_eq!(modos.len(), 8, "{modos:?}");
    assert!(ampliados > 0, "la tabla no tiene ningún caso ampliado: no juzgaría «no ampliar»");
    assert!(
        distintos.is_empty(),
        "{} de {} distintos, p. ej. {:?}",
        distintos.len(),
        casos.len(),
        &distintos[..distintos.len().min(3)]
    );
}

#[test]
fn el_enfoque_de_salida_es_el_de_lightcraft() {
    let t = oraculo();
    let mut juzgadas = 0;
    let mut movidas = 0;
    for caso in t["sharpen"].as_array().unwrap() {
        let (w, h) = (caso["width"].as_u64().unwrap() as usize, caso["height"].as_u64().unwrap() as usize);
        let a8: Vec<u8> = serde_json::from_value(caso["rgba8"].clone()).unwrap();
        let a16: Vec<u16> = serde_json::from_value(caso["rgb16"].clone()).unwrap();
        for s in caso["salidas"].as_array().unwrap() {
            let destino: SharpenFor = serde_json::from_value(s["for"].clone()).unwrap();
            let cantidad: SharpenAmount = serde_json::from_value(s["amount"].clone()).unwrap();
            let e8: Vec<u8> = serde_json::from_value(s["rgba8"].clone()).unwrap();
            let e16: Vec<u16> = serde_json::from_value(s["rgb16"].clone()).unwrap();
            let mut o8 = a8.clone();
            output_sharpen_u8(&mut o8, w, h, destino, cantidad);
            assert_eq!(o8, e8, "8 bits, {w}×{h}, {destino:?} {cantidad:?}");
            // Lightcraft enfoca el de 16 bits en RGB; CedarLabs, en RGBA con el alfa al máximo, que no se toca.
            let mut o16: Vec<u16> = a16.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], u16::MAX]).collect();
            output_sharpen_u16(&mut o16, w, h, destino, cantidad);
            let rgb: Vec<u16> = o16.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
            assert!(o16.as_chunks::<4>().0.iter().all(|p| p[3] == u16::MAX), "el alfa se tocó");
            assert_eq!(rgb, e16, "16 bits, {w}×{h}, {destino:?} {cantidad:?}");
            juzgadas += 1;
            if destino != SharpenFor::None && w >= 3 && h >= 3 {
                assert!(e8 != a8 && e16 != a16, "{w}×{h} {destino:?} {cantidad:?}: el enfoque no mueve la imagen");
                movidas += 1;
            } else {
                assert!(e8 == a8 && e16 == a16, "{w}×{h} {destino:?}: sin enfoque, la imagen cambia");
            }
        }
    }
    assert_eq!((juzgadas, movidas), (36, 18), "casos juzgados y con enfoque");
}
