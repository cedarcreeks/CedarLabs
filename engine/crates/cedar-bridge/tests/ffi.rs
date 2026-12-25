//! La frontera C usada como la usa Swift: punteros, códigos, mensajes y propiedad de la memoria.

use std::ffi::{CStr, CString, c_char};
use std::ptr;

use cedar_bridge::*;
use cedar_develop::{Develop, Document, Material, StandardSpace};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_profile;
use cedar_engine::tone::{RenderBuffer, RenderData};

fn dir() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let d =
        std::env::temp_dir().join(format!("cedar-ffi-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// La interpretación que pregunta la app, contra la del documento: cada material, con «Avanzado» y con un perfil asignado (T071).
#[test]
fn la_interpretacion_por_la_frontera_es_la_del_documento() {
    let lee = |d: &Document| -> serde_json::Value {
        let (t, mut j) = (c(&d.to_json()), ptr::null_mut());
        assert_eq!(unsafe { cedar_develop_interpretation_json(t.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
        serde_json::from_str(&take(j)).unwrap()
    };
    for (m, id) in [
        (Material::Digital, "digital"),
        (Material::NegativeBw, "negative_bw"),
        (Material::NegativeColour, "negative_colour"),
        (Material::PositiveColour, "positive_colour"),
    ] {
        let d = Develop::neutral().with_material(m).unwrap();
        assert_eq!(lee(&d.clone().into()), serde_json::json!({ "material": id, "asignado": null, "avanzado": false }));
        let a = d.with_assign(Some(StandardSpace::AdobeRgb)).unwrap();
        assert_eq!(lee(&a.into()), serde_json::json!({ "material": id, "asignado": "adobe_rgb", "avanzado": false }));
    }
    let d = Develop::neutral().with_material(Material::NegativeColour).unwrap().with_negative_advanced(true).unwrap();
    assert_eq!(lee(&d.into())["avanzado"], true);
    // uno de 0.1 no tiene interpretación: es un error, no «digital»
    let (t, mut j) = (c("{\"schema\":1}"), ptr::null_mut());
    assert_eq!(
        unsafe { cedar_develop_interpretation_json(t.as_ptr(), &mut j, ptr::null_mut()) },
        CEDAR_ERR_INVALID_EDIT
    );
    assert!(j.is_null());
}

/// La versión que enseña la app es la que el motor apunta en cada documento.
#[test]
fn la_version_es_la_del_motor() {
    let v = unsafe { CStr::from_ptr(cedar_engine_version()) }.to_str().unwrap();
    assert_eq!(v, format!("cedar-engine {}", cedar_engine::ENGINE_VERSION));
}

/// TIFF RGB de 16 bits, 64×48, con perfil sRGB.
fn tiff(path: &std::path::Path) {
    let (w, h) = (64u32, 48u32);
    let data: Vec<u16> =
        (0..w * h).flat_map(|i| [(i * 13 % 65_536) as u16, (i * 7 % 65_536) as u16, 30_000, 65_535]).collect();
    let buf = RenderBuffer { width: w, height: h, channels: 4, data: RenderData::U16(data) };
    std::fs::write(path, encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap();
}

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

/// Toma una cadena del motor y la libera.
fn take(p: *mut c_char) -> String {
    assert!(!p.is_null());
    let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
    unsafe { cedar_string_free(p) };
    s
}

fn open(path: &std::path::Path) -> *mut CedarSession {
    let mut s = ptr::null_mut();
    let mut e = ptr::null_mut();
    let p = c(path.to_str().unwrap());
    assert_eq!(unsafe { cedar_session_open(p.as_ptr(), &mut s, &mut e) }, CEDAR_OK);
    assert!(e.is_null(), "con éxito no hay mensaje");
    s
}

#[test]
fn abrir_informar_revelar_y_liberar() {
    let d = dir();
    let ruta = d.join("a.tif");
    tiff(&ruta);
    let s = open(&ruta);
    let mut j = ptr::null_mut();
    assert_eq!(unsafe { cedar_session_info_json(s, &mut j, ptr::null_mut()) }, CEDAR_OK);
    let info: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(
        (info["width"].as_u64(), info["height"].as_u64(), info["bits"].as_u64()),
        (Some(64), Some(48), Some(16))
    );
    assert_eq!(info["color_source"], "embedded");

    let (mut data, mut len) = (ptr::null(), 0usize);
    assert_eq!(unsafe { cedar_session_icc(s, &mut data, &mut len, ptr::null_mut()) }, CEDAR_OK);
    assert_eq!(unsafe { std::slice::from_raw_parts(data, len) }, srgb_profile().as_slice());

    let edit = c(r#"{"schema":1,"ops":[{"id":"e","kind":"exposure","params":{"ev":0.5},"version":1,"enabled":true}]}"#);
    let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
    let cancel = cedar_cancel_new();
    let code = unsafe { cedar_session_render(s, edit.as_ptr(), 32, 8, false, cancel, b.as_mut_ptr(), ptr::null_mut()) };
    assert_eq!(code, CEDAR_OK);
    let b = unsafe { b.assume_init() };
    assert_eq!((b.width, b.height, b.channels, b.bits_per_component), (32, 24, 4, 8));
    assert_eq!(b.bytes_per_row, 32 * 4);
    assert_eq!(b.len, b.bytes_per_row * 24);
    let px = unsafe { std::slice::from_raw_parts(b.data, b.len) };
    assert!(px.chunks(4).all(|p| p[3] == 255), "X al máximo");
    unsafe { cedar_buffer_free(b.owner) };

    let mut h = ptr::null_mut();
    assert_eq!(unsafe { cedar_session_histogram_json(s, edit.as_ptr(), &mut h, ptr::null_mut()) }, CEDAR_OK);
    let hist: serde_json::Value = serde_json::from_str(&take(h)).unwrap();
    assert_eq!(hist["pixels"].as_u64(), Some(64 * 48));

    unsafe {
        cedar_cancel_free(cancel);
        cedar_session_free(s);
        // Liberar NULL no hace nada.
        cedar_session_free(ptr::null_mut());
        cedar_buffer_free(ptr::null_mut());
        cedar_string_free(ptr::null_mut());
        cedar_cancel_free(ptr::null_mut());
    }
}

#[test]
fn los_errores_llegan_con_su_codigo_y_su_mensaje() {
    let mut s = ptr::null_mut();
    let mut e = ptr::null_mut();
    let p = c("/no/existe.tif");
    assert_eq!(unsafe { cedar_session_open(p.as_ptr(), &mut s, &mut e) }, CEDAR_ERR_IO);
    assert!(s.is_null());
    assert!(take(e).contains("/no/existe.tif"));

    assert_eq!(unsafe { cedar_session_open(ptr::null(), &mut s, &mut e) }, CEDAR_ERR_INVALID_ARGUMENT);
    assert!(take(e).contains("path"));

    let malo = c(r#"{"schema":1,"ops":[{"id":"x","kind":"saturation","params":{},"version":1,"enabled":true}]}"#);
    let mut j = ptr::null_mut();
    assert_eq!(unsafe { cedar_edit_normalize(malo.as_ptr(), &mut j, &mut e) }, CEDAR_ERR_INVALID_EDIT);
    assert!(j.is_null());
    assert!(take(e).contains("saturation"));

    let d = dir();
    let ruta = d.join("b.tif");
    tiff(&ruta);
    let s = open(&ruta);
    let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
    let code = unsafe { cedar_session_render(s, ptr::null(), 0, 12, false, ptr::null(), b.as_mut_ptr(), &mut e) };
    assert_eq!(code, CEDAR_ERR_INVALID_ARGUMENT);
    assert!(take(e).contains("bits"));

    let cancel = cedar_cancel_new();
    unsafe { cedar_cancel_request(cancel) };
    let code = unsafe { cedar_session_render(s, ptr::null(), 0, 16, false, cancel, b.as_mut_ptr(), &mut e) };
    assert_eq!(code, CEDAR_ERR_CANCELLED);
    take(e);

    let destino = c(ruta.to_str().unwrap());
    let mut r = ptr::null_mut();
    let code = unsafe {
        cedar_session_export(s, ptr::null(), destino.as_ptr(), CEDAR_EXPORT_TIFF16, 0, ptr::null(), &mut r, &mut e)
    };
    assert_eq!(code, CEDAR_ERR_WOULD_OVERWRITE_ORIGINAL);
    assert!(r.is_null());
    take(e);
    let otro = c(d.join("c.jpg").to_str().unwrap());
    let code = unsafe {
        cedar_session_export(s, ptr::null(), otro.as_ptr(), CEDAR_EXPORT_JPEG, 0, ptr::null(), &mut r, &mut e)
    };
    assert_eq!(code, CEDAR_ERR_INVALID_ARGUMENT);
    take(e);
    unsafe {
        cedar_cancel_free(cancel);
        cedar_session_free(s);
    }
}

#[test]
fn exportar_y_la_biblioteca_por_la_frontera() {
    let d = dir();
    let ruta = d.join("orig.tif");
    tiff(&ruta);
    let s = open(&ruta);
    let dest = c(d.join("salida.tif").to_str().unwrap());
    let mut r = ptr::null_mut();
    let code = unsafe {
        cedar_session_export(
            s,
            ptr::null(),
            dest.as_ptr(),
            CEDAR_EXPORT_TIFF16,
            0,
            ptr::null(),
            &mut r,
            ptr::null_mut(),
        )
    };
    assert_eq!(code, CEDAR_OK);
    let rep: serde_json::Value = serde_json::from_str(&take(r)).unwrap();
    assert_eq!(rep["source_unchanged"], true);
    assert_eq!(std::fs::read(&ruta).unwrap(), std::fs::read(d.join("salida.tif")).unwrap(), "neutro = original");

    let mut l = ptr::null_mut();
    let lp = c(d.join("bib.sqlite").to_str().unwrap());
    assert_eq!(unsafe { cedar_library_open(lp.as_ptr(), &mut l, ptr::null_mut()) }, CEDAR_OK);
    let mut j = ptr::null_mut();
    assert_eq!(unsafe { cedar_library_import(l, s, 0, &mut j, ptr::null_mut()) }, CEDAR_OK);
    let fotograma: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    let id = fotograma["id"].as_i64().unwrap();
    let pedir = |peticion: String| -> String {
        let p = c(&peticion);
        let mut r = ptr::null_mut();
        let mut e = ptr::null_mut();
        let code = unsafe { cedar_library_request(l, p.as_ptr(), &mut r, &mut e) };
        assert_eq!(code, CEDAR_OK, "{peticion}: {}", if e.is_null() { String::new() } else { take(e) });
        take(r)
    };
    assert_eq!(pedir(format!(r#"{{"op":"load_edit","frame":{id}}}"#)), "null", "sin edición guardada, null");
    let mut def = ptr::null_mut();
    assert_eq!(unsafe { cedar_edit_default_json(&mut def, ptr::null_mut()) }, CEDAR_OK);
    let doc = take(def).replace("\"ev\":0.0", "\"ev\":-1.25");
    pedir(format!(r#"{{"op":"save_edit","frame":{id},"document":{doc}}}"#));
    assert!(pedir(format!(r#"{{"op":"load_edit","frame":{id}}}"#)).contains("-1.25"));
    assert_eq!(pedir(format!(r#"{{"op":"verify","id":{id}}}"#)), r#""Unchanged""#);
    let todos: serde_json::Value = serde_json::from_str(&pedir(r#"{"op":"frames"}"#.into())).unwrap();
    assert_eq!(todos.as_array().unwrap().len(), 1);
    let malo = c(r#"{"op":"no_existe"}"#);
    let (mut r, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_library_request(l, malo.as_ptr(), &mut r, &mut e) }, CEDAR_ERR_LIBRARY);
    assert!(take(e).contains("no_existe"));
    pedir(format!(r#"{{"op":"remove_frame","id":{id}}}"#));
    unsafe {
        cedar_library_free(l);
        cedar_session_free(s);
    }
}

#[test]
fn una_sesion_se_usa_desde_varios_hilos_a_la_vez() {
    let d = dir();
    let ruta = d.join("hilos.tif");
    tiff(&ruta);
    let s = open(&ruta) as usize;
    let hilos: Vec<_> = (0..8)
        .map(|i| {
            std::thread::spawn(move || {
                let edit = c(&format!(
                    r#"{{"schema":1,"ops":[{{"id":"c","kind":"contrast","params":{{"amount":{}}},"version":1,"enabled":true}}]}}"#,
                    i * 10
                ));
                for _ in 0..20 {
                    let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
                    let code = unsafe {
                        cedar_session_render(s as *const CedarSession, edit.as_ptr(), 32, 8, true, ptr::null(), b.as_mut_ptr(), ptr::null_mut())
                    };
                    assert_eq!(code, CEDAR_OK);
                    unsafe { cedar_buffer_free(b.assume_init().owner) };
                }
            })
        })
        .collect();
    for h in hilos {
        h.join().unwrap();
    }
    unsafe { cedar_session_free(s as *mut CedarSession) };
}

fn render(s: *mut CedarSession, doc: Option<&str>, lado: u32, bits: u32) -> (CedarImageBuffer, Vec<u8>) {
    let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
    let j = doc.map(c);
    let p = j.as_ref().map(|j| j.as_ptr()).unwrap_or(ptr::null());
    let mut e = ptr::null_mut();
    let code = unsafe { cedar_session_render(s, p, lado, bits, false, ptr::null(), b.as_mut_ptr(), &mut e) };
    assert_eq!(code, CEDAR_OK, "{}", if e.is_null() { String::new() } else { take(e) });
    let b = unsafe { b.assume_init() };
    let icc = unsafe { std::slice::from_raw_parts(b.icc, b.icc_len) }.to_vec();
    (b, icc)
}

fn error_de(code: i32, e: *mut c_char) -> (i32, String) {
    (code, take(e))
}

#[test]
fn el_revelado_del_proceso_2_por_la_frontera() {
    let d = dir();
    let ruta = d.join("v2.tif");
    tiff(&ruta);
    let s = open(&ruta);
    let mut j = ptr::null_mut();
    // El documento neutro del proceso 2 y la lista de controles.
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = take(j);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&neutro).unwrap()["schema"], 2);
    assert_eq!(unsafe { cedar_develop_controls_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let controles: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert!(controles.as_array().unwrap().iter().any(|c| c["id"] == "light.exposure"));
    // Cambiar y leer un control por su id.
    let (id, n) = (c("light.exposure"), c(&neutro));
    assert_eq!(unsafe { cedar_edit_set(n.as_ptr(), id.as_ptr(), 1.0, &mut j, ptr::null_mut()) }, CEDAR_OK);
    let mas_uno = take(j);
    let mut v = 0.0;
    let m = c(&mas_uno);
    assert_eq!(unsafe { cedar_edit_get(m.as_ptr(), id.as_ptr(), &mut v, ptr::null_mut()) }, CEDAR_OK);
    assert_eq!(v, 1.0);
    // Fuera de rango, un id que no existe o un documento del proceso 1: error con su código, y nada cambia.
    let mut e = ptr::null_mut();
    let (code, msg) = error_de(unsafe { cedar_edit_set(n.as_ptr(), id.as_ptr(), 99.0, &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{msg}");
    let malo = c("light.exposre");
    let (code, msg) = error_de(unsafe { cedar_edit_set(n.as_ptr(), malo.as_ptr(), 0.0, &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    assert!(msg.contains("light.exposre"), "{msg}");
    assert_eq!(unsafe { cedar_edit_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let v1 = c(&take(j));
    let (code, msg) = error_de(unsafe { cedar_edit_get(v1.as_ptr(), id.as_ptr(), &mut v, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{msg}");
    // El render del proceso 2 viene en Display P3 con su perfil; el del 1, con el de la imagen.
    let mut icc_imagen = (ptr::null(), 0usize);
    assert_eq!(unsafe { cedar_session_icc(s, &mut icc_imagen.0, &mut icc_imagen.1, ptr::null_mut()) }, CEDAR_OK);
    let icc_imagen = unsafe { std::slice::from_raw_parts(icc_imagen.0, icc_imagen.1) }.to_vec();
    let (b1, icc1) = render(s, None, 0, 8);
    assert_eq!(icc1, icc_imagen);
    let (b2, icc2) = render(s, Some(&mas_uno), 32, 16);
    assert_eq!(icc2, cedar_develop::perfiles::profile(cedar_develop::VIEW_SPACE));
    assert_ne!(icc2, icc_imagen);
    assert_eq!((b2.width, b2.height, b2.channels, b2.bits_per_component), (32, 24, 4, 16));
    assert_eq!(b2.bytes_per_row, 32 * 4 * 2);
    assert_eq!(b2.len, 32 * 24 * 4 * 2);
    unsafe { cedar_buffer_free(b1.owner) };
    unsafe { cedar_buffer_free(b2.owner) };
    // Exportar el proceso 2: el original es sRGB, así que sale en sRGB con su perfil.
    let dest = c(d.join("v2-export.tif").to_str().unwrap());
    let m = c(&mas_uno);
    let code = unsafe {
        cedar_session_export(s, m.as_ptr(), dest.as_ptr(), CEDAR_EXPORT_TIFF16, 0, ptr::null(), &mut j, ptr::null_mut())
    };
    assert_eq!(code, CEDAR_OK);
    let informe: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(informe["profile"], "sRGB", "{informe}");
    unsafe { cedar_session_free(s) };
}

#[test]
fn el_negativo_bn_por_la_frontera() {
    let d = dir();
    // Un negativo gris con rango en los tres canales (el `tiff` de los otros tiene el azul plano, y Lightcraft se niega a
    // medir un canal sin rango: «the scan has no tonal range between black and white»).
    let ruta = d.join("neg.tif");
    let data: Vec<u16> =
        (0..64u32 * 48).flat_map(|i| [(3_000 + i * 19 % 60_000) as u16; 3].into_iter().chain([65_535])).collect();
    let buf = RenderBuffer { width: 64, height: 48, channels: 4, data: RenderData::U16(data) };
    std::fs::write(&ruta, encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap();
    let s = open(&ruta);
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    // Cambiar el material: la conversión de los autores, sin medir; un material desconocido es un error.
    let bn = c("negative_bw");
    assert_eq!(unsafe { cedar_develop_with_material(neutro.as_ptr(), bn.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    let doc_bn = take(j);
    let v: serde_json::Value = serde_json::from_str(&doc_bn).unwrap();
    assert_eq!(v["interpretation"]["material"], "negative_bw");
    assert_eq!(v["interpretation"]["negative"]["preset"], "Monochrome");
    assert!(v["interpretation"]["negative"]["measured"].is_null());
    // (B1: «negative_colour» ya es un material; el desconocido, uno mal escrito)
    let malo = c("negative_color");
    let (code, msg) =
        error_de(unsafe { cedar_develop_with_material(neutro.as_ptr(), malo.as_ptr(), &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    assert!(msg.contains("negative_color"), "{msg}");
    // Medir: base, negro y blanco en el documento; en un digital, o con un borde imposible, error.
    let doc_bn = c(&doc_bn);
    let code = unsafe { cedar_session_measure_negative(s, doc_bn.as_ptr(), 0.08, &mut j, &mut e) };
    assert_eq!(code, CEDAR_OK, "{}", if e.is_null() { String::new() } else { take(e) });
    let medido = take(j);
    let m = &serde_json::from_str::<serde_json::Value>(&medido).unwrap()["interpretation"]["negative"]["measured"];
    assert!(m["base"].is_array() && m["black"].is_array() && m["white"].is_array(), "{m}");
    let (code, msg) = error_de(unsafe { cedar_session_measure_negative(s, neutro.as_ptr(), 0.08, &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{msg}");
    for borde in [0.6, -0.1, f64::NAN] {
        let (code, msg) =
            error_de(unsafe { cedar_session_measure_negative(s, doc_bn.as_ptr(), borde, &mut j, &mut e) }, e);
        assert_eq!(code, CEDAR_ERR_INVALID_ARGUMENT, "borde {borde}: {msg}");
    }
    // Un control del negativo se fija en el documento B/N y no en el digital; el revelado del B/N es gris.
    let id = c("negative.contrast");
    let med = c(&medido);
    assert_eq!(unsafe { cedar_edit_set(med.as_ptr(), id.as_ptr(), 20.0, &mut j, ptr::null_mut()) }, CEDAR_OK);
    let _ = take(j);
    let (code, msg) = error_de(unsafe { cedar_edit_set(neutro.as_ptr(), id.as_ptr(), 20.0, &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{msg}");
    let (b, _) = render(s, Some(&medido), 32, 8);
    let px = unsafe { std::slice::from_raw_parts(b.data, b.len) };
    assert!(px.chunks(4).all(|p| p[0] == p[1] && p[1] == p[2]), "un negativo B/N se revela en gris");
    assert!(px.chunks(4).any(|p| p[0] > 10) && px.chunks(4).any(|p| p[0] < 245), "con tonos");
    unsafe { cedar_buffer_free(b.owner) };
    unsafe { cedar_session_free(s) };
}

/// Una diapositiva de prueba, 120×80: montura oscura y uniforme (0,003 lineal) del 10 % de cada lado, y dentro una rampa
/// con una mancha en el máximo del original.
fn tiff_diapositiva(path: &std::path::Path) -> (u32, u32) {
    let (w, h) = (120u32, 80u32);
    let srgb = |x: f64| if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
    let data: Vec<u16> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let dentro = (12..108).contains(&x) && (8..72).contains(&y);
            let v = if !dentro {
                (srgb(0.003) * 65_535.0).round() as u16
            } else if (50..60).contains(&x) && (30..40).contains(&y) {
                65_535
            } else {
                (srgb(0.02 + 0.6 * x as f64 / w as f64) * 65_535.0).round() as u16
            };
            [v, v, v, 65_535]
        })
        .collect();
    let buf = RenderBuffer { width: w, height: h, channels: 4, data: RenderData::U16(data) };
    std::fs::write(path, encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap();
    (w, h)
}

#[test]
fn la_diapositiva_por_la_frontera() {
    // Los códigos del mapa son los del motor.
    use cedar_develop::capture;
    assert_eq!(
        [
            CEDAR_CAPTURE_OK,
            CEDAR_CAPTURE_SOURCE_HIGH,
            CEDAR_CAPTURE_SOURCE_LOW,
            CEDAR_CAPTURE_RENDER_HIGH,
            CEDAR_CAPTURE_RENDER_LOW
        ],
        [capture::OK, capture::SOURCE_HIGH, capture::SOURCE_LOW, capture::RENDER_HIGH, capture::RENDER_LOW]
    );
    assert_eq!(CEDAR_SLIDE_BORDER, cedar_develop::SLIDE_BORDER);
    let ruta = dir().join("diapositiva.tif");
    let (w, h) = tiff_diapositiva(&ruta);
    let s = open(&ruta);
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let pc = c("positive_colour");
    assert_eq!(unsafe { cedar_develop_with_material(neutro.as_ptr(), pc.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    let diapo = c(&take(j));
    // Medir el velo: el negro de la montura en cada canal; en un digital, o con un borde imposible, error.
    let code = unsafe { cedar_session_measure_slide(s, diapo.as_ptr(), CEDAR_SLIDE_BORDER, &mut j, &mut e) };
    assert_eq!(code, CEDAR_OK, "{}", if e.is_null() { String::new() } else { take(e) });
    let medido = take(j);
    let v: serde_json::Value = serde_json::from_str(&medido).unwrap();
    let negro = v["interpretation"]["slide"]["black"].as_array().expect("el negro medido").clone();
    assert_eq!(negro.len(), 3);
    for n in &negro {
        assert!((n.as_f64().unwrap() - 0.003).abs() < 2e-4, "negro {n}, la montura es 0,003");
    }
    let (code, msg) = error_de(unsafe { cedar_session_measure_slide(s, neutro.as_ptr(), 0.05, &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{msg}");
    assert!(msg.contains("no es una diapositiva"), "{msg}");
    for borde in [0.6, 0.0, f64::NAN] {
        let (code, msg) = error_de(unsafe { cedar_session_measure_slide(s, diapo.as_ptr(), borde, &mut j, &mut e) }, e);
        assert_eq!(code, CEDAR_ERR_INVALID_ARGUMENT, "borde {borde}: {msg}");
    }
    // El mapa: un byte por píxel, la mancha en el máximo marcada como del original, y el recuento del JSON es el del
    // búfer.
    let med = c(&medido);
    let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
    let code = unsafe { cedar_session_capture_map(s, med.as_ptr(), 0, b.as_mut_ptr(), &mut j, &mut e) };
    assert_eq!(code, CEDAR_OK, "{}", if e.is_null() { String::new() } else { take(e) });
    let b = unsafe { b.assume_init() };
    let resumen: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!((b.width, b.height, b.channels, b.bits_per_component), (w, h, 1, 8));
    assert_eq!((b.len, b.bytes_per_row), ((w * h) as usize, w as usize));
    assert!(b.icc.is_null() && b.icc_len == 0, "el mapa no es una imagen de color");
    let codigos = unsafe { std::slice::from_raw_parts(b.data, b.len) }.to_vec();
    for y in 30..40 {
        for x in 50..60 {
            assert_eq!(codigos[(y * w + x) as usize], CEDAR_CAPTURE_SOURCE_HIGH, "({x}, {y})");
        }
    }
    let cuentas: Vec<u64> = resumen["counts"].as_array().unwrap().iter().map(|n| n.as_u64().unwrap()).collect();
    let contados: Vec<u64> = (0..5u8).map(|k| codigos.iter().filter(|&&c| c == k).count() as u64).collect();
    assert_eq!(cuentas, contados);
    assert_eq!((resumen["width"].as_u64(), resumen["height"].as_u64()), (Some(w as u64), Some(h as u64)));
    unsafe { cedar_buffer_free(b.owner) };
    // Con un giro, el mapa sale (hasta G5 era un error): cuadra con su JSON y la mancha, girada con la foto, sigue marcada
    // como del original (lo que pinta cada píxel lo juzga `cedar-develop/tests/marca_geometria.rs`).
    let rot = c("geometry.rotate");
    assert_eq!(unsafe { cedar_edit_set(med.as_ptr(), rot.as_ptr(), 5.0, &mut j, ptr::null_mut()) }, CEDAR_OK);
    let girado = c(&take(j));
    let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
    let code = unsafe { cedar_session_capture_map(s, girado.as_ptr(), 0, b.as_mut_ptr(), &mut j, &mut e) };
    assert_eq!(code, CEDAR_OK, "{}", if e.is_null() { String::new() } else { take(e) });
    let b = unsafe { b.assume_init() };
    let resumen: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    let codigos = unsafe { std::slice::from_raw_parts(b.data, b.len) }.to_vec();
    let cuentas: Vec<u64> = resumen["counts"].as_array().unwrap().iter().map(|n| n.as_u64().unwrap()).collect();
    let contados: Vec<u64> = (0..5u8).map(|k| codigos.iter().filter(|&&c| c == k).count() as u64).collect();
    assert_eq!(cuentas, contados, "girado: el recuento del JSON es el del búfer");
    assert!(
        contados[CEDAR_CAPTURE_SOURCE_HIGH as usize] >= 50,
        "girado: la mancha de 10 × 10 sigue marcada: {contados:?}"
    );
    unsafe { cedar_buffer_free(b.owner) };
    unsafe { cedar_session_free(s) };
}

#[test]
fn la_gestion_de_color_por_la_frontera() {
    use cedar_develop::StandardSpace;
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    // La lista de espacios es la del motor, en su orden.
    assert_eq!(unsafe { cedar_color_spaces_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let lista: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    let ids: Vec<&str> = lista.as_array().unwrap().iter().map(|v| v["id"].as_str().unwrap()).collect();
    assert_eq!(ids, StandardSpace::ALL.map(|s| s.id()));
    // Asignar: el documento lo lleva; "" lo quita; uno desconocido es un error del documento que da los válidos.
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let pro = c("prophoto");
    let code = unsafe { cedar_develop_with_assigned_space(neutro.as_ptr(), pro.as_ptr(), &mut j, &mut e) };
    assert_eq!(code, CEDAR_OK, "{}", if e.is_null() { String::new() } else { take(e) });
    let asignado = take(j);
    let v: serde_json::Value = serde_json::from_str(&asignado).unwrap();
    assert_eq!(v["interpretation"]["assign"], "prophoto");
    let asignado = c(&asignado);
    let vacio = c("");
    assert_eq!(
        unsafe { cedar_develop_with_assigned_space(asignado.as_ptr(), vacio.as_ptr(), &mut j, ptr::null_mut()) },
        CEDAR_OK
    );
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert!(v["interpretation"].get("assign").is_none(), "«» no quitó la asignación: {v}");
    let malo = c("adobe");
    let (code, msg) =
        error_de(unsafe { cedar_develop_with_assigned_space(neutro.as_ptr(), malo.as_ptr(), &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{msg}");
    assert!(StandardSpace::ALL.iter().all(|s| msg.contains(s.id())), "{msg}");
    // Cambiar de material conserva la asignación.
    let bn = c("negative_bw");
    assert_eq!(
        unsafe { cedar_develop_with_material(asignado.as_ptr(), bn.as_ptr(), &mut j, ptr::null_mut()) },
        CEDAR_OK
    );
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(
        (v["interpretation"]["material"].as_str(), v["interpretation"]["assign"].as_str()),
        (Some("negative_bw"), Some("prophoto"))
    );
    // Convertir: el informe dice el espacio pedido; uno desconocido es un argumento malo; en un documento de 0.1, error.
    let d = dir();
    let ruta = d.join("color.tif");
    tiff(&ruta);
    let s = open(&ruta);
    let rec = c("rec2020");
    let dest = c(d.join("rec2020.tif").to_str().unwrap());
    let code = unsafe {
        cedar_session_export_in(
            s,
            neutro.as_ptr(),
            dest.as_ptr(),
            CEDAR_EXPORT_TIFF16,
            0,
            rec.as_ptr(),
            ptr::null(),
            &mut j,
            &mut e,
        )
    };
    assert_eq!(code, CEDAR_OK, "{}", if e.is_null() { String::new() } else { take(e) });
    let informe: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(informe["profile"].as_str(), Some(StandardSpace::Rec2020.label()), "{informe}");
    let dest2 = c(d.join("malo.tif").to_str().unwrap());
    let (code, msg) = error_de(
        unsafe {
            cedar_session_export_in(
                s,
                neutro.as_ptr(),
                dest2.as_ptr(),
                CEDAR_EXPORT_TIFF16,
                0,
                malo.as_ptr(),
                ptr::null(),
                &mut j,
                &mut e,
            )
        },
        e,
    );
    assert_eq!(code, CEDAR_ERR_INVALID_ARGUMENT, "{msg}");
    let v1 = c(r#"{"schema":1,"ops":[]}"#);
    let (code, msg) = error_de(
        unsafe {
            cedar_session_export_in(
                s,
                v1.as_ptr(),
                dest2.as_ptr(),
                CEDAR_EXPORT_TIFF16,
                0,
                rec.as_ptr(),
                ptr::null(),
                &mut j,
                &mut e,
            )
        },
        e,
    );
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{msg}");
    assert!(!d.join("malo.tif").exists(), "un error dejó un fichero");
    // Sin espacio, `export_in` es `export`: sale en el del original (sRGB).
    let dest3 = c(d.join("auto.tif").to_str().unwrap());
    let code = unsafe {
        cedar_session_export_in(
            s,
            neutro.as_ptr(),
            dest3.as_ptr(),
            CEDAR_EXPORT_TIFF16,
            0,
            ptr::null(),
            ptr::null(),
            &mut j,
            &mut e,
        )
    };
    assert_eq!(code, CEDAR_OK);
    let informe: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(informe["profile"].as_str(), Some(StandardSpace::Srgb.label()));
    // El mapa cuenta lo que queda fuera de la gama de trabajo: nada con el perfil del fichero, algo con ProPhoto.
    for (doc, hay) in [(&neutro, false), (&asignado, true)] {
        let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
        let code = unsafe { cedar_session_capture_map(s, doc.as_ptr(), 0, b.as_mut_ptr(), &mut j, &mut e) };
        assert_eq!(code, CEDAR_OK, "{}", if e.is_null() { String::new() } else { take(e) });
        let resumen: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
        let fuera = resumen["outside_working_gamut"].as_u64().expect("el recuento de fuera de gama");
        assert_eq!(fuera > 0, hay, "fuera de gama: {fuera}");
        unsafe { cedar_buffer_free(b.assume_init().owner) };
    }
    unsafe { cedar_session_free(s) };
}

/// I13.1: el inspector por la frontera, el modo avanzado del negativo y la escala con que se enseña un control.
#[test]
fn el_inspector_por_la_frontera() {
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    let bn = c("negative_bw");
    assert_eq!(unsafe { cedar_develop_inspector_json(bn.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(v[0]["id"], "negativo");
    let ids: Vec<&str> = v
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["controles"].as_array().unwrap())
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"negative.range") && !ids.contains(&"wb.temp"), "en B/N, la conversión sí y el balance no");
    // B1: el negativo color, con su conversión entera y el balance; un material mal escrito, error.
    let color = c("negative_colour");
    assert_eq!(unsafe { cedar_develop_inspector_json(color.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    let ids: Vec<String> = v
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["controles"].as_array().unwrap())
        .map(|c| c["id"].as_str().unwrap().to_string())
        .collect();
    for id in ["negative.temp", "negative.range", "wb.temp"] {
        assert!(ids.iter().any(|i| i == id), "{id} en un negativo color");
    }
    let malo = c("negative_color");
    let (code, _) = error_de(unsafe { cedar_develop_inspector_json(malo.as_ptr(), &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    // El modo avanzado, en el documento del negativo; en uno digital, error.
    let mut d = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut d, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(d));
    assert_eq!(unsafe { cedar_develop_with_material(neutro.as_ptr(), bn.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    let doc_bn = c(&take(j));
    assert_eq!(
        unsafe { cedar_develop_with_negative_advanced(doc_bn.as_ptr(), true, &mut j, ptr::null_mut()) },
        CEDAR_OK
    );
    let av: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(av["interpretation"]["negative"]["advanced"], true);
    let (code, _) = error_de(unsafe { cedar_develop_with_negative_advanced(neutro.as_ptr(), true, &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    // Restablecer el revelado deja el material y el modo.
    let av = c(&serde_json::to_string(&av).unwrap());
    let exp = c("light.exposure");
    assert_eq!(unsafe { cedar_edit_set(av.as_ptr(), exp.as_ptr(), 1.0, &mut j, ptr::null_mut()) }, CEDAR_OK);
    let editado = c(&take(j));
    assert_eq!(unsafe { cedar_develop_with_neutral_develop(editado.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    let r: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(r["interpretation"]["negative"]["advanced"], true);
    assert_eq!(r["interpretation"]["material"], "negative_bw");
    // La temperatura se enseña relativa: 0 es el «tal cual» (6500 K), y va y vuelve.
    let temp = c("wb.temp");
    let (mut enseñado, mut doc) = (f64::NAN, f64::NAN);
    assert_eq!(unsafe { cedar_inspector_shown_value(temp.as_ptr(), 6500.0, &mut enseñado, ptr::null_mut()) }, CEDAR_OK);
    assert_eq!(enseñado, 0.0);
    assert_eq!(unsafe { cedar_inspector_document_value(temp.as_ptr(), 50.0, &mut doc, ptr::null_mut()) }, CEDAR_OK);
    assert!((doc - 1e6 / (1e6 / 6500.0 - 40.0)).abs() < 1e-9, "{doc}");
    let exp = c("light.exposure");
    assert_eq!(unsafe { cedar_inspector_document_value(exp.as_ptr(), 1.5, &mut doc, ptr::null_mut()) }, CEDAR_OK);
    assert_eq!(doc, 1.5);
    let nada = c("no.existe");
    let (code, _) = error_de(unsafe { cedar_inspector_shown_value(nada.as_ptr(), 1.0, &mut enseñado, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
}

/// I13.2 (D5, D6): el perfil y el tratamiento por la frontera, y lo que la app necesita saber de ellos.
#[test]
fn el_perfil_y_el_blanco_y_negro_por_la_frontera() {
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    let mut d = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut d, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(d));
    let look = |doc: &CString| {
        let mut j = ptr::null_mut();
        assert_eq!(unsafe { cedar_develop_look_json(doc.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
        serde_json::from_str::<serde_json::Value>(&take(j)).unwrap()
    };
    let a = look(&neutro);
    assert_eq!(
        (a["perfil"].as_str(), a["bn"].as_bool(), a["mezclaBnNeutra"].as_bool()),
        (Some("lc.color"), Some(false), Some(true))
    );
    // Un perfil B/N: se revela en blanco y negro por el perfil, y su mezcla no está a cero.
    let filtro = c("lc.bw.red-filter");
    assert_eq!(
        unsafe { cedar_develop_with_profile(neutro.as_ptr(), filtro.as_ptr(), &mut j, ptr::null_mut()) },
        CEDAR_OK
    );
    let con_filtro = c(&take(j));
    let a = look(&con_filtro);
    assert_eq!(
        (a["perfil"].as_str(), a["bn"].as_bool(), a["bnPorPerfil"].as_bool(), a["tratamientoBn"].as_bool()),
        (Some("lc.bw.red-filter"), Some(true), Some(true), Some(false))
    );
    assert_eq!(a["mezclaBnNeutra"], false);
    let malo = c("lc.inventado");
    let (code, _) = error_de(unsafe { cedar_develop_with_profile(neutro.as_ptr(), malo.as_ptr(), &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    // El tratamiento: en un digital, sí; en un negativo B/N, error.
    assert_eq!(unsafe { cedar_develop_with_bw(neutro.as_ptr(), true, &mut j, ptr::null_mut()) }, CEDAR_OK);
    let a = look(&c(&take(j)));
    assert_eq!(
        (a["bn"].as_bool(), a["tratamientoBn"].as_bool(), a["bnPorPerfil"].as_bool()),
        (Some(true), Some(true), Some(false))
    );
    let bn = c("negative_bw");
    assert_eq!(unsafe { cedar_develop_with_material(neutro.as_ptr(), bn.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    let doc_bn = c(&take(j));
    let (code, _) = error_de(unsafe { cedar_develop_with_bw(doc_bn.as_ptr(), true, &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
}

/// I13.2 (D3): copiar y pegar por secciones por la frontera: la lista de grupos (en español, con los de por defecto) y el
/// pegar, que cambia sólo los grupos pedidos y dice si la conversión del negativo se quedó sin pegar.
#[test]
fn pegar_por_secciones_por_la_frontera() {
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_groups_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let g: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    let g = g.as_array().unwrap();
    assert_eq!(g.len(), 23);
    let medida = g.last().unwrap();
    assert_eq!(
        *medida,
        serde_json::json!({"id": "negativeMeasurement", "nombre": "Medida del escaneo", "porDefecto": false})
    );
    assert_eq!(g[0], serde_json::json!({"id": "profile", "nombre": "Perfil", "porDefecto": true}));
    let recorte = g.iter().find(|x| x["id"] == "crop").unwrap();
    assert_eq!((recorte["nombre"].as_str(), recorte["porDefecto"].as_bool()), (Some("Recorte"), Some(false)));
    let mut d = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut d, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(d));
    let fijar = |doc: &CString, id: &str, v: f64| {
        let (id, mut j) = (c(id), ptr::null_mut());
        assert_eq!(unsafe { cedar_edit_set(doc.as_ptr(), id.as_ptr(), v, &mut j, ptr::null_mut()) }, CEDAR_OK);
        c(&take(j))
    };
    let leer = |doc: &str, id: &str| {
        let (doc, id, mut v) = (c(doc), c(id), 0.0);
        assert_eq!(unsafe { cedar_edit_get(doc.as_ptr(), id.as_ptr(), &mut v, ptr::null_mut()) }, CEDAR_OK);
        v
    };
    let origen = fijar(&fijar(&neutro, "light.exposure", 1.0), "color.saturation", 30.0);
    let mut sin = true;
    let mut pegar = |dst: &CString, src: &CString, grupos: &str, j: &mut *mut c_char, e: *mut *mut c_char| {
        let grupos = c(grupos);
        let code = unsafe { cedar_develop_paste(dst.as_ptr(), src.as_ptr(), grupos.as_ptr(), j, &mut sin, e) };
        (code, sin)
    };
    assert_eq!(pegar(&neutro, &origen, r#"["color"]"#, &mut j, ptr::null_mut()), (CEDAR_OK, false));
    let doc = take(j);
    assert_eq!((leer(&doc, "light.exposure"), leer(&doc, "color.saturation")), (0.0, 30.0));
    // De un negativo B/N a un digital, la conversión no viaja y se dice; la exposición, sí.
    let bn = c("negative_bw");
    assert_eq!(unsafe { cedar_develop_with_material(origen.as_ptr(), bn.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    let negativo = c(&take(j));
    for solo in [r#"["negative"]"#, r#"["negativeMeasurement"]"#] {
        assert_eq!(pegar(&neutro, &negativo, solo, &mut j, ptr::null_mut()), (CEDAR_OK, true), "{solo}");
        assert_eq!(take(j), neutro.to_str().unwrap(), "{solo}");
    }
    assert_eq!(pegar(&neutro, &negativo, r#"["convertNegative", "light"]"#, &mut j, ptr::null_mut()), (CEDAR_OK, true));
    let doc = take(j);
    let p: serde_json::Value = serde_json::from_str(&doc).unwrap();
    assert_eq!(p["interpretation"]["material"], "digital");
    assert_eq!(leer(&doc, "light.exposure"), 1.0);
    // Un grupo que no existe, o una lista que no lo es, es un error.
    for malo in [r#"["inventado"]"#, r#"{"color": true}"#] {
        let (code, _) = error_de(pegar(&neutro, &origen, malo, &mut j, &mut e).0, e);
        assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{malo}");
    }
}

/// I13.4 (X9): una receta propia con cantidad por la frontera: al 100 % lo mismo que pegar, en medio la mezcla, al 0 % la
/// foto; la conversión del negativo desde el 50 %; una cantidad fuera de 0–200, `CEDAR_ERR_INVALID_EDIT`.
#[test]
fn pegar_con_cantidad_por_la_frontera() {
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    let mut d = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut d, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(d));
    let fijar = |doc: &CString, id: &str, v: f64| {
        let (id, mut j) = (c(id), ptr::null_mut());
        assert_eq!(unsafe { cedar_edit_set(doc.as_ptr(), id.as_ptr(), v, &mut j, ptr::null_mut()) }, CEDAR_OK);
        c(&take(j))
    };
    let leer = |doc: &str, id: &str| {
        let (doc, id, mut v) = (c(doc), c(id), 0.0);
        assert_eq!(unsafe { cedar_edit_get(doc.as_ptr(), id.as_ptr(), &mut v, ptr::null_mut()) }, CEDAR_OK);
        v
    };
    let origen = fijar(&neutro, "light.exposure", 1.0);
    let foto = fijar(&neutro, "light.exposure", -1.0);
    // `sin` empieza al revés de lo esperado: así se ve que la frontera lo escribe
    let pegar = |dst: &CString,
                 src: &CString,
                 grupos: &str,
                 cantidad: f64,
                 sin: &mut bool,
                 j: &mut *mut c_char,
                 e: *mut *mut c_char| {
        let grupos = c(grupos);
        unsafe { cedar_develop_paste_at(dst.as_ptr(), src.as_ptr(), grupos.as_ptr(), cantidad, j, sin, e) }
    };
    let mut sin = true;
    for (cantidad, esperada) in [(100.0, 1.0), (50.0, 0.0), (25.0, -0.5), (0.0, -1.0), (150.0, 2.0)] {
        assert_eq!(pegar(&foto, &origen, r#"["light"]"#, cantidad, &mut sin, &mut j, ptr::null_mut()), CEDAR_OK);
        assert_eq!(leer(&take(j), "light.exposure"), esperada, "{cantidad} %");
    }
    // de un negativo B/N a un digital: la conversión no viaja, y lo dice sólo desde el 50 % (antes no se pidió)
    let bn = c("negative_bw");
    assert_eq!(unsafe { cedar_develop_with_material(origen.as_ptr(), bn.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    let negativo = c(&take(j));
    for (cantidad, dice) in [(49.0, false), (50.0, true)] {
        sin = !dice;
        assert_eq!(
            pegar(&foto, &negativo, r#"["negative", "light"]"#, cantidad, &mut sin, &mut j, ptr::null_mut()),
            CEDAR_OK
        );
        let p: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
        assert_eq!((p["interpretation"]["material"].as_str(), sin), (Some("digital"), dice), "{cantidad} %");
    }
    for (cantidad, grupos) in [(200.5, r#"["light"]"#), (-1.0, r#"["light"]"#), (50.0, r#"["inventado"]"#)] {
        let (code, _) = error_de(pegar(&foto, &origen, grupos, cantidad, &mut sin, &mut j, &mut e), e);
        assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{cantidad} {grupos}");
    }
}

#[test]
fn recetas_de_camara_por_la_frontera() {
    let mut j = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_camera_recipes_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let l: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    let nombres: Vec<_> = l.as_array().unwrap().iter().map(|r| r["nombre"].as_str().unwrap().to_string()).collect();
    assert_eq!(nombres, ["Eggers", "Eggers en color", "Wes Anderson", "Estilo Tri-X", "Estilo Double-X"]);
    // el preset que señala lo acepta la función que lo aplica
    let mut d = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut d, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(d));
    for r in l.as_array().unwrap() {
        let (p, mut o) = (c(r["preset"].as_str().unwrap()), ptr::null_mut());
        assert_eq!(
            unsafe { cedar_develop_with_preset(neutro.as_ptr(), p.as_ptr(), 100.0, &mut o, ptr::null_mut()) },
            CEDAR_OK
        );
        assert_ne!(take(o), neutro.to_str().unwrap());
    }
    assert_eq!(
        unsafe { cedar_develop_camera_recipes_json(ptr::null_mut(), ptr::null_mut()) },
        CEDAR_ERR_INVALID_ARGUMENT
    );
}

#[test]
fn presets_de_lightroom_por_la_frontera() {
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    let (nombre, grupo, id) = (c("El mío"), c("Míos"), c("cl.eggers"));
    let n = ptr::null();
    let escribe =
        |edit: *const c_char, id: *const c_char, a: *const c_char, j: &mut *mut c_char, e: *mut *mut c_char| unsafe {
            cedar_develop_lightroom_write(nombre.as_ptr(), grupo.as_ptr(), edit, id, a, j, e)
        };
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    // de un preset, a un fichero, y de él otra vez a una foto
    assert_eq!(escribe(n, id.as_ptr(), n, &mut j, ptr::null_mut()), CEDAR_OK);
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(v["noCaben"], serde_json::json!([]));
    let f = std::env::temp_dir().join(format!("cedar-ffi-{}.xmp", std::process::id()));
    std::fs::write(&f, v["xmp"].as_str().unwrap()).unwrap();
    let ruta = c(f.to_str().unwrap());
    assert_eq!(unsafe { cedar_develop_lightroom_read(ruta.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    std::fs::remove_file(&f).unwrap();
    let l: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(
        (l["nombre"].as_str(), l["grupo"].as_str(), &l["perdido"]),
        (Some("El mío"), Some("Míos"), &v["noCaben"])
    );
    let ajustes = c(l["ajustes"].as_str().unwrap());
    let pon = |a: &CString, cuanto: f64, j: &mut *mut c_char, e: *mut *mut c_char| unsafe {
        cedar_develop_with_settings(neutro.as_ptr(), a.as_ptr(), cuanto, j, e)
    };
    assert_eq!(pon(&ajustes, 100.0, &mut j, ptr::null_mut()), CEDAR_OK);
    let puesto = c(&take(j));
    assert_ne!(puesto, neutro);
    // las otras dos fuentes
    assert_eq!(escribe(puesto.as_ptr(), n, n, &mut j, ptr::null_mut()), CEDAR_OK);
    take(j);
    assert_eq!(escribe(n, n, ajustes.as_ptr(), &mut j, ptr::null_mut()), CEDAR_OK);
    take(j);
    // y los errores
    let (code, _) = error_de(escribe(n, n, n, &mut j, &mut e), e);
    assert_eq!(code, CEDAR_ERR_INVALID_ARGUMENT, "sin fuente");
    let (code, _) = error_de(escribe(puesto.as_ptr(), id.as_ptr(), n, &mut j, &mut e), e);
    assert_eq!(code, CEDAR_ERR_INVALID_ARGUMENT, "con dos");
    let (code, _) = error_de(escribe(neutro.as_ptr(), n, n, &mut j, &mut e), e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "una foto sin tocar");
    for (a, cuanto) in [(&ajustes, 201.0), (&c("no es json"), 100.0), (&c(r#"{"crop": {}}"#), 100.0)] {
        let (code, _) = error_de(pon(a, cuanto, &mut j, &mut e), e);
        assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{a:?}");
    }
    let (code, _) = error_de(unsafe { cedar_develop_lightroom_read(ruta.as_ptr(), &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_IO, "el fichero ya no está");
}

#[test]
fn presets_de_fabrica_por_la_frontera() {
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_presets_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let l: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!((l["grupos"].as_array().unwrap().len(), l["presets"].as_array().unwrap().len()), (11, 47));
    let vivo = l["presets"].as_array().unwrap().iter().find(|p| p["id"] == "lc.vivid-pop").unwrap();
    assert_eq!(vivo["nombre"], "Color vivo");
    let mut d = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut d, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(d));
    let contraste = c("light.contrast");
    let mut aplicar = |id: &str, cantidad: f64, e: *mut *mut c_char| {
        let id = c(id);
        let code = unsafe { cedar_develop_with_preset(neutro.as_ptr(), id.as_ptr(), cantidad, &mut j, e) };
        if code != CEDAR_OK {
            return (code, f64::NAN);
        }
        let (doc, mut v) = (c(&take(j)), 0.0);
        assert_eq!(unsafe { cedar_edit_get(doc.as_ptr(), contraste.as_ptr(), &mut v, ptr::null_mut()) }, CEDAR_OK);
        (code, v)
    };
    // «Vivid Pop» lleva el contraste a 18: al 100 %, 18; al 50 %, 9; al 200 %, 36; al 0 %, el de la foto.
    for (cantidad, esperado) in [(100.0, 18.0), (50.0, 9.0), (200.0, 36.0), (0.0, 0.0)] {
        assert_eq!(aplicar("lc.vivid-pop", cantidad, ptr::null_mut()), (CEDAR_OK, esperado), "{cantidad} %");
    }
    let (code, _) = aplicar("lc.no-existe", 100.0, &mut e);
    let (code, msg) = error_de(code, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    assert!(msg.contains("lc.no-existe"), "{msg}");
    let mut e = ptr::null_mut();
    let (code, _) = aplicar("lc.vivid-pop", 250.0, &mut e);
    assert_eq!(error_de(code, e).0, CEDAR_ERR_INVALID_EDIT);
}

/// I13.2, D7 (DT033): los tonos y el cuentagotas de la base por la frontera. El escaneo, un negativo gris con un borde
/// claro a la izquierda (la película sin exponer; sólo ahí, para que un punto con x e y cambiadas caiga en otro sitio) y
/// el resto más denso; elegir en el borde da la base clara, en el centro otra.
#[test]
fn el_negativo_avanzado_por_la_frontera() {
    let d = dir();
    let ruta = d.join("neg_d7.tif");
    let data: Vec<u16> = (0..64u32 * 48)
        .flat_map(|i| {
            let (x, y) = (i % 64, i / 64);
            let v = if x < 6 { 60_000 } else { (3_000 + (i - y * 6) * 19 % 45_000) as u16 };
            [v; 3].into_iter().chain([65_535])
        })
        .collect();
    let buf = RenderBuffer { width: 64, height: 48, channels: 4, data: RenderData::U16(data) };
    std::fs::write(&ruta, encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap();
    let s = open(&ruta);
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_negative_tones_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let tonos: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    let tonos = tonos.as_array().unwrap();
    assert_eq!(tonos.len(), 13);
    assert_eq!((tonos[0]["id"].as_str(), tonos[0]["nombre"].as_str()), (Some("linear"), Some("Lineal")));
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let bn = c("negative_bw");
    assert_eq!(unsafe { cedar_develop_with_material(neutro.as_ptr(), bn.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    let doc_bn = c(&take(j));
    let elecciones = |doc: &CString| {
        let mut j = ptr::null_mut();
        assert_eq!(unsafe { cedar_develop_negative_choices_json(doc.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
        serde_json::from_str::<serde_json::Value>(&take(j)).unwrap()
    };
    // (B1: el punto gris y las elecciones del negativo color, `null` fuera de él)
    let nada = serde_json::json!({"gris": null, "preset": null, "aspecto": null, "balance": null, "neutro": null});
    let con = |mut v: serde_json::Value| {
        v.as_object_mut().unwrap().extend(nada.as_object().unwrap().clone());
        v
    };
    assert_eq!(elecciones(&doc_bn), con(serde_json::json!({"tono": "linear", "base": null, "opaco": false})));
    assert_eq!(elecciones(&neutro), con(serde_json::json!({"tono": null, "base": null, "opaco": false})));
    // El tono: se guarda y se lee; uno desconocido, o en un digital, es un error que lo dice.
    let duro = c("lab_hard");
    assert_eq!(
        unsafe { cedar_develop_with_negative_tone(doc_bn.as_ptr(), duro.as_ptr(), &mut j, ptr::null_mut()) },
        CEDAR_OK
    );
    let con_tono = c(&take(j));
    assert_eq!(elecciones(&con_tono)["tono"], "lab_hard");
    let malo = c("lab_extra");
    let (code, msg) =
        error_de(unsafe { cedar_develop_with_negative_tone(doc_bn.as_ptr(), malo.as_ptr(), &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    assert!(msg.contains("lab_extra"), "{msg}");
    let (code, _) =
        error_de(unsafe { cedar_develop_with_negative_tone(neutro.as_ptr(), duro.as_ptr(), &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    // El cuentagotas: sin medida, mide y pasa a Avanzada; el borde da la base clara y el centro otra, más densa.
    let elegir = |doc: &CString, x: f64, y: f64| {
        let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
        let code = unsafe { cedar_session_pick_negative_base(s, doc.as_ptr(), x, y, &mut j, &mut e) };
        assert_eq!(code, CEDAR_OK, "{}", if e.is_null() { String::new() } else { take(e) });
        c(&take(j))
    };
    let borde = elegir(&doc_bn, 0.02, 0.5);
    let v: serde_json::Value = serde_json::from_str(borde.to_str().unwrap()).unwrap();
    assert_eq!(v["interpretation"]["negative"]["advanced"], true);
    assert!(v["interpretation"]["negative"]["measured"]["base"].is_array());
    let b_borde = elecciones(&borde)["base"][0].as_f64().unwrap();
    let b_centro = elecciones(&elegir(&doc_bn, 0.5, 0.5))["base"][0].as_f64().unwrap();
    assert!(b_borde > 0.8 && b_centro < b_borde - 0.1, "borde {b_borde}, centro {b_centro}");
    // Quitarla: vuelve a no tener base; en un digital, error. Elegir en un digital, o en un punto que no es un número, error.
    assert_eq!(unsafe { cedar_develop_without_negative_base(borde.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    assert!(elecciones(&c(&take(j)))["base"].is_null());
    let (code, _) = error_de(unsafe { cedar_develop_without_negative_base(neutro.as_ptr(), &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    let (code, _) =
        error_de(unsafe { cedar_session_pick_negative_base(s, neutro.as_ptr(), 0.5, 0.5, &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    let (code, _) =
        error_de(unsafe { cedar_session_pick_negative_base(s, doc_bn.as_ptr(), f64::NAN, 0.5, &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    unsafe { cedar_session_free(s) };
}

/// B1: el negativo color por la frontera: sus listas, el material, sus elecciones, el cuentagotas del gris y «Medir».
#[test]
fn el_negativo_color_por_la_frontera() {
    let ruta = dir().join("negativo_color.tif");
    // Un negativo color pequeño: la base naranja en el borde y una rampa de densidad por canal dentro.
    let data: Vec<u16> = (0..64 * 48)
        .flat_map(|i| {
            let (x, y) = (i % 64, i / 64);
            let borde = !(4..60).contains(&x) || !(4..44).contains(&y);
            let t = if borde { 0.0 } else { (x - 4) as f64 / 55.0 };
            let base = [0.60, 0.23, 0.11];
            let v = |k: usize| (base[k] * 10f64.powf(-(0.9 + 0.1 * k as f64) * t) * 65535.0) as u16;
            [v(0), v(1), v(2), 65_535]
        })
        .collect();
    let buf = RenderBuffer { width: 64, height: 48, channels: 4, data: RenderData::U16(data) };
    std::fs::write(&ruta, encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap();
    let s = open(&ruta);
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_negative_colour_lists_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let listas: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    let ids = |k: &str| {
        listas[k].as_array().unwrap().iter().map(|v| v["id"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(ids("presets").len(), 11);
    assert_eq!(listas["presets"][0], serde_json::json!({"id": "Standard", "nombre": "Estándar"}));
    assert_eq!(ids("aspectos"), ["neutral", "lab_warm", "lab_cool", "print", "clean"]);
    assert_eq!(ids("balances"), ["as_is", "warm", "cool", "tungsten_film"]);
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let color = c("negative_colour");
    assert_eq!(
        unsafe { cedar_develop_with_material(neutro.as_ptr(), color.as_ptr(), &mut j, ptr::null_mut()) },
        CEDAR_OK
    );
    let doc = c(&take(j));
    assert_eq!(unsafe { cedar_session_measure_negative(s, doc.as_ptr(), 0.08, &mut j, ptr::null_mut()) }, CEDAR_OK);
    let doc = c(&take(j));
    let elecciones = |doc: &CString| {
        let mut j = ptr::null_mut();
        assert_eq!(unsafe { cedar_develop_negative_choices_json(doc.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
        serde_json::from_str::<serde_json::Value>(&take(j)).unwrap()
    };
    let v = elecciones(&doc);
    assert_eq!(
        (&v["preset"], &v["aspecto"], &v["balance"], &v["neutro"], &v["gris"]),
        (
            &serde_json::json!("Standard"),
            &serde_json::json!("neutral"),
            &serde_json::json!("as_is"),
            &serde_json::json!(true),
            &serde_json::Value::Null
        )
    );
    // Las elecciones: se guardan y se leen; una desconocida o en otro material es un error que lo dice.
    let elegir = |doc: &CString, k: &str, v: &str| {
        let (k, v) = (c(k), c(v));
        let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
        let code = unsafe { cedar_develop_with_negative_choice(doc.as_ptr(), k.as_ptr(), v.as_ptr(), &mut j, &mut e) };
        if code == CEDAR_OK { Ok(c(&take(j))) } else { Err(error_de(code, e)) }
    };
    let portra = elegir(&doc, "preset", "Portra 400").unwrap();
    let calido = elegir(&portra, "wb", "warm").unwrap();
    let copia = elegir(&calido, "look", "print").unwrap();
    let v = elecciones(&copia);
    assert_eq!(
        (v["preset"].as_str(), v["balance"].as_str(), v["aspecto"].as_str()),
        (Some("Portra 400"), Some("warm"), Some("print"))
    );
    let (code, msg) = elegir(&doc, "look", "sepia").unwrap_err();
    assert!(code == CEDAR_ERR_INVALID_EDIT && msg.contains("sepia"), "{code} {msg}");
    assert_eq!(elegir(&neutro, "preset", "Portra 400").unwrap_err().0, CEDAR_ERR_INVALID_EDIT);
    // El cuentagotas del gris: lo deja, pasa a Avanzada; quitarlo lo quita.
    assert_eq!(unsafe { cedar_session_pick_negative_gray(s, doc.as_ptr(), 0.5, 0.5, &mut j, &mut e) }, CEDAR_OK);
    let gris = c(&take(j));
    assert!(elecciones(&gris)["gris"].is_array());
    let v: serde_json::Value = serde_json::from_str(gris.to_str().unwrap()).unwrap();
    assert_eq!(v["interpretation"]["negative"]["advanced"], true);
    assert_eq!(unsafe { cedar_develop_without_negative_gray(gris.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    assert!(elecciones(&c(&take(j)))["gris"].is_null());
    // «Medir»: «Color de la escena» vuelve a medir sin equilibrar; en un digital, error.
    assert_eq!(unsafe { cedar_session_negative_balance(s, doc.as_ptr(), 0, &mut j, &mut e) }, CEDAR_OK);
    let escena = c(&take(j));
    assert_eq!(elecciones(&escena)["neutro"], false);
    let v: serde_json::Value = serde_json::from_str(escena.to_str().unwrap()).unwrap();
    assert_eq!(v["interpretation"]["negative"]["measured"]["balance"], serde_json::json!([1.0, 1.0, 1.0]));
    let (code, _) = error_de(unsafe { cedar_session_negative_balance(s, neutro.as_ptr(), 1, &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    unsafe { cedar_session_free(s) };
}

/// 0.5, DT085: buscar motas, quitarlas, un clic, dónde están los retoques y quitarlos; y los errores de cada una.
#[test]
fn las_motas_por_la_frontera() {
    let ruta = dir().join("motas.tif");
    let (w, h) = (400u32, 300u32);
    // un negativo color liso, con su grano (dos niveles alternos) y dos motas de radio 3
    let data: Vec<u16> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (f64::from(i % w), f64::from(i / w));
            let mota = [(120.0, 100.0), (280.0, 200.0)].iter().any(|m: &(f64, f64)| (x - m.0).hypot(y - m.1) <= 3.0);
            let t = 0.4 + 0.4 * x / f64::from(w) + 0.01 * f64::from((i * 7 % 5) as u8) + if mota { 0.4 } else { 0.0 };
            let v = |base: f64| (base * 10f64.powf(-t) * 65535.0) as u16;
            [v(0.60), v(0.23), v(0.11), 65_535]
        })
        .collect();
    let buf = RenderBuffer { width: w, height: h, channels: 4, data: RenderData::U16(data) };
    std::fs::write(&ruta, encode(&buf, &cedar_engine::icc::srgb_linear_profile(), ExportFormat::Tiff16).unwrap())
        .unwrap();
    let s = open(&ruta);
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let material = c("negative_colour");
    assert_eq!(unsafe { cedar_develop_with_material(neutro.as_ptr(), material.as_ptr(), &mut j, &mut e) }, CEDAR_OK);
    let doc = c(&take(j));
    let lista = |j: *mut c_char| -> Vec<serde_json::Value> { serde_json::from_str(&take(j)).unwrap() };
    let retoques = |d: &CString| -> Vec<serde_json::Value> {
        let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
        assert_eq!(unsafe { cedar_session_retouches_json(s, d.as_ptr(), &mut j, &mut e) }, CEDAR_OK);
        serde_json::from_str(&take(j)).unwrap()
    };
    assert_eq!(unsafe { cedar_session_find_dust(s, doc.as_ptr(), 50.0, &mut j, &mut e) }, CEDAR_OK);
    let motas = lista(j);
    assert_eq!(motas.len(), 2, "{motas:?}");
    for m in &motas {
        let x = m["vista"][0][0].as_f64().unwrap() * f64::from(w);
        assert!((x - 120.5).abs() < 1.5 || (x - 280.5).abs() < 1.5, "{m}");
        assert!(m["radio_vista"].as_f64().unwrap() * f64::from(w) > 3.0, "{m}");
    }
    // quitar sólo una: un retoque, donde estaba
    let una = c(&serde_json::to_string(&motas[..1]).unwrap());
    assert_eq!(unsafe { cedar_session_remove_dust(s, doc.as_ptr(), una.as_ptr(), &mut j, &mut e) }, CEDAR_OK);
    let sin_una = c(&take(j));
    assert_eq!(retoques(&sin_una).len(), 1);
    assert_eq!(retoques(&sin_una)[0]["vista"], motas[0]["vista"]);
    // la otra, con un clic; ya no queda ninguna
    let p = c(&serde_json::json!([motas[1]["vista"][0]]).to_string());
    assert_eq!(unsafe { cedar_session_retouch(s, sin_una.as_ptr(), p.as_ptr(), 0.01, &mut j, &mut e) }, CEDAR_OK);
    let limpia = c(&take(j));
    assert_eq!(retoques(&limpia).len(), 2);
    assert_eq!(unsafe { cedar_session_find_dust(s, limpia.as_ptr(), 50.0, &mut j, &mut e) }, CEDAR_OK);
    assert!(lista(j).is_empty());
    // borrar el primero deja el segundo; borrarlos todos, el documento de partida
    assert_eq!(unsafe { cedar_develop_without_retouch(limpia.as_ptr(), 0, &mut j, &mut e) }, CEDAR_OK);
    assert_eq!(retoques(&c(&take(j)))[0], retoques(&limpia)[1]);
    assert_eq!(unsafe { cedar_develop_without_retouch(limpia.as_ptr(), -1, &mut j, &mut e) }, CEDAR_OK);
    assert_eq!(take(j).as_str(), doc.to_str().unwrap());
    // los errores: un índice que no hay, un material digital, y un JSON que no lo es
    let (code, _) = error_de(unsafe { cedar_develop_without_retouch(limpia.as_ptr(), 2, &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    let (code, msg) = error_de(unsafe { cedar_session_find_dust(s, neutro.as_ptr(), 50.0, &mut j, &mut e) }, e);
    assert!(code == CEDAR_ERR_INVALID_EDIT && msg.contains("película"), "{code} {msg}");
    let malo = c("[[0.5");
    let (code, _) = error_de(unsafe { cedar_session_retouch(s, doc.as_ptr(), malo.as_ptr(), 0.01, &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    let (code, _) = error_de(unsafe { cedar_session_remove_dust(s, doc.as_ptr(), malo.as_ptr(), &mut j, &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT);
    unsafe { cedar_session_free(s) };
}

/// 0.6, DT086: el juicio de un negativo y su copia de laboratorio; y los errores de los dos.
#[test]
fn el_tecnico_por_la_frontera() {
    let ruta = dir().join("tecnico.tif");
    let (w, h) = (360u32, 300u32);
    // un borde sin exponer y, dentro, una rampa de densidad
    let data: Vec<u16> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let borde = x < 25 || y < 25 || x >= w - 25 || y >= h - 25;
            let t = if borde { 0.0 } else { 0.25 + 1.3 * f64::from(x - 25) / 310.0 + 0.2 * f64::from(y % 7) / 7.0 };
            let v = |base: f64, d: f64| (base * 10f64.powf(-d) * 65535.0) as u16;
            [v(0.40, 0.82 * t), v(0.147, t), v(0.062, 1.15 * t), 65_535]
        })
        .collect();
    let buf = RenderBuffer { width: w, height: h, channels: 4, data: RenderData::U16(data) };
    std::fs::write(&ruta, encode(&buf, &cedar_engine::icc::srgb_linear_profile(), ExportFormat::Tiff16).unwrap())
        .unwrap();
    let s = open(&ruta);
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let material = c("negative_colour");
    assert_eq!(unsafe { cedar_develop_with_material(neutro.as_ptr(), material.as_ptr(), &mut j, &mut e) }, CEDAR_OK);
    let doc = c(&take(j));
    assert_eq!(unsafe { cedar_session_measure_negative(s, doc.as_ptr(), 0.08, &mut j, &mut e) }, CEDAR_OK);
    let doc = c(&take(j));
    let juicio = |d: &CString| -> serde_json::Value {
        let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
        assert_eq!(unsafe { cedar_session_judge_negative(s, d.as_ptr(), &mut j, &mut e) }, CEDAR_OK);
        serde_json::from_str(&take(j)).unwrap()
    };
    let antes = juicio(&doc);
    assert!(antes["propone"] == true && antes["preset"] == true, "{antes}");
    // la media de esta rampa no es un gris medio, y la medida de siempre la pone ahí
    let luz = antes["hallazgos"].as_array().unwrap().iter().find(|h| h["id"] == "luz").expect("la luz");
    assert!(luz["arregla"] == true && luz["titulo"] == "Sale clara", "{luz}");
    assert!((antes["lectura"]["base"][1].as_f64().unwrap() - 0.147).abs() < 0.003, "{antes}");
    assert_eq!(unsafe { cedar_session_lab_print(s, doc.as_ptr(), &mut j, &mut e) }, CEDAR_OK);
    let copia = c(&take(j));
    let despues = juicio(&copia);
    assert!(despues["propone"] == false && despues["preset"] == false, "{despues}");
    // sólo se toca la conversión y el aspecto: el resto del documento, igual
    let partes = |d: &CString| -> serde_json::Value { serde_json::from_str(d.to_str().unwrap()).unwrap() };
    assert_eq!(partes(&copia)["develop"]["crop"], partes(&doc)["develop"]["crop"]);
    assert_ne!(copia, doc);
    // los errores: un material digital, un JSON que no lo es
    let malo = c("{");
    for f in [cedar_session_judge_negative, cedar_session_lab_print] {
        let (code, msg) = error_de(unsafe { f(s, neutro.as_ptr(), &mut j, &mut e) }, e);
        assert!(code == CEDAR_ERR_INVALID_EDIT && msg.contains("negativo color"), "{code} {msg}");
        assert_ne!(unsafe { f(s, malo.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    }
    unsafe { cedar_session_free(s) };
}

/// El lote por la frontera (I13.4, X5): el informe en JSON, uno por foto y en orden, el progreso hasta el total, una foto
/// que falla sin que falle la llamada, y una petición o una receta malas con su código.
#[test]
fn exportar_por_lotes_por_la_frontera() {
    let d = dir();
    let (a, b) = (d.join("a.tif"), d.join("b.tif"));
    tiff(&a);
    tiff(&b);
    let out = d.join("salida");
    let doc: serde_json::Value = serde_json::from_str(&cedar_develop::Develop::neutral().to_json()).unwrap();
    let peticion = serde_json::json!({
        "items": [
            {"source": a, "document": doc},
            {"source": d.join("no-existe.tif"), "document": doc},
            {"source": b, "document": doc},
        ],
        "dir": out,
        "recipe": {"format": "jpeg", "longEdge": 32},
        "conflict": "unique",
    });
    let prog = cedar_progress_new();
    let (mut hechas, mut total) = (99u64, 99u64);
    unsafe { cedar_progress_get(prog, &mut hechas, &mut total) };
    assert_eq!((hechas, total), (0, 0));
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    let rc = unsafe { cedar_export_batch(c(&peticion.to_string()).as_ptr(), ptr::null(), prog, &mut j, &mut e) };
    assert_eq!(rc, 0, "{}", if e.is_null() { String::new() } else { take(e) });
    let rep: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    unsafe { cedar_progress_get(prog, &mut hechas, ptr::null_mut()) };
    unsafe { cedar_progress_get(prog, ptr::null_mut(), &mut total) };
    assert_eq!((hechas, total), (3, 3));
    unsafe { cedar_progress_free(prog) };
    let e0 = &rep["entries"][0];
    assert_eq!(e0["source"], a.display().to_string());
    assert_eq!(e0["exported"]["width"], 32, "{rep}");
    assert_eq!(rep["entries"][1]["failed"]["code"], 1, "{rep}");
    assert_eq!(rep["entries"][2]["exported"]["path"], out.join("b.jpg").display().to_string());
    assert_eq!(rep["cancelled"], false);
    assert!(rep["peak"].as_u64().unwrap() <= rep["lanes"].as_u64().unwrap());
    for (pet, codigo) in [
        (serde_json::json!({"items": [], "dir": out, "recipe": {}, "conflicto": "skip"}), 10),
        (serde_json::json!({"items": [], "dir": out}), 10),
        (serde_json::json!({"items": [], "dir": out, "recipe": {"format": "png"}}), 5),
        (serde_json::json!({"items": [{"source": a, "document": {"schema": 99}}], "dir": out, "recipe": {}}), 5),
        (serde_json::json!({"items": [{"source": a, "document": {}}], "dir": out, "recipe": {}}), 5),
    ] {
        let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
        let rc = unsafe { cedar_export_batch(c(&pet.to_string()).as_ptr(), ptr::null(), ptr::null(), &mut j, &mut e) };
        assert_eq!(error_de(rc, e).0, codigo, "{pet}");
        assert!(j.is_null());
    }
    // Nulos: la petición y la salida son obligatorias; el progreso y la cancelación, no (arriba).
    let buena = c(&serde_json::json!({"items": [], "dir": out, "recipe": {}}).to_string());
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    let rc = unsafe { cedar_export_batch(ptr::null(), ptr::null(), ptr::null(), &mut j, &mut e) };
    assert_eq!(error_de(rc, e).0, CEDAR_ERR_INVALID_ARGUMENT);
    let rc = unsafe { cedar_export_batch(buena.as_ptr(), ptr::null(), ptr::null(), ptr::null_mut(), &mut e) };
    assert_eq!(error_de(rc, e).0, CEDAR_ERR_INVALID_ARGUMENT);
    let rc = unsafe { cedar_export_batch(buena.as_ptr(), ptr::null(), ptr::null(), &mut j, ptr::null_mut()) };
    assert_eq!(rc, 0, "un lote vacío");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&take(j)).unwrap()["entries"], serde_json::json!([]));
    unsafe { cedar_progress_get(ptr::null(), ptr::null_mut(), ptr::null_mut()) };
    unsafe { cedar_progress_free(ptr::null_mut()) };
}

/// Nombres, subcarpetas y destino por la frontera (I13.4, X8): el carrete de cada foto y la hora del lote llegan a las
/// fichas; «junto al original» no necesita carpeta; sin carpeta y sin «junto», o con una clave de carrete que no existe,
/// el error con su código.
#[test]
fn exportar_con_plantilla_por_la_frontera() {
    let d = dir();
    let (a, b) = (d.join("orig/a.tif"), d.join("orig/b.tif"));
    std::fs::create_dir_all(d.join("orig")).unwrap();
    tiff(&a);
    tiff(&b);
    let out = d.join("salida-x8");
    let doc: serde_json::Value = serde_json::from_str(&cedar_develop::Develop::neutral().to_json()).unwrap();
    let pedir = |pet: serde_json::Value| -> Result<serde_json::Value, (i32, String)> {
        let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
        let rc = unsafe { cedar_export_batch(c(&pet.to_string()).as_ptr(), ptr::null(), ptr::null(), &mut j, &mut e) };
        if rc == 0 { Ok(serde_json::from_str(&take(j)).unwrap()) } else { Err(error_de(rc, e)) }
    };
    let rep = pedir(serde_json::json!({
        "items": [
            {"source": a, "document": doc, "film": {"roll": "R1", "frame": 3, "emulsion": "HP5"}},
            {"source": b, "document": doc},
        ],
        "dir": out,
        "recipe": {"format": "jpeg", "longEdge": 32, "naming": "{carrete}{fotograma:2}{name}", "subfolder": "{hour}/{emulsion}"},
        "now": "2026-12-18T09:05:00",
    }))
    .unwrap();
    assert_eq!(rep["entries"][0]["exported"]["path"], out.join("0905/HP5/R103a.jpg").display().to_string(), "{rep}");
    assert_eq!(rep["entries"][1]["exported"]["path"], out.join("0905/b.jpg").display().to_string(), "{rep}");
    // Junto al original: sin `dir`.
    let rep = pedir(serde_json::json!({
        "items": [{"source": a, "document": doc}],
        "recipe": {"format": "jpeg", "longEdge": 32, "destinationMode": "sameAsOriginal"},
    }))
    .unwrap();
    assert_eq!(rep["entries"][0]["exported"]["path"], d.join("orig/a.jpg").display().to_string(), "{rep}");
    for (pet, codigo) in [
        (serde_json::json!({"items": [{"source": a, "document": doc}], "recipe": {}}), CEDAR_ERR_INVALID_EDIT),
        (
            serde_json::json!({"items": [{"source": a, "document": doc, "film": {"carrete": "x"}}], "dir": out, "recipe": {}}),
            CEDAR_ERR_INVALID_ARGUMENT,
        ),
        (serde_json::json!({"items": [], "dir": out, "recipe": {"naming": "{rating}"}}), CEDAR_ERR_INVALID_EDIT),
    ] {
        assert_eq!(pedir(pet.clone()).unwrap_err().0, codigo, "{pet}");
    }
}

/// La forma completa de una receta (I13.4, X6): la de una de fábrica lleva todo explícito, es un punto fijo, exporta lo
/// mismo que la mínima, y una mala da su código.
#[test]
fn la_forma_completa_de_una_receta_por_la_frontera() {
    let completa = |r: &str| -> (i32, String) {
        let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
        let rc = unsafe { cedar_export_recipe_complete(c(r).as_ptr(), &mut j, &mut e) };
        if rc == 0 { (rc, take(j)) } else { error_de(rc, e) }
    };
    let minima = r#"{"format": "jpeg", "quality": 85, "longEdge": 1080, "colorSpace": "srgb", "sharpen": "screen"}"#;
    let (rc, a) = completa(minima);
    assert_eq!(rc, 0, "{a}");
    let v: serde_json::Value = serde_json::from_str(&a).unwrap();
    for k in [
        "format",
        "quality",
        "colorSpace",
        "resize",
        "dontEnlarge",
        "sharpen",
        "sharpenAmount",
        "metadata",
        "removeLocation",
    ] {
        assert!(v.get(k).is_some(), "falta «{k}» en {a}");
    }
    assert_eq!((v["resize"]["mode"].as_str(), v["resize"]["value"].as_f64()), (Some("longEdge"), Some(1080.0)), "{a}");
    assert_eq!(completa(&a), (0, a.clone()), "punto fijo");
    // Exportar con la completa da los mismos bytes que con la mínima.
    let d = dir();
    let src = d.join("o.tif");
    tiff(&src);
    let s = open(&src);
    let mut bytes = Vec::new();
    let neutro = c(&cedar_develop::Develop::neutral().to_json());
    for (k, r) in [minima, a.as_str()].into_iter().enumerate() {
        let dest = d.join(format!("r{k}.jpg"));
        let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
        let rc = unsafe {
            cedar_session_export_recipe(
                s,
                neutro.as_ptr(),
                c(dest.to_str().unwrap()).as_ptr(),
                c(r).as_ptr(),
                ptr::null(),
                &mut j,
                &mut e,
            )
        };
        assert_eq!(rc, 0, "{}", if e.is_null() { String::new() } else { take(e) });
        take(j);
        bytes.push(std::fs::read(&dest).unwrap());
    }
    assert!(bytes[0] == bytes[1], "la completa exporta otra cosa");
    unsafe { cedar_session_free(s) };
    assert_eq!(completa("{").0, CEDAR_ERR_INVALID_ARGUMENT);
    let (rc, m) = completa(r#"{"format": "png"}"#);
    assert_eq!(rc, CEDAR_ERR_INVALID_EDIT);
    assert!(m.contains("png") || m.contains("format"), "{m}");
    // Una clave que no es de Lightcraft es un error, como en su `validate`, no algo que se ignore.
    let (rc, m) = completa(r#"{"format": "jpeg", "quality": 80, "calidad": 80}"#);
    assert_eq!(rc, CEDAR_ERR_INVALID_EDIT);
    assert!(m.contains("calidad"), "{m}");
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_export_recipe_complete(ptr::null(), &mut j, &mut e) }, CEDAR_ERR_INVALID_ARGUMENT);
    take(e);
}

/// Las máscaras por la frontera (T069, M2): crear, ajustar la elegida, elegir y borrar; una orden mala no toca ni el
/// documento ni la elegida; y los deslizadores de cada material.
#[test]
fn las_mascaras_por_la_frontera() {
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let orden = |doc: &CString, activa: i64, o: &str, p: &str| {
        let (o, p) = (c(o), c(p));
        let (mut j, mut a) = (ptr::null_mut(), -7);
        let r = unsafe {
            cedar_develop_mask(
                doc.as_ptr(),
                3000,
                2000,
                activa,
                o.as_ptr(),
                p.as_ptr(),
                &mut j,
                &mut a,
                ptr::null_mut(),
            )
        };
        assert_eq!(r, CEDAR_OK);
        (c(&take(j)), a)
    };
    let mascaras = |d: &CString| {
        let v: serde_json::Value = serde_json::from_str(d.to_str().unwrap()).unwrap();
        v["develop"]["masks"].as_array().cloned().unwrap_or_default()
    };
    let (una, a) = orden(&neutro, -1, "mask.add", r#"{"kind": "radial", "name": "Cara"}"#);
    let m = mascaras(&una);
    assert_eq!((m.len(), &m[0]["name"], a), (1, &serde_json::json!("Cara"), m[0]["id"].as_i64().unwrap()));
    let (dos, b) = orden(&una, a, "mask.add", r#"{"kind": "linear"}"#);
    assert_ne!(a, b);
    // sin decir cuál, a la elegida que se le da; no a la última
    let (clara, sigue) = orden(&dos, a, "mask.adjust", r#"{"values": {"exposure": 1.5}}"#);
    let m = mascaras(&clara);
    assert_eq!((&m[0]["adjust"]["exposure"], &m[1]["adjust"]["exposure"], sigue), (&1.5.into(), &0.0.into(), a));
    assert_eq!(orden(&clara, a, "mask.select", &format!(r#"{{"id": {b}}}"#)).1, b);
    let (ninguna, sin) = orden(&clara, a, "mask.deleteAll", "{}");
    assert_eq!((mascaras(&ninguna).len(), sin), (0, -1));

    for (activa, o, p) in [
        (-1, "mask.adjust", r#"{"values": {}}"#),
        (a, "mask.nada", "{}"),
        (a, "mask.add", r#"{"kind": "sky"}"#),
        (a, "mask.add", "{roto"),
        (i64::MAX, "mask.invert", "{}"),
    ] {
        let (o_, p_, mut elegida) = (c(o), c(p), -7);
        j = ptr::null_mut();
        let r = unsafe {
            cedar_develop_mask(dos.as_ptr(), 3000, 2000, activa, o_.as_ptr(), p_.as_ptr(), &mut j, &mut elegida, &mut e)
        };
        let (codigo, msg) = error_de(r, e);
        assert_eq!((codigo, j.is_null(), elegida), (CEDAR_ERR_INVALID_EDIT, true, -7), "{o} {p}: {msg}");
    }

    // la lista para la app: sin trazos, con el valor de cada deslizador por su id
    let (pintada, _) = orden(&clara, b, "mask.brushStroke", r#"{"points": [[0.1, 0.1], [0.2, 0.2]], "size": 0.05}"#);
    j = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_masks_json(pintada.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    let clases = |i: usize| -> Vec<String> {
        v[i]["partes"].as_array().unwrap().iter().map(|p| p["clase"].as_str().unwrap().to_string()).collect()
    };
    assert_eq!(
        (v.as_array().unwrap().len(), clases(0), clases(1)),
        (2, vec!["radial".into()], vec!["linear".into(), "brush".into()])
    );
    assert_eq!((&v[0]["nombre"], &v[0]["visible"], &v[0]["invertida"]), (&"Cara".into(), &true.into(), &false.into()));
    assert_eq!((v[0]["id"].as_i64(), v[1]["id"].as_i64()), (Some(a), Some(b)));
    let ajustes = v[0]["ajustes"].as_object().unwrap();
    assert_eq!(
        (ajustes.len(), &ajustes["mascara.exposure"], &ajustes["mascara.contrast"]),
        (18, &1.5.into(), &0.0.into())
    );

    let ids = |material: &str| {
        let (m, mut j) = (c(material), ptr::null_mut());
        assert_eq!(unsafe { cedar_develop_mask_controls_json(m.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
        let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
        v.as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    let (digital, bn) = (ids("digital"), ids("negative_bw"));
    assert_eq!((digital.len(), digital[0].as_str()), (18, "mascara.exposure"));
    assert_eq!(
        digital.iter().filter(|i| !bn.contains(i)).collect::<Vec<_>>(),
        ["mascara.saturation", "mascara.hue", "mascara.defringe"]
    );
    let malo = c("acuarela");
    let (codigo, msg) = error_de(unsafe { cedar_develop_mask_controls_json(malo.as_ptr(), &mut j, &mut e) }, e);
    assert_eq!(codigo, CEDAR_ERR_INVALID_EDIT, "{msg}");
}

/// El recorte por la frontera (I13.5, G1): una orden con sus parámetros devuelve el documento recortado; una orden
/// desconocida, unos parámetros malos o un JSON roto, `CEDAR_ERR_INVALID_EDIT`; y la lista de proporciones, en su orden.
#[test]
fn recortar_por_la_frontera() {
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let orden = |doc: &CString, o: &str, p: &str, j: &mut *mut c_char, e: *mut *mut c_char| {
        let (o, p) = (c(o), c(p));
        unsafe { cedar_develop_crop(doc.as_ptr(), 3000, 2000, o.as_ptr(), p.as_ptr(), j, e) }
    };
    assert_eq!(orden(&neutro, "crop.set", r#"{"rect": [0.1, 0.2, 0.6, 0.7]}"#, &mut j, ptr::null_mut()), CEDAR_OK);
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(
        v["develop"]["crop"]["geometry"]["rect"],
        serde_json::json!({"x0": 0.1, "y0": 0.2, "x1": 0.6, "y1": 0.7})
    );
    assert_eq!(orden(&neutro, "photo.rotateRight", "{}", &mut j, ptr::null_mut()), CEDAR_OK);
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(v["develop"]["orientation"], "Rotate90");
    for (o, p) in [("crop.nada", "{}"), ("crop.set", r#"{"rect": [0.1, 0.2]}"#), ("crop.set", "{roto")] {
        let (code, msg) = error_de(orden(&neutro, o, p, &mut j, &mut e), e);
        assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{o} {p}: {msg}");
    }
    assert_eq!(unsafe { cedar_develop_crop_aspects_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    let ids: Vec<&str> = v.as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect();
    assert_eq!(ids[..10], ["free", "original", "1x1", "4x5", "8.5x11", "5x7", "2x3", "4x3", "16x9", "16x10"]);
    assert_eq!(ids[10..], ["13x18", "210x297", "1.19x1", "11x8", "1.66x1", "1.85x1", "2.39x1", "65x24"]);
    assert_eq!(
        (&v[0]["grupo"], &v[2]["grupo"]),
        (&serde_json::json!(""), &serde_json::json!("Foto, papel y pantalla"))
    );
    assert_eq!(
        v[12],
        serde_json::json!({"id": "1.19x1", "nombre": "1,19 : 1 (El faro)", "grupo": "Cine y panorámica"})
    );
}

/// Las guías por la frontera (I13.5, G2): la lista en el orden de Lightcraft; los tercios, cuatro líneas en 1/3 y 2/3; el
/// triángulo reflejado con la orientación 1; «ninguna», vacía; un id desconocido, `CEDAR_ERR_INVALID_EDIT`.
#[test]
fn las_guias_por_la_frontera() {
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_crop_guides_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    let ids: Vec<&str> = v.as_array().unwrap().iter().map(|g| g["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["thirds", "grid", "golden", "diagonal", "triangle", "spiral", "none"]);
    let trazos = |id: &str, o: u8, j: &mut *mut c_char, e: *mut *mut c_char| {
        let id = c(id);
        unsafe { cedar_develop_crop_guide_paths_json(id.as_ptr(), o, 3.0, 2.0, j, e) }
    };
    assert_eq!(trazos("thirds", 0, &mut j, ptr::null_mut()), CEDAR_OK);
    let v: Vec<Vec<[f32; 2]>> = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(v.len(), 4);
    assert_eq!(v[0], [[1.0 / 3.0, 0.0], [1.0 / 3.0, 1.0]]);
    assert_eq!(trazos("triangle", 1, &mut j, ptr::null_mut()), CEDAR_OK);
    let v: Vec<Vec<[f32; 2]>> = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(v[0], [[1.0, 0.0], [0.0, 1.0]]);
    assert_eq!(trazos("none", 0, &mut j, ptr::null_mut()), CEDAR_OK);
    assert_eq!(take(j), "[]");
    let (code, msg) = error_de(trazos("rejilla", 0, &mut j, &mut e), e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{msg}");
}

/// La vista de la herramienta de recorte por la frontera (I13.5, G3): el cuadro de un recorte sin ángulo es su rect, el
/// punto de la vista vuelve al recorte, y el revelado sin recorte mide la foto entera mientras el recortado mide el
/// recorte; un documento de 0.1 no tiene vista de recorte.
#[test]
fn la_vista_del_recorte_por_la_frontera() {
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let (o, p) = (c("crop.set"), c(r#"{"rect": [0.25, 0.25, 0.75, 0.75]}"#));
    assert_eq!(
        unsafe { cedar_develop_crop(neutro.as_ptr(), 64, 48, o.as_ptr(), p.as_ptr(), &mut j, ptr::null_mut()) },
        CEDAR_OK
    );
    let doc = c(&take(j));
    assert_eq!(unsafe { cedar_develop_crop_view_json(doc.as_ptr(), 64, 48, &mut j, ptr::null_mut()) }, CEDAR_OK);
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(v["cuadro"], serde_json::json!([[0.25, 0.25], [0.75, 0.25], [0.75, 0.75], [0.25, 0.75]]));
    assert_eq!((v["angulo"].as_f64(), v["tamano"].clone()), (Some(0.0), serde_json::json!([64.0, 48.0])));
    assert_eq!(v["recortado"], serde_json::json!([32.0, 24.0]));
    assert_eq!(
        (v["rect"].clone(), v["proporcion"].clone(), v["volteo"].clone()),
        (serde_json::json!([0.25, 0.25, 0.75, 0.75]), serde_json::Value::Null, serde_json::json!([false, false]))
    );
    assert_eq!((v["restringir"].as_bool(), v["perspectiva"].as_str()), (Some(false), Some("off")));
    // G4: «Restringir al recorte» (develop.merge) y un deslizador de geometría (develop.set) por la misma frontera
    let mut geo = neutro.clone();
    for (orden, param) in [
        ("develop.merge", r#"{"settings": {"geometry": {"constrain_crop": true}}}"#),
        ("develop.set", r#"{"control": "geometry.rotate", "value": 6.5}"#),
    ] {
        let (o, p) = (c(orden), c(param));
        assert_eq!(
            unsafe { cedar_develop_crop(geo.as_ptr(), 64, 48, o.as_ptr(), p.as_ptr(), &mut j, ptr::null_mut()) },
            CEDAR_OK,
            "{orden}"
        );
        geo = c(&take(j));
    }
    assert_eq!(unsafe { cedar_develop_crop_view_json(geo.as_ptr(), 64, 48, &mut j, ptr::null_mut()) }, CEDAR_OK);
    let g: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(g["restringir"].as_bool(), Some(true));
    let r: Vec<f64> = g["rect"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    assert!(
        r[0] > 0.01 && r[1] > 0.01 && r[2] < 0.99 && r[3] < 0.99,
        "con «Restringir», girar la foto 6,5° encoge el recorte entero hasta caber: {r:?}"
    );
    let (o, p) = (c("develop.set"), c(r#"{"control": "light.exposure", "value": 1}"#));
    assert_eq!(
        unsafe { cedar_develop_crop(geo.as_ptr(), 64, 48, o.as_ptr(), p.as_ptr(), &mut j, &mut e) },
        CEDAR_ERR_INVALID_EDIT,
        "la exposición no va por el recorte"
    );
    let _ = take(e);
    // un recorte asimétrico (para que x e y no se confundan), con la proporción bloqueada tal cual está y un volteo
    let mut asim = doc.clone();
    for (orden, param) in [
        ("crop.set", r#"{"rect": [0.1, 0.2, 0.6, 0.9]}"#),
        ("crop.aspect", r#"{"aspect": "current"}"#),
        ("photo.flipHorizontal", "{}"),
    ] {
        let (o, p) = (c(orden), c(param));
        assert_eq!(
            unsafe { cedar_develop_crop(asim.as_ptr(), 64, 48, o.as_ptr(), p.as_ptr(), &mut j, ptr::null_mut()) },
            CEDAR_OK,
            "{orden}"
        );
        asim = c(&take(j));
        if orden == "crop.aspect" {
            assert_eq!(
                unsafe { cedar_develop_crop_view_json(asim.as_ptr(), 64, 48, &mut j, ptr::null_mut()) },
                CEDAR_OK
            );
            let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
            let rect: Vec<f64> = v["rect"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
            assert!(rect.iter().zip([0.1, 0.2, 0.6, 0.9]).all(|(a, b)| (a - b).abs() < 1e-12), "rect {rect:?}");
            // 0,5 × 64 = 32 px de ancho y 0,7 × 48 = 33,6 de alto, en centésimas
            assert_eq!(v["proporcion"], serde_json::json!([3200, 3360]));
            assert_eq!(v["volteo"], serde_json::json!([false, false]));
        }
    }
    assert_eq!(unsafe { cedar_develop_crop_view_json(asim.as_ptr(), 64, 48, &mut j, ptr::null_mut()) }, CEDAR_OK);
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(v["volteo"], serde_json::json!([true, false]));
    // el «antes» con el encuadre del actual: el neutro con el recorte de `doc`
    assert_eq!(
        unsafe { cedar_develop_with_geometry_of(neutro.as_ptr(), doc.as_ptr(), &mut j, ptr::null_mut()) },
        CEDAR_OK
    );
    let antes: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    let ahora: serde_json::Value = serde_json::from_str(doc.to_str().unwrap()).unwrap();
    assert_eq!(antes["develop"]["crop"], ahora["develop"]["crop"]);
    assert_eq!(
        unsafe { cedar_develop_crop_point_json(doc.as_ptr(), 64, 48, 0.5, 0.25, 0.0, &mut j, ptr::null_mut()) },
        CEDAR_OK
    );
    assert_eq!(take(j), "[0.5,0.25]");

    let d = dir();
    let ruta = d.join("vista.tif");
    tiff(&ruta);
    let s = open(&ruta);
    let cancel = cedar_cancel_new();
    let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
    assert_eq!(
        unsafe { cedar_session_render_uncropped(s, doc.as_ptr(), 0, cancel, b.as_mut_ptr(), ptr::null_mut()) },
        CEDAR_OK
    );
    let b = unsafe { b.assume_init() };
    assert_eq!((b.width, b.height, b.bits_per_component), (64, 48, 8), "la vista, la foto entera");
    unsafe { cedar_buffer_free(b.owner) };
    let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
    assert_eq!(
        unsafe { cedar_session_render(s, doc.as_ptr(), 0, 8, false, cancel, b.as_mut_ptr(), ptr::null_mut()) },
        CEDAR_OK
    );
    let b = unsafe { b.assume_init() };
    assert_eq!((b.width, b.height), (32, 24), "el revelado, el recorte");
    unsafe { cedar_buffer_free(b.owner) };
    let v1 = c(r#"{"schema":1,"ops":[]}"#);
    let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
    let (code, msg) =
        error_de(unsafe { cedar_session_render_uncropped(s, v1.as_ptr(), 0, cancel, b.as_mut_ptr(), &mut e) }, e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{msg}");
    unsafe {
        cedar_cancel_free(cancel);
        cedar_session_free(s);
    }
}

/// T069, M3: dibujar un degradado de un arrastre, cogerlo de un clic, moverlo y verlo en rojo, por la frontera.
#[test]
fn las_manos_de_las_mascaras_por_la_frontera() {
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let arrastra = |doc: &CString, activa: i64, g: &str| {
        let (g, mut j, mut a, mut e) = (c(g), ptr::null_mut(), -7, ptr::null_mut());
        let r = unsafe { cedar_develop_mask_drag(doc.as_ptr(), 64, 48, activa, g.as_ptr(), &mut j, &mut a, &mut e) };
        if r == CEDAR_OK { Ok((c(&take(j)), a)) } else { Err((error_de(r, e).0, j.is_null(), a)) }
    };
    let toca = |doc: &CString, activa: i64, x: f64, y: f64| -> serde_json::Value {
        let mut j = ptr::null_mut();
        let r = unsafe {
            cedar_develop_mask_hit_json(doc.as_ptr(), 64, 48, activa, x, y, 640.0, 480.0, 10.0, &mut j, ptr::null_mut())
        };
        assert_eq!(r, CEDAR_OK);
        serde_json::from_str(&take(j)).unwrap()
    };
    let asas = |doc: &CString| -> Vec<serde_json::Value> {
        let mut j = ptr::null_mut();
        assert_eq!(unsafe { cedar_develop_masks_view_json(doc.as_ptr(), 64, 48, &mut j, ptr::null_mut()) }, CEDAR_OK);
        let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
        v[0]["partes"][0]["asas"].as_array().unwrap().iter().map(|a| a["en"].clone()).collect()
    };
    let nueva = r#"{"desde": [0.25, 0.5], "hasta": [0.75, 0.5], "dibujar": {"kind": "linear", "name": "Cielo"}}"#;
    let (una, id) = arrastra(&neutro, -1, nueva).unwrap();
    assert_eq!(
        asas(&una),
        [serde_json::json!([0.5, 0.5]), serde_json::json!([0.25, 0.5]), serde_json::json!([0.75, 0.5])]
    );
    let final_ = toca(&una, id, 0.76, 0.5);
    assert_eq!(final_, serde_json::json!({"mascara": id, "parte": 0, "asa": 2}));
    assert!(toca(&una, -1, 0.76, 0.5).is_null(), "sin elegir, sólo su centro");
    let (dos, sigue) =
        arrastra(&una, id, &format!(r#"{{"desde": [0.75, 0.5], "hasta": [0.75, 0.25], "agarre": {final_}}}"#)).unwrap();
    assert_eq!((asas(&dos)[2].clone(), sigue), (serde_json::json!([0.75, 0.25]), id));
    // con `op`, otra parte de la elegida: no una máscara más
    let parte = r#"{"desde": [0.5, 0.5], "hasta": [0.6, 0.6], "dibujar": {"kind": "radial", "op": "subtract"}}"#;
    let (tres, _) = arrastra(&dos, id, parte).unwrap();
    let v: serde_json::Value = serde_json::from_str(tres.to_str().unwrap()).unwrap();
    let m = v["develop"]["masks"].as_array().unwrap();
    assert_eq!(
        (m.len(), m[0]["components"].as_array().unwrap().len(), &m[0]["name"]),
        (1, 2, &serde_json::json!("Cielo"))
    );
    for roto in [
        r#"{"desde": [0, 0], "hasta": [1, 1]}"#.to_string(),
        format!(r#"{{"desde": [0, 0], "hasta": [1, 1], "agarre": {final_}, "dibujar": {{"kind": "linear"}}}}"#),
        r#"{"desde": [0, 0], "hasta": [1, 1], "dibujar": {"kind": "sky"}}"#.into(),
        r#"{"desde": [0], "hasta": [1, 1], "dibujar": {"kind": "linear"}}"#.into(),
        r#"{"desde": [0, 0], "hasta": [1, 1], "agarre": {"mascara": 40, "parte": 0, "asa": 1}}"#.into(),
    ] {
        assert_eq!(arrastra(&una, id, &roto).unwrap_err(), (CEDAR_ERR_INVALID_EDIT, true, -7), "{roto}");
    }

    // el pincel: una máscara nueva con su nombre, otro trazo en ella y un error que no deja nada
    let pinta = |doc: &CString, activa: i64, trazo: &str| {
        let (mut j, mut e, mut a) = (ptr::null_mut(), ptr::null_mut(), -7i64);
        let g = c(trazo);
        let r = unsafe { cedar_develop_mask_paint(doc.as_ptr(), 64, 48, activa, g.as_ptr(), &mut j, &mut a, &mut e) };
        if r == CEDAR_OK { Ok((c(&take(j)), a)) } else { Err((error_de(r, e).0, j.is_null(), a)) }
    };
    let trazos = |doc: &CString| -> serde_json::Value {
        let v: serde_json::Value = serde_json::from_str(doc.to_str().unwrap()).unwrap();
        v["develop"]["masks"][0].clone()
    };
    let (p1, id1) =
        pinta(&neutro, -1, r#"{"points": [[0.25, 0.5], [0.75, 0.5]], "size": 4, "name": "Pincel"}"#).unwrap();
    let (p2, id2) = pinta(&p1, id1, r#"{"points": [[0.5, 0.25]], "size": 0.1, "erase": true}"#).unwrap();
    let m = trazos(&p2);
    let s = m["components"][0]["shape"]["strokes"].as_array().unwrap();
    assert_eq!((id1, id2, &m["name"], s.len()), (1, 1, &serde_json::json!("Pincel"), 2));
    assert_eq!(
        (&s[0]["points"], &s[1]["erase"]),
        (&serde_json::json!([{"x": 0.25, "y": 0.5}, {"x": 0.75, "y": 0.5}]), &serde_json::json!(true))
    );
    for roto in
        ["[]", "{}", r#"{"points": []}"#, r#"{"points": [[0.5]]}"#, "no", r#"{"points": [[0, 0]], "op": "xor"}"#]
    {
        assert_eq!(pinta(&una, id, roto).unwrap_err(), (CEDAR_ERR_INVALID_EDIT, true, -7), "{roto}");
    }
    let mut radio = 0.0;
    assert_eq!(unsafe { cedar_develop_brush_radius(neutro.as_ptr(), 64, 48, &mut radio, ptr::null_mut()) }, CEDAR_OK);
    assert_eq!(radio, 1.0, "la foto entera a lo ancho: el lado largo es la vista");

    let ruta = dir().join("manos.tif");
    tiff(&ruta);
    let s = open(&ruta);
    // los rangos: el cuentagotas pone una máscara con su nombre, otra parte en ella, y sus deslizadores la cambian
    let pincha = |doc: &CString, activa: i64, x: f64, p: &str| {
        let (mut j, mut e, mut a) = (ptr::null_mut(), ptr::null_mut(), -7i64);
        let g = c(p);
        let r =
            unsafe { cedar_session_pick_range(s, doc.as_ptr(), activa, x, 0.5, g.as_ptr(), &mut j, &mut a, &mut e) };
        if r == CEDAR_OK { Ok((c(&take(j)), a)) } else { Err((error_de(r, e).0, j.is_null(), a)) }
    };
    let desliza = |doc: &CString, id: i64, k: u32, campo: &str, v: f64| {
        let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
        let g = c(campo);
        let r = unsafe { cedar_develop_mask_range(doc.as_ptr(), id, k, g.as_ptr(), v, &mut j, &mut e) };
        if r == CEDAR_OK { Ok(c(&take(j))) } else { Err((error_de(r, e).0, j.is_null())) }
    };
    let (r1, id1) = pincha(&neutro, -1, 0.5, r#"{"clase": "colorRange", "name": "Color 1"}"#).unwrap();
    let (r2, id2) = pincha(&r1, id1, 0.5, r#"{"clase": "luminanceRange", "op": "intersect"}"#).unwrap();
    let r3 = desliza(&desliza(&r2, 1, 0, "amplitud", 70.0).unwrap(), 1, 1, "hasta", 90.0).unwrap();
    let m = trazos(&r3);
    let forma = |k: usize| m["components"][k]["shape"].clone();
    assert_eq!((id1, id2, &m["name"]), (1, 1, &serde_json::json!("Color 1")));
    assert_eq!((&forma(0)["refine"], forma(0)["samples"].as_array().unwrap().len()), (&serde_json::json!(70.0), 1));
    assert_eq!(
        (&forma(1)["hi"], &m["components"][1]["op"]),
        (&serde_json::json!(0.9), &serde_json::json!("intersect"))
    );
    for (x, p) in [(0.5, "no"), (0.5, "{}"), (1.5, r#"{"clase": "colorRange"}"#), (0.5, r#"{"parte": 7}"#)] {
        assert_eq!(pincha(&r1, id1, x, p).unwrap_err(), (CEDAR_ERR_INVALID_EDIT, true, -7), "{p}");
    }
    for (id, k, campo) in [(-1, 0, "amplitud"), (1, 5, "amplitud"), (1, 0, "desde")] {
        assert_eq!(desliza(&r1, id, k, campo, 1.0).unwrap_err(), (CEDAR_ERR_INVALID_EDIT, true), "{id}, {k}, {campo}");
    }

    // T071: cada color, el suyo; en el blanco nada baja de lo que hay en el rojo.
    let pintada = |color: u32| unsafe {
        let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
        let r = cedar_session_render_mask(
            s,
            una.as_ptr(),
            id as u32,
            color,
            0,
            ptr::null(),
            b.as_mut_ptr(),
            ptr::null_mut(),
        );
        assert_eq!(r, CEDAR_OK);
        let b = b.assume_init();
        assert_eq!((b.width, b.height, b.bits_per_component), (64, 48, 8));
        let px = std::slice::from_raw_parts(b.data, b.len).to_vec();
        cedar_buffer_free(b.owner);
        px
    };
    let (roja, blanca) = (pintada(0), pintada(4));
    assert!(roja != blanca && roja.iter().zip(&blanca).all(|(r, b)| b >= r), "el blanco no es blanco");
    let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
    // T088: la de un control y la de las motas; un control sin vista, o una sensibilidad que no existe, se niegan.
    let vista = |id: Option<&str>, n: u32| unsafe {
        let (mut b, mut e) = (std::mem::MaybeUninit::<CedarImageBuffer>::zeroed(), ptr::null_mut());
        let id = id.map(|i| std::ffi::CString::new(i).unwrap());
        let r = match &id {
            Some(i) => {
                cedar_session_render_control(s, una.as_ptr(), i.as_ptr(), 0, ptr::null(), b.as_mut_ptr(), &mut e)
            }
            None => cedar_session_render_spots(s, una.as_ptr(), n, 0, ptr::null(), b.as_mut_ptr(), &mut e),
        };
        if r == 0 {
            cedar_buffer_free(b.assume_init().owner);
        } else {
            cedar_string_free(e);
        }
        r
    };
    assert_eq!((vista(Some("light.exposure"), 0), vista(None, 50)), (0, 0));
    assert_eq!((vista(Some("light.contrast"), 0), vista(None, 101)), (CEDAR_ERR_INVALID_EDIT, CEDAR_ERR_INVALID_EDIT));
    for (mascara, color) in [(40, 0), (id as u32, 5)] {
        let r = unsafe {
            cedar_session_render_mask(s, una.as_ptr(), mascara, color, 0, ptr::null(), b.as_mut_ptr(), &mut e)
        };
        assert_eq!(error_de(r, e).0, CEDAR_ERR_INVALID_EDIT, "{mascara}, {color}");
    }
    unsafe { cedar_session_free(s) };
}

/// T097: «Recortar al fotograma» por la frontera, sobre la carta de Lightcraft, que no es un escaneo con margen: contesta por qué no, con
/// el mismo documento, y de una foto digital es un error. Que lo halle se prueba en `cedar-develop/tests/fotograma.rs`.
#[test]
fn recortar_al_fotograma_por_la_frontera() {
    let s = open(&std::path::PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/geometria/horizonte_m45.png"
    )));
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let code = unsafe { cedar_session_crop_to_frame(s, neutro.as_ptr(), &mut j, &mut e) };
    assert_eq!(error_de(code, e).0, CEDAR_ERR_INVALID_EDIT);
    let material = c("negative_colour");
    assert_eq!(
        unsafe { cedar_develop_with_material(neutro.as_ptr(), material.as_ptr(), &mut j, ptr::null_mut()) },
        CEDAR_OK
    );
    let negativo = c(&take(j));
    let mut e = ptr::null_mut();
    let code = unsafe { cedar_session_crop_to_frame(s, negativo.as_ptr(), &mut j, &mut e) };
    assert_eq!(code, CEDAR_OK, "{}", if e.is_null() { String::new() } else { take(e) });
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert!(["sin_base", "sin_borde", "no_cuadra"].contains(&v["reason"].as_str().expect("un motivo")), "{v}");
    assert_eq!(v["doc"], serde_json::from_str::<serde_json::Value>(negativo.to_str().unwrap()).unwrap());
    unsafe { cedar_session_free(s) };
}

/// G4 (I13.5, DT048): el «Auto» del ángulo y la perspectiva por la frontera, sobre una foto con el horizonte a 4,5° que
/// baja hacia la derecha (`fixtures/geometria`): el ángulo, el documento con él en el recorte, la corrección guardada, la
/// nota en español de un modo que corrige menos, y los errores.
#[test]
fn el_auto_y_la_perspectiva_por_la_frontera() {
    let fx = |f: &str| std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures")).join(f);
    let s = open(&fx("geometria/horizonte_m45.png"));
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let code = unsafe { cedar_session_auto_straighten(s, neutro.as_ptr(), &mut j, &mut e) };
    assert_eq!(code, CEDAR_OK, "{}", if e.is_null() { String::new() } else { take(e) });
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    let a = v["angle"].as_f64().expect("un ángulo");
    assert!((a + 4.5).abs() < 0.1, "{a}");
    assert_eq!(v["doc"]["develop"]["crop"]["geometry"]["angle"].as_f64(), Some((a * 100.0).round() / 100.0), "{v}");
    // Vertical sobre un horizonte: corrige menos de lo que dice y lo explica en español; nivela en su lugar.
    let p = c(r#"{"mode": "vertical"}"#);
    let code = unsafe { cedar_session_upright(s, neutro.as_ptr(), p.as_ptr(), &mut j, &mut e) };
    assert_eq!(code, CEDAR_OK, "{}", if e.is_null() { String::new() } else { take(e) });
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!(v["mode"], "vertical");
    assert_eq!(v["doc"]["develop"]["geometry"]["upright"], "vertical", "{v}");
    assert_eq!(v["doc"]["develop"]["geometry"]["upright_transform"], v["transform"], "{v}");
    assert_eq!(
        v["nota"],
        "Sin corrección vertical: hay pocas líneas rectas. En su lugar, se niveló la foto. Prueba con «Guiada»: dibuja dos líneas sobre lo que debería ser vertical.",
        "{v}"
    );
    assert!(v["note"].as_str().unwrap().starts_with("No vertical correction: too few straight lines."), "{v}");
    // Sin corrección, sin transformación ni nota.
    let p = c(r#"{"mode": "off"}"#);
    assert_eq!(unsafe { cedar_session_upright(s, neutro.as_ptr(), p.as_ptr(), &mut j, &mut e) }, CEDAR_OK);
    let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert!(v["transform"].is_null() && v["nota"].is_null(), "{v}");
    // Un modo desconocido o unos parámetros que no son JSON: error de edición.
    for p in [r#"{"mode": "torcido"}"#, "no es json"] {
        let p = c(p);
        let (code, msg) = error_de(unsafe { cedar_session_upright(s, neutro.as_ptr(), p.as_ptr(), &mut j, &mut e) }, e);
        assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{msg}");
    }
    unsafe { cedar_session_free(s) };
}

/// T038: el lado del borrador por la frontera es el de `lado_borrador` en Rust (la regla de Lightcraft la juzga
/// T038: el modelo de ruido precalentado por la frontera. Sin la GPU no calcula nada; con ella, la primera vez sí y la
/// segunda no (ya está); un documento de 0.1 no tiene nada que precalentar; una sesión nula es un error. Que el revelado
/// lo tome con los mismos bits lo juzga `cedar-develop/tests/ruido_precalentado.rs`.
#[test]
fn el_ruido_precalentado_por_la_frontera() {
    let d = dir();
    let ruta = d.join("ruido.tif");
    tiff(&ruta);
    let s = open(&ruta);
    let mut j = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let mut e = ptr::null_mut();
    let precalentar = |doc: &CString, e: &mut *mut c_char| {
        let mut hecho = -1;
        let r = unsafe { cedar_session_prewarm_noise(s, doc.as_ptr(), 2048, 1, &mut hecho, e) };
        (r, hecho)
    };
    assert_eq!(precalentar(&neutro, &mut e), (CEDAR_OK, 0), "sin la GPU calculó algo");
    assert_eq!(unsafe { cedar_session_set_gpu(s, 1, &mut e) }, CEDAR_OK);
    if std::env::var("CEDAR_SIN_GPU").as_deref() != Ok("1") {
        assert_eq!(precalentar(&neutro, &mut e), (CEDAR_OK, 1), "con la GPU no calculó nada");
        assert_eq!(precalentar(&neutro, &mut e), (CEDAR_OK, 0), "lo ya calculado se calculó otra vez");
    }
    assert_eq!(unsafe { cedar_edit_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let v1 = c(&take(j));
    assert_eq!(precalentar(&v1, &mut e), (CEDAR_OK, 0), "un documento de 0.1 precalentó algo");
    assert!(e.is_null());
    let mut hecho = -1;
    let r = unsafe { cedar_session_prewarm_noise(ptr::null(), neutro.as_ptr(), 2048, 1, &mut hecho, &mut e) };
    assert_eq!(error_de(r, e).0, CEDAR_ERR_INVALID_ARGUMENT);
    unsafe { cedar_session_free(s) };
}

/// `cedar-develop/tests/lado_borrador.rs`), también con números hostiles.
#[test]
fn el_lado_del_borrador_por_la_frontera() {
    use cedar_develop::arrastre::lado_borrador;
    let px = [f32::NAN, f32::INFINITY, -1.0, 0.0, 7.0, 1100.0, 1856.0, 2000.0, 2047.5, 2560.0, 4240.0, 30000.0];
    for &dibujado in &px {
        for &lienzo in &px {
            for nativo in [0u32, 7, 1500, 2559, 4240, 20000] {
                for escala in [1.0f32, 0.6, f32::NAN, 2.0] {
                    let r = cedar_draft_edge(dibujado, lienzo, nativo, escala);
                    assert_eq!(
                        r as usize,
                        lado_borrador(dibujado, lienzo, nativo as usize, escala),
                        "{dibujado} {lienzo} {nativo} {escala}"
                    );
                }
            }
        }
    }
    assert_eq!(cedar_draft_edge(2000.0, 2000.0, 4240, 1.0), 2048);
}

/// I13.6, F4: `EscalaArrastre` por la frontera da lo mismo que llamada en Rust, también al acabar el arrastre (control
/// NULL), con la clave de pantalla negativa (ninguna) y con un fotograma no finito (sin medida).
#[test]
fn la_escala_del_arrastre_por_la_frontera() {
    use cedar_develop::arrastre::EscalaArrastre;
    let d = cedar_drag_scale_new();
    let mut directa = EscalaArrastre::default();
    let ruido = c("detail.nrColor");
    let mut err: *mut c_char = ptr::null_mut();
    let escala = |control: Option<&CString>, gpu: bool, visto: i64, ahora: f64| -> f32 {
        let (mut s, mut e) = (-1.0f32, ptr::null_mut());
        let p = control.map_or(ptr::null(), |c| c.as_ptr());
        assert_eq!(unsafe { cedar_drag_scale_scale(d, 9, p, i32::from(gpu), visto, ahora, &mut s, &mut e) }, CEDAR_OK);
        assert!(e.is_null());
        s
    };
    let mut vistas = Vec::new();
    for vuelta in 0..3 {
        for clave in 1..=10u64 {
            let ahora = f64::from(vuelta) + clave as f64 * 0.01;
            let a = escala(Some(&ruido), true, clave as i64 - 1, ahora);
            let b = directa.escala(Some((9, "detail.nrColor")), true, Some(clave - 1), ahora).unwrap_or(0.0);
            assert_eq!(a, b, "vuelta {vuelta}, paso {clave}");
            vistas.push(a);
            assert_eq!(unsafe { cedar_drag_scale_observe(d, clave, 56.0, f64::NAN, &mut err) }, CEDAR_OK);
            directa.observar(clave, 56.0, None);
        }
        assert_eq!(escala(None, true, -1, f64::from(vuelta) + 0.5), 0.0, "sin control no hay arrastre");
        assert_eq!(directa.escala(None, true, None, f64::from(vuelta) + 0.5), None);
    }
    assert!(vistas.contains(&1.0) && vistas.contains(&0.6), "la secuencia no llega a bajar: {vistas:?}");
    assert!(err.is_null());
    unsafe { cedar_drag_scale_free(d) };
    unsafe { cedar_drag_scale_free(ptr::null_mut()) };
    // la GPU: preparar vuelve al momento y repetirlo no hace nada
    let t = std::time::Instant::now();
    cedar_gpu_prepare();
    cedar_gpu_prepare();
    assert!(t.elapsed() < std::time::Duration::from_millis(100), "cedar_gpu_prepare tardó {:?}", t.elapsed());
}

/// B4: los valores de muchos controles con una sola lectura del documento son, bit a bit, los de `cedar_edit_get` y
/// `cedar_inspector_shown_value` uno a uno, en los cuatro materiales y con controles movidos; lo mal pedido, error.
#[test]
fn muchos_valores_de_una_vez_son_los_de_uno_en_uno() {
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    let mut d = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut d, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(d));
    for material in ["digital", "negative_bw", "negative_colour", "positive_colour"] {
        let m = c(material);
        assert_eq!(unsafe { cedar_develop_inspector_json(m.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
        let v: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
        let ids: Vec<String> = v
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| s["controles"].as_array().unwrap())
            .map(|c| c["id"].as_str().unwrap().to_string())
            .collect();
        assert!(ids.len() > 20, "{material}: {} controles", ids.len());
        assert_eq!(
            unsafe { cedar_develop_with_material(neutro.as_ptr(), m.as_ptr(), &mut j, ptr::null_mut()) },
            CEDAR_OK
        );
        let mut doc = take(j);
        // Tres documentos: el neutro del material y dos con controles movidos a valores dentro de su rango.
        for paso in 0..3 {
            if paso > 0 {
                for (k, id) in ids.iter().enumerate().filter(|(k, _)| k % (paso + 2) == 0) {
                    let (cd, ci) = (c(&doc), c(id));
                    let mut actual = 0.0;
                    assert_eq!(
                        unsafe { cedar_edit_get(cd.as_ptr(), ci.as_ptr(), &mut actual, ptr::null_mut()) },
                        CEDAR_OK
                    );
                    let ctl = v
                        .as_array()
                        .unwrap()
                        .iter()
                        .flat_map(|s| s["controles"].as_array().unwrap())
                        .find(|c| c["id"] == id.as_str())
                        .unwrap();
                    let (lo, hi) = (ctl["min"].as_f64().unwrap(), ctl["max"].as_f64().unwrap());
                    // El enseñado, a un punto del rango; de vuelta al documento por la frontera.
                    let enseñado = lo + (hi - lo) * ((k * 37 + paso * 11) % 100) as f64 / 100.0;
                    let mut nuevo = 0.0;
                    if unsafe { cedar_inspector_document_value(ci.as_ptr(), enseñado, &mut nuevo, ptr::null_mut()) }
                        != CEDAR_OK
                    {
                        continue;
                    }
                    if unsafe { cedar_edit_set(cd.as_ptr(), ci.as_ptr(), nuevo, &mut j, ptr::null_mut()) } == CEDAR_OK {
                        doc = take(j);
                    }
                }
            }
            let cd = c(&doc);
            let lista = c(&serde_json::to_string(&ids).unwrap());
            let (mut vals, mut ens) = (vec![f64::NAN; ids.len()], vec![f64::NAN; ids.len()]);
            assert_eq!(
                unsafe {
                    cedar_edit_get_many(
                        cd.as_ptr(),
                        lista.as_ptr(),
                        vals.as_mut_ptr(),
                        ens.as_mut_ptr(),
                        ids.len(),
                        &mut e,
                    )
                },
                CEDAR_OK,
                "{material}: {}",
                take(e)
            );
            for (i, id) in ids.iter().enumerate() {
                let ci = c(id);
                let (mut uno, mut ens_uno) = (f64::NAN, f64::NAN);
                assert_eq!(unsafe { cedar_edit_get(cd.as_ptr(), ci.as_ptr(), &mut uno, ptr::null_mut()) }, CEDAR_OK);
                assert_eq!(
                    unsafe { cedar_inspector_shown_value(ci.as_ptr(), uno, &mut ens_uno, ptr::null_mut()) },
                    CEDAR_OK
                );
                assert_eq!(vals[i].to_bits(), uno.to_bits(), "{material} paso {paso}: {id} {} frente a {uno}", vals[i]);
                assert_eq!(
                    ens[i].to_bits(),
                    ens_uno.to_bits(),
                    "{material} paso {paso}: {id} enseñado {} frente a {ens_uno}",
                    ens[i]
                );
            }
        }
    }
    // Lo mal pedido: un control desconocido, una cuenta que no casa, una lista que no es una lista; vacía, bien.
    let (mut a, mut b) = ([0.0; 2], [0.0; 2]);
    for (lista, n) in [(r#"["light.exposure","no.existe"]"#, 2), (r#"["light.exposure"]"#, 2), (r#"{"a":1}"#, 1)] {
        let l = c(lista);
        let code =
            unsafe { cedar_edit_get_many(neutro.as_ptr(), l.as_ptr(), a.as_mut_ptr(), b.as_mut_ptr(), n, &mut e) };
        let (code, _) = error_de(code, e);
        assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{lista} con {n}");
    }
    let vacia = c("[]");
    assert_eq!(
        unsafe {
            cedar_edit_get_many(neutro.as_ptr(), vacia.as_ptr(), ptr::null_mut(), ptr::null_mut(), 0, ptr::null_mut())
        },
        CEDAR_OK
    );
    let l = c(r#"["light.exposure"]"#);
    let (code, _) = error_de(
        unsafe { cedar_edit_get_many(neutro.as_ptr(), l.as_ptr(), ptr::null_mut(), b.as_mut_ptr(), 1, &mut e) },
        e,
    );
    assert_ne!(code, CEDAR_OK, "un puntero nulo con valores que escribir");
}

/// La perspectiva guiada por la frontera (T034): dos líneas dibujadas dejan la foto en ese modo, la vista las devuelve derechas, un
/// clic coge un extremo o la línea, y mover y quitar dejan las que tocan. Un gesto desconocido, `CEDAR_ERR_INVALID_EDIT`.
#[test]
fn la_perspectiva_guiada_por_la_frontera() {
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let mut doc = take(j);
    let gesto = |doc: &str, g: &str, j: &mut *mut c_char, e: *mut *mut c_char| {
        let (doc, g) = (c(doc), c(g));
        unsafe { cedar_develop_guide(doc.as_ptr(), 3000, 2000, g.as_ptr(), j, e) }
    };
    let vista = |doc: &str| -> Vec<[[f64; 2]; 2]> {
        let (doc, mut j) = (c(doc), ptr::null_mut());
        assert_eq!(
            unsafe { cedar_develop_guides_view_json(doc.as_ptr(), 3000, 2000, &mut j, ptr::null_mut()) },
            CEDAR_OK
        );
        serde_json::from_str(&take(j)).unwrap()
    };
    assert!(vista(&doc).is_empty());
    for g in [r#"{"dibujar": [[0.25, 0.1], [0.3, 0.9]]}"#, r#"{"dibujar": [[0.75, 0.1], [0.7, 0.9]]}"#] {
        assert_eq!(gesto(&doc, g, &mut j, ptr::null_mut()), CEDAR_OK);
        doc = take(j);
    }
    let v = vista(&doc);
    assert_eq!(v.len(), 2);
    for l in &v {
        assert!((l[0][0] - l[1][0]).abs() < 1e-9, "no quedó vertical: {l:?}");
    }
    let toca = |x: f64, y: f64| {
        let (doc, mut j) = (c(&doc), ptr::null_mut());
        let r = unsafe {
            cedar_develop_guide_hit_json(doc.as_ptr(), 3000, 2000, x, y, 900.0, 600.0, 8.0, &mut j, ptr::null_mut())
        };
        assert_eq!(r, CEDAR_OK);
        take(j)
    };
    assert_eq!(toca(v[1][1][0], v[1][1][1]), r#"{"linea":1,"extremo":1}"#);
    assert_eq!(toca(v[0][0][0], 0.5), r#"{"linea":0,"extremo":null}"#);
    assert_eq!(toca(0.5, 0.5), "null");
    assert_eq!(
        gesto(&doc, r#"{"mover": {"linea": 0, "extremo": 0}, "a": [0.2, 0.2]}"#, &mut j, ptr::null_mut()),
        CEDAR_OK
    );
    assert_eq!(vista(&take(j)).len(), 2);
    assert_eq!(gesto(&doc, r#"{"quitar": 0}"#, &mut j, ptr::null_mut()), CEDAR_OK);
    assert_eq!(vista(&take(j)).len(), 1);
    let (code, msg) = error_de(gesto(&doc, r#"{"borrar": 0}"#, &mut j, &mut e), e);
    assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{msg}");
}

/// T079: «Auto», el balance automático y su cuentagotas, el de la cámara y sólo una parte, por la frontera.
#[test]
fn la_foto_se_pone_sola() {
    let ruta = dir().join("dominante.tif");
    // una rampa de grises con una dominante naranja y, en medio, un cuadro quemado
    let data: Vec<u16> = (0..96 * 64)
        .flat_map(|i| {
            let (x, y) = (i % 96, i / 96);
            if (40..56).contains(&x) && (24..40).contains(&y) {
                return [65_535; 4];
            }
            let g = 0.08 + 0.35 * x as f64 / 95.0;
            [(g * 1.12 * 65_535.0) as u16, (g * 65_535.0) as u16, (g * 0.80 * 65_535.0) as u16, 65_535]
        })
        .collect();
    let buf = RenderBuffer { width: 96, height: 64, channels: 4, data: RenderData::U16(data) };
    std::fs::write(&ruta, encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap();
    let s = open(&ruta);
    let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let auto = |doc: &CString, que: &str| {
        let (que, mut j, mut e) = (c(que), ptr::null_mut(), ptr::null_mut());
        let code = unsafe { cedar_session_auto(s, doc.as_ptr(), que.as_ptr(), &mut j, &mut e) };
        if code == CEDAR_OK { Ok(c(&take(j))) } else { Err(error_de(code, e)) }
    };
    let v = |d: &CString| serde_json::from_str::<serde_json::Value>(d.to_str().unwrap()).unwrap();
    let (de_fabrica, luz) = (v(&neutro), v(&auto(&neutro, "light").unwrap()));
    assert!(
        luz["develop"]["light"] != de_fabrica["develop"]["light"]
            && luz["develop"]["wb"] == de_fabrica["develop"]["wb"]
    );
    let balance = auto(&neutro, "balance").unwrap();
    assert!(v(&balance)["develop"]["wb"] != de_fabrica["develop"]["wb"]);
    assert_eq!(v(&auto(&neutro, "bw_mix").unwrap())["develop"]["treatment"], "bw");
    let (code, msg) = auto(&neutro, "magia").unwrap_err();
    assert!(code == CEDAR_ERR_INVALID_EDIT && msg.contains("magia"), "{code} {msg}");

    // el cuentagotas: lo pinchado, gris; en lo quemado, por qué no
    let mut resto = 9.0;
    assert_eq!(
        unsafe { cedar_session_pick_balance(s, neutro.as_ptr(), 0.2, 0.5, 0.0, &mut j, &mut resto, &mut e) },
        CEDAR_OK
    );
    let gris = c(&take(j));
    assert_eq!(resto, -1.0, "cabía entera");
    assert!(v(&gris)["develop"]["wb"]["temp"].as_f64().unwrap() < 6000.0, "{}", v(&gris)["develop"]["wb"]);
    let code = unsafe { cedar_session_pick_balance(s, neutro.as_ptr(), 0.5, 0.5, 0.0, &mut j, &mut resto, &mut e) };
    let (code, msg) = error_de(code, e);
    assert!(code == CEDAR_ERR_INVALID_EDIT && msg.contains("quemada"), "{code} {msg}");
    // lo que mide (T095): el lado que dice, y un tamaño que no hay, por qué no
    let mut lado = 0;
    assert_eq!(unsafe { cedar_session_balance_side(s, 0.0, &mut lado, &mut e) }, CEDAR_OK);
    assert_eq!(lado, 17);
    assert_eq!(unsafe { cedar_session_balance_side(s, 0.04, &mut lado, &mut e) }, CEDAR_OK);
    assert!(lado != 17 && lado % 2 == 1, "{lado}");
    let code = unsafe { cedar_session_pick_balance(s, neutro.as_ptr(), 0.2, 0.5, 0.5, &mut j, &mut resto, &mut e) };
    let (code, msg) = error_de(code, e);
    assert!(code == CEDAR_ERR_INVALID_EDIT && msg.contains("0,04"), "{code} {msg}");

    // la mitad queda entre los dos; nada, el de antes; y el de la cámara vuelve
    let parte = |q: f64| {
        let mut j = ptr::null_mut();
        let code = unsafe { cedar_develop_balance_partial(neutro.as_ptr(), gris.as_ptr(), q, &mut j, ptr::null_mut()) };
        assert_eq!(code, CEDAR_OK);
        v(&c(&take(j)))["develop"]["wb"].clone()
    };
    let t = |w: &serde_json::Value| w["temp"].as_f64().unwrap();
    assert!(t(&parte(1.0)) < t(&parte(0.5)) && t(&parte(0.5)) < 6500.0, "{} {}", parte(1.0), parte(0.5));
    assert_eq!(parte(0.0), de_fabrica["develop"]["wb"]);
    assert_eq!(unsafe { cedar_develop_balance_as_shot(gris.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    assert_eq!(v(&c(&take(j))), de_fabrica);
    unsafe { cedar_session_free(s) };
}

/// T080: la curva de puntos por la frontera: ponerla, dibujarla, su histograma y por dónde entra un punto de la foto.
#[test]
fn la_curva_de_puntos() {
    let ruta = dir().join("rampa_curva.tif");
    let data: Vec<u16> = (0..256 * 32).map(|i| (i % 256 * 257) as u16).flat_map(|v| [v, v, v, 65_535]).collect();
    let buf = RenderBuffer { width: 256, height: 32, channels: 4, data: RenderData::U16(data) };
    std::fs::write(&ruta, encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap();
    let s = open(&ruta);
    let mut j = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let orden = |doc: &CString, orden: &str, p: &str| {
        let (orden, p, mut j, mut e) = (c(orden), c(p), ptr::null_mut(), ptr::null_mut());
        let code = unsafe { cedar_develop_curve(doc.as_ptr(), orden.as_ptr(), p.as_ptr(), &mut j, &mut e) };
        if code == CEDAR_OK { Ok(c(&take(j))) } else { Err(error_de(code, e)) }
    };
    let vista = |doc: &CString| {
        let mut j = ptr::null_mut();
        assert_eq!(unsafe { cedar_develop_curve_json(doc.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
        serde_json::from_str::<serde_json::Value>(&take(j)).unwrap()
    };
    let de_fabrica = vista(&neutro);
    assert_eq!(de_fabrica["canales"].as_array().unwrap().len(), 4);
    assert_eq!(de_fabrica["canales"][0]["linea"], serde_json::json!([[0.0, 0.0], [1.0, 1.0]]));
    assert_eq!((&de_fabrica["zonas"], &de_fabrica["hecha"]), (&serde_json::Value::Null, &serde_json::json!("Linear")));

    let puesta =
        orden(&neutro, "develop.curve", r#"{"channel": "red", "points": [[0, 0], [0.5, 0.7], [1, 1]]}"#).unwrap();
    let v = vista(&puesta);
    assert_eq!(v["canales"][1]["puntos"], serde_json::json!([[0.0, 0.0], [0.5, 0.7], [1.0, 1.0]]));
    assert!(v["canales"][1]["linea"].as_array().unwrap().len() > 8 && v["hecha"].is_null());
    assert_eq!(orden(&puesta, "curve.reset", r#"{"channel": "red"}"#).unwrap(), neutro);
    let fuerte = orden(&neutro, "curve.applyPreset", r#"{"name": "Strong Contrast"}"#).unwrap();
    assert_eq!(vista(&fuerte)["hecha"], "Strong Contrast");
    for (o, p) in [("develop.curve", "{}"), ("develop.curve", "no es json"), ("curve.fold", "{}")] {
        let (code, msg) = orden(&neutro, o, p).unwrap_err();
        assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{o} {p}: {msg}");
    }

    let (general, mal) = (c("master"), c("alfa"));
    let mut h = [7u32; 257];
    let mut e = ptr::null_mut();
    let histo = |canal: &CString, h: *mut u32, e: &mut *mut c_char| unsafe {
        cedar_session_curve_histogram(s, puesta.as_ptr(), canal.as_ptr(), h, e)
    };
    assert_eq!(histo(&general, h.as_mut_ptr(), &mut e), CEDAR_OK);
    assert_eq!((h[..256].iter().sum::<u32>(), h[256]), (256 * 32, 7), "256 números y ni uno más");
    let (code, msg) = error_de(histo(&mal, h.as_mut_ptr(), &mut e), e);
    assert!(code == CEDAR_ERR_INVALID_EDIT && msg.contains("alfa"), "{code} {msg}");
    assert_eq!(histo(&general, ptr::null_mut(), &mut e), CEDAR_ERR_INVALID_ARGUMENT);

    let mut v = 0.0;
    let mut entra = |x: f64| {
        let code =
            unsafe { cedar_session_curve_input(s, neutro.as_ptr(), general.as_ptr(), x, 0.5, &mut v, ptr::null_mut()) };
        (code, v)
    };
    let (code, v) = entra(0.5);
    assert!(code == CEDAR_OK && (v - 0.5).abs() < 0.01, "{v}");
    assert_eq!(entra(1.5).0, CEDAR_ERR_INVALID_EDIT);
    unsafe { cedar_session_free(s) };
}

/// T081: el color por punto y el arrastre sobre la foto, por la frontera.
#[test]
fn el_color_por_punto() {
    let ruta = dir().join("carta_color.tif");
    // cuatro franjas: rojo, verde, azul y gris
    let franjas = [[52_000u16, 12_000, 9_000], [11_000, 42_000, 13_000], [10_000, 16_000, 50_000], [30_000; 3]];
    let data: Vec<u16> = (0..256 * 32)
        .flat_map(|i| {
            let [r, g, b] = franjas[i % 256 / 64];
            [r, g, b, 65_535]
        })
        .collect();
    let buf = RenderBuffer { width: 256, height: 32, channels: 4, data: RenderData::U16(data) };
    std::fs::write(&ruta, encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap();
    let s = open(&ruta);
    let mut j = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let json = |t: &str| serde_json::from_str::<serde_json::Value>(t).unwrap();
    let orden = |doc: &CString, orden: &str, p: &str| {
        let (orden, p, mut j, mut e) = (c(orden), c(p), ptr::null_mut(), ptr::null_mut());
        let code = unsafe { cedar_develop_color(doc.as_ptr(), orden.as_ptr(), p.as_ptr(), &mut j, &mut e) };
        if code == CEDAR_OK { Ok(c(&take(j))) } else { Err(error_de(code, e)) }
    };
    let en = |doc: &CString, que: &str, x: f64| {
        let (que, mut j, mut e) = (c(que), ptr::null_mut(), ptr::null_mut());
        let code = unsafe { cedar_session_color_at(s, doc.as_ptr(), que.as_ptr(), x, 0.5, &mut j, &mut e) };
        if code == CEDAR_OK { Ok(json(&take(j))) } else { Err(error_de(code, e)) }
    };
    let vista = |doc: &CString| {
        let mut j = ptr::null_mut();
        assert_eq!(unsafe { cedar_develop_point_colors_json(doc.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
        json(&take(j))
    };
    assert_eq!(vista(&neutro), serde_json::json!({"puntos": [], "maximo": 8, "motivo": null}));

    let rojo = en(&neutro, "point", 0.125).unwrap();
    assert!(rojo["chroma"].as_f64().unwrap() > 0.1 && rojo["bandas"] == serde_json::json!([]), "{rojo}");
    let puesto = orden(&neutro, "pointColor.pick", &rojo.to_string()).unwrap();
    let v = vista(&puesto);
    assert_eq!((v["puntos"].as_array().unwrap().len(), &v["puntos"][0]["neutro"]), (1, &serde_json::json!(true)));
    assert_eq!(v["puntos"][0]["controles"][0]["id"], "pointColor.0.hueShift");
    assert_eq!(orden(&puesto, "pointColor.delete", r#"{"index": 0}"#).unwrap(), neutro);

    let verde = en(&neutro, "sat", 0.375).unwrap();
    assert_eq!(verde["bandas"][0]["id"].as_str().map(|b| b.ends_with(".sat")), Some(true), "{verde}");
    let mut p = verde.clone();
    (p["target"], p["delta"]) = ("sat".into(), 10.0.into());
    let arrastrado = orden(&neutro, "develop.targeted", &p.to_string()).unwrap();
    assert_ne!(arrastrado, neutro);

    for (que, x, motivo) in [("sat", 0.875, "gris"), ("brillo", 0.125, "brillo"), ("point", 1.5, "fuera")] {
        let (code, msg) = en(&neutro, que, x).unwrap_err();
        assert!(code == CEDAR_ERR_INVALID_EDIT && msg.contains(motivo), "{que} en {x}: {code} {msg}");
    }
    for (o, p) in [("pointColor.pick", "{}"), ("pointColor.pick", "no es json"), ("pointColor.fold", "{}")] {
        let (code, msg) = orden(&neutro, o, p).unwrap_err();
        assert_eq!(code, CEDAR_ERR_INVALID_EDIT, "{o} {p}: {msg}");
    }

    // lo que alcanza el rojo: él como está, y lo demás en gris
    let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
    let r = unsafe {
        cedar_session_render_point_range(s, puesto.as_ptr(), 0, 0, ptr::null(), b.as_mut_ptr(), ptr::null_mut())
    };
    assert_eq!(r, CEDAR_OK);
    let b = unsafe { b.assume_init() };
    assert_eq!((b.width, b.height), (256, 32));
    let px = |b: &CedarImageBuffer, x: usize| {
        let v = unsafe { std::slice::from_raw_parts(b.data, b.len) };
        let i = 16 * b.bytes_per_row + x * 4;
        [v[i], v[i + 1], v[i + 2]]
    };
    let (r, g) = (px(&b, 32), px(&b, 96));
    assert!(r[0] > r[1].saturating_add(60) && g.iter().max().unwrap() - g.iter().min().unwrap() <= 2, "{r:?} {g:?}");
    unsafe { cedar_buffer_free(b.owner) };
    let mut e = ptr::null_mut();
    let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
    let code =
        unsafe { cedar_session_render_point_range(s, puesto.as_ptr(), 1, 0, ptr::null(), b.as_mut_ptr(), &mut e) };
    assert_eq!(error_de(code, e).0, CEDAR_ERR_INVALID_EDIT);
    unsafe { cedar_session_free(s) };
}

/// T083: una sección apagada, encendida y por defecto, por la frontera.
#[test]
fn una_seccion_apagada() {
    let mut j = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let (clave, mut j) = (c("light.exposure"), ptr::null_mut());
    assert_eq!(unsafe { cedar_edit_set(neutro.as_ptr(), clave.as_ptr(), 1.0, &mut j, ptr::null_mut()) }, CEDAR_OK);
    let claro = c(&take(j));
    let orden = |doc: &CString, orden: &str, id: &str| {
        let (orden, id, mut j, mut e) = (c(orden), c(id), ptr::null_mut(), ptr::null_mut());
        let code =
            unsafe { cedar_develop_section(doc.as_ptr(), 300, 200, orden.as_ptr(), id.as_ptr(), &mut j, &mut e) };
        if code == CEDAR_OK { Ok(c(&take(j))) } else { Err(error_de(code, e)) }
    };
    let estado = |doc: &CString| {
        let mut j = ptr::null_mut();
        assert_eq!(unsafe { cedar_develop_sections_json(doc.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
        serde_json::from_str::<serde_json::Value>(&take(j)).unwrap()
    };
    assert_eq!(estado(&claro)["luz"], serde_json::json!({"tocada": true, "apagada": false}));
    assert_eq!(estado(&claro)["grano"], serde_json::json!({"tocada": false, "apagada": false}));
    let off = orden(&claro, "section.off", "luz").unwrap();
    assert_eq!(estado(&off)["luz"], serde_json::json!({"tocada": true, "apagada": true}));
    assert_eq!(orden(&off, "section.on", "luz").unwrap(), claro);
    assert_eq!(orden(&off, "section.reset", "luz").unwrap(), neutro);
    for (o, id, dice) in [("section.off", "perfil", "perfil"), ("section.fold", "luz", "section.fold")] {
        let (code, msg) = orden(&claro, o, id).unwrap_err();
        assert!(code == CEDAR_ERR_INVALID_EDIT && msg.contains(dice), "{o} {id}: {msg}");
    }
    // con la geometría apagada, lo elegido en ella se sigue viendo, y la foto no se deforma
    let (o, p, mut j) =
        (c("develop.merge"), c(r#"{"settings": {"geometry": {"constrain_crop": true}}}"#), ptr::null_mut());
    let code =
        unsafe { cedar_develop_crop(neutro.as_ptr(), 300, 200, o.as_ptr(), p.as_ptr(), &mut j, ptr::null_mut()) };
    assert_eq!(code, CEDAR_OK);
    let off = orden(&c(&take(j)), "section.off", "geometria").unwrap();
    let mut j = ptr::null_mut();
    let code = unsafe { cedar_develop_crop_view_json(off.as_ptr(), 300, 200, &mut j, ptr::null_mut()) };
    assert_eq!(code, CEDAR_OK);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&take(j)).unwrap()["restringir"], true);
}

/// T085: sumar a una de varias fotos, igualar su exposición y leer los datos de la toma.
#[test]
fn cada_una_desde_lo_suyo() {
    let mut j = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let neutro = c(&take(j));
    let suma = |doc: &CString, id: &str, cuanto: f64| {
        let (id, mut j, mut tope, mut e) = (c(id), ptr::null_mut(), false, ptr::null_mut());
        let code = unsafe { cedar_develop_add(doc.as_ptr(), id.as_ptr(), cuanto, &mut j, &mut tope, &mut e) };
        if code == CEDAR_OK { Ok((c(&take(j)), tope)) } else { Err(error_de(code, e)) }
    };
    let valor = |doc: &CString, id: &str| {
        let (id, mut v) = (c(id), 0.0);
        assert_eq!(unsafe { cedar_edit_get(doc.as_ptr(), id.as_ptr(), &mut v, ptr::null_mut()) }, CEDAR_OK);
        v
    };
    let (claro, tope) = suma(&neutro, "light.exposure", 1.5).unwrap();
    assert_eq!((valor(&claro, "light.exposure"), tope), (1.5, false));
    let (blanco, tope) = suma(&claro, "light.exposure", 4.0).unwrap();
    assert_eq!((valor(&blanco, "light.exposure"), tope), (5.0, true));
    let (code, msg) = suma(&neutro, "crop.angle", 1.0).unwrap_err();
    assert!(code == CEDAR_ERR_INVALID_EDIT && msg.contains("crop.angle"), "{msg}");

    let mut j = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_addable_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let lista: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    for x in lista.as_array().unwrap() {
        let (doc, tope) = suma(&claro, x["id"].as_str().unwrap(), x["paso"].as_f64().unwrap()).unwrap();
        assert!(doc != claro && !tope, "{x}");
    }

    let toma = |f: &str| {
        let ruta = c(&format!("{}/../../fixtures/{f}", env!("CARGO_MANIFEST_DIR")));
        let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
        let code = unsafe { cedar_shot_json(ruta.as_ptr(), &mut j, &mut e) };
        if code == CEDAR_OK { Ok(serde_json::from_str(&take(j)).unwrap()) } else { Err(error_de(code, e)) }
    };
    let t: serde_json::Value = toma("meta_camara.jpg").unwrap();
    let luz = t["luz"].as_f64().unwrap();
    assert!((luz - (0.004f64 * 400.0 / 64.0).log2()).abs() < 1e-9 && t["iso"] == 400 && t["f"] == 8.0, "{t}");
    let nada = serde_json::json!({"exposicion": null, "f": null, "iso": null, "luz": null});
    assert_eq!(toma("gris_16.png").unwrap(), nada);
    assert!(toma("no_existe.jpg").is_err());

    let iguala = |doc: &CString, luz: f64, su_luz: f64| {
        let (mut j, mut tope, mut e) = (ptr::null_mut(), false, ptr::null_mut());
        let code = unsafe {
            cedar_develop_match_exposure(doc.as_ptr(), luz, claro.as_ptr(), su_luz, &mut j, &mut tope, &mut e)
        };
        if code == CEDAR_OK { Ok((c(&take(j)), tope)) } else { Err(error_de(code, e)) }
    };
    let (r, tope) = iguala(&neutro, luz + 1.0, luz).unwrap();
    assert!((valor(&r, "light.exposure") - 0.5).abs() < 1e-9 && !tope);
    assert_eq!(iguala(&neutro, f64::NAN, luz).unwrap_err().0, CEDAR_ERR_INVALID_EDIT);
}

/// T086: el punto, los medidores, sus marcas y los datos de la toma.
#[test]
fn leer_la_foto_por_la_frontera() {
    let dir = dir();
    let ruta = dir.join("leer.tif");
    tiff(&ruta);
    let s = open(&ruta);
    let mut j = ptr::null_mut();
    assert_eq!(unsafe { cedar_develop_default_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let doc = c(&take(j));
    let leer = |doc: &CString, x: f64, y: f64| {
        let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
        let code = unsafe { cedar_session_read_point_json(s, doc.as_ptr(), x, y, &mut j, &mut e) };
        if code == CEDAR_OK {
            Ok(serde_json::from_str::<serde_json::Value>(&take(j)).unwrap())
        } else {
            Err(error_de(code, e))
        }
    };
    // Sin una vista puesta no hay qué leer, y lo dice.
    let (code, msg) = leer(&doc, 0.5, 0.5).unwrap_err();
    assert!(code == CEDAR_ERR_INVALID_EDIT && msg.contains("no se está enseñando"), "{msg}");

    let mut b = std::mem::MaybeUninit::<CedarImageBuffer>::zeroed();
    let code =
        unsafe { cedar_session_render(s, doc.as_ptr(), 0, 8, false, ptr::null(), b.as_mut_ptr(), ptr::null_mut()) };
    assert_eq!(code, CEDAR_OK);
    let vista = unsafe { b.assume_init() };
    let v = leer(&doc, 0.5, 0.5).unwrap();
    assert!(v["punto"]["srgb"].as_array().unwrap().len() == 3 && v["punto"]["lab"][0].as_f64().unwrap() > 0.0, "{v}");
    assert!(v["densidad"].is_null(), "una digital no tiene densidad: {v}");
    assert_eq!(leer(&doc, 1.5, 0.5).unwrap_err().0, CEDAR_ERR_INVALID_EDIT);

    let medidor = |clase: u32| {
        let (mut b, mut e) = (std::mem::MaybeUninit::<CedarImageBuffer>::zeroed(), ptr::null_mut());
        let code = unsafe { cedar_session_scope(s, doc.as_ptr(), clase, b.as_mut_ptr(), &mut e) };
        if code == CEDAR_OK { Ok(unsafe { b.assume_init() }) } else { Err(error_de(code, e)) }
    };
    for (clase, w, h) in [(CEDAR_SCOPE_WAVEFORM, 396, 256), (CEDAR_SCOPE_VECTORSCOPE, 160, 160)] {
        let m = medidor(clase).unwrap();
        assert_eq!((m.width, m.height, m.channels, m.bits_per_component), (w, h, 4, 8));
        let px = unsafe { std::slice::from_raw_parts(m.data, m.len) };
        assert!(px.chunks(4).any(|p| p[..3] != px[..3]), "el medidor {clase} sale liso");
        assert!(m.icc_len > 0);
        unsafe { cedar_buffer_free(m.owner) };
    }
    assert_eq!(medidor(2).err().unwrap().0, CEDAR_ERR_INVALID_ARGUMENT);
    // El histograma en L*a*b* (T095), de lo mismo; y sin documento, por qué no.
    let mut j = ptr::null_mut();
    assert_eq!(unsafe { cedar_session_lab_histogram_json(s, doc.as_ptr(), &mut j, ptr::null_mut()) }, CEDAR_OK);
    let lab: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    for (eje, casillas) in [("l", 101), ("a", 256), ("b", 256)] {
        let v: Vec<u64> = serde_json::from_value(lab[eje].clone()).unwrap();
        assert_eq!((v.len(), v.iter().sum::<u64>()), (casillas, lab["total"].as_u64().unwrap()), "{eje}");
    }
    let mut e = ptr::null_mut();
    let code = unsafe { cedar_session_lab_histogram_json(s, ptr::null(), &mut j, &mut e) };
    assert_eq!(error_de(code, e).0, CEDAR_ERR_INVALID_ARGUMENT);
    unsafe { cedar_buffer_free(vista.owner) };
    // Con la vista ya soltada, tampoco.
    assert_eq!(leer(&doc, 0.5, 0.5).unwrap_err().0, CEDAR_ERR_INVALID_EDIT);

    let mut j = ptr::null_mut();
    assert_eq!(unsafe { cedar_scope_guides_json(&mut j, ptr::null_mut()) }, CEDAR_OK);
    let g: serde_json::Value = serde_json::from_str(&take(j)).unwrap();
    assert_eq!((g["colores"].as_array().unwrap().len(), g["canales"].as_array().unwrap().len()), (6, 3));

    let toma = |s: *mut CedarSession| {
        let mut j = ptr::null_mut();
        assert_eq!(unsafe { cedar_session_shot_json(s, ptr::null(), &mut j, ptr::null_mut()) }, CEDAR_OK);
        serde_json::from_str::<serde_json::Value>(&take(j)).unwrap()
    };
    let sin = toma(s);
    assert!(sin["camara"].is_null() && sin["ubicacion"] == false, "{sin}");
    unsafe { cedar_session_free(s) };
    let s = open(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/meta_camara.jpg")));
    let con = toma(s);
    assert!(con["camara"] == "Nikon FM2" && con["iso"] == 400 && con["ubicacion"] == true, "{con}");
    assert!(!con.to_string().contains("40.4"), "la ubicación no sale: {con}");
    // Con lo escrito a mano (T018), lo suyo manda; lo que no se entiende, error y nada escrito.
    let escrita = |info: &str| {
        let (mut j, mut e) = (ptr::null_mut(), ptr::null_mut());
        let info = CString::new(info).unwrap();
        let code = unsafe { cedar_session_shot_json(s, info.as_ptr(), &mut j, &mut e) };
        if code == CEDAR_OK {
            Ok(serde_json::from_str::<serde_json::Value>(&take(j)).unwrap())
        } else {
            Err(error_de(code, e))
        }
    };
    assert_eq!(escrita("{}").unwrap(), con);
    let suya = escrita(r#"{"title":" Playa ","captured":"1987"}"#).unwrap();
    assert!(suya["titulo"] == "Playa" && suya["fecha"] == "1987" && suya["iso"] == 400, "{suya}");
    assert_eq!(escrita(r#"{"lugar":"x"}"#).unwrap_err().0, CEDAR_ERR_INVALID_ARGUMENT);
    assert!(escrita(r#"{"captured":"1987-02-31"}"#).unwrap_err().1.contains("1987-02-31"));
    unsafe { cedar_session_free(s) };
}
