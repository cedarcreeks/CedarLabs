//! Motor fotográfico de CedarLabs.
//!
//! Independiente de la interfaz (spec §15.3 y §15.5): se prueba sin la app. Módulos:
//!
//! - [`icc`]: lectura de perfiles ICC matriz/TRC y gris/TRC, curvas de tono y el perfil sRGB que se asigna a lo que llega
//!   sin perfil (DT004).
//! - [`edit`]: el documento de edición no destructivo, versionado (DT005).
//! - [`tone`]: las operaciones punto a punto, su referencia en `f64` y su tabla exacta (DT006).
//! - [`codec`]: decodificación (TIFF 8/16, JPEG, PNG) y exportación (TIFF 8/16, JPEG) con su perfil.
//! - [`metadata`]: la resolución del original y los bloques EXIF y XMP de la exportación (I12).
//! - [`proxy`]: la versión reducida para la vista previa, promediada en luz lineal.
//! - [`histogram`]: histogramas RGB y de luminancia, con el recorte de origen separado del de revelado (§7.3).
//! - [`pipeline`]: el grafo de nodos con caché por contenido e invalidación selectiva (§17), y la sesión.

pub mod codec;
pub mod edit;
pub mod histogram;
pub mod icc;
pub mod image;
pub mod metadata;
pub mod pipeline;
pub mod proxy;
pub mod tone;

use std::fmt;

/// Error del motor. Cada variante tiene un código estable para la frontera FFI (`docs/FFI_CONTRACT.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Io(String),
    UnsupportedFormat(String),
    Decode(String),
    UnsupportedProfile(String),
    InvalidEdit(String),
    Cancelled,
    WouldOverwriteOriginal(String),
    Encode(String),
    Library(String),
    Internal(String),
}

impl Error {
    /// Código estable para la frontera FFI. No se reutilizan ni se renumeran.
    pub fn code(&self) -> i32 {
        match self {
            Error::Io(_) => 1,
            Error::UnsupportedFormat(_) => 2,
            Error::Decode(_) => 3,
            Error::UnsupportedProfile(_) => 4,
            Error::InvalidEdit(_) => 5,
            Error::Cancelled => 6,
            Error::WouldOverwriteOriginal(_) => 7,
            Error::Encode(_) => 8,
            Error::Library(_) => 9,
            Error::Internal(_) => 99,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(m) => write!(f, "error de lectura o escritura: {m}"),
            Error::UnsupportedFormat(m) => write!(f, "formato no admitido: {m}"),
            Error::Decode(m) => write!(f, "no se pudo decodificar la imagen: {m}"),
            Error::UnsupportedProfile(m) => write!(f, "perfil de color no admitido: {m}"),
            Error::InvalidEdit(m) => write!(f, "documento de edición no válido: {m}"),
            Error::Cancelled => write!(f, "cancelado"),
            Error::WouldOverwriteOriginal(m) => write!(f, "se negó a sobrescribir un original: {m}"),
            Error::Encode(m) => write!(f, "no se pudo codificar la imagen: {m}"),
            Error::Library(m) => write!(f, "error de la biblioteca: {m}"),
            Error::Internal(m) => write!(f, "error interno: {m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Versión del motor, la que queda en cada exportación y en la biblioteca.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");
