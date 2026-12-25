//! El revelado de CedarLabs desde 0.2 (DT020, DT021).
//!
//! - `color_punto`: el color por punto, y ajustar arrastrando sobre la foto (los de Lightcraft; T081).
//! - `curva`: la curva de puntos, general y por canal (la de Lightcraft; T080).
//! - `documento`: el documento de edición de cualquier esquema (1 = 0.1; 2 = interpretación + revelado de Lightcraft).
//! - `entrada`: la imagen del fichero al espacio de trabajo, lineal Rec.2020, con una conversión explícita.
//! - `guias`: las guías de composición del recorte (las de Lightcraft; I13.5, G2).
//! - `leer`: lo que hay bajo el puntero, la forma de onda y el vectorscopio (las cuentas, de Lightcraft; T086).
//! - `metadatos`: los del original que pasan a la exportación (EXIF, XMP, IPTC, con el `meta` de Lightcraft; I12).
//! - `nombres`: el nombre, la subcarpeta y el destino de cada fichero exportado (los de Lightcraft; I13.4, X8).
//! - `perfiles`: los cinco espacios de salida y sus perfiles ICC.
//! - `rangos`: los rangos de luminancia y de color de una máscara, y su cuentagotas (T069, M5).
//! - `raw`: los RAW de una cámara, con el lector de Lightcraft (T067, DT091).
//! - `recorte`: el recorte, el enderezado, el giro y el volteo (los de Lightcraft; I13.5, G1).
//! - `sesion`: una imagen abierta que se revela con el proceso que pida su documento.

pub mod apagadas;
pub mod arrastre;
pub mod automatico;
pub mod color_punto;
pub mod copiar;
pub mod curva;
pub mod datos;
pub mod documento;
mod encuadre;
pub mod entrada;
pub mod fondo;
pub mod fotograma;
pub mod geometria;
mod gris;
pub mod guias;
pub mod inspector;
pub mod leer;
pub mod lightroom;
pub mod lineas;
pub mod lote;
pub mod manos;
pub mod mascaras;
pub mod metadatos;
pub mod nombres;
pub mod perfiles;
pub mod polvo;
pub mod presets;
pub mod rangos;
pub mod raw;
pub mod receta;
pub mod recetas_camara;
pub mod recorte;
pub mod retoque;
pub mod salida;
pub mod sesion;
pub mod tecnico;
pub mod varias;

pub use documento::{
    ASPECTOS, BALANCES, BW_PRESET, COLOUR_PRESET, DEFAULT_BORDER, Develop, Document, Interpretation, Material, PROCESO,
    SCHEMA_V2, SLIDE_MAX_BLACK, SlideMeasure, StandardSpace, TONOS, colour_preset_name, colour_presets,
    control_material, controls_json, por_defecto,
};
pub use sesion::{
    CaptureMap, HISTOGRAM_SIDE, Rendered, SLIDE_BORDER, SLIDE_MAX_SPREAD, Session, Stats, VIEW_SPACE,
    WORKING_GAMUT_TOLERANCE, capture, outside_working_gamut,
};

/// Crea el dispositivo de la GPU y compila sus núcleos en otro hilo, ya (I13.6, F4): `lightcraft_gpu::warm_up`, lo que su
/// app hace al arrancar. Sin esto, la primera vista por la GPU espera a crearlo (~0,4 s). No espera; repetirla no hace nada.
pub fn preparar_gpu() {
    lightcraft_gpu::warm_up();
}

/// Lo que el cierre espera a un `warm_up` aún dentro del driver: el `WARM_UP_EXIT_WAIT` de la app de Lightcraft.
pub const ESPERA_PREPARAR_AL_SALIR: std::time::Duration = std::time::Duration::from_secs(30);

/// El proceso va a acabar (I13.6, F4): ningún trabajo nuevo va a la GPU (lo que se pida después va por la CPU) y se espera
/// hasta `tope` a que acabe el que está dentro del driver, y a un `warm_up` en curso hasta [`ESPERA_PREPARAR_AL_SALIR`],
/// porque no se puede cortar. Es el `shutdown` de la app de Lightcraft (su #620: un proceso que acaba con trabajo dentro del
/// driver revienta allí). `true`: no queda nada dentro y el proceso puede acabar. No tiene vuelta atrás.
pub fn cerrar_gpu(tope: std::time::Duration) -> bool {
    lightcraft_gpu::begin_shutdown();
    let quieta = lightcraft_gpu::wait_idle(tope);
    lightcraft_gpu::wait_warm_up(ESPERA_PREPARAR_AL_SALIR) && quieta
}

/// Si el dispositivo de la GPU ya está creado (con éxito o no). No espera.
pub fn gpu_lista() -> bool {
    lightcraft_gpu::ready()
}

/// El commit de Lightcraft con el que revela este motor (DT020). Si cambia, cambia lo que sale del proceso 2.
pub const LIGHTCRAFT_REV: &str = "3fce8cc399e982319f362c7d819221fd1b379562";

/// El commit de Lightcraft que escribió las tablas de `fixtures/oraculo_*.json` (T073): el juez de cómo salen las fotos con
/// nuestro proceso ([`PROCESO`]). No se regeneran al subir [`LIGHTCRAFT_REV`]: si lo hicieran, darían por bueno lo que cambiase.
pub const ORACULO_REV: &str = "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023";

/// Qué motor reveló un documento, para guardarlo con él (§3.7): el proceso 1 es el motor propio; el 2, además, Lightcraft.
pub fn engine_id(doc: &Document) -> String {
    match doc {
        Document::V1(_) => cedar_engine::ENGINE_VERSION.to_string(),
        Document::V2(_) => format!("{}+lightcraft.{}", cedar_engine::ENGINE_VERSION, &LIGHTCRAFT_REV[..12]),
    }
}
