//! La frontera C entre el motor y la app (DT003, `docs/FFI_CONTRACT.md`).
//!
//! Reglas de esta capa, todas comprobadas por los tests:
//! - ningún pánico cruza la frontera: cada función lo atrapa y devuelve `CEDAR_ERR_INTERNAL` con su mensaje;
//! - cada función devuelve un código (`CEDAR_OK` = 0) y, si se le pasa `err`, un mensaje en español que se libera con
//!   `cedar_string_free`; con éxito, `*err` queda a `NULL`;
//! - todo lo que el motor entrega (cadenas, búferes, sesiones, bibliotecas) tiene su función de liberar, y liberar `NULL`
//!   no hace nada;
//! - los datos estructurados viajan en JSON (información, histograma, documento de edición, informes);
//! - las sesiones y las bibliotecas se pueden usar a la vez desde varios hilos; liberarlas, no.

#![allow(clippy::missing_safety_doc)] // la seguridad de cada función está en FFI_CONTRACT.md y en su comentario

use std::ffi::{CStr, CString, OsStr, c_char};
use std::os::unix::ffi::OsStrExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use cedar_develop::lote::{Batch, BatchExtras, BatchItem, Conflict, Film, export_batch_with};
use cedar_develop::receta::ExportSettings;
use cedar_develop::salida::ExportOptions;
use cedar_develop::{
    ASPECTOS, BALANCES, Develop, Document, Material, Session, StandardSpace, TONOS, apagadas, automatico, color_punto,
    colour_preset_name, colour_presets, copiar, curva, guias, lightroom, lineas, manos, mascaras, presets, rangos,
    recetas_camara, recorte, varias,
};
use cedar_engine::codec::ExportFormat;
use cedar_engine::edit::EditDocument;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use cedar_library::Library;

mod leidos;

/// Éxito.
pub const CEDAR_OK: i32 = 0;
/// No se pudo leer o escribir un fichero.
pub const CEDAR_ERR_IO: i32 = 1;
/// Formato de imagen no admitido.
pub const CEDAR_ERR_UNSUPPORTED_FORMAT: i32 = 2;
/// El fichero está dañado o no se pudo decodificar.
pub const CEDAR_ERR_DECODE: i32 = 3;
/// Perfil de color no admitido.
pub const CEDAR_ERR_UNSUPPORTED_PROFILE: i32 = 4;
/// Documento de edición no válido.
pub const CEDAR_ERR_INVALID_EDIT: i32 = 5;
/// Operación cancelada.
pub const CEDAR_ERR_CANCELLED: i32 = 6;
/// La exportación habría sobrescrito el original.
pub const CEDAR_ERR_WOULD_OVERWRITE_ORIGINAL: i32 = 7;
/// No se pudo codificar la exportación.
pub const CEDAR_ERR_ENCODE: i32 = 8;
/// Error de la biblioteca (SQLite).
pub const CEDAR_ERR_LIBRARY: i32 = 9;
/// Argumento no válido en la llamada (puntero nulo, texto que no es UTF-8, valor fuera de rango).
pub const CEDAR_ERR_INVALID_ARGUMENT: i32 = 10;
/// La biblioteca está dañada, o no es una biblioteca: no se ha tocado, y puede haber copias (`cedar_library_file_request`).
pub const CEDAR_ERR_LIBRARY_DAMAGED: i32 = 11;
/// Error interno (incluido un pánico atrapado).
pub const CEDAR_ERR_INTERNAL: i32 = 99;

/// Formatos de exportación.
pub const CEDAR_EXPORT_TIFF8: u32 = 0;
pub const CEDAR_EXPORT_TIFF16: u32 = 1;
pub const CEDAR_EXPORT_JPEG: u32 = 2;

/// Los códigos del mapa de lo no capturado (I11): uno por píxel en el búfer de `cedar_session_capture_map`. Un píxel
/// lleva el primero que cumple, en este orden; un canal basta, como en los avisos de recorte de Lightcraft.
/// Hay información y el revelado no la recorta.
pub const CEDAR_CAPTURE_OK: u8 = 0;
/// Un canal del original en su código máximo: no se capturó y no se recupera.
pub const CEDAR_CAPTURE_SOURCE_HIGH: u8 = 1;
/// Un canal del original en 0: no se capturó y no se recupera.
pub const CEDAR_CAPTURE_SOURCE_LOW: u8 = 2;
/// Un canal de la vista de 8 bits en 255: se recupera bajando la exposición o las altas luces.
pub const CEDAR_CAPTURE_RENDER_HIGH: u8 = 3;
/// Un canal de la vista de 8 bits en 0: se recupera subiendo las sombras o los negros.
pub const CEDAR_CAPTURE_RENDER_LOW: u8 = 4;
/// La franja de cada lado que mide el velo de una diapositiva si no se dice otra (I11).
pub const CEDAR_SLIDE_BORDER: f64 = 0.03;

/// Una imagen abierta (opaca). Revela documentos del proceso 1 (0.1) y del 2 (Lightcraft, DT020).
pub struct CedarSession(Session);

/// Una biblioteca abierta (opaca).
pub struct CedarLibrary(Library);

/// Una señal de cancelación (opaca): la app la crea por petición y la activa cuando la petición queda vieja.
pub struct CedarCancel(AtomicBool);

/// Un render entregado a la app. `data` es de sólo lectura y vive hasta `cedar_buffer_free(owner)`; en Swift, el
/// `CGDataProvider` lo libera al soltar el `CGImage`. Las muestras de 16 bits van en el orden de bytes de la máquina.
#[repr(C)]
pub struct CedarImageBuffer {
    pub width: u32,
    pub height: u32,
    /// 4 (RGBX: el cuarto byte o palabra no se usa) o 1 (gris).
    pub channels: u32,
    /// 8 o 16.
    pub bits_per_component: u32,
    pub bytes_per_row: usize,
    pub data: *const u8,
    pub len: usize,
    /// El perfil ICC de los píxeles: el de la imagen en el proceso 1, Display P3 en el 2 (DT021). Prestado: vive lo que
    /// viva la sesión, no se libera, y es con el que hay que etiquetar el `CGImage`.
    pub icc: *const u8,
    pub icc_len: usize,
    /// Lo que hay que pasar a `cedar_buffer_free`.
    pub owner: *mut std::ffi::c_void,
}

enum Fail {
    Engine(cedar_engine::Error),
    Arg(String),
}

impl From<cedar_engine::Error> for Fail {
    fn from(e: cedar_engine::Error) -> Self {
        Fail::Engine(e)
    }
}

fn to_c(s: String) -> *mut c_char {
    CString::new(s.replace('\0', "\u{FFFD}")).expect("sin NUL").into_raw()
}

fn panic_message(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "pánico sin mensaje".into()
    }
}

/// Ejecuta `f`, atrapa cualquier pánico y traduce el resultado a código y mensaje.
fn call(err: *mut *mut c_char, f: impl FnOnce() -> Result<(), Fail>) -> i32 {
    let (code, msg) = match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(())) => (CEDAR_OK, None),
        Ok(Err(Fail::Engine(e))) => (e.code(), Some(e.to_string())),
        Ok(Err(Fail::Arg(m))) => (CEDAR_ERR_INVALID_ARGUMENT, Some(format!("Argumento no válido: {m}"))),
        Err(p) => (CEDAR_ERR_INTERNAL, Some(format!("Error interno del motor: {}", panic_message(&*p)))),
    };
    if !err.is_null() {
        // SAFETY: el llamador da un puntero válido a un `char *` o NULL (comprobado).
        unsafe { *err = msg.map(to_c).unwrap_or(ptr::null_mut()) };
    }
    code
}

unsafe fn arg_str<'a>(p: *const c_char, name: &str) -> Result<&'a str, Fail> {
    if p.is_null() {
        return Err(Fail::Arg(format!("{name} es NULL")));
    }
    // SAFETY: el llamador da una cadena C terminada en NUL que vive durante la llamada.
    unsafe { CStr::from_ptr(p) }.to_str().map_err(|_| Fail::Arg(format!("{name} no es UTF-8")))
}

/// Un id de espacio de color opcional: NULL o "" es ninguno.
unsafe fn arg_space_id<'a>(p: *const c_char, name: &str) -> Result<Option<&'a str>, Fail> {
    if p.is_null() {
        return Ok(None);
    }
    Ok(Some(unsafe { arg_str(p, name) }?).filter(|id| !id.is_empty()))
}

unsafe fn arg_path<'a>(p: *const c_char, name: &str) -> Result<&'a Path, Fail> {
    if p.is_null() {
        return Err(Fail::Arg(format!("{name} es NULL")));
    }
    // SAFETY: como en `arg_str`; una ruta de macOS son bytes, no hace falta que sea UTF-8.
    Ok(Path::new(OsStr::from_bytes(unsafe { CStr::from_ptr(p) }.to_bytes())))
}

unsafe fn arg_ref<'a, T>(p: *const T, name: &str) -> Result<&'a T, Fail> {
    // SAFETY: el llamador da un puntero que creó esta biblioteca y que no ha liberado.
    unsafe { p.as_ref() }.ok_or_else(|| Fail::Arg(format!("{name} es NULL")))
}

unsafe fn out<T>(p: *mut T, name: &str) -> Result<&'static mut T, Fail> {
    // SAFETY: el llamador da un puntero válido donde escribir el resultado.
    unsafe { p.as_mut() }.ok_or_else(|| Fail::Arg(format!("{name} (salida) es NULL")))
}

fn put_string(dst: &mut *mut c_char, s: String) {
    *dst = to_c(s);
}

static LEIDOS: leidos::Leidos = leidos::Leidos::new();

/// Cuántas veces se ha leído un documento entero en este proceso, y soltar los que se guardan: para los tests.
pub fn documentos_leidos() -> u64 {
    LEIDOS.leidas()
}
pub fn olvidar_documentos() {
    LEIDOS.olvidar();
}

/// El documento de edición, de cualquier esquema (`NULL` = el neutro del proceso 1, el de 0.1).
unsafe fn edit_doc(p: *const c_char) -> Result<Arc<Document>, Fail> {
    if p.is_null() {
        return Ok(Arc::new(Document::V1(EditDocument::default())));
    }
    Ok(LEIDOS.documento(unsafe { arg_str(p, "edit_json") }?)?)
}

fn cancel_flag(c: *const CedarCancel) -> &'static AtomicBool {
    static NUNCA: AtomicBool = AtomicBool::new(false);
    // SAFETY: si no es NULL, lo creó `cedar_cancel_new` y la app lo mantiene vivo durante la llamada.
    unsafe { c.as_ref() }.map(|c| &c.0).unwrap_or(&NUNCA)
}

fn json<T: serde::Serialize>(v: &T) -> Result<String, Fail> {
    serde_json::to_string(v).map_err(|e| Fail::Engine(cedar_engine::Error::Internal(e.to_string())))
}

// ── Generales ───────────────────────────────────────────────────────────────────────────────────────────────────────

/// Versión del motor, cadena estática (no se libera).
#[unsafe(no_mangle)]
pub extern "C" fn cedar_engine_version() -> *const c_char {
    // La de este crate, que es la del motor (`version.workspace`; lo comprueba `la_version_es_la_del_motor`).
    concat!("cedar-engine ", env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

/// Libera una cadena entregada por el motor. `NULL` no hace nada.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_string_free(s: *mut c_char) {
    if !s.is_null() {
        // SAFETY: la cadena la creó `CString::into_raw` en esta biblioteca.
        drop(unsafe { CString::from_raw(s) });
    }
}

/// Libera un render (`CedarImageBuffer.owner`). `NULL` no hace nada.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_buffer_free(owner: *mut std::ffi::c_void) {
    if !owner.is_null() {
        // SAFETY: `owner` es el `Box<Arc<RenderBuffer>>` que entregó `cedar_session_render`.
        drop(unsafe { Box::from_raw(owner as *mut Arc<RenderBuffer>) });
    }
}

/// Documento de edición neutro del proceso 1 (esquema 1, el de 0.1), en JSON. Liberar con `cedar_string_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_edit_default_json(out_json: *mut *mut c_char, err: *mut *mut c_char) -> i32 {
    call(err, || {
        put_string(unsafe { out(out_json, "out_json") }?, EditDocument::default().to_json());
        Ok(())
    })
}

/// Valida un documento de edición (esquema 1 o 2) y lo devuelve normalizado (el mismo JSON que escribe el motor).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_edit_normalize(
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let doc = LEIDOS.documento(unsafe { arg_str(edit_json, "edit_json") }?)?;
        put_string(unsafe { out(out_json, "out_json") }?, doc.to_json());
        Ok(())
    })
}

/// El documento neutro del proceso 2 (esquema 2: material digital, revelado de Lightcraft por defecto).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_default_json(out_json: *mut *mut c_char, err: *mut *mut c_char) -> i32 {
    call(err, || {
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(Develop::neutral()).to_json());
        Ok(())
    })
}

/// La lista de controles del revelado (id, nombre, grupo, mínimo, máximo, neutro, paso…), en JSON: la interfaz se
/// construye a partir de ella, y cada control mueve un parámetro que el motor usa (§36.14).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_controls_json(out_json: *mut *mut c_char, err: *mut *mut c_char) -> i32 {
    call(err, || {
        put_string(unsafe { out(out_json, "out_json") }?, cedar_develop::controls_json());
        Ok(())
    })
}

/// Los cinco espacios de color estándar (`id`, `label`), en su orden: los que se pueden asignar al original y a los que
/// se puede convertir la exportación (I12, DT025).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_color_spaces_json(out_json: *mut *mut c_char, err: *mut *mut c_char) -> i32 {
    call(err, || {
        let v: Vec<serde_json::Value> =
            StandardSpace::ALL.iter().map(|s| serde_json::json!({ "id": s.id(), "label": s.label() })).collect();
        put_string(unsafe { out(out_json, "out_json") }?, json(&v)?);
        Ok(())
    })
}

/// Un documento de 0.2 ya leído, que se comparte: quien lo cambia se hace una copia.
struct Revelado(Arc<Document>);

impl std::ops::Deref for Revelado {
    type Target = Develop;
    fn deref(&self) -> &Develop {
        match &*self.0 {
            Document::V2(d) => d,
            Document::V1(_) => unreachable!("`develop_doc` sólo da los de 0.2"),
        }
    }
}

fn develop_doc(edit_json: *const c_char) -> Result<Revelado, Fail> {
    let d = LEIDOS.documento(unsafe { arg_str(edit_json, "edit_json") }?)?;
    match &*d {
        Document::V2(_) => Ok(Revelado(d)),
        Document::V1(_) => Err(Fail::Engine(cedar_engine::Error::InvalidEdit(
            "un documento del proceso 1 (esquema 1) no tiene controles de revelado".into(),
        ))),
    }
}

/// Cambia un control del revelado (`control_id`, p. ej. `light.exposure`) en un documento de esquema 2 y devuelve el
/// documento nuevo. Un id desconocido o un valor fuera de su rango es un error y no cambia nada.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_edit_set(
    edit_json: *const c_char,
    control_id: *const c_char,
    value: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let mut d = develop_doc(edit_json)?.clone();
        d.set(unsafe { arg_str(control_id, "control_id") }?, value)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// Lee un control del revelado de un documento de esquema 2.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_edit_get(
    edit_json: *const c_char,
    control_id: *const c_char,
    out_value: *mut f64,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        *unsafe { out(out_value, "out_value") }? = d.get(unsafe { arg_str(control_id, "control_id") }?)?;
        Ok(())
    })
}

/// Los valores de varios controles de un documento de esquema 2 con una sola lectura del documento (B4): en
/// `out_values`, el del documento, y en `out_shown`, el que enseña el inspector, en el orden de `ids_json` (un array JSON
/// de identificadores, `count` de ellos). Lo mismo que `cedar_edit_get` y `cedar_inspector_shown_value` uno a uno; la app
/// pone así al día sus deslizadores en cada paso de un arrastre. Un control que no es del inspector, una cuenta que no
/// casa o una lista que no lo es dan `CEDAR_ERR_INVALID_EDIT`; con `count` 0 no se escribe nada.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_edit_get_many(
    edit_json: *const c_char,
    ids_json: *const c_char,
    out_values: *mut f64,
    out_shown: *mut f64,
    count: usize,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let ids: Vec<String> = serde_json::from_str(unsafe { arg_str(ids_json, "ids_json") }?).map_err(|e| {
            Fail::from(cedar_engine::Error::InvalidEdit(format!("ids_json no es una lista de identificadores: {e}")))
        })?;
        if ids.len() != count {
            return Err(cedar_engine::Error::InvalidEdit(format!(
                "ids_json trae {} identificadores y count es {count}",
                ids.len()
            ))
            .into());
        }
        if count == 0 {
            return Ok(());
        }
        if out_values.is_null() || out_shown.is_null() {
            return Err(Fail::Arg("out_values u out_shown (salida) es NULL".into()));
        }
        // SAFETY: el llamador da dos arrays de `count` doubles donde escribir.
        let (vals, shown) = unsafe {
            (std::slice::from_raw_parts_mut(out_values, count), std::slice::from_raw_parts_mut(out_shown, count))
        };
        for (i, id) in ids.iter().enumerate() {
            let id = control_conocido(id)?;
            let v = d.get(id)?;
            vals[i] = v;
            shown[i] = cedar_develop::inspector::presentado(id, v);
        }
        Ok(())
    })
}

/// Cambia el material de un documento de esquema 2 (`digital`, `negative_bw` o `positive_colour`) y devuelve el documento
/// nuevo: la conversión del negativo vuelve a la de los autores, sin medir, el perfil asignado se conserva (es del
/// escaneo, no del material) y el revelado no cambia (DT022, DT025).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_with_material(
    edit_json: *const c_char,
    material: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let m = Material::parse(unsafe { arg_str(material, "material") }?)?;
        let d = d.with_material(m)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// El inspector del revelado para un material (`digital`, `negative_bw`, `positive_colour`), en JSON: las secciones en el
/// orden de la tubería (`id`, `titulo`, `interpretacion`, `controles`), y en cada control `id`, `nombre`, `esencial`,
/// `min`, `max`, `defecto`, `paso`, `decimales` (tal como se enseñan, ver `escala`), `escala`, `depende` (I13.1) y
/// `soloColor` (I13.2); la sección `perfil` trae además `perfiles` y `tratamiento`. Lo que no viene, no se enseña: el
/// motivo está en `cedar_develop::inspector`. Un material desconocido da `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_inspector_json(
    material: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let m = Material::parse(unsafe { arg_str(material, "material") }?)?;
        put_string(unsafe { out(out_json, "out_json") }?, cedar_develop::inspector::inspector_json(m));
        Ok(())
    })
}

/// La conversión del negativo del documento en «Avanzado» (`advanced` true) o «Simple»: en Avanzado actúan el rango, las
/// luces y sombras, los blancos y negros, el desvanecido y el brillo suave. Sin conversión (un digital, una diapositiva),
/// `CEDAR_ERR_INVALID_EDIT` (I13.1).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_with_negative_advanced(
    edit_json: *const c_char,
    advanced: bool,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?.with_negative_advanced(advanced)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// El documento con el revelado por defecto y la misma interpretación (material, medidas, modo de la conversión, perfil
/// asignado): lo que hace «Restablecer» en 0.2 (I13.1).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_with_neutral_develop(
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?.with_neutral_develop();
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// El documento con el proceso de revelado de las fotos nuevas (T094): los controles se quedan donde están y la foto puede cambiar. Uno
/// que ya lo tiene sale igual.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_with_current_process(
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?.with_current_process();
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// El documento con otro perfil (`lc.vivid`…, la lista de `cedar_develop_inspector_json`), con la misma intensidad. Uno
/// que no está en la lista da `CEDAR_ERR_INVALID_EDIT` (I13.2).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_with_profile(
    edit_json: *const c_char,
    profile_id: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?.with_profile(unsafe { arg_str(profile_id, "profile_id") }?)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// El tratamiento en blanco y negro (`bw` true) o en color. En un negativo B/N, `CEDAR_ERR_INVALID_EDIT`: su positivo ya
/// es gris (I13.2).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_with_bw(
    edit_json: *const c_char,
    bw: bool,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?.with_bw(bw)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// Los grupos de «Elegir ajustes para copiar», los de Lightcraft en su orden, en JSON: `[{"id", "nombre", "porDefecto"}]`
/// (`porDefecto`: los que se marcan al abrir la lista; sin recorte, máscaras, eliminar, ojos rojos ni desenfoque de lente).
/// I13.2, D3.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_groups_json(out_json: *mut *mut c_char, err: *mut *mut c_char) -> i32 {
    call(err, || {
        put_string(unsafe { out(out_json, "out_json") }?, copiar::grupos_json());
        Ok(())
    })
}

/// Pega en `dst_json` los grupos `groups_json` (una lista de ids de `cedar_develop_groups_json`) de `src_json`, los dos de
/// 0.2: lo de esos grupos, como en `src_json`; lo demás, como estaba. Con `negative`, la interpretación viaja si los
/// materiales son iguales (con el perfil asignado de `dst_json`); si no, no viaja y `out_conversion_skipped` lo dice.
/// Devuelve el documento nuevo. Un id desconocido, `CEDAR_ERR_INVALID_EDIT` (I13.2, D3, DT031).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_paste(
    dst_json: *const c_char,
    src_json: *const c_char,
    groups_json: *const c_char,
    out_json: *mut *mut c_char,
    out_conversion_skipped: *mut bool,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let (dst, src) = (develop_doc(dst_json)?, develop_doc(src_json)?);
        let grupos = copiar::grupos_de_json(unsafe { arg_str(groups_json, "groups_json") }?)?;
        let p = copiar::paste(&dst, &src, &grupos)?;
        *unsafe { out(out_conversion_skipped, "out_conversion_skipped") }? = p.conversion_skipped;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(p.develop).to_json());
        Ok(())
    })
}

/// Como `cedar_develop_paste`, al `amount` por ciento (0–200): la receta de revelado propia con su cantidad (I13.4, X9,
/// DT043). Al 100 %, lo mismo que pegar; al 0 %, `dst_json` sin cambios; en medio, la composición de Lightcraft de lo que
/// dejaría pegar, con las máscaras de `src_json` en lugar de las de `dst_json` y la conversión del negativo desde el 50 %.
/// Una cantidad fuera de 0–200 o un id de grupo desconocido, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_paste_at(
    dst_json: *const c_char,
    src_json: *const c_char,
    groups_json: *const c_char,
    amount: f64,
    out_json: *mut *mut c_char,
    out_conversion_skipped: *mut bool,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let (dst, src) = (develop_doc(dst_json)?, develop_doc(src_json)?);
        let grupos = copiar::grupos_de_json(unsafe { arg_str(groups_json, "groups_json") }?)?;
        let p = copiar::paste_at(&dst, &src, &grupos, amount)?;
        *unsafe { out(out_conversion_skipped, "out_conversion_skipped") }? = p.conversion_skipped;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(p.develop).to_json());
        Ok(())
    })
}

/// `edit_json` (de 0.2) con una orden de recorte de Lightcraft aplicada (I13.5, G1, DT044): `command` es una de
/// `crop.set`, `crop.drag`, `crop.box`, `crop.straighten`, `crop.aspect`, `crop.rotateAspect`, `crop.reset`,
/// `photo.rotateLeft`, `photo.rotateRight`, `photo.flipHorizontal` y `photo.flipVertical`, y `params_json`, sus
/// parámetros, los de Lightcraft (coordenadas de 0 a 1 en el marco enderezado). `width` y `height` son los del original,
/// sin orientar. Una orden desconocida o unos parámetros que Lightcraft rechazaría, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_crop(
    edit_json: *const c_char,
    width: u32,
    height: u32,
    command: *const c_char,
    params_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let orden = unsafe { arg_str(command, "command") }?;
        let p: serde_json::Value = serde_json::from_str(unsafe { arg_str(params_json, "params_json") }?)
            .map_err(|e| Fail::Engine(cedar_engine::Error::InvalidEdit(format!("params_json: {e}"))))?;
        let r = recorte::aplicar(&d, width, height, orden, &p)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(r).to_json());
        Ok(())
    })
}

/// `edit_json` (de 0.2) con una sección del inspector apagada, encendida o por defecto (T083, DT115): `command` es `section.off`,
/// `section.on` o `section.reset` (que también la enciende), y `section`, su id de `cedar_develop_inspector_json`. Apagada, conserva
/// sus valores y no cuenta. `width` y `height`, los del original sin orientar. Una sección que no se apaga, o que no está con ese
/// material, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_section(
    edit_json: *const c_char,
    width: u32,
    height: u32,
    command: *const c_char,
    section: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let (orden, id) = (unsafe { arg_str(command, "command") }?, unsafe { arg_str(section, "section") }?);
        let r = apagadas::aplicar(&d, width, height, orden, id)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(r).to_json());
        Ok(())
    })
}

/// Las secciones de `edit_json` (de 0.2) que se pueden apagar, en JSON (T083): `{"luz": {"tocada": b, "apagada": b}, …}`. `tocada`:
/// lleva algo distinto de lo de por defecto, esté apagada o no.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_sections_json(
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        put_string(unsafe { out(out_json, "out_json") }?, apagadas::vista_json(&d));
        Ok(())
    })
}

/// Los controles que se suman a varias fotos, en JSON (T085): `[{"id", "nombre", "paso", "grande"}, …]`, con los pasos en la escala
/// que enseña el inspector.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_addable_json(out_json: *mut *mut c_char, err: *mut *mut c_char) -> i32 {
    call(err, || {
        put_string(unsafe { out(out_json, "out_json") }?, varias::sumables_json());
        Ok(())
    })
}

/// `edit_json` (de 0.2) con `amount` sumado a un control de `cedar_develop_addable_json`, desde lo que se ve y en la escala del
/// inspector (T085, DT116). Si no cabe entero en su rango, se queda en el límite y `out_clamped` lo dice. Un control que no se suma,
/// o que no se enseña con ese material, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_add(
    edit_json: *const c_char,
    control_id: *const c_char,
    amount: f64,
    out_json: *mut *mut c_char,
    out_clamped: *mut bool,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let r = varias::sumar(&*develop_doc(edit_json)?, unsafe { arg_str(control_id, "control_id") }?, amount)?;
        *unsafe { out(out_clamped, "out_clamped") }? = r.tope;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(r.develop).to_json());
        Ok(())
    })
}

/// `edit_json` (de 0.2) con la exposición que iguala su luz total a la de `ref_json` (T085): la de la toma (`light` y `ref_light`,
/// el `luz` de `cedar_shot_json`) más su deslizador. `out_clamped`, como en `cedar_develop_add`. Con un negativo, o sin los datos,
/// `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_match_exposure(
    edit_json: *const c_char,
    light: f64,
    ref_json: *const c_char,
    ref_light: f64,
    out_json: *mut *mut c_char,
    out_clamped: *mut bool,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let (d, referencia) = (develop_doc(edit_json)?, develop_doc(ref_json)?);
        let r = varias::igualar_exposicion(&d, light, &referencia, ref_light)?;
        *unsafe { out(out_clamped, "out_clamped") }? = r.tope;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(r.develop).to_json());
        Ok(())
    })
}

/// Con qué ajustes se hizo la foto de `path`, en JSON y sin revelarla (T085): `{"exposicion": segundos, "f", "iso", "luz"}`, con
/// `null` en lo que el fichero no dice. `luz`, los pasos de luz que recogió, sólo si están los tres.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_shot_json(
    path: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let bytes = cedar_engine::pipeline::read_original(unsafe { arg_path(path, "path") }?)?;
        let t = cedar_develop::metadatos::Toma::leer(&bytes);
        let v = serde_json::json!({"exposicion": t.exposicion, "f": t.f, "iso": t.iso, "luz": t.luz()});
        put_string(unsafe { out(out_json, "out_json") }?, v.to_string());
        Ok(())
    })
}

/// `edit_json` (de 0.2) con una orden de máscaras de Lightcraft aplicada (T069, DT094): `command` es una de
/// `cedar_develop::mascaras::ORDENES` (`mask.add`, `mask.adjust`, `mask.brushStroke`…) y `params_json`, sus parámetros, los de
/// Lightcraft. `active` es el número de la máscara elegida, o −1 si no hay ninguna, y `out_active`, la elegida después.
/// `width` y `height` son los del original, sin orientar. Una orden desconocida, unos parámetros que Lightcraft rechazaría o
/// una selección por modelo (sujeto, cielo…), `CEDAR_ERR_INVALID_EDIT`, y no cambia nada.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_mask(
    edit_json: *const c_char,
    width: u32,
    height: u32,
    active: i64,
    command: *const c_char,
    params_json: *const c_char,
    out_json: *mut *mut c_char,
    out_active: *mut i64,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let orden = unsafe { arg_str(command, "command") }?;
        let p: serde_json::Value = serde_json::from_str(unsafe { arg_str(params_json, "params_json") }?)
            .map_err(|e| Fail::Engine(cedar_engine::Error::InvalidEdit(format!("params_json: {e}"))))?;
        let (json, elegida) = unsafe { (out(out_json, "out_json")?, out(out_active, "out_active")?) };
        let (r, id) = mascaras::aplicar(&d, width, height, u32::try_from(active).ok(), orden, &p)?;
        *elegida = id.map_or(-1, i64::from);
        put_string(json, Document::from(r).to_json());
        Ok(())
    })
}

/// Los deslizadores de una máscara para un material (T069), en JSON y con los campos de los controles de
/// `cedar_develop_inspector_json`; su `id`, sin el `mascara.` de delante, es el campo de `values` en la orden `mask.adjust`.
/// Sólo vienen los que mueven algo en ese material. Uno desconocido da `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_mask_controls_json(
    material: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let m = Material::parse(unsafe { arg_str(material, "material") }?)?;
        put_string(unsafe { out(out_json, "out_json") }?, mascaras::controles_json(m));
        Ok(())
    })
}

/// Las máscaras de `edit_json` (de 0.2) para la lista de la app (T069), en JSON y en su orden: `id`, `nombre`, `visible`,
/// `invertida`, `partes` (`clase`, el `kind` de `mask.add` o `modelo`; `operacion`; `invertida`; `nombre`) y `ajustes`, el
/// valor de cada deslizador por el `id` de `cedar_develop_mask_controls_json`. Sin los trazos de los pinceles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_masks_json(
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        put_string(unsafe { out(out_json, "out_json") }?, mascaras::lista_json(&d));
        Ok(())
    })
}

/// Lo que la herramienta de recorte dibuja sobre su vista (I13.5, G3, DT046), en JSON:
/// `{"cuadro": [[x, y] ×4], "angulo": a, "tamano": [ancho, alto]}`: las esquinas del recorte de `edit_json` (de 0.2) sobre la
/// foto entera sin recortar, de 0 a 1 desde arriba a la izquierda y en el orden de las asas de Lightcraft (0 arriba a la
/// izquierda, 1 arriba a la derecha, 2 abajo a la derecha, 3 abajo a la izquierda del recorte); su ángulo, en grados; el
/// tamaño de la vista en píxeles (la foto orientada) y el del revelado recortado (`recortado`, el de
/// `native_output_size`); y, para los gestos, el `rect` del recorte, su `proporcion` bloqueada (`null` si va libre) y su
/// `volteo` (a lo ancho, a lo alto). `width` y `height`, los del original sin orientar.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_crop_view_json(
    edit_json: *const c_char,
    width: u32,
    height: u32,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let s = d.effective();
        let v = serde_json::json!({
            "cuadro": recorte::cuadro(width, height, &s),
            "angulo": s.crop.geometry.angle,
            "tamano": <[f64; 2]>::from(recorte::tamano_sin_recorte(width, height, &s)),
            "recortado": <[f64; 2]>::from(recorte::tamano_recortado(width, height, &s)),
            "rect": [s.crop.geometry.rect.x0, s.crop.geometry.rect.y0, s.crop.geometry.rect.x1, s.crop.geometry.rect.y1],
            "proporcion": s.crop.aspect.map(|(w, h)| [w, h]),
            "volteo": [s.crop.flip_h, s.crop.flip_v],
            // G4: «Restringir al recorte» y el modo de la perspectiva automática (`off`, `auto`, `level`…), los elegidos: con la
            // geometría apagada, los que volverán con ella
            "restringir": d.develop.geometry.constrain_crop,
            "perspectiva": d.develop.geometry.upright,
        });
        put_string(unsafe { out(out_json, "out_json") }?, v.to_string());
        Ok(())
    })
}

/// Las líneas de la perspectiva guiada de `edit_json` (de 0.2; T034), en la vista del revelado recortado (0–1 desde arriba a la
/// izquierda): `[[[x, y], [x, y]], …]`, con un extremo a `null` si la perspectiva no lo coloca.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_guides_view_json(
    edit_json: *const c_char,
    width: u32,
    height: u32,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        put_string(unsafe { out(out_json, "out_json") }?, lineas::vista(width, height, &d.effective()).to_string());
        Ok(())
    })
}

/// Lo que coge un clic en (`x`, `y`) de la vista (0–1), que mide `view_width` × `view_height` puntos de pantalla, con
/// `tolerance` puntos de margen: `{"linea": 0, "extremo": 1}`, con `extremo` a `null` en medio de una, o `null` si nada.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_guide_hit_json(
    edit_json: *const c_char,
    width: u32,
    height: u32,
    x: f64,
    y: f64,
    view_width: f64,
    view_height: f64,
    tolerance: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let g = lineas::tocar(width, height, &d.effective(), [x, y], [view_width, view_height], tolerance);
        put_string(unsafe { out(out_json, "out_json") }?, json(&g)?);
        Ok(())
    })
}

/// `edit_json` (de 0.2) después de un gesto con esas líneas: `{"dibujar": [[x, y], [x, y]]}`, `{"mover": {"linea": 0, "extremo": 1},
/// "a": [x, y]}` o `{"quitar": 0}`, con los puntos en la vista. `edit_json` es el de antes del gesto. La foto queda enderezada con
/// ellas; una línea que no llega al 2 % de la foto no cambia nada.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_guide(
    edit_json: *const c_char,
    width: u32,
    height: u32,
    gesture_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let g: serde_json::Value = serde_json::from_str(unsafe { arg_str(gesture_json, "gesture_json") }?)
            .map_err(|e| Fail::Engine(cedar_engine::Error::InvalidEdit(format!("gesture_json: {e}"))))?;
        put_string(
            unsafe { out(out_json, "out_json") }?,
            Document::from(lineas::gesto(&d, width, height, &g)?).to_json(),
        );
        Ok(())
    })
}

/// Lo que se dibuja sobre la foto de las máscaras de `edit_json` (de 0.2; T069, M3), en JSON:
/// `[{"id": 1, "partes": [{"asas": [{"asa": 1, "en": [x, y]}, …], "lineas": [{"puntos": [[x, y], …], "final": false}, …]}]}]`,
/// con los puntos en la vista del revelado recortado (0–1 desde arriba a la izquierda) y `en` a `null` si la perspectiva no lo
/// coloca. El asa 0 es el centro; en un degradado lineal, 1 y 2, su principio y su final; en uno radial, 1 a 4, los lados
/// derecho, inferior, izquierdo y superior, y 5, el giro. `final`, la línea del final de uno lineal.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_masks_view_json(
    edit_json: *const c_char,
    width: u32,
    height: u32,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        put_string(unsafe { out(out_json, "out_json") }?, manos::vista(width, height, &d.effective()).to_string());
        Ok(())
    })
}

/// Lo que coge un clic en (`x`, `y`) de la vista (0–1), que mide `view_width` × `view_height` puntos de pantalla, con
/// `tolerance` puntos de margen: `{"mascara": 1, "parte": 0, "asa": 2}` (`cedar_develop_masks_view_json`), o `null` si nada.
/// `active`, la máscara elegida o −1: de las demás sólo se coge el centro.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_mask_hit_json(
    edit_json: *const c_char,
    width: u32,
    height: u32,
    active: i64,
    x: f64,
    y: f64,
    view_width: f64,
    view_height: f64,
    tolerance: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let activa = u32::try_from(active).ok();
        let g = manos::tocar(width, height, &d.effective(), activa, [x, y], [view_width, view_height], tolerance);
        put_string(unsafe { out(out_json, "out_json") }?, json(&g)?);
        Ok(())
    })
}

/// `edit_json` (de 0.2) después de un arrastre sobre la foto (T069, M3). `gesture_json` lleva `desde` y `hasta` (puntos de la
/// vista, 0–1), `alt` y `mayusculas` (⌥ y ⇧, como en Lightcraft), y o bien `agarre` (lo que dio
/// `cedar_develop_mask_hit_json`: mueve, estira o gira), o bien `dibujar`, los parámetros de `mask.add` (con `kind` `linear` o
/// `radial`) o, con `op`, los de `mask.addComponent`. `edit_json` es el de antes del gesto: cada paso se calcula desde él.
/// `active` y `out_active`, como en `cedar_develop_mask`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_mask_drag(
    edit_json: *const c_char,
    width: u32,
    height: u32,
    active: i64,
    gesture_json: *const c_char,
    out_json: *mut *mut c_char,
    out_active: *mut i64,
    err: *mut *mut c_char,
) -> i32 {
    #[derive(serde::Deserialize)]
    struct Gesto {
        #[serde(flatten)]
        arrastre: manos::Arrastre,
        agarre: Option<manos::Agarre>,
        dibujar: Option<serde_json::Value>,
    }
    call(err, || {
        let d = develop_doc(edit_json)?;
        let mal = |e: String| Fail::Engine(cedar_engine::Error::InvalidEdit(format!("gesture_json: {e}")));
        let g: Gesto =
            serde_json::from_str(unsafe { arg_str(gesture_json, "gesture_json") }?).map_err(|e| mal(e.to_string()))?;
        let activa = u32::try_from(active).ok();
        let (r, id) = match (g.agarre, g.dibujar) {
            (Some(a), None) => (manos::arrastrar(&d, width, height, a, g.arrastre)?, Some(a.mascara)),
            (None, Some(p)) => {
                let clase = p.get("kind").and_then(|k| k.as_str()).unwrap_or_default().to_string();
                manos::dibujar(&d, width, height, activa, &clase, &p, g.arrastre)?
            }
            _ => return Err(mal("tiene que llevar `agarre` o `dibujar`, y sólo uno".into())),
        };
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(r).to_json());
        *unsafe { out(out_active, "out_active") }? = id.map_or(-1, i64::from);
        Ok(())
    })
}

/// `edit_json` (de 0.2) con un trazo del pincel (T069, M4). `stroke_json` lleva `points` (puntos de la vista, 0–1) y lo demás
/// de `mask.brushStroke` (`size`, en lados largos de la foto; `feather`, `flow` y `density`, de 0 a 100; `erase`; `connect`, el
/// ⇧), y además `name`, el de la máscara si hace falta una nueva, u `op` (`add`, `subtract` o `intersect`), que pinta en otra
/// parte de la elegida. `edit_json` es el de antes del trazo: mientras se pinta, cada paso lleva todos sus puntos. `active` y
/// `out_active`, como en `cedar_develop_mask`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_mask_paint(
    edit_json: *const c_char,
    width: u32,
    height: u32,
    active: i64,
    stroke_json: *const c_char,
    out_json: *mut *mut c_char,
    out_active: *mut i64,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let mal = |e: String| Fail::Engine(cedar_engine::Error::InvalidEdit(format!("stroke_json: {e}")));
        let p: serde_json::Value =
            serde_json::from_str(unsafe { arg_str(stroke_json, "stroke_json") }?).map_err(|e| mal(e.to_string()))?;
        let puntos: Vec<[f64; 2]> =
            serde_json::from_value(p.get("points").cloned().unwrap_or_default()).map_err(|e| mal(e.to_string()))?;
        let (r, id) = manos::pintar(&d, width, height, u32::try_from(active).ok(), &puntos, &p)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(r).to_json());
        *unsafe { out(out_active, "out_active") }? = id.map_or(-1, i64::from);
        Ok(())
    })
}

/// El radio de un pincel de tamaño 1 en la vista de `edit_json` (de 0.2), en anchos de ella: el del círculo del cursor.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_brush_radius(
    edit_json: *const c_char,
    width: u32,
    height: u32,
    out_radius: *mut f64,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        *unsafe { out(out_radius, "out_radius") }? = manos::radio(width, height, &d.effective());
        Ok(())
    })
}

/// `edit_json` (de 0.2) con un deslizador de un rango en `value`, de 0 a 100 (T069, M5): `field` es `desde`, `hasta` o
/// `suavidad` en uno de luminancia, y `amplitud` en uno de color; `mask` y `part`, la máscara y cuál de sus partes. Un extremo
/// se para en el otro. Lo que no exista, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_mask_range(
    edit_json: *const c_char,
    mask: i64,
    part: u32,
    field: *const c_char,
    value: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let campo = unsafe { arg_str(field, "field") }?;
        let id = u32::try_from(mask)
            .map_err(|_| Fail::Engine(cedar_engine::Error::InvalidEdit(format!("no hay máscara {mask}"))))?;
        let r = rangos::ajustar(&d, id, part as usize, campo, value)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(r).to_json());
        Ok(())
    })
}

/// El cuentagotas de los rangos (T069, M5): `edit_json` (de 0.2) con el color del punto (`x`, `y`) de la vista recortada, de 0
/// a 1, en un rango. `params_json` dice en cuál: `parte`, el de esa parte de la máscara elegida; `op` (`add`, `subtract` o
/// `intersect`), uno nuevo que se junta con ella; ninguno, una máscara nueva que se llama `name`. Uno nuevo es de `clase`,
/// `luminanceRange` o `colorRange`. Con `suma` (⇧) se añade a lo que hay: hasta cinco colores, o la luminancia ensanchada hasta
/// ese tono. `active` y `out_active`, como en `cedar_develop_mask`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_pick_range(
    s: *const CedarSession,
    edit_json: *const c_char,
    active: i64,
    x: f64,
    y: f64,
    params_json: *const c_char,
    out_json: *mut *mut c_char,
    out_active: *mut i64,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let d = develop_doc(edit_json)?;
        let p: serde_json::Value = serde_json::from_str(unsafe { arg_str(params_json, "params_json") }?)
            .map_err(|e| Fail::Engine(cedar_engine::Error::InvalidEdit(format!("params_json: {e}"))))?;
        let (r, id) = s.0.pick_range(&d, u32::try_from(active).ok(), x, y, &p)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(r).to_json());
        *unsafe { out(out_active, "out_active") }? = id.map_or(-1, i64::from);
        Ok(())
    })
}

/// `base_json` (de 0.2) con el recorte, la orientación y la geometría de `from_json` (de 0.2): el «antes» de una
/// comparación con el encuadre del revelado actual (I13.5, G3, DT047).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_with_geometry_of(
    base_json: *const c_char,
    from_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let (base, de) = (develop_doc(base_json)?, develop_doc(from_json)?);
        put_string(
            unsafe { out(out_json, "out_json") }?,
            Document::from(recorte::con_geometria_de(&base, &de)).to_json(),
        );
        Ok(())
    })
}

/// Un punto de la vista de la herramienta de recorte (`x`, `y` de 0 a 1 desde arriba a la izquierda) en coordenadas del
/// recorte (las de `crop.drag` y `crop.box`) con el ángulo `angle`, en JSON `[u, v]` (I13.5, G3, DT046).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_crop_point_json(
    edit_json: *const c_char,
    width: u32,
    height: u32,
    x: f64,
    y: f64,
    angle: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let p = recorte::al_recorte(width, height, &d.effective(), x, y, angle);
        put_string(unsafe { out(out_json, "out_json") }?, serde_json::to_string(&p).expect("números finitos"));
        Ok(())
    })
}

/// Las proporciones de recorte con nombre (las del panel de Lightcraft, en su orden, y detrás las de CedarLabs, T049), en
/// JSON: `[{"id": "2x3", "nombre": "2 × 3 / 4 × 6", "grupo": "Foto, papel y pantalla"}, …]`; el id es lo que se pasa como
/// `aspect` a `crop.aspect` (I13.5, G1), y el grupo, «» en las que van sueltas.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_crop_aspects_json(out_json: *mut *mut c_char, err: *mut *mut c_char) -> i32 {
    call(err, || {
        let v: Vec<serde_json::Value> = recorte::PROPORCIONES
            .iter()
            .map(|p| serde_json::json!({"id": p.id, "nombre": p.nombre, "grupo": p.grupo}))
            .collect();
        put_string(unsafe { out(out_json, "out_json") }?, serde_json::Value::Array(v).to_string());
        Ok(())
    })
}

/// Las guías de composición del recorte (las de Lightcraft, en el orden de su menú), en JSON: `[{"id", "nombre"}]`
/// (I13.5, G2, DT045).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_crop_guides_json(out_json: *mut *mut c_char, err: *mut *mut c_char) -> i32 {
    call(err, || {
        let v: Vec<serde_json::Value> =
            guias::GUIAS.iter().map(|(_, id, nombre)| serde_json::json!({"id": id, "nombre": nombre})).collect();
        put_string(unsafe { out(out_json, "out_json") }?, serde_json::Value::Array(v).to_string());
        Ok(())
    })
}

/// Las polilíneas de la guía `guide_id` (un id de `cedar_develop_crop_guides_json`) sobre un recorte de `width` × `height`
/// (en cualquier unidad), con la `orientation` de las asimétricas (0..4: el bit 0 refleja a lo ancho y el 1 a lo alto), en
/// JSON: `[[[u, v], …], …]`, con `u` y `v` de 0 a 1 en el recorte (I13.5, G2, DT045). Un id desconocido,
/// `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_crop_guide_paths_json(
    guide_id: *const c_char,
    orientation: u8,
    width: f64,
    height: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let id = unsafe { arg_str(guide_id, "guide_id") }?;
        let g = guias::guia(id)
            .ok_or_else(|| Fail::Engine(cedar_engine::Error::InvalidEdit(format!("guía desconocida «{id}»"))))?;
        let trazos = guias::trazos(g, orientation, width as f32, height as f32);
        let v: Vec<Vec<[f32; 2]>> = trazos.into_iter().map(|l| l.into_iter().map(|(u, v)| [u, v]).collect()).collect();
        put_string(unsafe { out(out_json, "out_json") }?, serde_json::to_string(&v).expect("números finitos"));
        Ok(())
    })
}

/// Los presets de fábrica de Lightcraft, en su orden y con nombre en español, en JSON:
/// `{"grupos": [{"id", "nombre"}], "presets": [{"id", "nombre", "grupo"}]}` (I13.2, D4, DT032).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_presets_json(out_json: *mut *mut c_char, err: *mut *mut c_char) -> i32 {
    call(err, || {
        put_string(unsafe { out(out_json, "out_json") }?, presets::presets_json());
        Ok(())
    })
}

/// Las recetas de cámara (T050), en JSON: `[{"id", "nombre", "preset", "camara", "resumen", "probada", "ajustes": [{"menu",
/// "nombre", "valor"}], "notas": […]}]`. `preset` es el id del preset de fábrica que la aplica a una foto
/// (`cedar_develop_with_preset`); `ajustes`, lo que se pone en la cámara, y `probada`, si se comparó con un JPEG suyo.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_camera_recipes_json(out_json: *mut *mut c_char, err: *mut *mut c_char) -> i32 {
    call(err, || {
        put_string(unsafe { out(out_json, "out_json") }?, recetas_camara::recetas_json());
        Ok(())
    })
}

/// `edit_json` (de 0.2) con el preset de fábrica `preset_id` (un id de `cedar_develop_presets_json`) aplicado al `amount`
/// por ciento (0–200), compuesto sobre su revelado como en Lightcraft; la interpretación no cambia. Un id desconocido o una
/// cantidad fuera de 0–200, `CEDAR_ERR_INVALID_EDIT` (I13.2, D4, DT032).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_with_preset(
    edit_json: *const c_char,
    preset_id: *const c_char,
    amount: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?.with_preset(unsafe { arg_str(preset_id, "preset_id") }?, amount)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// Lee un preset de Lightroom o de Camera Raw (`.xmp`, `.lrtemplate`, o una foto con sus ajustes dentro) del fichero `path`
/// (T047, DT077): `{"nombre", "grupo", "ajustes", "perdido", "deMascara"}`. `grupo` puede ser null; `ajustes` es un texto JSON,
/// el que recibe `cedar_develop_with_settings` o, si `deMascara` (T071, DT144), los valores de `mask.applyEffect`; `perdido`, lo
/// que el preset lleva y CedarLabs no trae. Un fichero sin ajustes que se entiendan es un error.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_lightroom_read(
    path: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let l = lightroom::leer_fichero(Path::new(unsafe { arg_str(path, "path") }?))?;
        let v = serde_json::json!({"nombre": l.nombre, "grupo": l.grupo, "ajustes": l.ajustes.to_string(),
            "perdido": l.perdido, "deMascara": l.de_mascara});
        put_string(unsafe { out(out_json, "out_json") }?, v.to_string());
        Ok(())
    })
}

/// `edit_json` (de 0.2) con los ajustes parciales `settings_json` (los de `cedar_develop_lightroom_read`) al `amount` por
/// ciento (0–200), compuestos como un preset de fábrica. Lo que es de la foto (conversión del negativo, recorte, máscaras) no
/// se acepta: `CEDAR_ERR_INVALID_EDIT` (T047, DT077).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_with_settings(
    edit_json: *const c_char,
    settings_json: *const c_char,
    amount: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let a = ajustes_json(settings_json)?;
        let d = develop_doc(edit_json)?.with_settings(&a, amount)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

fn ajustes_json(settings_json: *const c_char) -> Result<serde_json::Value, Fail> {
    let s = unsafe { arg_str(settings_json, "settings_json") }?;
    serde_json::from_str(s).map_err(|e| Fail::Engine(cedar_engine::Error::InvalidEdit(format!("ajustes: {e}"))))
}

fn preset_escrito(e: lightroom::PresetEscrito) -> String {
    serde_json::json!({"xmp": e.xmp, "noCaben": e.no_caben}).to_string()
}

/// Escribe un preset `.xmp` para Lightroom y Camera Raw (T047, DT077): `{"xmp", "noCaben"}`, con el texto del fichero y lo que
/// allí no existe. Sale de una sola fuente, y las otras dos van a NULL: `edit_json`, lo que un revelado de 0.2 cambia;
/// `preset_id`, un preset de fábrica; `settings_json`, unos ajustes parciales. Sin nada que exportar es un error.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_lightroom_write(
    name: *const c_char,
    group: *const c_char,
    edit_json: *const c_char,
    preset_id: *const c_char,
    settings_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let (nombre, grupo) = (unsafe { arg_str(name, "name") }?, unsafe { arg_str(group, "group") }?);
        let e = match (edit_json.is_null(), preset_id.is_null(), settings_json.is_null()) {
            (false, true, true) => lightroom::escribir_revelado(nombre, grupo, &*develop_doc(edit_json)?)?,
            (true, false, true) => {
                let id = unsafe { arg_str(preset_id, "preset_id") }?;
                let p = presets::preset(id)
                    .ok_or_else(|| cedar_engine::Error::InvalidEdit(format!("preset desconocido «{id}»")))?;
                lightroom::escribir(nombre, grupo, &presets::ajustes_de(p)?)?
            }
            (true, true, false) => lightroom::escribir(nombre, grupo, &ajustes_json(settings_json)?)?,
            _ => {
                return Err(Fail::Arg(
                    "hace falta una fuente, y sólo una: edit_json, preset_id o settings_json".into(),
                ));
            }
        };
        put_string(unsafe { out(out_json, "out_json") }?, preset_escrito(e));
        Ok(())
    })
}

/// El perfil y el tratamiento de un documento de 0.2, en JSON: `perfil`, `intensidad`, `tratamientoBn` (el interruptor),
/// `bn` (si se revela en blanco y negro), `bnPorPerfil` (lo pone el perfil: el interruptor no lo quita) y `mezclaBnNeutra`
/// (la mezcla B/N que se revela está a cero: los controles «sólo en color» no se ven). I13.2.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_look_json(
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        put_string(unsafe { out(out_json, "out_json") }?, d.look_json());
        Ok(())
    })
}

/// La interpretación de un documento de 0.2, en JSON: `material`, `asignado` (el perfil asignado al original, o nada) y
/// `avanzado` (la conversión del negativo). La app la pregunta varias veces por paso, y el documento entero puede llevar
/// cientos de kilobytes de trazos (T071).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_interpretation_json(
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let v = serde_json::json!({
            "material": d.interpretation.material,
            "asignado": d.interpretation.assign,
            "avanzado": d.negative_advanced(),
        });
        put_string(unsafe { out(out_json, "out_json") }?, json(&v)?);
        Ok(())
    })
}

fn control_conocido(id: &str) -> Result<&str, Fail> {
    if cedar_develop::inspector::es_control(id) {
        Ok(id)
    } else {
        Err(cedar_engine::Error::InvalidEdit(format!("control desconocido «{id}»")).into())
    }
}

/// El valor que enseña el inspector para el valor `value` del documento (la temperatura de una imagen no raw va de −100
/// a 100 sobre el «tal cual»; el resto, igual). Un control desconocido da `CEDAR_ERR_INVALID_EDIT` (I13.1).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_inspector_shown_value(
    control_id: *const c_char,
    value: f64,
    out_value: *mut f64,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let id = control_conocido(unsafe { arg_str(control_id, "control_id") }?)?;
        *unsafe { out(out_value, "out_value") }? = cedar_develop::inspector::presentado(id, value);
        Ok(())
    })
}

/// El valor del documento para lo que enseña el inspector (`shown`); el inverso de `cedar_inspector_shown_value`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_inspector_document_value(
    control_id: *const c_char,
    shown: f64,
    out_value: *mut f64,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let id = control_conocido(unsafe { arg_str(control_id, "control_id") }?)?;
        *unsafe { out(out_value, "out_value") }? = cedar_develop::inspector::del_documento(id, shown);
        Ok(())
    })
}

/// **Asigna** un perfil al original del documento (I12, DT025): sus números se leen como si fueran de ese espacio, sin
/// cambiarlos. `space`: el id de uno de los cinco espacios (`cedar_color_spaces_json`), o NULL o "" para volver al del
/// fichero. Las medidas del negativo y del velo se quitan, porque se hicieron con la lectura anterior. Un id desconocido
/// da `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_with_assigned_space(
    edit_json: *const c_char,
    space: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let sp = unsafe { arg_space_id(space, "space") }?.map(StandardSpace::parse).transpose()?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d.with_assign(sp)?).to_json());
        Ok(())
    })
}

/// Mide el negativo de la sesión (base, negro y blanco) dentro del recorte del documento, en el marco que deja `border`, la
/// fracción de cada lado que se ignora (la de los autores es 0,08), y devuelve el documento con la medida. Un documento
/// digital, o un recorte sin píxeles que medir, es un error.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_measure_negative(
    s: *const CedarSession,
    edit_json: *const c_char,
    border: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let d = develop_doc(edit_json)?;
        if !(0.0..0.5).contains(&border) {
            return Err(Fail::Arg(format!("border = {border}; entre 0 y 0,5")));
        }
        let d = s.0.measure_negative(&d, border)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// Los tonos de la conversión del negativo (de `lightcraft_film`), en el orden de su menú y con nombre en español, en
/// JSON: `[{"id", "nombre"}]` (I13.2, D7, DT033).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_negative_tones_json(out_json: *mut *mut c_char, err: *mut *mut c_char) -> i32 {
    call(err, || {
        let v: Vec<_> = TONOS.iter().map(|(id, nombre)| serde_json::json!({"id": id, "nombre": nombre})).collect();
        put_string(unsafe { out(out_json, "out_json") }?, serde_json::Value::Array(v).to_string());
        Ok(())
    })
}

/// `edit_json` (de 0.2) con el tono `tone` en la conversión del negativo (un id de `cedar_negative_tones_json`; actúa en
/// «Avanzada»). El del preset se guarda vacío. Sin conversión o un tono desconocido, `CEDAR_ERR_INVALID_EDIT` (D7).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_with_negative_tone(
    edit_json: *const c_char,
    tone: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?.with_negative_tone(unsafe { arg_str(tone, "tone") }?)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// Las listas de la conversión del negativo color (B1), en el orden de los menús de Lightcraft y con nombre en español,
/// en JSON: `{"presets": [{"id", "nombre"}], "aspectos": […], "balances": […]}`. El `id` es el que reciben
/// `cedar_develop_with_negative_choice` y `cedar_develop_negative_choices_json`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_negative_colour_lists_json(out_json: *mut *mut c_char, err: *mut *mut c_char) -> i32 {
    call(err, || {
        let par = |(id, nombre): (&str, &str)| serde_json::json!({"id": id, "nombre": nombre});
        let v = serde_json::json!({
            "presets": colour_presets().map(|p| par((p, colour_preset_name(p)))).collect::<Vec<_>>(),
            "aspectos": ASPECTOS.iter().copied().map(par).collect::<Vec<_>>(),
            "balances": BALANCES.iter().copied().map(par).collect::<Vec<_>>(),
        });
        put_string(unsafe { out(out_json, "out_json") }?, v.to_string());
        Ok(())
    })
}

/// `edit_json` (de 0.2) con una elección de la conversión de un negativo color (B1): `key` `preset`, `look` o `wb`, y
/// `value` un id de `cedar_negative_colour_lists_json`. El aspecto del preset y el balance «como se escaneó» se guardan
/// vacíos. Sin conversión, en un negativo B/N o con un id desconocido, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_with_negative_choice(
    edit_json: *const c_char,
    key: *const c_char,
    value: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let (k, v) = (unsafe { arg_str(key, "key") }?, unsafe { arg_str(value, "value") }?);
        let d = develop_doc(edit_json)?.with_negative_choice(k, v)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// `edit_json` (de 0.2) sin el punto gris elegido con el cuentagotas (B1). Sin conversión, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_without_negative_gray(
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?.without_negative_gray()?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// El cuentagotas del punto gris (B1): como `cedar_session_pick_negative_base`, y el color leído es lo que debe salir
/// gris. Sólo en un negativo color; si no, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_pick_negative_gray(
    s: *const CedarSession,
    edit_json: *const c_char,
    x: f64,
    y: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let d = s.0.pick_negative_gray(&*develop_doc(edit_json)?, x, y)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// Lo que la foto se pone sola (T079): `edit_json` (de 0.2) con lo que pide lo que hay dentro del recorte. `what`: `light` («Auto»:
/// la exposición y los tonos), `balance` (el balance de blancos), `fix` (los dos; el balance, sólo si hay una dominante clara; T100) o
/// `bw_mix` (la mezcla del blanco y negro, y la foto pasa a blanco y negro). Donde no se ofrece (los tres primeros, en un negativo),
/// `CEDAR_ERR_INVALID_EDIT` con el motivo.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_auto(
    s: *const CedarSession,
    edit_json: *const c_char,
    what: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let d = develop_doc(edit_json)?;
        let r = match unsafe { arg_str(what, "what") }? {
            "light" => s.0.auto_light(&d)?,
            "balance" => s.0.auto_balance(&d)?,
            "fix" => s.0.auto_fix(&d)?,
            "bw_mix" => s.0.auto_bw_mix(&d)?,
            otro => {
                return Err(Fail::Engine(cedar_engine::Error::InvalidEdit(format!(
                    "no hay nada automático que se llame «{otro}»"
                ))));
            }
        };
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(r).to_json());
        Ok(())
    })
}

/// El cuentagotas del balance de blancos (T079): lo que hay alrededor del punto (`x`, `y`) de la vista, de 0 a 1, sale gris.
/// `out_rest`, cuánto color le queda (de 0 a 1) si la dominante no cabía en los topes, o -1 si cabía. Quemado, casi negro o sin
/// un color que domine, `CEDAR_ERR_INVALID_EDIT` con el motivo. `part` (T095), el lado del cuadro que mide, en lados largos de la
/// foto (de 0,002 a 0,04), o 0, el de siempre.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_pick_balance(
    s: *const CedarSession,
    edit_json: *const c_char,
    x: f64,
    y: f64,
    part: f64,
    out_json: *mut *mut c_char,
    out_rest: *mut f64,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let b = s.0.pick_balance_sized(&*develop_doc(edit_json)?, x, y, part)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(b.documento).to_json());
        *unsafe { out(out_rest, "out_rest") }? = b.resto.unwrap_or(-1.0);
        Ok(())
    })
}

/// Los píxeles que tiene de lado el cuadro que mide el cuentagotas del balance con ese `part` (T095).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_balance_side(
    s: *const CedarSession,
    part: f64,
    out_side: *mut u32,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        *unsafe { out(out_side, "out_side") }? = s.0.balance_side(part)?;
        Ok(())
    })
}

/// `edit_json` (de 0.2) con una orden de Lightcraft sobre la curva de tonos (T080): `develop.curve` (`{channel, points}`),
/// `curve.reset` (`{channel}`) o `curve.applyPreset` (`{name}`). Una curva recta se guarda sin puntos.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_curve(
    edit_json: *const c_char,
    command: *const c_char,
    params_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let orden = unsafe { arg_str(command, "command") }?;
        let p: serde_json::Value = serde_json::from_str(unsafe { arg_str(params_json, "params_json") }?)
            .map_err(|e| Fail::Engine(cedar_engine::Error::InvalidEdit(format!("params_json: {e}"))))?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(curva::aplicar(&d, orden, &p)?).to_json());
        Ok(())
    })
}

/// La curva de tonos de `edit_json` (de 0.2) para dibujarla (T080), en JSON: `canales` (los que se ofrecen: `id`, `puntos` y
/// `linea`, pares de 0 a 1 que se unen por rectas y son lo que aplica el revelado), `zonas` (la de los cuatro deslizadores, o
/// `null` si están a cero) y `hecha` (el nombre de la curva hecha que lleva, o `null`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_curve_json(
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        put_string(unsafe { out(out_json, "out_json") }?, curva::vista_json(&d));
        Ok(())
    })
}

/// Cuántos píxeles de la foto (a 256 de lado, dentro del recorte) entran en cada uno de los 256 niveles de la curva `channel`
/// (T080). `out_counts`, 256 números.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_curve_histogram(
    s: *const CedarSession,
    edit_json: *const c_char,
    channel: *const c_char,
    out_counts: *mut u32,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let h = s.0.curve_histogram(&*develop_doc(edit_json)?, unsafe { arg_str(channel, "channel") }?)?;
        unsafe { out(out_counts, "out_counts") }?;
        // SAFETY: no es nulo, y quien llama da sitio para 256.
        unsafe { std::slice::from_raw_parts_mut(out_counts, 256) }.copy_from_slice(&h);
        Ok(())
    })
}

/// Por qué sitio de la curva `channel`, de 0 a 1, entra lo que hay en el punto (`x`, `y`) de la vista, de 0 a 1 (T080).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_curve_input(
    s: *const CedarSession,
    edit_json: *const c_char,
    channel: *const c_char,
    x: f64,
    y: f64,
    out_input: *mut f64,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        *unsafe { out(out_input, "out_input") }? =
            s.0.curve_input(&*develop_doc(edit_json)?, unsafe { arg_str(channel, "channel") }?, x, y)?;
        Ok(())
    })
}

/// `edit_json` (de 0.2) con una orden de Lightcraft sobre el color (T081): `pointColor.pick` (`{lum, chroma, hue}`, lo que da
/// `cedar_session_color_at`), `pointColor.delete` (`{index}`) o `develop.targeted` (`{target, lum, chroma, hue, delta}`, con `target`
/// `hue`, `sat` o `lum`). Lo que no se puede, `CEDAR_ERR_INVALID_EDIT` con el motivo para enseñarlo.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_color(
    edit_json: *const c_char,
    command: *const c_char,
    params_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let orden = unsafe { arg_str(command, "command") }?;
        let p: serde_json::Value = serde_json::from_str(unsafe { arg_str(params_json, "params_json") }?)
            .map_err(|e| Fail::Engine(cedar_engine::Error::InvalidEdit(format!("params_json: {e}"))))?;
        put_string(
            unsafe { out(out_json, "out_json") }?,
            Document::from(color_punto::aplicar(&d, orden, &p)?).to_json(),
        );
        Ok(())
    })
}

/// Los colores cogidos de `edit_json` (de 0.2) para dibujarlos (T081), en JSON: `puntos` (`color`, el cogido, y `queda`, en qué se
/// convierte, en sRGB de 0 a 1; `neutro`; y `controles`, como los de `cedar_develop_inspector_json`), `maximo`, y `motivo` (por qué
/// ahora no actúan, o `null`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_point_colors_json(
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        put_string(unsafe { out(out_json, "out_json") }?, color_punto::vista_json(&d));
        Ok(())
    })
}

/// El color que hay en el punto (`x`, `y`) de la vista, de 0 a 1, donde actúa la herramienta (T081): `target` `point`, el que
/// recibiría un color por punto nuevo; `hue`, `sat` o `lum`, el que recibe la mezcla de color. En JSON: `lum`, `chroma`, `hue` (OkLCh,
/// en grados) y `bandas` (`id` y `peso`, de 0 a 1: los deslizadores que mueve arrastrar ahí; vacía con `point`). Arrastrar sobre un
/// gris, `CEDAR_ERR_INVALID_EDIT` con el motivo.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_color_at(
    s: *const CedarSession,
    edit_json: *const c_char,
    target: *const c_char,
    x: f64,
    y: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let d = develop_doc(edit_json)?;
        let que = unsafe { arg_str(target, "target") }?;
        let punto = que == "point";
        let etapa = if punto { color_punto::Etapa::Punto } else { color_punto::Etapa::Mezclador };
        let color = s.0.color_at(&d, x, y, etapa)?;
        let bandas = if punto { Vec::new() } else { color_punto::bandas(&d, que, color)? };
        let mut j = color.json();
        j["bandas"] = bandas.iter().map(|(id, peso)| serde_json::json!({"id": id, "peso": peso})).collect();
        put_string(unsafe { out(out_json, "out_json") }?, j.to_string());
        Ok(())
    })
}

/// `edit_json` (de 0.2) con el balance de blancos de la cámara, o del escaneo (T079).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_balance_as_shot(
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = automatico::balance_original(&*develop_doc(edit_json)?)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// `to_json` (de 0.2) con sólo una parte, `amount` de 0 a 1, de lo que su balance de blancos cambia desde el de `from_json` (T079).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_balance_partial(
    from_json: *const c_char,
    to_json: *const c_char,
    amount: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = automatico::balance_parcial(&*develop_doc(from_json)?, &*develop_doc(to_json)?, amount)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// El juicio de un técnico de laboratorio sobre un negativo color (0.6, DT086): `{"lectura", "hallazgos": [{"id", "titulo",
/// "detalle", "arregla"}], "propone", "preset"}`. `propone`, si `cedar_session_lab_print` la mejora; `preset`, si además
/// pondría el preset «Noritsu». No cambia nada. En otro material, o si no se ve la base de la película,
/// `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_judge_negative(
    s: *const CedarSession,
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let j = s.0.judge_negative(&*develop_doc(edit_json)?)?;
        put_string(unsafe { out(out_json, "out_json") }?, serde_json::to_string(&j).expect("el juicio se serializa"));
        Ok(())
    })
}

/// `edit_json` con la copia que haría un laboratorio (0.6, DT086): la conversión con su medida y los controles del negativo a
/// cero y, si la foto no tenía un aspecto, el preset «Noritsu». Lo demás se queda. Los errores, los de
/// `cedar_session_judge_negative`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_lab_print(
    s: *const CedarSession,
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let d = s.0.with_lab_print(&*develop_doc(edit_json)?)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// Las motas y pelusas que se ven dentro del recorte de `edit_json` (0.5, DT085), de la que más lo parece a la que menos:
/// `[{"puntos", "radio", "vista", "radio_vista", "pico", "nota"}]`. `vista` son los puntos del trazo de 0 a 1 desde arriba a
/// la izquierda de la vista, y `radio_vista` va en anchos de la vista; `puntos` y `radio` son los que recibe
/// `cedar_session_remove_dust`. `sensitivity`, de 0 a 100. No cambia nada. En una foto digital, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_find_dust(
    s: *const CedarSession,
    edit_json: *const c_char,
    sensitivity: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let m = s.0.find_dust(&*develop_doc(edit_json)?, sensitivity)?;
        put_string(unsafe { out(out_json, "out_json") }?, serde_json::to_string(&m).expect("las motas se serializan"));
        Ok(())
    })
}

/// `edit_json` con las motas de `dust_json` (todas o parte de las de `cedar_session_find_dust`) quitadas: cada una, un
/// retoque con su origen (0.5, DT085).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_remove_dust(
    s: *const CedarSession,
    edit_json: *const c_char,
    dust_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let motas: Vec<cedar_develop::retoque::Mota> =
            serde_json::from_str(unsafe { arg_str(dust_json, "dust_json") }?)
                .map_err(|e| cedar_engine::Error::InvalidEdit(format!("las motas no se entienden: {e}")))?;
        let d = s.0.remove_dust(&*develop_doc(edit_json)?, &motas)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// Un clic o un arrastre de la herramienta de retocar (0.5, DT085). `points_json`, `[[x, y], …]` de 0 a 1 desde arriba a la
/// izquierda de la vista; `radius`, en anchos de la vista. Con un solo punto sobre una mota de una película, se quita la mota
/// entera, con su trazo; si no, lo marcado.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_retouch(
    s: *const CedarSession,
    edit_json: *const c_char,
    points_json: *const c_char,
    radius: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let puntos: Vec<[f64; 2]> = serde_json::from_str(unsafe { arg_str(points_json, "points_json") }?)
            .map_err(|e| cedar_engine::Error::InvalidEdit(format!("los puntos no se entienden: {e}")))?;
        let d = s.0.retouch(&*develop_doc(edit_json)?, &puntos, radius)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// Los retoques de `edit_json` donde se ven, en su orden, con la forma de `cedar_session_find_dust` (0.5, DT085).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_retouches_json(
    s: *const CedarSession,
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let m = s.0.retouches(&*develop_doc(edit_json)?)?;
        put_string(
            unsafe { out(out_json, "out_json") }?,
            serde_json::to_string(&m).expect("los retoques se serializan"),
        );
        Ok(())
    })
}

/// `edit_json` sin el retoque `index` (el de `cedar_session_retouches_json`), o sin ninguno si es negativo (0.5, DT085). Un
/// índice que no existe, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_without_retouch(
    edit_json: *const c_char,
    index: i32,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = cedar_develop::retoque::sin(&*develop_doc(edit_json)?, usize::try_from(index).ok())?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// «Medir» de la conversión de un negativo color (B1): `neutral` distinto de 0, la media de la escena gris; 0, la escena
/// con su color. Cambiarlo vuelve a medir el escaneo, como en Lightcraft. Sin un negativo color, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_negative_balance(
    s: *const CedarSession,
    edit_json: *const c_char,
    neutral: i32,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let d = s.0.with_negative_balance(&*develop_doc(edit_json)?, neutral != 0)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// Las elecciones de la conversión avanzada de un documento de 0.2, en JSON: `tono` (el que convierte: el elegido o el
/// del preset), `base` y `gris` (los elegidos con el cuentagotas, `[r, g, b]` en sRGB lineal), y en un negativo color
/// (B1) `preset`, `aspecto`, `balance` (los ids que convierten: los elegidos o los del preset) y `neutro` («Medir»);
/// `null` sin conversión o sin elegir. `opaco` (siempre, `true` o `false`): la medida cogió algo que no es película, como el
/// portanegativos, y hay que recortar y volver a medir (T041).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_negative_choices_json(
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?;
        let n = d.interpretation.negative.as_ref();
        let (base, gris) = (n.and_then(|n| n.base), n.and_then(|n| n.gray));
        let color = d.interpretation.material == Material::NegativeColour;
        let elecciones = d.negative_choices().filter(|_| color);
        let v = serde_json::json!({
            "tono": d.negative_tone(),
            "base": base,
            "gris": gris,
            "preset": elecciones.map(|e| e.0),
            "aspecto": elecciones.map(|e| e.1),
            "balance": elecciones.map(|e| e.2),
            "neutro": n.filter(|_| color).map(|n| n.measure_neutral),
            "opaco": d.measured_opaque(),
        });
        put_string(unsafe { out(out_json, "out_json") }?, v.to_string());
        Ok(())
    })
}

/// `edit_json` (de 0.2) sin la base elegida con el cuentagotas: vuelve a la medida. Sin conversión,
/// `CEDAR_ERR_INVALID_EDIT` (D7).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_develop_without_negative_base(
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = develop_doc(edit_json)?.without_negative_base()?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// El cuentagotas de la base (I13.2, D7, DT033): el color del escaneo alrededor del punto (`x`, `y`) de la vista (de 0 a
/// 1, con el recorte y la orientación del documento) es la base de la película; la conversión pasa a «Avanzada» y, sin
/// medida, se mide antes. Un documento sin conversión o un punto que no es un número, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_pick_negative_base(
    s: *const CedarSession,
    edit_json: *const c_char,
    x: f64,
    y: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let d = s.0.pick_negative_base(&*develop_doc(edit_json)?, x, y)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// Mide el velo de una diapositiva (el negro de cada canal, en la montura: la franja de `border` de cada lado) y devuelve
/// el documento con la medida, que el revelado resta antes de Lightcraft (DT024). Si la franja no es oscura y uniforme, o
/// el documento no es una diapositiva, es un error que lo dice.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_measure_slide(
    s: *const CedarSession,
    edit_json: *const c_char,
    border: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let d = develop_doc(edit_json)?;
        if !(border > 0.0 && border < 0.5) {
            return Err(Fail::Arg(format!("border = {border}; entre 0 y 0,5")));
        }
        let d = s.0.measure_slide(&d, border)?;
        put_string(unsafe { out(out_json, "out_json") }?, Document::from(d).to_json());
        Ok(())
    })
}

/// El «Auto» del ángulo (I13.5, G4, DT048; `crop.autoStraighten` de Lightcraft): analiza la foto de la sesión con
/// `edit_json` (de 0.2) y devuelve `{"doc": …, "angle": a}`, el documento con el ángulo de recorte que nivela el horizonte
/// o las verticales (acotado a ±45° y redondeado a centésimas en el recorte) y ese ángulo en grados; sin líneas en que
/// fiarse, `"angle": null` y el mismo documento.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_auto_straighten(
    s: *const CedarSession,
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let d = develop_doc(edit_json)?;
        let (d, angulo) = s.0.auto_enderezar(&d)?;
        let v = serde_json::json!({"doc": serde_json::from_str::<serde_json::Value>(&Document::from(d).to_json()).expect("json"), "angle": angulo});
        put_string(unsafe { out(out_json, "out_json") }?, v.to_string());
        Ok(())
    })
}

/// «Recortar al fotograma» (T097): busca el fotograma de 35 mm en el escaneo de un negativo con margen y devuelve
/// `{"doc": …, "reason": null}`, el documento con el recorte y el giro que lo dejan solo y el negativo vuelto a medir dentro. Si no se
/// ve con seguridad, el mismo documento y por qué: `sin_base` (no hay película sin exponer a la vista), `sin_borde` (nada que quitar)
/// o `no_cuadra` (lo que queda dentro no mide lo que un fotograma de 35 mm). Otro material, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_crop_to_frame(
    s: *const CedarSession,
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let d = develop_doc(edit_json)?;
        let (d, motivo) = match s.0.crop_to_frame(&d)? {
            Ok(d) => (Document::from(d), None),
            Err(m) => (Document::from(Develop::clone(&d)), Some(m)),
        };
        let v = serde_json::json!({"doc": serde_json::from_str::<serde_json::Value>(&d.to_json()).expect("json"), "reason": motivo});
        put_string(unsafe { out(out_json, "out_json") }?, v.to_string());
        Ok(())
    })
}

/// La corrección de perspectiva (I13.5, G4, DT048; `geometry.upright` de Lightcraft): `params_json` es
/// `{"mode": "off"|"auto"|"level"|"vertical"|"full"|"guided"}` (sin modo, `auto`). Devuelve `{"doc": …, "mode", "transform",
/// "note", "nota"}`: el documento con la corrección guardada (con «Restringir al recorte», el recorte reencajado), la
/// transformación hallada (`null` sin corrección), y si el modo corrigió menos de lo que dice, por qué, en inglés
/// (`note`, la de Lightcraft) y en español (`nota`, la que enseña la app). Un modo desconocido, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_upright(
    s: *const CedarSession,
    edit_json: *const c_char,
    params_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let d = develop_doc(edit_json)?;
        let p: serde_json::Value = serde_json::from_str(unsafe { arg_str(params_json, "params_json") }?)
            .map_err(|e| Fail::Engine(cedar_engine::Error::InvalidEdit(format!("params_json: {e}"))))?;
        let r = s.0.perspectiva(&d, &p)?;
        let mut v = r.to_json();
        v["doc"] = serde_json::from_str(&Document::from(r.doc).to_json()).expect("json");
        put_string(unsafe { out(out_json, "out_json") }?, v.to_string());
        Ok(())
    })
}

/// El mapa de lo no capturado de un documento del proceso 2, al tamaño de un render de `max_side` (0, el original): un
/// byte por píxel con un `CEDAR_CAPTURE_*` (un canal de 8 bits, sin perfil: no es una imagen de color), y en JSON el
/// tamaño y cuántos píxeles hay de cada código. El búfer se libera con `cedar_buffer_free`. Con recorte, giro,
/// perspectiva, orientación u óptica que deforma, el original pasa por la misma transformación que el revelado (I13.5, G5).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_capture_map(
    s: *const CedarSession,
    edit_json: *const c_char,
    max_side: u32,
    out_buffer: *mut CedarImageBuffer,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let o = unsafe { out(out_buffer, "out_buffer") }?;
        let oj = unsafe { out(out_json, "out_json") }?;
        let doc = unsafe { edit_doc(edit_json) }?;
        let m = s.0.capture_map(&doc, max_side)?;
        let resumen = json(&m)?;
        let mapa =
            Arc::new(RenderBuffer { width: m.width, height: m.height, channels: 1, data: RenderData::U8(m.codes) });
        let RenderData::U8(v) = &mapa.data else { unreachable!("se acaba de crear con U8") };
        let (data, len) = (v.as_ptr(), v.len());
        *o = CedarImageBuffer {
            width: m.width,
            height: m.height,
            channels: 1,
            bits_per_component: 8,
            bytes_per_row: m.width as usize,
            data,
            len,
            icc: ptr::null(),
            icc_len: 0,
            owner: Box::into_raw(Box::new(mapa)) as *mut std::ffi::c_void,
        };
        put_string(oj, resumen);
        Ok(())
    })
}

// ── Cancelación ─────────────────────────────────────────────────────────────────────────────────────────────────────

#[unsafe(no_mangle)]
pub extern "C" fn cedar_cancel_new() -> *mut CedarCancel {
    Box::into_raw(Box::new(CedarCancel(AtomicBool::new(false))))
}

/// Pide cancelar: las llamadas que la usan acaban con `CEDAR_ERR_CANCELLED` en la siguiente banda de filas.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_cancel_request(c: *const CedarCancel) {
    // SAFETY: puntero de `cedar_cancel_new`, vivo.
    if let Some(c) = unsafe { c.as_ref() } {
        c.0.store(true, Ordering::Relaxed);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_cancel_free(c: *mut CedarCancel) {
    if !c.is_null() {
        // SAFETY: puntero de `cedar_cancel_new`, que ninguna llamada en curso usa ya.
        drop(unsafe { Box::from_raw(c) });
    }
}

// ── El borrador de un arrastre y la GPU (I13.6, F4) ─────────────────────────────────────────────────────────────────

/// El tamaño del borrador de los arrastres de deslizador: `EscalaArrastre`, el `DragScale` de Lightcraft. Uno por visor.
pub struct CedarDragScale(std::sync::Mutex<cedar_develop::arrastre::EscalaArrastre>);

#[unsafe(no_mangle)]
pub extern "C" fn cedar_drag_scale_new() -> *mut CedarDragScale {
    Box::into_raw(Box::new(CedarDragScale(std::sync::Mutex::new(Default::default()))))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_drag_scale_free(d: *mut CedarDragScale) {
    if !d.is_null() {
        // SAFETY: puntero de `cedar_drag_scale_new`, que ninguna llamada en curso usa ya.
        drop(unsafe { Box::from_raw(d) });
    }
}

/// La escala del borrador de este paso de un arrastre (`*out_scale`): 1 (tamaño completo) o 0,6; con `control` NULL no hay
/// arrastre (acaba el que hubiera) y sale 0. `gpu` ≠ 0 si la GPU dibuja la vista; `shown`, la clave del revelado en
/// pantalla, o negativa si no hay; `now`, un reloj en segundos.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_drag_scale_scale(
    d: *const CedarDragScale,
    photo: u64,
    control: *const c_char,
    gpu: i32,
    shown: i64,
    now: f64,
    out_scale: *mut f32,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = unsafe { arg_ref(d, "drag_scale") }?;
        let control = if control.is_null() { None } else { Some(unsafe { arg_str(control, "control") }?) };
        let mut e = d.0.lock().map_err(|_| Fail::Arg("drag_scale envenenado".into()))?;
        let s = e.escala(control.map(|c| (photo, c)), gpu != 0, u64::try_from(shown).ok(), now);
        // SAFETY: el llamador da un `float` escribible.
        *unsafe { out(out_scale, "out_scale") }? = s.unwrap_or(0.0);
        Ok(())
    })
}

/// Un borrador que llegó a la pantalla: `key` lo identifica y `render_ms` es lo que tardó; `frame_ms`, el fotograma que lo
/// enseñó (no finito = sin esa medida, que para la cuenta es lo mismo).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_drag_scale_observe(
    d: *const CedarDragScale,
    key: u64,
    render_ms: f64,
    frame_ms: f64,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let d = unsafe { arg_ref(d, "drag_scale") }?;
        let mut e = d.0.lock().map_err(|_| Fail::Arg("drag_scale envenenado".into()))?;
        e.observar(key, render_ms, frame_ms.is_finite().then_some(frame_ms));
        Ok(())
    })
}

/// El lado mayor (px) del borrador de un paso de arrastre (T038, la regla de Lightcraft, `arrastre::lado_borrador`): con la
/// foto dibujada a `drawn` px en un lienzo de `canvas` px (lados mayores, en píxeles físicos), `native` el lado mayor de la
/// foto y `scale` la de `cedar_drag_scale_scale` (1 o 0,6). Al tamaño dibujado, sin pasar del lienzo, en pasos de 64, sin
/// pasar del nativo ni de 2560; cualquier número sirve (no finitos y negativos incluidos).
#[unsafe(no_mangle)]
pub extern "C" fn cedar_draft_edge(drawn: f32, canvas: f32, native: u32, scale: f32) -> u32 {
    let lado = cedar_develop::arrastre::lado_borrador(drawn, canvas, native as usize, scale);
    u32::try_from(lado).unwrap_or(u32::MAX)
}

/// Crea el dispositivo de la GPU y compila sus núcleos en otro hilo (el `warm_up` de Lightcraft); vuelve al momento. La
/// app lo llama al arrancar, para que la primera vista no espere a crearlo.
#[unsafe(no_mangle)]
pub extern "C" fn cedar_gpu_prepare() {
    let _ = catch_unwind(cedar_develop::preparar_gpu);
}

/// El proceso va a acabar: nada nuevo a la GPU, y espera hasta `timeout_ms` a lo que está dentro del driver (y a un
/// `cedar_gpu_prepare` en curso, hasta 30 s). 1 si no queda nada dentro; 0 si venció el plazo. La app lo llama al salir
/// (Lightcraft #620: salir con trabajo dentro del driver revienta allí). Sin vuelta atrás: después, todo va por la CPU.
#[unsafe(no_mangle)]
pub extern "C" fn cedar_gpu_shutdown(timeout_ms: u64) -> i32 {
    catch_unwind(|| cedar_develop::cerrar_gpu(std::time::Duration::from_millis(timeout_ms))).map_or(0, i32::from)
}

// ── Progreso de un lote (I13.4, X5) ─────────────────────────────────────────────────────────────────────────────

/// Cuántas fotos de un lote van hechas y cuántas son: el lote las escribe y la app las lee mientras corre (desde otro
/// hilo).
pub struct CedarProgress {
    done: AtomicU64,
    total: AtomicU64,
}

#[unsafe(no_mangle)]
pub extern "C" fn cedar_progress_new() -> *mut CedarProgress {
    Box::into_raw(Box::new(CedarProgress { done: AtomicU64::new(0), total: AtomicU64::new(0) }))
}

/// Lee las hechas y el total (0 y 0 antes de empezar). Cualquier puntero de salida puede ser NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_progress_get(p: *const CedarProgress, out_done: *mut u64, out_total: *mut u64) {
    // SAFETY: puntero de `cedar_progress_new`, vivo; las salidas, NULL o escribibles.
    if let Some(p) = unsafe { p.as_ref() } {
        if let Some(d) = unsafe { out_done.as_mut() } {
            *d = p.done.load(Ordering::Relaxed);
        }
        if let Some(t) = unsafe { out_total.as_mut() } {
            *t = p.total.load(Ordering::Relaxed);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_progress_free(p: *mut CedarProgress) {
    if !p.is_null() {
        // SAFETY: puntero de `cedar_progress_new`, que ninguna llamada en curso usa ya.
        drop(unsafe { Box::from_raw(p) });
    }
}

/// La petición de `cedar_export_batch`.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PeticionLote {
    items: Vec<FotoLote>,
    #[serde(default)]
    dir: std::path::PathBuf,
    recipe: serde_json::Value,
    #[serde(default)]
    conflict: Conflict,
    #[serde(default)]
    protect: Vec<std::path::PathBuf>,
    #[serde(default)]
    lanes: Option<usize>,
    #[serde(default)]
    now: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FotoLote {
    source: std::path::PathBuf,
    document: serde_json::Value,
    #[serde(default)]
    film: Option<CarreteLote>,
    #[serde(default)]
    info: Option<cedar_develop::datos::Datos>,
}

/// El carrete de una foto del lote, para `{carrete}`, `{fotograma}` y `{emulsion}` (X8).
#[derive(serde::Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct CarreteLote {
    #[serde(default)]
    roll: String,
    #[serde(default)]
    frame: Option<i64>,
    #[serde(default)]
    emulsion: String,
}

/// Exporta por lotes (I13.4, X5, DT039; X8, DT042): `request_json` es `{"items": [{"source": ruta del original,
/// "document": su documento, "film": {"roll", "frame", "emulsion"} si está en un carrete, "info": lo escrito a mano de ella
/// (T018: `title`, `caption`, `artist`, `copyright`, `captured`, `camera` y `lens`, los que haya)}], "dir": carpeta, "recipe":
/// parámetros de una receta de exportación, "conflict": "unique" | "overwrite" | "skip", "protect": [originales sobre los
/// que no escribir además de los del lote], "lanes": null o un número, "now": la hora local del lote en ISO 8601}` (`film`,
/// `conflict`, `protect`, `lanes` y `now`, opcionales; sin `now`, la del reloj; `dir`, opcional si la receta exporta junto
/// al original). Devuelve en `out_report_json` el informe del lote: `{"entries": [{"source", y "exported": informe
/// | "skipped": {"path"} | "failed": {"error", "code"} | "cancelled": {}}], "lanes", "peak", "cancelled"}`, uno por foto y
/// en orden; un fallo de una foto no es un error de la llamada. `cancel` y `progress` pueden ser NULL. Una petición mal
/// formada da `CEDAR_ERR_INVALID_ARGUMENT`; una receta o un documento que el motor no admite, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_export_batch(
    request_json: *const c_char,
    cancel: *const CedarCancel,
    progress: *const CedarProgress,
    out_report_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let p: PeticionLote = serde_json::from_str(unsafe { arg_str(request_json, "request_json") }?)
            .map_err(|e| Fail::Arg(format!("petición de lote: {e}")))?;
        let o = unsafe { out(out_report_json, "out_report_json") }?;
        let settings = ExportSettings::from_params(&p.recipe)
            .map_err(|e| cedar_engine::Error::InvalidEdit(format!("receta de exportación: {e}")))?;
        let mut films = Vec::with_capacity(p.items.len());
        let mut datos = Vec::with_capacity(p.items.len());
        let items = p
            .items
            .into_iter()
            .map(|f| {
                let c = f.film.unwrap_or_default();
                films.push(Film { roll: c.roll, frame: c.frame, emulsion: c.emulsion });
                datos.push(f.info.unwrap_or_default().limpios()?);
                Ok(BatchItem { source: f.source, document: Document::from_json(&f.document.to_string())? })
            })
            .collect::<Result<Vec<_>, Fail>>()?;
        // SAFETY: si no es NULL, lo creó `cedar_progress_new` y la app lo mantiene vivo durante la llamada.
        let prog = unsafe { progress.as_ref() };
        if let Some(pr) = prog {
            pr.done.store(0, Ordering::Relaxed);
            pr.total.store(items.len() as u64, Ordering::Relaxed);
        }
        let b = Batch {
            items: &items,
            dir: &p.dir,
            settings: &settings,
            conflict: p.conflict,
            protect: &p.protect,
            lanes: p.lanes,
        };
        let x = BatchExtras { films: &films, datos: &datos, now: p.now.as_deref() };
        let rep = export_batch_with(&b, &x, cancel_flag(cancel), &mut |hechas, _| {
            if let Some(pr) = prog {
                pr.done.store(hechas as u64, Ordering::Relaxed);
            }
        })?;
        put_string(o, json(&rep)?);
        Ok(())
    })
}

// ── Sesión ──────────────────────────────────────────────────────────────────────────────────────────────────────────

/// Abre una imagen (TIFF, JPEG, PNG o el RAW de una cámara). El original sólo se lee.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_open(
    path: *const c_char,
    out_session: *mut *mut CedarSession,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let o = unsafe { out(out_session, "out_session") }?;
        *o = ptr::null_mut();
        let s = Session::open(unsafe { arg_path(path, "path") }?)?;
        *o = Box::into_raw(Box::new(CedarSession(s)));
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_free(s: *mut CedarSession) {
    if !s.is_null() {
        // SAFETY: puntero de `cedar_session_open`, que ninguna llamada en curso usa ya.
        drop(unsafe { Box::from_raw(s) });
    }
}

/// Información de la imagen en JSON: dimensiones, formato, huella, perfil, origen del color y avisos.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_info_json(
    s: *const CedarSession,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        put_string(unsafe { out(out_json, "out_json") }?, json(&s.0.info())?);
        Ok(())
    })
}

/// Perfil ICC de la imagen (el incrustado o el asignado). Prestado: vive lo que viva la sesión; no se libera.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_icc(
    s: *const CedarSession,
    out_data: *mut *const u8,
    out_len: *mut usize,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let icc = s.0.icc();
        *unsafe { out(out_data, "out_data") }? = icc.as_ptr();
        *unsafe { out(out_len, "out_len") }? = icc.len();
        Ok(())
    })
}

/// Contadores de la caché del grafo, en JSON (para las pruebas y el diagnóstico).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_stats_json(
    s: *const CedarSession,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        put_string(unsafe { out(out_json, "out_json") }?, json(&s.0.stats())?);
        Ok(())
    })
}

/// La vista de 8 bits del revelado de 0.2 por la GPU (`on` ≠ 0) o por la CPU (I13.6, F2, DT051). Apagado al abrir; la
/// exportación va siempre por la CPU. Si la GPU no puede con una vista, la hace la CPU y `cedar_session_stats_json` dice por
/// qué (`gpu_fallback`) y cuántas hizo la GPU (`gpu_renders`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_set_gpu(s: *const CedarSession, on: i32, err: *mut *mut c_char) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        s.0.set_gpu(on != 0);
        Ok(())
    })
}

/// Revela la imagen con el documento de edición (esquema 1 o 2; `NULL` = neutro del proceso 1). `max_side` 0 =
/// resolución completa; `bits` 8 o 16. El búfer trae el perfil ICC de sus píxeles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_render(
    s: *const CedarSession,
    edit_json: *const c_char,
    max_side: u32,
    bits: u32,
    clip_overlay: bool,
    cancel: *const CedarCancel,
    out_buffer: *mut CedarImageBuffer,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let o = unsafe { out(out_buffer, "out_buffer") }?;
        if bits != 8 && bits != 16 {
            return Err(Fail::Arg(format!("bits = {bits}; sólo 8 o 16")));
        }
        let doc = unsafe { edit_doc(edit_json) }?;
        let r =
            s.0.render_view(&doc, RenderRequest { max_side, bits: bits as u8, clip_overlay }, cancel_flag(cancel))?;
        empaquetar(r, o);
        Ok(())
    })
}

/// Un revelado en el búfer de la frontera: los píxeles pasan a ser del búfer (los suelta `cedar_image_buffer_free`), el
/// perfil sigue siendo de la sesión.
fn empaquetar(r: cedar_develop::sesion::SharedView<'_>, o: &mut CedarImageBuffer) {
    let (icc, icc_len) = (r.icc.as_ptr(), r.icc.len());
    let buf = r.buffer;
    let (data, len, bpc) = match &buf.data {
        RenderData::U8(v) => (v.as_ptr(), v.len(), 8u32),
        RenderData::U16(v) => (v.as_ptr() as *const u8, v.len() * 2, 16u32),
    };
    *o = CedarImageBuffer {
        width: buf.width,
        height: buf.height,
        channels: buf.channels as u32,
        bits_per_component: bpc,
        bytes_per_row: buf.width as usize * buf.channels as usize * (bpc as usize / 8),
        data,
        len,
        icc,
        icc_len,
        // Compartido: la sesión puede guardarlo hasta contar su histograma (T043). Nadie lo escribe.
        owner: Box::into_raw(Box::new(buf)) as *mut std::ffi::c_void,
    };
}

/// La vista de la herramienta de recorte (I13.5, G3, DT046): la foto entera, orientada y volteada, sin el recorte de
/// `edit_json` (de 0.2) ni su ángulo, a 8 bits en el espacio de la vista; `max_side` 0 = resolución completa. Un documento
/// de 0.1, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_render_uncropped(
    s: *const CedarSession,
    edit_json: *const c_char,
    max_side: u32,
    cancel: *const CedarCancel,
    out_buffer: *mut CedarImageBuffer,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let o = unsafe { out(out_buffer, "out_buffer") }?;
        let doc = unsafe { edit_doc(edit_json) }?;
        let r = s.0.render_sin_recorte(&doc, max_side, cancel_flag(cancel))?;
        empaquetar(r.into(), o);
        Ok(())
    })
}

/// La vista de 8 bits con la máscara `mask` de `edit_json` (de 0.2) pintada encima, con la cobertura que usa el revelado (T069, M3).
/// `colour`: 0 rojo, 1 verde, 2 azul, 3 amarillo, 4 blanco. `max_side` 0 = resolución completa. No cambia el histograma de la sesión.
/// Sin esa máscara o ese color, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_render_mask(
    s: *const CedarSession,
    edit_json: *const c_char,
    mask: u32,
    colour: u32,
    max_side: u32,
    cancel: *const CedarCancel,
    out_buffer: *mut CedarImageBuffer,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let o = unsafe { out(out_buffer, "out_buffer") }?;
        let doc = unsafe { edit_doc(edit_json) }?;
        let r = s.0.render_mascara(&doc, mask, colour as usize, max_side, cancel_flag(cancel))?;
        empaquetar(r.into(), o);
        Ok(())
    })
}

/// La vista de 8 bits con lo que alcanza el color cogido `index` de `edit_json` (de 0.2) como es y lo demás en gris y más oscuro
/// (T081), con lo que pesa en el revelado; `max_side` 0 = resolución completa. No cambia el histograma de la sesión. Sin ese color, o
/// en blanco y negro, `CEDAR_ERR_INVALID_EDIT`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_render_point_range(
    s: *const CedarSession,
    edit_json: *const c_char,
    index: u32,
    max_side: u32,
    cancel: *const CedarCancel,
    out_buffer: *mut CedarImageBuffer,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let o = unsafe { out(out_buffer, "out_buffer") }?;
        let doc = unsafe { edit_doc(edit_json) }?;
        let r = s.0.render_alcance(&doc, index as usize, max_side, cancel_flag(cancel))?;
        empaquetar(r.into(), o);
        Ok(())
    })
}

/// La vista de 8 bits de `edit_json` (de 0.2) que ayuda a mover el control `control` (T088, la de Lightcraft al arrastrarlo con ⌥): lo
/// que se quema o se pierde en los de la luz, y lo que miran los de enfoque y ruido. Los que tienen una llevan `vista` en
/// `cedar_inspector_json`; con otro, `CEDAR_ERR_INVALID_EDIT`. `max_side` 0 = resolución completa. No cambia el histograma.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_render_control(
    s: *const CedarSession,
    edit_json: *const c_char,
    control: *const c_char,
    max_side: u32,
    cancel: *const CedarCancel,
    out_buffer: *mut CedarImageBuffer,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let o = unsafe { out(out_buffer, "out_buffer") }?;
        let doc = unsafe { edit_doc(edit_json) }?;
        let r = s.0.render_control(&doc, unsafe { arg_str(control, "control") }?, max_side, cancel_flag(cancel))?;
        empaquetar(r.into(), o);
        Ok(())
    })
}

/// Las motas en negativo (T088): blanco donde algo pequeño destaca de lo de alrededor, negro lo demás. `sensitivity`, de 0 a 100: con
/// más, las más tenues; fuera, `CEDAR_ERR_INVALID_EDIT`. `max_side` 0 = resolución completa. No cambia el histograma.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_render_spots(
    s: *const CedarSession,
    edit_json: *const c_char,
    sensitivity: u32,
    max_side: u32,
    cancel: *const CedarCancel,
    out_buffer: *mut CedarImageBuffer,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let o = unsafe { out(out_buffer, "out_buffer") }?;
        let doc = unsafe { edit_doc(edit_json) }?;
        let r = s.0.render_motas(&doc, sensitivity.min(255) as u8, max_side, cancel_flag(cancel))?;
        empaquetar(r.into(), o);
        Ok(())
    })
}

/// T038: calcula ya (en el pool de fondo de QoS `utility`, y vuelve al acabar) los modelos de ruido que necesitará el primer
/// borrador de un arrastre del ruido de color a `max_side` px, y los deja donde ese revelado los toma
/// (`Session::precalentar_ruido`); `crop` 0, el de la vista sin recortar (la herramienta de recorte abierta).
/// `*out_computed` = 1 si calculó algo; 0 si ya estaban, la sesión no usa la GPU o el documento no es de 0.2.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_prewarm_noise(
    s: *const CedarSession,
    edit_json: *const c_char,
    max_side: u32,
    crop: i32,
    out_computed: *mut i32,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let doc = unsafe { edit_doc(edit_json) }?;
        let hecho = s.0.precalentar_ruido(&doc, max_side, crop != 0)?;
        // SAFETY: el llamador da un `int32_t` escribible.
        *unsafe { out(out_computed, "out_computed") }? = i32::from(hecho);
        Ok(())
    })
}

/// Histograma del revelado, en JSON. Proceso 1: RGB exacto a resolución completa y L* sobre la vista reducida. Proceso
/// 2: el de la última vista de ese documento, o el de un render de 1024 px, en Display P3 (DT021).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_histogram_json(
    s: *const CedarSession,
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let doc = unsafe { edit_doc(edit_json) }?;
        put_string(unsafe { out(out_json, "out_json") }?, json(&s.0.histogram(&doc)?)?);
        Ok(())
    })
}

/// Lo que hay en el punto (`x`, `y`) de la vista de `edit_json` (de 0.2), de 0 a 1, en JSON (T086): `{"punto": {"srgb": [R, G, B] de 0
/// a 255, "lab": [L*, a*, b*], "vector": [x, y] en el dibujo del vectorscopio}, "densidad": …}`. `densidad` es `null` si no es un
/// negativo o no se sabe cuál es la base de su película; si no, `{"sobre_base": [R, G, B], "sin_imagen", "elegida"}`. Si la vista de ese
/// documento no se está enseñando, o lleva marcas pintadas encima, `CEDAR_ERR_INVALID_EDIT` y el motivo.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_read_point_json(
    s: *const CedarSession,
    edit_json: *const c_char,
    x: f64,
    y: f64,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let o = unsafe { out(out_json, "out_json") }?;
        let d = develop_doc(edit_json)?;
        let punto = s.0.read_point(&d, x, y)?;
        let densidad = if d.interpretation.negative.is_some() { s.0.film_density(&d, x, y)? } else { None };
        put_string(o, serde_json::json!({"punto": punto, "densidad": densidad}).to_string());
        Ok(())
    })
}

/// Los medidores de [`cedar_session_scope`].
pub const CEDAR_SCOPE_WAVEFORM: u32 = 0;
pub const CEDAR_SCOPE_VECTORSCOPE: u32 = 1;

/// El dibujo de un medidor de `edit_json` (de 0.2), a 8 bits en sRGB (T086): la forma de onda de los tres canales, uno al lado de
/// otro, o el vectorscopio (`kind`: `CEDAR_SCOPE_*`). Sale de la última vista de ese documento, o de un render de 1024 px. Sin
/// marcas: dónde van lo dice [`cedar_scope_guides_json`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_scope(
    s: *const CedarSession,
    edit_json: *const c_char,
    kind: u32,
    out_buffer: *mut CedarImageBuffer,
    err: *mut *mut c_char,
) -> i32 {
    use cedar_develop::{StandardSpace, leer, perfiles};
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let o = unsafe { out(out_buffer, "out_buffer") }?;
        let d = develop_doc(edit_json)?;
        let dibujo = match kind {
            CEDAR_SCOPE_WAVEFORM => leer::dibujar_onda(&s.0.waveform(&d)?),
            CEDAR_SCOPE_VECTORSCOPE => leer::dibujar_vectorscopio(&s.0.vectorscope(&d)?),
            _ => return Err(Fail::Arg(format!("kind = {kind}; sólo la forma de onda (0) o el vectorscopio (1)"))),
        };
        let icc = perfiles::profile(StandardSpace::Srgb.output());
        empaquetar(cedar_develop::sesion::SharedView { buffer: std::sync::Arc::new(dibujo), icc }, o);
        Ok(())
    })
}

/// El histograma de `edit_json` (de 0.2) en L*a*b* (T095), en JSON: `{"l": [101], "a": [256], "b": [256], "total"}`, una casilla por
/// unidad, y el 0 de a* y b* en la 128. De la misma vista que los medidores de [`cedar_session_scope`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_lab_histogram_json(
    s: *const CedarSession,
    edit_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let h = s.0.lab_histogram(&*develop_doc(edit_json)?)?;
        let v = serde_json::json!({"l": &h.l[..], "a": &h.a[..], "b": &h.b[..], "total": h.total});
        put_string(unsafe { out(out_json, "out_json") }?, v.to_string());
        Ok(())
    })
}

/// Las marcas de los dibujos de [`cedar_session_scope`], en JSON (T086): `{"colores": [{"nombre", "en": [x, y]}], "piel", "canales"}`, en
/// partes del dibujo desde arriba a la izquierda. `colores` son las seis barras en el vectorscopio; `piel`, la línea de la piel; y
/// `canales`, dónde empieza y acaba cada canal de la forma de onda.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_scope_guides_json(out_json: *mut *mut c_char, err: *mut *mut c_char) -> i32 {
    call(err, || {
        put_string(unsafe { out(out_json, "out_json") }?, cedar_develop::leer::guias().to_string());
        Ok(())
    })
}

/// Con qué y cómo se hizo la foto, en JSON (T086): cámara, objetivo, focal, exposición, f, ISO, fecha, autor… con `null` en lo que el
/// fichero no dice. `ubicacion` sólo dice si el fichero la lleva, no dónde es. En una película son los de la copia, salvo lo que se
/// haya escrito a mano: `info_json` son esos datos (los de `info` en `cedar_export_batch`), o NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_shot_json(
    s: *const CedarSession,
    info_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let datos: cedar_develop::datos::Datos = if info_json.is_null() {
            Default::default()
        } else {
            serde_json::from_str(unsafe { arg_str(info_json, "info_json") }?)
                .map_err(|e| Fail::Arg(format!("los datos de la foto: {e}")))?
        };
        put_string(unsafe { out(out_json, "out_json") }?, json(&s.0.metadatos().con(&datos.limpios()?).ficha())?);
        Ok(())
    })
}

/// Exporta a resolución completa sin convertir: el proceso 1, con el perfil de la imagen; el 2, en el espacio asignado
/// al original, o en su espacio estándar si lo es, o en Display P3, con su perfil (DT021, DT025). `format`:
/// `CEDAR_EXPORT_*`; `quality` sólo para JPEG (1–100). Nunca escribe sobre el original. El informe (ruta, bytes, huella,
/// dimensiones, perfil, y los metadatos del original que lleva y los que no, `metadata` y `metadata_notes`; DT026) sale en
/// JSON. Es `cedar_session_export_in` sin espacio.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_export(
    s: *const CedarSession,
    edit_json: *const c_char,
    dest_path: *const c_char,
    format: u32,
    quality: u32,
    cancel: *const CedarCancel,
    out_report_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    unsafe {
        cedar_session_export_in(s, edit_json, dest_path, format, quality, ptr::null(), cancel, out_report_json, err)
    }
}

/// Exporta como `cedar_session_export_in` con las opciones de salida de `options_json` (I13.4): `{"resize": {"mode":
/// "longEdge", "value": 2048, "height": 2048, "dontEnlarge": true}, "sharpen": "none|screen|matte|glossy",
/// "sharpenAmount": "low|standard|high", "metadata": "all|allExceptCamera|copyright|none", "removeLocation": false}`, los
/// nombres de Lightcraft; lo que falte, por defecto (a resolución completa, sin enfocar y con todos los metadatos). NULL es
/// `cedar_session_export_in`. Unas opciones que no se entienden dan `CEDAR_ERR_INVALID_ARGUMENT`; tamaño o enfoque con un
/// documento de 0.1, `CEDAR_ERR_INVALID_EDIT` (la política de metadatos sí vale con él).
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn cedar_session_export_with(
    s: *const CedarSession,
    edit_json: *const c_char,
    dest_path: *const c_char,
    format: u32,
    quality: u32,
    space: *const c_char,
    options_json: *const c_char,
    cancel: *const CedarCancel,
    out_report_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    unsafe {
        export_options(s, edit_json, dest_path, format, quality, space, options_json, cancel, out_report_json, err)
    }
}

/// Exporta como `cedar_session_export` y, si `space` es el id de un espacio (`cedar_color_spaces_json`), **convierte** a
/// él: los mismos colores con otros números (I12, DT025). NULL o "" no convierte. Un id desconocido da
/// `CEDAR_ERR_INVALID_ARGUMENT`; pedir un espacio con un documento de 0.1, `CEDAR_ERR_INVALID_EDIT` (el proceso 1 no
/// convierte).
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn cedar_session_export_in(
    s: *const CedarSession,
    edit_json: *const c_char,
    dest_path: *const c_char,
    format: u32,
    quality: u32,
    space: *const c_char,
    cancel: *const CedarCancel,
    out_report_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    unsafe {
        export_options(s, edit_json, dest_path, format, quality, space, ptr::null(), cancel, out_report_json, err)
    }
}

/// Exporta con una receta de exportación (I13.4, X4, DT038): `recipe_json` son sus parámetros, con los nombres de
/// `app.export` de Lightcraft (los de una receta de `{"op":"builtin_export_recipes"}` o de `{"op":"export_recipes"}` de la
/// biblioteca), y de ahí salen el formato, el espacio y las opciones. Una receta que no es JSON da
/// `CEDAR_ERR_INVALID_ARGUMENT`; una que el motor no admite, `CEDAR_ERR_INVALID_EDIT` con el motivo.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_session_export_recipe(
    s: *const CedarSession,
    edit_json: *const c_char,
    dest_path: *const c_char,
    recipe_json: *const c_char,
    cancel: *const CedarCancel,
    out_report_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let receta: serde_json::Value = serde_json::from_str(unsafe { arg_str(recipe_json, "recipe_json") }?)
            .map_err(|e| Fail::Arg(format!("receta de exportación: {e}")))?;
        let doc = unsafe { edit_doc(edit_json) }?;
        let dest = unsafe { arg_path(dest_path, "dest_path") }?;
        let o = unsafe { out(out_report_json, "out_report_json") }?;
        put_string(o, json(&s.0.export_recipe(&doc, dest, &receta, cancel_flag(cancel))?)?);
        Ok(())
    })
}

/// Los parámetros de una receta de exportación en su forma completa (I13.4, X6): leídos como los lee el motor (DT038) y
/// escritos con todo explícito, como los guarda la biblioteca. Es la forma que edita la hoja de exportar de la app: las de
/// fábrica vienen con lo mínimo (`{"format": "jpeg", "quality": 85, …}`). Una receta que no es JSON da
/// `CEDAR_ERR_INVALID_ARGUMENT`; una que el motor no admite, `CEDAR_ERR_INVALID_EDIT` con el motivo.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_export_recipe_complete(
    recipe_json: *const c_char,
    out_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let receta: serde_json::Value = serde_json::from_str(unsafe { arg_str(recipe_json, "recipe_json") }?)
            .map_err(|e| Fail::Arg(format!("receta de exportación: {e}")))?;
        let o = unsafe { out(out_json, "out_json") }?;
        let s = ExportSettings::from_params(&receta)
            .map_err(|e| cedar_engine::Error::InvalidEdit(format!("receta de exportación: {e}")))?;
        put_string(o, s.to_params().to_string());
        Ok(())
    })
}

/// La exportación de `cedar_session_export_in` y `cedar_session_export_with`.
#[allow(clippy::too_many_arguments)]
unsafe fn export_options(
    s: *const CedarSession,
    edit_json: *const c_char,
    dest_path: *const c_char,
    format: u32,
    quality: u32,
    space: *const c_char,
    options_json: *const c_char,
    cancel: *const CedarCancel,
    out_report_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let s = unsafe { arg_ref(s, "session") }?;
        let to = match unsafe { arg_space_id(space, "space") }? {
            None => None,
            Some(id) => Some(StandardSpace::parse(id).map_err(|e| Fail::Arg(e.to_string()))?),
        };
        let fmt = match format {
            CEDAR_EXPORT_TIFF8 => ExportFormat::Tiff8,
            CEDAR_EXPORT_TIFF16 => ExportFormat::Tiff16,
            CEDAR_EXPORT_JPEG if (1..=100).contains(&quality) => ExportFormat::Jpeg { quality: quality as u8 },
            CEDAR_EXPORT_JPEG => return Err(Fail::Arg(format!("calidad JPEG {quality}; va de 1 a 100"))),
            f => return Err(Fail::Arg(format!("formato de exportación {f} desconocido"))),
        };
        let doc = unsafe { edit_doc(edit_json) }?;
        let dest = unsafe { arg_path(dest_path, "dest_path") }?;
        let o = unsafe { out(out_report_json, "out_report_json") }?;
        let opciones = match options_json.is_null() {
            true => ExportOptions::default(),
            false => serde_json::from_str(unsafe { arg_str(options_json, "options_json") }?)
                .map_err(|e| Fail::Arg(format!("opciones de exportación: {e}")))?,
        };
        put_string(o, json(&s.0.export_with_options(&doc, dest, fmt, to, &opciones, cancel_flag(cancel))?)?);
        Ok(())
    })
}

// ── Biblioteca ──────────────────────────────────────────────────────────────────────────────────────────────────────

/// Abre (o crea y migra) una biblioteca SQLite.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_library_open(
    path: *const c_char,
    out_library: *mut *mut CedarLibrary,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let o = unsafe { out(out_library, "out_library") }?;
        *o = ptr::null_mut();
        let l = Library::open(unsafe { arg_path(path, "path") }?)?;
        *o = Box::into_raw(Box::new(CedarLibrary(l)));
        Ok(())
    })
}

/// Lo que se le pide a una biblioteca **sin abrirla** (`cedar_library::copias`, T090): sus copias, la de hoy, recuperar una o
/// empezar de nuevo. Recuperar y empezar de nuevo, con la biblioteca cerrada. La respuesta, en JSON.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_library_file_request(
    path: *const c_char,
    request_json: *const c_char,
    out_response_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let r = cedar_library::copias::request(unsafe { arg_path(path, "path") }?, unsafe {
            arg_str(request_json, "request_json")
        }?)?;
        put_string(unsafe { out(out_response_json, "out_response_json") }?, r);
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_library_free(l: *mut CedarLibrary) {
    if !l.is_null() {
        // SAFETY: puntero de `cedar_library_open`, que ninguna llamada en curso usa ya.
        drop(unsafe { Box::from_raw(l) });
    }
}

/// Importa la imagen de una sesión como fotograma (por referencia: ruta, tamaño y huella), en el carrete `roll_id` o
/// suelto si `roll_id <= 0`. Devuelve el fotograma en JSON. Si la ruta ya estaba, devuelve su fotograma.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_library_import(
    l: *const CedarLibrary,
    s: *const CedarSession,
    roll_id: i64,
    out_frame_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let l = unsafe { arg_ref(l, "library") }?;
        let s = unsafe { arg_ref(s, "session") }?;
        let f = l.0.import(&s.0.info(), (roll_id > 0).then_some(roll_id))?;
        put_string(unsafe { out(out_frame_json, "out_frame_json") }?, json(&f)?);
        Ok(())
    })
}

/// Cualquier otra operación de la biblioteca, pedida en JSON (`cedar_library::Request`, DT019): carretes, fotogramas,
/// versiones, recetas. La respuesta, en JSON (`null` si la operación no devuelve nada).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cedar_library_request(
    l: *const CedarLibrary,
    request_json: *const c_char,
    out_response_json: *mut *mut c_char,
    err: *mut *mut c_char,
) -> i32 {
    call(err, || {
        let l = unsafe { arg_ref(l, "library") }?;
        let r = l.0.request(unsafe { arg_str(request_json, "request_json") }?)?;
        put_string(unsafe { out(out_response_json, "out_response_json") }?, r);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_panico_no_cruza_la_frontera() {
        let mut e: *mut c_char = ptr::null_mut();
        let code = call(&mut e, || panic!("prueba de pánico"));
        assert_eq!(code, CEDAR_ERR_INTERNAL);
        let m = unsafe { CStr::from_ptr(e) }.to_str().unwrap().to_string();
        unsafe { cedar_string_free(e) };
        assert!(m.contains("prueba de pánico"), "{m}");
    }

    #[test]
    fn los_codigos_del_motor_coinciden_con_los_de_la_cabecera() {
        use cedar_engine::Error as E;
        let casos = [
            (E::Io(String::new()), CEDAR_ERR_IO),
            (E::UnsupportedFormat(String::new()), CEDAR_ERR_UNSUPPORTED_FORMAT),
            (E::Decode(String::new()), CEDAR_ERR_DECODE),
            (E::UnsupportedProfile(String::new()), CEDAR_ERR_UNSUPPORTED_PROFILE),
            (E::InvalidEdit(String::new()), CEDAR_ERR_INVALID_EDIT),
            (E::Cancelled, CEDAR_ERR_CANCELLED),
            (E::WouldOverwriteOriginal(String::new()), CEDAR_ERR_WOULD_OVERWRITE_ORIGINAL),
            (E::Encode(String::new()), CEDAR_ERR_ENCODE),
            (E::Library(String::new()), CEDAR_ERR_LIBRARY),
            (E::LibraryDamaged(String::new()), CEDAR_ERR_LIBRARY_DAMAGED),
            (E::Internal(String::new()), CEDAR_ERR_INTERNAL),
        ];
        for (e, c) in casos {
            assert_eq!(e.code(), c, "{e:?}");
        }
    }
}
