//! Representación de una imagen decodificada.
//!
//! Los valores son los **codificados** del fichero (con la curva de tono de su perfil), nunca lineales: la linealización
//! la hace el motor con la curva del perfil (spec §8.4: «No asumir que los valores RGB de un TIFF son lineales»).

use crate::icc::ColorInfo;

/// Profundidad por canal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Depth {
    U8,
    U16,
}

impl Depth {
    pub fn max(self) -> u32 {
        match self {
            Depth::U8 => 255,
            Depth::U16 => 65_535,
        }
    }
    pub fn bits(self) -> u8 {
        match self {
            Depth::U8 => 8,
            Depth::U16 => 16,
        }
    }
}

/// Píxeles entrelazados (RGBRGB… o gris), fila a fila, sin relleno.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pixels {
    U8(Vec<u8>),
    U16(Vec<u16>),
}

impl Pixels {
    pub fn depth(&self) -> Depth {
        match self {
            Pixels::U8(_) => Depth::U8,
            Pixels::U16(_) => Depth::U16,
        }
    }
    pub fn len(&self) -> usize {
        match self {
            Pixels::U8(v) => v.len(),
            Pixels::U16(v) => v.len(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Bytes que ocupa en memoria.
    pub fn bytes(&self) -> usize {
        match self {
            Pixels::U8(v) => v.len(),
            Pixels::U16(v) => v.len() * 2,
        }
    }
}

/// Imagen decodificada con su interpretación de color.
#[derive(Debug, Clone)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// 1 (gris) o 3 (RGB). El alfa se descarta al decodificar y queda anotado en `notes`.
    pub channels: u8,
    pub pixels: Pixels,
    pub color: ColorInfo,
    /// Avisos de la decodificación que la interfaz debe enseñar (alfa descartado, perfil asumido…).
    pub notes: Vec<String>,
}

impl Image {
    pub fn depth(&self) -> Depth {
        self.pixels.depth()
    }
    pub fn pixel_count(&self) -> usize {
        self.width as usize * self.height as usize
    }
    /// Comprueba que el tamaño del búfer cuadra con las dimensiones.
    pub fn validate(&self) -> crate::Result<()> {
        if self.width == 0 || self.height == 0 {
            return Err(crate::Error::Decode("dimensiones nulas".into()));
        }
        if self.channels != 1 && self.channels != 3 {
            return Err(crate::Error::Decode(format!("{} canales", self.channels)));
        }
        let esperado = self.pixel_count() * self.channels as usize;
        if self.pixels.len() != esperado {
            return Err(crate::Error::Decode(format!(
                "búfer de {} valores para {}×{}×{}",
                self.pixels.len(),
                self.width,
                self.height,
                self.channels
            )));
        }
        Ok(())
    }
}
