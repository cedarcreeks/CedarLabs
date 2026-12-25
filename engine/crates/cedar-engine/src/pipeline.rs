//! Grafo de la tubería, caché por contenido y sesión de una imagen (spec §17).
//!
//! Cada nodo declara lo que pide §17.1 ([`NodeSpec`]). Su resultado se guarda con una **clave de contenido**: el hash de
//! su tipo, la versión de su algoritmo, sus parámetros y las claves de sus entradas. Cambiar el contraste cambia sólo la
//! clave de la tabla de tono: la decodificación, la vista reducida y la cuenta de origen siguen en caché (invalidación
//! selectiva, §17.2), y un resultado no se reutiliza nunca con otra versión o con otros parámetros (§17.3).
//!
//! En 0.1 el grafo es una cadena; la estructura ya admite nodos con varias entradas (0.4+).

use std::any::Any;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::codec::{self, ExportFormat, SourceFormat};
use crate::edit::{EditDocument, ToneOp};
use crate::histogram::{self, Histogram, SourceCounts};
use crate::image::Image;
use crate::metadata::{ExportMeta, Resolution};
use crate::proxy;
use crate::tone::{self, ApplyOptions, RenderBuffer, ToneLut};
use crate::{Error, Result, motivo};

/// Lo que declara cada nodo (§17.1).
#[derive(Debug, Clone, Serialize)]
pub struct NodeSpec {
    pub id: &'static str,
    pub inputs: &'static [&'static str],
    pub version: u32,
    pub params: &'static str,
    pub cost: &'static str,
    pub memory: &'static str,
    pub device: &'static str,
    pub parallel: bool,
    pub cache: &'static str,
}

/// El grafo de 0.1.
pub const GRAPH: &[NodeSpec] = &[
    NodeSpec {
        id: "decode",
        inputs: &[],
        version: 1,
        params: "ruta",
        cost: "lectura + descompresión, una vez",
        memory: "W·H·C·(1|2) B",
        device: "cpu",
        parallel: false,
        cache: "toda la sesión",
    },
    NodeSpec {
        id: "proxy",
        inputs: &["decode"],
        version: 1,
        params: "lado máximo",
        cost: "O(W·H), una vez por tamaño",
        memory: "w·h·C·2 B",
        device: "cpu",
        parallel: true,
        cache: "LRU por tamaño",
    },
    NodeSpec {
        id: "source_counts",
        inputs: &["decode"],
        version: 1,
        params: "—",
        cost: "O(W·H), una vez",
        memory: "C·(256|65.536)·8 B",
        device: "cpu",
        parallel: true,
        cache: "LRU",
    },
    NodeSpec {
        id: "tone_lut",
        inputs: &["decode"],
        version: 1,
        params: "operaciones punto a punto, profundidades",
        cost: "O(C·(256|65.536)), no depende del tamaño",
        memory: "C·(256|65.536)·3 B",
        device: "cpu",
        parallel: true,
        cache: "LRU por clave de parámetros",
    },
    NodeSpec {
        id: "apply",
        inputs: &["proxy|decode", "tone_lut"],
        version: 1,
        params: "profundidad de salida, marca de recorte",
        cost: "O(píxeles), lectura de memoria",
        memory: "salida: w·h·(1|4)·(1|2) B",
        device: "cpu",
        parallel: true,
        cache: "no (la salida es del que llama)",
    },
    NodeSpec {
        id: "histogram",
        inputs: &["source_counts", "tone_lut", "proxy"],
        version: 1,
        params: "—",
        cost: "O(C·65.536) + O(vista reducida)",
        memory: "pequeña",
        device: "cpu",
        parallel: true,
        cache: "no",
    },
];

/// Cuántas veces se ha calculado cada nodo (para los tests de invalidación y los diagnósticos).
#[derive(Debug, Default)]
pub struct Stats {
    pub proxy: AtomicU64,
    pub source_counts: AtomicU64,
    pub tone_lut: AtomicU64,
    pub apply: AtomicU64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StatsSnapshot {
    pub proxy: u64,
    pub source_counts: u64,
    pub tone_lut: u64,
    pub apply: u64,
}

struct Entry {
    value: Arc<dyn Any + Send + Sync>,
    bytes: usize,
    tick: u64,
}

/// Caché por contenido con presupuesto de memoria y expulsión del menos usado (§21.3).
struct Cache {
    entries: HashMap<u64, Entry>,
    budget: usize,
    used: usize,
    tick: u64,
}

impl Cache {
    fn get<T: Any + Send + Sync>(&mut self, key: u64) -> Option<Arc<T>> {
        self.tick += 1;
        let tick = self.tick;
        let e = self.entries.get_mut(&key)?;
        e.tick = tick;
        e.value.clone().downcast::<T>().ok()
    }
    fn put<T: Any + Send + Sync>(&mut self, key: u64, value: Arc<T>, bytes: usize) {
        self.tick += 1;
        if bytes > self.budget {
            // Lo que no cabe en el presupuesto no se guarda: se recalcula si vuelve a hacer falta.
            return;
        }
        while self.used + bytes > self.budget && !self.entries.is_empty() {
            let oldest = *self.entries.iter().min_by_key(|(_, e)| e.tick).map(|(k, _)| k).expect("no vacía");
            if let Some(e) = self.entries.remove(&oldest) {
                self.used -= e.bytes;
            }
        }
        self.used += bytes;
        if let Some(old) = self.entries.insert(key, Entry { value, bytes, tick: self.tick }) {
            self.used -= old.bytes;
        }
    }
}

/// Presupuesto por defecto de la caché de una sesión.
pub const DEFAULT_CACHE_BUDGET: usize = 512 * 1024 * 1024;

fn key(parts: &[&dyn KeyPart]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in parts {
        p.feed(&mut h);
    }
    h.finish()
}

trait KeyPart {
    fn feed(&self, h: &mut std::collections::hash_map::DefaultHasher);
}
impl<T: Hash> KeyPart for T {
    fn feed(&self, h: &mut std::collections::hash_map::DefaultHasher) {
        self.hash(h);
    }
}

fn ops_key(ops: &[ToneOp]) -> Vec<(u8, u64)> {
    ops.iter()
        .map(|o| match *o {
            ToneOp::Exposure { gain } => (0, gain.to_bits()),
            ToneOp::Contrast { k } => (1, k.to_bits()),
        })
        .collect()
}

/// Qué se pide a un render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderRequest {
    /// Lado mayor de la vista reducida; 0 = resolución completa.
    pub max_side: u32,
    /// 8 o 16 bits por canal.
    pub bits: u8,
    pub clip_overlay: bool,
}

/// Lo que se sabe de la imagen abierta, para la interfaz.
#[derive(Debug, Clone, Serialize)]
pub struct ImageInfo {
    pub path: Option<String>,
    pub format: &'static str,
    pub width: u32,
    pub height: u32,
    pub channels: u8,
    pub bits: u8,
    pub sha256: String,
    pub file_bytes: u64,
    pub color_source: &'static str,
    pub profile: String,
    pub trc: String,
    pub notes: Vec<String>,
    pub engine: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportReport {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    pub bits: u8,
    /// El perfil con el que va etiquetada (el del original en el proceso 1; el del espacio de salida en el 2).
    pub profile: String,
    pub source_unchanged: bool,
    /// Los metadatos del original que lleva (I12): `make`, `capture_time`, `resolution`…
    pub metadata: Vec<String>,
    /// Lo que no se pudo conservar del original, y por qué.
    pub metadata_notes: Vec<String>,
}

/// Una imagen abierta: su decodificación, su caché y sus contadores. Se puede usar desde varios hilos; la interfaz la
/// serializa con un actor por imagen (DT009).
pub struct Session {
    path: Option<PathBuf>,
    format: SourceFormat,
    sha256: String,
    file_bytes: u64,
    source: Arc<Image>,
    source_key: u64,
    /// La resolución que declara el original (I12): se conserva al exportar.
    resolution: Option<Resolution>,
    cache: Mutex<Cache>,
    pub stats: Stats,
}

/// Lee el original una vez, con la ruta en el error.
pub fn read_original(path: &Path) -> Result<Vec<u8>> {
    let mal = |que: &str| Error::Io(format!("{}: {que}", path.display()));
    let io = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::NotFound => mal("no está"),
        std::io::ErrorKind::PermissionDenied => mal("no hay permiso para leerlo"),
        _ => mal(&e.to_string()),
    };
    // Antes de abrirlo: de una tubería se espera para siempre a que alguien escriba (T090).
    let m = std::fs::metadata(path).map_err(io)?;
    if m.is_dir() {
        return Err(mal("es una carpeta"));
    }
    if !m.is_file() {
        return Err(mal("no es un fichero"));
    }
    if m.len() == 0 {
        return Err(mal("está vacío"));
    }
    if m.len() > MAX_FILE {
        return Err(mal(&format!("ocupa {} GB, y se abren hasta {}", m.len() >> 30, MAX_FILE >> 30)));
    }
    std::fs::read(path).map_err(io)
}

/// Lo que ocupa como mucho un original: es lo que cabe en un TIFF, que cuenta en 32 bits.
pub const MAX_FILE: u64 = 4 << 30;

pub fn sha256_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

impl Session {
    /// Abre un fichero: lo lee una vez, calcula su huella y lo decodifica. El fichero no se vuelve a abrir salvo para
    /// comprobar, al exportar, que sigue intacto.
    pub fn open(path: &Path) -> Result<Session> {
        let bytes = read_original(path)?;
        Ok(Session::from_bytes(&bytes)?.at(path))
    }

    /// La misma sesión, abierta desde `path`: así se comprueba al exportar que el original sigue intacto. Para quien ya
    /// leyó los bytes (el proceso 2 lee también sus metadatos y no vuelve a abrir el fichero).
    pub fn at(mut self, path: &Path) -> Session {
        self.path = Some(path.to_path_buf());
        self
    }

    /// La resolución que declara el original.
    pub fn resolution(&self) -> Option<Resolution> {
        self.resolution
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Session> {
        let (img, format) = codec::decode(bytes)?;
        Ok(Session::from_decoded(img, format, bytes, crate::metadata::resolution(bytes)))
    }

    /// Una sesión sobre una imagen que ya leyó otro (un RAW, T067) de los `bytes` del original, de los que sale su huella.
    pub fn from_decoded(img: Image, format: SourceFormat, bytes: &[u8], resolution: Option<Resolution>) -> Session {
        let sha256 = sha256_hex(bytes);
        let source_key = key(&[&"decode", &1u32, &sha256, &img.color.cache_key()]);
        Session {
            resolution,
            path: None,
            format,
            sha256,
            file_bytes: bytes.len() as u64,
            source: Arc::new(img),
            source_key,
            cache: Mutex::new(Cache { entries: HashMap::new(), budget: DEFAULT_CACHE_BUDGET, used: 0, tick: 0 }),
            stats: Stats::default(),
        }
    }

    pub fn image(&self) -> &Image {
        &self.source
    }

    pub fn icc(&self) -> &[u8] {
        &self.source.color.icc
    }

    pub fn info(&self) -> ImageInfo {
        let img = &self.source;
        ImageInfo {
            path: self.path.as_ref().map(|p| p.display().to_string()),
            format: self.format.as_str(),
            width: img.width,
            height: img.height,
            channels: img.channels,
            bits: img.depth().bits(),
            sha256: self.sha256.clone(),
            file_bytes: self.file_bytes,
            color_source: img.color.source.as_str(),
            profile: img.color.description.clone(),
            trc: img.color.trc(0).describe(),
            notes: img.notes.clone(),
            engine: crate::ENGINE_VERSION,
        }
    }

    pub fn stats(&self) -> StatsSnapshot {
        StatsSnapshot {
            proxy: self.stats.proxy.load(Ordering::Relaxed),
            source_counts: self.stats.source_counts.load(Ordering::Relaxed),
            tone_lut: self.stats.tone_lut.load(Ordering::Relaxed),
            apply: self.stats.apply.load(Ordering::Relaxed),
        }
    }

    /// Cambia el presupuesto de la caché (vacía lo que sobre en el siguiente uso).
    pub fn set_cache_budget(&self, bytes: usize) {
        self.cache.lock().expect("caché").budget = bytes;
    }

    fn cached<T: Any + Send + Sync>(
        &self,
        k: u64,
        size: impl Fn(&T) -> usize,
        make: impl FnOnce() -> Result<T>,
    ) -> Result<Arc<T>> {
        if let Some(v) = self.cache.lock().expect("caché").get::<T>(k) {
            return Ok(v);
        }
        // Se calcula fuera del candado: dos hilos pueden calcular lo mismo a la vez, pero nunca se bloquean entre sí.
        let v = Arc::new(make()?);
        self.cache.lock().expect("caché").put(k, v.clone(), size(&v));
        Ok(v)
    }

    /// La imagen a procesar para un lado máximo: la vista reducida o el original.
    fn input_for(&self, max_side: u32) -> Result<(Arc<Image>, u64)> {
        let f = proxy::factor(self.source.width, self.source.height, max_side);
        if f <= 1 {
            return Ok((self.source.clone(), self.source_key));
        }
        let k = key(&[&"proxy", &1u32, &self.source_key, &f]);
        let img = self.cached(
            k,
            |i: &Image| i.pixels.bytes(),
            || {
                self.stats.proxy.fetch_add(1, Ordering::Relaxed);
                Ok(proxy::downsample(&self.source, f))
            },
        )?;
        Ok((img, k))
    }

    fn lut(&self, ops: &[ToneOp], in_max: u32, out_max: u32) -> Result<Arc<ToneLut>> {
        let color = &self.source.color;
        let k = key(&[&"tone_lut", &1u32, &color.cache_key(), &ops_key(ops), &in_max, &out_max, &self.source.channels]);
        self.cached(k, ToneLut::bytes, || {
            self.stats.tone_lut.fetch_add(1, Ordering::Relaxed);
            Ok(tone::build_lut(color, self.source.channels, ops, in_max, out_max))
        })
    }

    /// Render de un documento. La vista previa y la exportación pasan por aquí (§17.5).
    pub fn render(&self, doc: &EditDocument, req: RenderRequest, cancel: &AtomicBool) -> Result<RenderBuffer> {
        doc.validate()?;
        let out_max = match req.bits {
            8 => 255,
            16 => 65_535,
            b => return Err(Error::InvalidEdit(format!("salida de {b} bits"))),
        };
        if req.clip_overlay && self.source.channels != 3 {
            return Err(Error::InvalidEdit("la marca de recorte sólo existe para imágenes RGB".into()));
        }
        let ops = doc.effective_ops();
        let (img, _) = self.input_for(req.max_side)?;
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let lut = self.lut(&ops, img.depth().max(), out_max)?;
        self.stats.apply.fetch_add(1, Ordering::Relaxed);
        tone::apply(&img, &lut, ApplyOptions { clip_overlay: req.clip_overlay, parallel: true }, cancel)
    }

    /// Histograma del resultado de un documento.
    pub fn histogram(&self, doc: &EditDocument) -> Result<Histogram> {
        doc.validate()?;
        let ops = doc.effective_ops();
        let counts = self.cached(key(&[&"source_counts", &1u32, &self.source_key]), SourceCounts::bytes, || {
            self.stats.source_counts.fetch_add(1, Ordering::Relaxed);
            Ok(histogram::source_counts(&self.source))
        })?;
        let lut8 = self.lut(&ops, self.source.depth().max(), 255)?;
        let (rgb, clip) = histogram::rgb_from_counts(&counts, &lut8);
        let (small, _) = self.input_for(1024)?;
        let small = if small.depth().max() == 65_535 { small } else { Arc::new(proxy::downsample(&small, 1)) };
        let lut16 = self.lut(&ops, 65_535, 65_535)?;
        let luma = histogram::luma(&small, &lut16);
        Ok(Histogram {
            channels: self.source.channels,
            pixels: counts.pixels,
            rgb,
            luma,
            luma_pixels: small.pixel_count() as u64,
            clip,
        })
    }

    /// Exporta a resolución completa. Escribe en un temporal del mismo directorio y lo renombra (nunca deja un fichero a
    /// medias), se niega a escribir sobre el original y comprueba después que el original sigue intacto (§29.3).
    pub fn export(
        &self,
        doc: &EditDocument,
        dest: &Path,
        format: ExportFormat,
        cancel: &AtomicBool,
    ) -> Result<ExportReport> {
        self.export_with(doc, dest, format, &ExportMeta::resolution_only(self.resolution), cancel)
    }

    /// Como [`Session::export`], con los metadatos que prepare quien llama (el proceso 2 conserva también EXIF y XMP).
    pub fn export_with(
        &self,
        doc: &EditDocument,
        dest: &Path,
        format: ExportFormat,
        meta: &ExportMeta,
        cancel: &AtomicBool,
    ) -> Result<ExportReport> {
        self.check_destination(dest)?;
        self.encode_with(doc, format, meta, cancel)?.write(dest, cancel)
    }

    /// El render y la codificación de [`Session::export_with`], sin escribir (I13.4, X5): un lote codifica en paralelo y
    /// escribe en orden.
    pub fn encode_with(
        &self,
        doc: &EditDocument,
        format: ExportFormat,
        meta: &ExportMeta,
        cancel: &AtomicBool,
    ) -> Result<Encoded> {
        let bits = if format.out_max() == 65_535 { 16 } else { 8 };
        let buf = self.render(doc, RenderRequest { max_side: 0, bits, clip_overlay: false }, cancel)?;
        let description = self.source.color.description.clone();
        self.encode_export(&buf, self.icc(), &description, format, meta)
    }

    /// Se niega a exportar sobre el original.
    pub fn check_destination(&self, dest: &Path) -> Result<()> {
        check_not_source(self.path.as_deref(), dest)
    }

    /// Escribe un render ya hecho como exportación, etiquetado con `icc`: las mismas garantías para cualquier proceso
    /// (destino distinto del original, temporal y renombrado, original intacto después). Con `meta`, los metadatos que lleva.
    // Cada argumento es una cosa distinta de la exportación; agruparlos sólo por el número escondería cuál es cuál.
    #[allow(clippy::too_many_arguments)]
    pub fn write_export(
        &self,
        buf: &RenderBuffer,
        icc: &[u8],
        profile: &str,
        dest: &Path,
        format: ExportFormat,
        meta: &ExportMeta,
        cancel: &AtomicBool,
    ) -> Result<ExportReport> {
        self.check_destination(dest)?;
        self.encode_export(buf, icc, profile, format, meta)?.write(dest, cancel)
    }

    /// Codifica un render ya hecho como exportación, sin escribirlo: lo que escribe [`Encoded::write`].
    pub fn encode_export(
        &self,
        buf: &RenderBuffer,
        icc: &[u8],
        profile: &str,
        format: ExportFormat,
        meta: &ExportMeta,
    ) -> Result<Encoded> {
        let bits = if format.out_max() == 65_535 { 16 } else { 8 };
        if buf.bits() != bits {
            return Err(Error::Internal(format!("render de {} bits para un formato de {bits}", buf.bits())));
        }
        let bytes = codec::encode_with(buf, icc, format, meta)?;
        Ok(Encoded {
            bytes,
            width: buf.width,
            height: buf.height,
            bits,
            profile: profile.to_string(),
            metadata: meta.carried.clone(),
            metadata_notes: meta.notes.clone(),
            source: self.path.clone(),
            source_sha256: self.sha256.clone(),
        })
    }
}

/// Se niega a escribir en `dest` si es el original `src`.
fn check_not_source(src: Option<&Path>, dest: &Path) -> Result<()> {
    if let Some(src) = src {
        let same = match (std::fs::canonicalize(src), std::fs::canonicalize(dest)) {
            (Ok(a), Ok(b)) => a == b,
            _ => src == dest,
        };
        if same {
            return Err(Error::WouldOverwriteOriginal(dest.display().to_string()));
        }
    }
    Ok(())
}

/// Una exportación codificada y aún sin escribir (I13.4, X5): los bytes del fichero y lo que dirá su informe. Lleva el
/// original del que salió para negarse a escribir sobre él y comprobar después que sigue intacto, aunque la sesión ya no
/// exista.
#[derive(Debug, Clone)]
pub struct Encoded {
    bytes: Vec<u8>,
    width: u32,
    height: u32,
    bits: u8,
    profile: String,
    metadata: Vec<String>,
    metadata_notes: Vec<String>,
    source: Option<PathBuf>,
    source_sha256: String,
}

impl Encoded {
    /// Los bytes del fichero.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Lo escribe en `dest` con las garantías de [`Session::write_export`]: nunca sobre su original, en un temporal que se
    /// renombra (un fallo o una cancelación no deja un fichero a medias) y con el original comprobado después.
    pub fn write(&self, dest: &Path, cancel: &AtomicBool) -> Result<ExportReport> {
        check_not_source(self.source.as_deref(), dest)?;
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let bytes = &self.bytes;
        let dir = dest.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let name = dest.file_name().ok_or_else(|| Error::Io("destino sin nombre".into()))?;
        // Con la huella del nombre y no con el nombre: uno que ya mide lo máximo no admite ni una letra más. El mismo cada vez, para
        // que el que deje una app muerta a mitad se pise al repetirlo.
        let huella = &sha256_hex(name.as_encoded_bytes())[..16];
        let tmp = dir.join(format!(".{huella}.cedarlabs-tmp"));
        let write = || -> std::io::Result<()> {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(bytes)?;
            f.sync_all()?;
            std::fs::rename(&tmp, dest)
        };
        if let Err(e) = write() {
            let _ = std::fs::remove_file(&tmp);
            let que = match e.kind() {
                std::io::ErrorKind::NotFound => "su carpeta ya no está".into(),
                _ => motivo(&e),
            };
            return Err(Error::Io(format!("{}: {que}", dest.display())));
        }
        if let Some(p) = &self.source {
            let b = read_original(p).map_err(|e| {
                Error::Io(format!(
                    "la exportación se hizo, pero no se puede comprobar que el original siga intacto: {e}"
                ))
            })?;
            if sha256_hex(&b) != self.source_sha256 {
                return Err(Error::Internal(format!(
                    "el original cambió durante la sesión ({}): la exportación se hizo, pero hay que revisarlo",
                    p.display()
                )));
            }
        }
        Ok(ExportReport {
            path: dest.display().to_string(),
            bytes: bytes.len() as u64,
            sha256: sha256_hex(bytes),
            width: self.width,
            height: self.height,
            bits: self.bits,
            profile: self.profile.clone(),
            source_unchanged: true,
            metadata: self.metadata.clone(),
            metadata_notes: self.metadata_notes.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::OpKind;
    use crate::tone::RenderData;

    /// Un TIFF de 16 bits con un degradado suave, codificado con el propio motor.
    pub(crate) fn tiff_de_prueba(w: u32, h: u32) -> Vec<u8> {
        let mut v = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                v.extend_from_slice(&[
                    (x * 65_535 / w) as u16,
                    (y * 65_535 / h) as u16,
                    ((x + y) * 30_000 / (w + h)) as u16,
                    65_535,
                ]);
            }
        }
        let buf = RenderBuffer { width: w, height: h, channels: 4, data: RenderData::U16(v) };
        codec::encode(&buf, &crate::icc::srgb_profile(), ExportFormat::Tiff16).unwrap()
    }

    fn doc(ev: f64, amount: f64) -> EditDocument {
        let mut d = EditDocument::default();
        d.ops[0].kind = OpKind::Exposure { ev };
        d.ops[1].kind = OpKind::Contrast { amount };
        d
    }

    #[test]
    fn cambiar_el_contraste_no_recalcula_lo_anterior() {
        let s = Session::from_bytes(&tiff_de_prueba(800, 600)).unwrap();
        let no = AtomicBool::new(false);
        let req = RenderRequest { max_side: 256, bits: 8, clip_overlay: false };
        s.render(&doc(0.5, 10.0), req, &no).unwrap();
        let a = s.stats();
        assert_eq!((a.proxy, a.tone_lut), (1, 1));
        s.render(&doc(0.5, 30.0), req, &no).unwrap();
        let b = s.stats();
        assert_eq!(b.proxy, 1, "la vista reducida sigue en caché");
        assert_eq!(b.tone_lut, 2, "sólo la tabla se rehace");
        s.render(&doc(0.5, 10.0), req, &no).unwrap();
        assert_eq!(s.stats().tone_lut, 2, "volver a un estado anterior lo saca de la caché");
        s.histogram(&doc(0.5, 10.0)).unwrap();
        s.histogram(&doc(0.5, 20.0)).unwrap();
        assert_eq!(s.stats().source_counts, 1, "la cuenta de origen se hace una vez");
    }

    #[test]
    fn la_cache_respeta_su_presupuesto() {
        let s = Session::from_bytes(&tiff_de_prueba(300, 200)).unwrap();
        s.set_cache_budget(400_000);
        let no = AtomicBool::new(false);
        for i in 0..10 {
            s.render(&doc(i as f64 * 0.3, 0.0), RenderRequest { max_side: 0, bits: 16, clip_overlay: false }, &no)
                .unwrap();
        }
        let c = s.cache.lock().unwrap();
        assert!(c.used <= 400_000, "{} bytes", c.used);
        assert_eq!(c.used, c.entries.values().map(|e| e.bytes).sum::<usize>());
    }

    #[test]
    fn vista_previa_y_exportacion_no_difieren_en_color() {
        // Regla 35: en un degradado suave, la vista reducida y la imagen completa reducida después coinciden.
        let s = Session::from_bytes(&tiff_de_prueba(512, 512)).unwrap();
        let no = AtomicBool::new(false);
        let d = doc(1.0, 40.0);
        let small = s.render(&d, RenderRequest { max_side: 128, bits: 16, clip_overlay: false }, &no).unwrap();
        let full = s.render(&d, RenderRequest { max_side: 0, bits: 16, clip_overlay: false }, &no).unwrap();
        let (RenderData::U16(a), RenderData::U16(b)) = (&small.data, &full.data) else { panic!() };
        let trc = s.image().color.trc(0).clone();
        let enc = crate::icc::Encoder::new(&trc, 65_535);
        let mut peor = 0i32;
        for y in 0..small.height as usize {
            for x in 0..small.width as usize {
                for c in 0..3 {
                    let mut acc = 0.0;
                    for dy in 0..4 {
                        for dx in 0..4 {
                            let i = ((y * 4 + dy) * 512 + x * 4 + dx) * 4 + c;
                            acc += trc.to_linear(b[i] as f64 / 65_535.0);
                        }
                    }
                    let ref_code = enc.encode(acc / 16.0) as i32;
                    peor = peor.max((a[(y * small.width as usize + x) * 4 + c] as i32 - ref_code).abs());
                }
            }
        }
        // Operar y luego promediar no es lo mismo que promediar y luego operar; en un degradado suave, < 0,5 %.
        assert!(peor < 330, "diferencia máxima de {peor} códigos de 65.535");
    }

    #[test]
    fn exportar_no_toca_el_original_ni_lo_sobrescribe() {
        let dir = tempdir();
        let src = dir.join("original.tif");
        std::fs::write(&src, tiff_de_prueba(64, 48)).unwrap();
        let antes = sha256_hex(&std::fs::read(&src).unwrap());
        let s = Session::open(&src).unwrap();
        let no = AtomicBool::new(false);
        assert!(matches!(
            s.export(&doc(1.0, 0.0), &src, ExportFormat::Tiff16, &no),
            Err(Error::WouldOverwriteOriginal(_))
        ));
        let alias = dir.join(".").join("original.tif");
        assert!(matches!(
            s.export(&doc(1.0, 0.0), &alias, ExportFormat::Jpeg { quality: 90 }, &no),
            Err(Error::WouldOverwriteOriginal(_))
        ));
        let out = dir.join("revelado.tif");
        let r = s.export(&doc(1.0, 0.0), &out, ExportFormat::Tiff16, &no).unwrap();
        assert!(r.source_unchanged);
        assert_eq!(sha256_hex(&std::fs::read(&src).unwrap()), antes);
        let (img, _) = codec::decode(&std::fs::read(&out).unwrap()).unwrap();
        assert_eq!((img.width, img.height), (64, 48));
        assert_eq!(img.color.icc.as_slice(), s.icc());
        let restos: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("cedarlabs-tmp"))
            .collect();
        assert!(restos.is_empty(), "quedó un temporal");
    }

    #[test]
    fn exportar_el_documento_neutro_reproduce_el_original() {
        let bytes = tiff_de_prueba(40, 30);
        let s = Session::from_bytes(&bytes).unwrap();
        let dir = tempdir();
        let out = dir.join("neutro.tif");
        s.export(&EditDocument::default(), &out, ExportFormat::Tiff16, &AtomicBool::new(false)).unwrap();
        let (a, _) = codec::decode(&bytes).unwrap();
        let (b, _) = codec::decode(&std::fs::read(&out).unwrap()).unwrap();
        assert_eq!(a.pixels, b.pixels);
    }

    #[test]
    fn el_mismo_documento_da_el_mismo_resultado() {
        let bytes = tiff_de_prueba(120, 90);
        let d = doc(-0.7, 55.0);
        let r = RenderRequest { max_side: 0, bits: 16, clip_overlay: false };
        let a = Session::from_bytes(&bytes).unwrap().render(&d, r, &AtomicBool::new(false)).unwrap();
        let b = Session::from_bytes(&bytes)
            .unwrap()
            .render(&EditDocument::from_json(&d.to_json()).unwrap(), r, &AtomicBool::new(false))
            .unwrap();
        assert_eq!(a, b, "§22: reproducible desde el original y el documento");
    }

    fn tempdir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("cedar-{}-{}", std::process::id(), rand_suffix()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn rand_suffix() -> u64 {
        use std::time::{SystemTime, UNIX_EPOCH};
        static N: AtomicU64 = AtomicU64::new(0);
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos() as u64
            ^ N.fetch_add(1, Ordering::Relaxed) << 48
    }
}
