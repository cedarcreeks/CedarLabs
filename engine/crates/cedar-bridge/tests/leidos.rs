//! Cada paso de un arrastre en la app llama a seis o siete funciones de la frontera con el mismo documento, y cada una lo
//! leía entero: con treinta trazos de pincel son 213 kB, y pesaba más que revelar (T071, C3). Un solo test, porque cuenta las
//! lecturas de todo el proceso.

use std::ffi::{CStr, CString, c_char};
use std::ptr;

use cedar_bridge::*;

fn texto(p: *mut c_char) -> String {
    assert!(!p.is_null());
    let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
    unsafe { cedar_string_free(p) };
    s
}

/// Lo que devuelven, seguidas, las que llama la app en un paso.
fn paso(doc: &str) -> [String; 5] {
    let (d, e) = (CString::new(doc).unwrap(), ptr::null_mut());
    let mut r = [ptr::null_mut(); 5];
    unsafe {
        assert_eq!(cedar_develop_look_json(d.as_ptr(), &mut r[0], e), CEDAR_OK);
        assert_eq!(cedar_develop_crop_view_json(d.as_ptr(), 4240, 2832, &mut r[1], e), CEDAR_OK);
        assert_eq!(cedar_develop_masks_json(d.as_ptr(), &mut r[2], e), CEDAR_OK);
        assert_eq!(cedar_edit_normalize(d.as_ptr(), &mut r[3], e), CEDAR_OK);
        assert_eq!(cedar_develop_interpretation_json(d.as_ptr(), &mut r[4], e), CEDAR_OK);
    }
    r.map(texto)
}

fn fijar(doc: &str, id: &str, v: f64) -> String {
    let (d, id, mut r) = (CString::new(doc).unwrap(), CString::new(id).unwrap(), ptr::null_mut());
    assert_eq!(unsafe { cedar_edit_set(d.as_ptr(), id.as_ptr(), v, &mut r, ptr::null_mut()) }, CEDAR_OK);
    texto(r)
}

#[test]
fn un_documento_se_lee_una_vez_y_dice_lo_mismo() {
    let mut p = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut p, ptr::null_mut()) }, CEDAR_OK);
    let partida = texto(p);
    let trazo = |k: usize| {
        let puntos: Vec<[f64; 2]> =
            (0..200).map(|n| [0.05 + 0.0045 * n as f64, 0.1 + 0.02 * k as f64 + 0.001 * (n % 7) as f64]).collect();
        serde_json::json!({ "points": puntos, "size": 0.04, "feather": 50, "flow": 100, "density": 100, "erase": false,
                            "connect": false, "name": "Pincel 1" })
        .to_string()
    };
    let (mut doc, mut id) = (partida, -1i64);
    for k in 0..12 {
        let (d, t, mut r) = (CString::new(doc).unwrap(), CString::new(trazo(k)).unwrap(), ptr::null_mut());
        let c = unsafe {
            cedar_develop_mask_paint(d.as_ptr(), 4240, 2832, id, t.as_ptr(), &mut r, &mut id, ptr::null_mut())
        };
        assert_eq!(c, CEDAR_OK);
        doc = texto(r);
    }
    assert!(doc.len() > 50_000, "{} bytes", doc.len());

    // veinte pasos de un deslizador: cada documento nuevo se lee una vez, y el de partida ya estaba
    paso(&doc);
    let antes = documentos_leidos();
    let salidas: Vec<_> = (0..20).map(|n| paso(&fijar(&doc, "light.exposure", 0.05 * n as f64 + 0.01))).collect();
    assert_eq!(documentos_leidos() - antes, 20, "lecturas en 20 pasos de 6 llamadas");

    // y lo que dicen es lo de leerlo cada vez
    for (n, con) in salidas.iter().enumerate() {
        let d = fijar(&doc, "light.exposure", 0.05 * n as f64 + 0.01);
        olvidar_documentos();
        assert_eq!(*con, paso(&d), "paso {n}");
    }
}
