//! T069, M1: las máscaras, contra Lightcraft. Criterio escrito antes (`docs/PENDIENTES.md`): las mismas secuencias de órdenes
//! `mask.*` en su `Session` (el oráculo, `oraculo_lightcraft mascaras`) y aquí dan las mismas máscaras, la misma elegida, el
//! mismo foco del desenfoque y el mismo recorte tras cada orden, y fallan las mismas.
//!
//! Diferencias aprobadas, escritas antes de comparar: el texto de los errores, y que aquí se rechazan las selecciones por
//! modelo (el oráculo no las pide). **Ninguna en los estados** (igualdad exacta de los números).

use std::collections::BTreeMap;

use cedar_develop::mascaras::{self, ORDENES};
use cedar_develop::{Develop, ORACULO_REV, recorte};
use lightcraft_develop::DevelopSettings;
use serde_json::{Value, json};

fn tabla() -> Value {
    let t = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/oraculo_mascaras.json"))
        .expect("la tabla del oráculo");
    serde_json::from_str(&t).expect("json")
}

fn estado(d: &DevelopSettings, activa: Option<u32>) -> Value {
    json!({"masks": d.masks, "activa": activa, "foco": d.lens_blur.focus_mask, "crop": d.crop})
}

#[test]
fn m1_las_ordenes_de_mascaras_son_las_de_lightcraft() {
    let t = tabla();
    assert_eq!(t["lightcraft"], ORACULO_REV, "la tabla es de otra rev de Lightcraft");
    let casos = t["casos"].as_array().expect("casos");
    let mut diferencias = Vec::new();
    // por orden: (pasos, errores)
    let mut cuenta: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (i, c) in casos.iter().enumerate() {
        let (ancho, alto) = (c["ancho"].as_u64().unwrap() as u32, c["alto"].as_u64().unwrap() as u32);
        let pedido: DevelopSettings = serde_json::from_value(c["inicial"].clone()).expect("inicial");
        let develop = recorte::guardar(ancho, alto, &cedar_develop::por_defecto(), pedido);
        let (mut doc, mut activa) = (Develop { develop, ..Develop::neutral() }, None);
        let mut toca = &c["estado0"];
        if estado(&doc.develop, activa) != *toca {
            diferencias.push(format!("caso {i}, estado inicial"));
        }
        for (j, p) in c["pasos"].as_array().unwrap().iter().enumerate() {
            let orden = p["orden"].as_str().unwrap();
            assert!(ORDENES.contains(&orden), "la tabla trae una orden que no está en ORDENES: {orden}");
            let r = mascaras::aplicar(&doc, ancho, alto, activa, orden, &p["params"]);
            let e = cuenta.entry(orden.to_string()).or_default();
            e.0 += 1;
            e.1 += usize::from(r.is_err());
            if r.is_err() != p["error"].as_bool().unwrap() {
                diferencias.push(format!("caso {i} paso {j} {orden} {}: error {:?}", p["params"], r.as_ref().err()));
            }
            if let Ok(nuevo) = r {
                (doc, activa) = nuevo;
            }
            // un paso sin `estado` dejó el de antes
            toca = p.get("estado").unwrap_or(toca);
            if estado(&doc.develop, activa) != *toca {
                diferencias.push(format!(
                    "caso {i} paso {j} {orden} {}:\n  CedarLabs  {}\n  Lightcraft {}",
                    p["params"],
                    estado(&doc.develop, activa),
                    toca
                ));
            }
        }
    }
    let n = diferencias.len();
    diferencias.truncate(5);
    assert!(n == 0, "{n} diferencias; las primeras:\n{}", diferencias.join("\n"));
    let total: usize = cuenta.values().map(|c| c.0).sum();
    println!("{} secuencias, {total} órdenes: {cuenta:?}", casos.len());
    // la tabla que se juzgó, contada: si se regenera con otro sorteo, se ve aquí
    let errores: usize = cuenta.values().map(|c| c.1).sum();
    assert_eq!((casos.len(), total, errores), (540, 3213, 992), "{cuenta:?}");
    // cada orden se ejercitó de sobra, y las que pueden fallar fallaron alguna vez
    // `mask.applyEffect` no está en la tabla: la suya va por nombre, de la lista que guarda ella, y la nuestra trae los valores. La juzga
    // `mascaras_ajustes.rs`.
    for o in ORDENES.iter().filter(|o| **o != "mask.applyEffect") {
        let (n, e) = cuenta.get(*o).copied().unwrap_or_default();
        assert!(n - e >= 30, "{o}: sólo {} de {n} pasos hacen algo", n - e);
        assert!(*o == "mask.deleteAll" || *o == "mask.select" || (e > 0 && e < n), "{o}: {e} errores de {n}");
    }
}

#[test]
fn m1_lo_que_necesita_un_modelo_se_rechaza() {
    let doc = Develop::neutral();
    for k in ["sky", "subject", "background", "object", "prompt"] {
        let e = mascaras::aplicar(&doc, 3000, 2000, None, "mask.add", &json!({"kind": k})).unwrap_err().to_string();
        assert!(e.contains("necesita un modelo"), "{k}: {e}");
    }
    let (doc, activa) = mascaras::aplicar(&doc, 3000, 2000, None, "mask.add", &json!({})).unwrap();
    let p = json!({"shape": {"kind": "sky"}});
    assert!(mascaras::aplicar(&doc, 3000, 2000, activa, "mask.update", &p).is_err());
    assert!(mascaras::aplicar(&doc, 3000, 2000, activa, "mask.nada", &json!({})).is_err());
}

/// Una máscara de las antiguas (en el marco corregido) que no ha pasado por ninguna edición: la primera orden de máscaras
/// la lleva a la foto, aunque toque otra, como el `set_develop` de Lightcraft. Lo que hace `attach`, en `tests/recorte.rs`.
#[test]
fn m1_una_mascara_antigua_pasa_a_la_foto_con_la_primera_orden() {
    let develop: DevelopSettings = serde_json::from_value(json!({
        "geometry": {"vertical": 15.0},
        "masks": [{"id": 1, "components": [{"shape": {"kind": "linear", "start": {"x": 0.1, "y": 0.2}, "end": {"x": 0.6, "y": 0.9}}}]}],
    }))
    .unwrap();
    assert!(!develop.masks[0].on_photo);
    let doc = Develop { develop, ..Develop::neutral() };
    let (r, _) = mascaras::aplicar(&doc, 3000, 2000, None, "mask.add", &json!({"kind": "brush"})).unwrap();
    assert!(r.develop.masks[0].on_photo && r.develop.masks[0].components != doc.develop.masks[0].components);
}
