//! Una imagen abierta, revelada con cualquier proceso (DT021).
//!
//! El proceso 1 (documentos de 0.1) sigue en el motor propio, sin cambiar un bit. El proceso 2 pasa la imagen una vez
//! al espacio de trabajo (lineal Rec.2020, `entrada`) y la revela con Lightcraft, que guarda sus etapas en su propia
//! caché: mover un deslizador sólo recalcula lo que depende de él.
//!
//! Salida del proceso 2: la vista va en Display P3 (las pantallas de los Mac son P3, y ColorSync la adapta a la que
//! haya); la exportación, en el espacio estándar del original si es uno de los cinco, o en Display P3 si no. Cada
//! búfer va con el perfil que lo describe.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Instant;

use cedar_engine::codec::{ExportFormat, SourceFormat};
use cedar_engine::histogram::{ClipCounts, Histogram, lstar};
use cedar_engine::image::{Image, Pixels};
use cedar_engine::pipeline::{self, Encoded, ExportReport, ImageInfo, RenderRequest, StatsSnapshot};
use cedar_engine::tone::{RenderBuffer, RenderData};
use cedar_engine::{Error, Result};
use lightcraft_pipeline::geometry::Frame;
use lightcraft_pipeline::{DeepSamples, OutputDepth, OutputSpace, PixelWindow, SourceInfo, StageCache, render_cached};
use lightcraft_raster::Rgb32f;
use lightcraft_raster::scope::{LabHistogram, ScopeSpace, Vectorscope, Waveform};
use rayon::prelude::*;
use serde::Serialize;

use crate::datos::Datos;
use crate::documento::{DEFAULT_BORDER, Develop, Document, Material, SLIDE_MAX_BLACK, SlideMeasure, StandardSpace};
use crate::fotograma::{self, Motivo};
use crate::gris::neutral_to_gray;
use crate::leer::{self, Densidad, Punto};
use crate::metadatos::Metadatos;
use crate::receta::ExportSettings;
use crate::retoque::{self, Mota};
use crate::salida::{ExportOptions, MetadataPolicy, Resize, SharpenFor, output_sharpen_u8, output_sharpen_u16};
use crate::tecnico::{self, Juicio, Lectura};
use crate::{automatico, color_punto, curva, encuadre, entrada, geometria, perfiles, raw};

/// El espacio de la vista del proceso 2.
pub const VIEW_SPACE: OutputSpace = OutputSpace::DisplayP3;
/// Lado mayor del render sobre el que se calcula el histograma del proceso 2.
pub const HISTOGRAM_SIDE: u32 = 1024;
/// Cuántos histogramas de vistas recientes guarda la sesión (I13.6, T036): los de un arrastre que llegan uno tras otro.
const HISTOGRAMAS_RECIENTES: usize = 4;
/// El borde que mide el velo de una diapositiva por defecto: una franja de la montura del 3 % de cada lado (I11).
pub const SLIDE_BORDER: f64 = 0.03;
/// Lo más que puede abrirse la franja medida (p90 − p10 de la luminancia) para tomarla por una montura: la de la ficha
/// abre ~0,003 con el ruido y la luz parásita; una zona con imagen, mucho más.
pub const SLIDE_MAX_SPREAD: f64 = 0.01;
/// Un canal de la imagen de trabajo (Rec.2020 lineal) por debajo de −esto o por encima de 1 + esto está fuera de la gama
/// de trabajo, no redondeado: el redondeo de las matrices da como mucho −1,7e-17 y 1,0 exacto, y un ProPhoto saturado
/// llega a −8e-2 y a 1,105 (medido el 16-dic en los ficheros de prueba, I12).
pub const WORKING_GAMUT_TOLERANCE: f32 = 1e-6;

/// Si un píxel de la imagen de trabajo cae fuera de la gama de trabajo (algún canal fuera de [0, 1] más la tolerancia).
pub fn outside_working_gamut(p: &[f32; 3]) -> bool {
    p.iter().any(|&v| !(-WORKING_GAMUT_TOLERANCE..=1.0 + WORKING_GAMUT_TOLERANCE).contains(&v))
}
/// Los códigos del mapa de lo no capturado (I11, A5): qué no se puede recuperar porque no está en el original, y qué
/// recorta el revelado (eso sí se recupera cambiando los ajustes). Un píxel lleva el primero que cumple, en este orden:
/// lo del original manda. La regla es la de los avisos de recorte de Lightcraft (`visualize::clip_warnings`): un canal
/// basta.
pub mod capture {
    /// Hay información y el revelado no la recorta.
    pub const OK: u8 = 0;
    /// Un canal del original en su código máximo: lo que había por encima no se capturó.
    pub const SOURCE_HIGH: u8 = 1;
    /// Un canal del original en 0: lo que había por debajo no se capturó. (El suelo de ruido medido en la montura no
    /// entra: no pasó R2 de la ficha de I11.)
    pub const SOURCE_LOW: u8 = 2;
    /// Un canal de la vista de 8 bits (la que enseña la app) en 255: se recupera bajando la exposición o las altas luces.
    pub const RENDER_HIGH: u8 = 3;
    /// Un canal de la vista de 8 bits en 0: se recupera subiendo las sombras o los negros.
    pub const RENDER_LOW: u8 = 4;
}

/// La marca de recorte de 0.2 sobre la vista (I13.2, D2), con los colores de la de 0.1: magenta lo que no está en el
/// original, rojo las luces y azul las sombras que recorta el revelado. Lo que no está marcado se queda como estaba.
fn pintar_marca(v: &mut [u8], codes: &[u8]) {
    v.as_chunks_mut::<4>().0.par_iter_mut().zip(codes).for_each(|(p, &c)| {
        let color = match c {
            capture::SOURCE_HIGH | capture::SOURCE_LOW => [255, 0, 255],
            capture::RENDER_HIGH => [255, 0, 0],
            capture::RENDER_LOW => [0, 0, 255],
            _ => return,
        };
        p[..3].copy_from_slice(&color);
    });
}

/// Un píxel de la vista fuera de la foto, en lo guardado de la marca: ahí no se marca ni lo del revelado.
const FUERA_DE_LA_FOTO: u8 = u8::MAX;

/// Los tamaños de vista cuya marca del original se guarda: el de arrastrar y el de soltar (T035).
const MARCAS_GUARDADAS: usize = 2;

/// Lo del original en cada píxel de una vista (T035): `capture::OK`, `SOURCE_HIGH`, `SOURCE_LOW` o `FUERA_DE_LA_FOTO`. No
/// depende del revelado: sólo de la geometría (`None`, la neutra) y del tamaño, que son su clave.
struct MarcaDelOriginal {
    geometria: Option<Frame>,
    ancho: usize,
    alto: usize,
    codes: Arc<Vec<u8>>,
}

/// El mapa de lo no capturado, al tamaño de un render: un código de `capture` por píxel y cuántos hay de cada uno.
#[derive(Debug, Clone, Serialize)]
pub struct CaptureMap {
    pub width: u32,
    pub height: u32,
    #[serde(skip)]
    pub codes: Vec<u8>,
    /// Cuántos píxeles de cada código, en el orden de `capture` (0 a 4).
    pub counts: [u64; 5],
    /// Píxeles del original (a su tamaño) que, leídos con la interpretación del documento, caen fuera de la gama de
    /// trabajo (algún canal de Rec.2020 lineal por debajo de 0 o por encima de 1): el revelado no conserva su color
    /// (Lightcraft pone a 0 las componentes negativas y comprime las de más de 1; medido en I12). Sólo pasa con
    /// originales más amplios que Rec.2020, como ProPhoto (DT025).
    pub outside_working_gamut: u64,
}

/// Un render con el perfil que describe sus valores.
pub struct Rendered<'a> {
    pub buffer: RenderBuffer,
    pub icc: &'a [u8],
}

/// La vista que se enseña (`Session::render_view`): sus píxeles son también de la sesión mientras su histograma está por
/// contar (T043). Nadie los escribe.
pub struct SharedView<'a> {
    pub buffer: Arc<RenderBuffer>,
    pub icc: &'a [u8],
}

impl<'a> From<Rendered<'a>> for SharedView<'a> {
    fn from(r: Rendered<'a>) -> Self {
        SharedView { buffer: Arc::new(r.buffer), icc: r.icc }
    }
}

/// De qué depende la base que se ve en el borde de un escaneo.
type ClaveBase = (Option<StandardSpace>, Material, lightcraft_geom::Orientation, lightcraft_develop::Crop);

/// El histograma de una vista reciente: contado, o los píxeles de los que saldrá si se pide (T043).
#[derive(Clone)]
enum HistogramaVista {
    Contado(Histogram),
    PorContar(Arc<RenderBuffer>),
}

#[derive(Debug, Clone, Serialize)]
pub struct Stats {
    #[serde(flatten)]
    pub engine: StatsSnapshot,
    /// Veces que la imagen se pasó al espacio de trabajo (una por sesión, si se revela con el proceso 2).
    pub working: u64,
    /// Renders del proceso 2.
    pub develop_renders: u64,
    /// Vistas del proceso 2 que reveló la GPU (I13.6, F2).
    pub gpu_renders: u64,
    /// Por qué la última vista que se pidió a la GPU salió de la CPU (`None` si la hizo la GPU o no se le pidió).
    pub gpu_fallback: Option<String>,
    /// Lo que tardó cada etapa de la última vista del proceso 2 (T036), para saber de dónde sale un paso lento.
    pub last_view_ms: Option<TiemposVista>,
    /// Vistas recientes cuyo histograma no se ha pedido: la sesión guarda sus píxeles (T043).
    pub pending_histograms: usize,
    /// Veces que se ha contado el original para la marca de recorte, y lo que ocupa lo guardado (T035).
    pub source_marks: u64,
    pub source_marks_bytes: usize,
}

/// Las etapas de una vista del proceso 2, en milisegundos (T036).
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct TiemposVista {
    /// El revelado de Lightcraft (`try_render` por la GPU o `render_cached` por la CPU).
    pub render: f64,
    /// Pasar su salida al búfer de la vista (RGBX).
    pub convert: f64,
    /// El histograma sobre ese búfer.
    pub histogram: f64,
    /// La marca de recorte, si se pidió.
    pub overlay: f64,
    /// Todo `render` del documento de 0.2.
    pub total: f64,
}

/// La fuente de una diapositiva con su velo restado, y la lectura y la medida con que se hizo.
type FuenteDiapositiva = (Option<StandardSpace>, SlideMeasure, Arc<Rgb32f>);

pub struct Session {
    engine: pipeline::Session,
    working: OnceLock<Arc<Rgb32f>>,
    /// Si el original es un RAW de cámara (T067).
    raw: bool,
    /// La imagen de trabajo leída con un perfil asignado, para el espacio con que se hizo (I12).
    assigned: Mutex<Option<(StandardSpace, Arc<Rgb32f>)>>,
    /// La búsqueda de motas del escaneo, para el perfil con que se hizo: mover la sensibilidad no la repite (0.5, DT085).
    motas: Mutex<Option<(Option<StandardSpace>, Arc<crate::polvo::Busqueda>)>>,
    /// La imagen de trabajo con el velo de la diapositiva restado, para la asignación y la medida con que se hizo.
    slide_source: Mutex<Option<FuenteDiapositiva>>,
    /// Píxeles recortados del original por canal (alto, bajo), para el histograma del proceso 2.
    source_clip: OnceLock<Vec<(u64, u64)>>,
    cache: StageCache,
    /// Las etapas de la última ventana revelada para leer un punto (T086).
    cache_punto: StageCache,
    /// Los histogramas de las últimas vistas del proceso 2 con su documento, la más reciente al final: la app lo pide justo
    /// después de cada render, y así no hace falta otro (medido: 45 ms aparte frente a ~2 ms sobre el búfer de la vista).
    /// Varias, no sólo la última: si mientras tanto llegó la vista del paso siguiente, el de la anterior se revelaba otra vez
    /// por la CPU y frenaba a la siguiente por la GPU (I13.6, T036: pasos de 70–80 ms en el guion).
    last_histogram: Mutex<std::collections::VecDeque<(Develop, HistogramaVista)>>,
    /// Las vistas de 8 bits sin marcas que alguien enseña, la más reciente al final (T086).
    vistas: Mutex<Vec<(Develop, Weak<RenderBuffer>)>>,
    /// La base de la película de la última pregunta, con lo que la decide (T086).
    base: Mutex<Option<(ClaveBase, Option<[f64; 3]>)>>,
    working_count: AtomicU64,
    renders: AtomicU64,
    /// Si la vista de 8 bits se pide a la GPU de Lightcraft (I13.6, F2, DT051); apagado por defecto.
    gpu: AtomicBool,
    gpu_renders: AtomicU64,
    gpu_fallback: Mutex<Option<String>>,
    /// Las etapas de la última vista (T036).
    last_view_ms: Mutex<Option<TiemposVista>>,
    /// Revelado y conversión del último `render_v2_en` de una vista, que `render` completa.
    etapas_render: Mutex<(f64, f64)>,
    /// Lo del original de la marca de recorte, la más reciente al final (T035).
    marcas: Mutex<Vec<MarcaDelOriginal>>,
    marcas_contadas: AtomicU64,
    /// Los metadatos del original, para la exportación (I12).
    metadatos: Metadatos,
}

impl Session {
    /// Una sesión sobre un motor ya abierto, sin los metadatos del fichero (sólo su resolución, que guarda el motor).
    pub fn new(engine: pipeline::Session) -> Self {
        let m = Metadatos::leer(&[], engine.resolution());
        Self::with_metadata(engine, m)
    }

    fn with_metadata(engine: pipeline::Session, metadatos: Metadatos) -> Self {
        Session {
            metadatos,
            engine,
            working: OnceLock::new(),
            raw: false,
            assigned: Mutex::new(None),
            motas: Mutex::new(None),
            slide_source: Mutex::new(None),
            source_clip: OnceLock::new(),
            cache: StageCache::default(),
            cache_punto: StageCache::default(),
            last_histogram: Mutex::new(std::collections::VecDeque::new()),
            vistas: Mutex::new(Vec::new()),
            base: Mutex::new(None),
            working_count: AtomicU64::new(0),
            renders: AtomicU64::new(0),
            gpu: AtomicBool::new(false),
            gpu_renders: AtomicU64::new(0),
            gpu_fallback: Mutex::new(None),
            last_view_ms: Mutex::new(None),
            etapas_render: Mutex::new((0.0, 0.0)),
            marcas: Mutex::new(Vec::new()),
            marcas_contadas: AtomicU64::new(0),
        }
    }

    /// Abre un fichero: lo lee una vez, para la imagen y para sus metadatos.
    pub fn open(path: &Path) -> Result<Self> {
        let bytes = pipeline::read_original(path)?;
        let mut s = Self::from_bytes(&bytes)?;
        s.engine = s.engine.at(path);
        Ok(s)
    }

    /// Un RAW de cámara se reconoce antes que nada: un DNG empieza como un TIFF, y leído como tal se abría su miniatura
    /// como si fuera la foto (T067).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if raw::formato(bytes).is_some() {
            return Self::de_un_raw(bytes);
        }
        let engine = pipeline::Session::from_bytes(bytes)?;
        let m = Metadatos::leer(bytes, engine.resolution());
        Ok(Self::with_metadata(engine, m))
    }

    fn de_un_raw(bytes: &[u8]) -> Result<Self> {
        let r = raw::revelar(bytes)?;
        let engine = pipeline::Session::from_decoded(r.copia, SourceFormat::Raw(r.formato), bytes, None);
        let mut s = Self::with_metadata(engine, Metadatos::leer(bytes, None));
        s.working = OnceLock::from(Arc::new(r.trabajo));
        s.raw = true;
        Ok(s)
    }

    /// Si el original es un RAW de cámara (T067).
    pub fn is_raw(&self) -> bool {
        self.raw
    }

    /// Cómo mira Lightcraft el original con un documento.
    fn fuente(&self, d: &Develop) -> SourceInfo {
        if self.raw { raw::fuente(d.interpretation.material) } else { SourceInfo::default() }
    }

    /// Lo que se comprueba de un documento antes de usarlo en esta sesión: que se sostiene y que casa con el original.
    fn comprobar(&self, d: &Develop) -> Result<()> {
        d.validate()?;
        if self.is_raw() && d.interpretation.assign.is_some() {
            return Err(Error::InvalidEdit(
                "un RAW no lleva perfil que cambiar: su color sale de los números del sensor".into(),
            ));
        }
        Ok(())
    }

    pub fn engine(&self) -> &pipeline::Session {
        &self.engine
    }

    /// Los metadatos del original (I12).
    pub fn metadatos(&self) -> &Metadatos {
        &self.metadatos
    }

    pub fn info(&self) -> ImageInfo {
        self.engine.info()
    }

    /// El perfil del original (el incrustado o el asignado).
    pub fn icc(&self) -> &[u8] {
        self.engine.icc()
    }

    pub fn stats(&self) -> Stats {
        Stats {
            engine: self.engine.stats(),
            working: self.working_count.load(Ordering::Relaxed),
            develop_renders: self.renders.load(Ordering::Relaxed),
            gpu_renders: self.gpu_renders.load(Ordering::Relaxed),
            gpu_fallback: self.gpu_fallback.lock().expect("motivo de la GPU").clone(),
            last_view_ms: *self.last_view_ms.lock().expect("etapas de la vista"),
            pending_histograms: {
                let recientes = self.last_histogram.lock().expect("histograma");
                recientes.iter().filter(|(_, h)| matches!(h, HistogramaVista::PorContar(_))).count()
            },
            source_marks: self.marcas_contadas.load(Ordering::Relaxed),
            source_marks_bytes: self.marcas.lock().expect("marcas").iter().map(|m| m.codes.len()).sum(),
        }
    }

    /// La vista de 8 bits del revelado de 0.2 por la GPU de Lightcraft, o no (I13.6, F2, DT051). La exportación y lo de 16
    /// bits van siempre por la CPU, la referencia; si la GPU no puede con una vista, la hace la CPU y `stats` dice por qué.
    pub fn set_gpu(&self, on: bool) {
        self.gpu.store(on, Ordering::Relaxed);
    }

    pub fn set_cache_budget(&self, bytes: usize) {
        self.engine.set_cache_budget(bytes);
    }

    /// La imagen en el espacio de trabajo; se calcula la primera vez que hace falta.
    pub fn working(&self) -> Arc<Rgb32f> {
        self.working
            .get_or_init(|| {
                self.working_count.fetch_add(1, Ordering::Relaxed);
                Arc::new(entrada::to_working(self.engine.image()))
            })
            .clone()
    }

    /// La imagen de trabajo de un documento: la del fichero o, con un perfil asignado (`interpretation.assign`), la de
    /// sus números leídos en ese espacio. Se guarda la última asignación: cambiarla la recalcula una vez.
    pub fn working_for(&self, d: &Develop) -> Arc<Rgb32f> {
        let Some(space) = d.interpretation.assign else {
            return self.working();
        };
        let mut guardada = self.assigned.lock().expect("imagen asignada");
        if let Some((sp, w)) = &*guardada
            && *sp == space
        {
            return w.clone();
        }
        self.working_count.fetch_add(1, Ordering::Relaxed);
        let img = self.engine.image();
        let w = Arc::new(entrada::to_working_as(img, &entrada::assigned_color(space, img)));
        *guardada = Some((space, w.clone()));
        w
    }

    fn motas_de(&self, d: &Develop) -> Arc<crate::polvo::Busqueda> {
        let clave = d.interpretation.assign;
        let mut guardada = self.motas.lock().expect("búsqueda de motas");
        if let Some((c, b)) = &*guardada
            && *c == clave
        {
            return b.clone();
        }
        let b = Arc::new(crate::polvo::Busqueda::de(&crate::polvo::reducida(&self.working_for(d))));
        *guardada = Some((clave, b.clone()));
        b
    }

    /// Las motas y pelusas que se ven dentro del recorte de `d`, para revisarlas (0.5, DT085): no cambia nada. Sólo en una
    /// película; en una foto digital, error.
    pub fn find_dust(&self, d: &Develop, sensibilidad: f64) -> Result<Vec<Mota>> {
        self.comprobar(d)?;
        // antes de buscar, que cuesta
        retoque::pelicula(d)?;
        retoque::buscar(&self.motas_de(d), &self.working_for(d), d, sensibilidad)
    }

    /// `d` con las motas `motas` quitadas: cada una, un retoque.
    pub fn remove_dust(&self, d: &Develop, motas: &[Mota]) -> Result<Develop> {
        self.comprobar(d)?;
        retoque::quitar(&self.working_for(d), d, motas)
    }

    /// Un clic o un arrastre de la herramienta de retocar en la vista ([`retoque::marcado`]).
    pub fn retouch(&self, d: &Develop, puntos: &[[f64; 2]], radio: f64) -> Result<Develop> {
        self.comprobar(d)?;
        let b = (d.interpretation.material != Material::Digital && puntos.len() == 1).then(|| self.motas_de(d));
        let src = self.working_for(d);
        let m = retoque::marcado(b.as_deref(), &src, d, puntos, radio)?;
        retoque::quitar(&src, d, &[m])
    }

    /// Los retoques de `d` donde se ven, en su orden.
    pub fn retouches(&self, d: &Develop) -> Result<Vec<Mota>> {
        self.comprobar(d)?;
        let img = self.engine.image();
        Ok(retoque::en_vista(img.width as usize, img.height as usize, d))
    }

    /// Render de un documento: la vista y la exportación pasan por aquí.
    pub fn render(&self, doc: &Document, req: RenderRequest, cancel: &AtomicBool) -> Result<Rendered<'_>> {
        let v = self.render_con(doc, req, cancel, false)?;
        // con el histograma ya contado, la sesión no se ha quedado los píxeles: no se copian
        let buffer = Arc::try_unwrap(v.buffer).unwrap_or_else(|b| (*b).clone());
        Ok(Rendered { buffer, icc: v.icc })
    }

    /// `render`, para enseñarlo: con la GPU puesta, una vista de 8 bits sin marca se entrega sin contar antes su histograma,
    /// que se cuenta de esos mismos píxeles cuando se pide (T043). Las demás, como `render`.
    pub fn render_view(&self, doc: &Document, req: RenderRequest, cancel: &AtomicBool) -> Result<SharedView<'_>> {
        let v = self.render_con(doc, req, cancel, true)?;
        // Se apunta sin quedársela: mientras la enseñe quien la pidió, se puede leer (T086); después no ocupa nada.
        if let Document::V2(d) = doc
            && req.bits == 8
            && !req.clip_overlay
        {
            let mut vistas = self.vistas.lock().expect("vistas");
            vistas.retain(|(v, b)| v != d.as_ref() && b.strong_count() > 0);
            vistas.push((d.as_ref().clone(), Arc::downgrade(&v.buffer)));
        }
        Ok(v)
    }

    fn render_con(
        &self,
        doc: &Document,
        req: RenderRequest,
        cancel: &AtomicBool,
        histograma_despues: bool,
    ) -> Result<SharedView<'_>> {
        match doc {
            Document::V1(d) => {
                Ok(SharedView { buffer: Arc::new(self.engine.render(d, req, cancel)?), icc: self.engine.icc() })
            }
            Document::V2(d) => {
                if req.clip_overlay && req.bits != 8 {
                    return Err(Error::InvalidEdit(
                        "la marca de recorte del revelado de 0.2 es de la vista de 8 bits, donde se mide".into(),
                    ));
                }
                let t0 = Instant::now();
                *self.etapas_render.lock().expect("etapas del render") = (0.0, 0.0);
                let mut buffer = self.render_v2(d, req.max_side, req.bits, VIEW_SPACE, cancel)?;
                let (render, convert) = *self.etapas_render.lock().expect("etapas del render");
                // El histograma, de la vista sin marca: la marca pinta encima. Sin GPU no se deja para después: cada vista
                // tarda mucho más que su cuenta.
                let despues =
                    histograma_despues && !req.clip_overlay && req.bits == 8 && self.gpu.load(Ordering::Relaxed);
                let (mut histogram, mut contado) = (0.0, None);
                if !despues {
                    let t1 = Instant::now();
                    contado = Some(self.histogram_of(&buffer));
                    histogram = t1.elapsed().as_secs_f64() * 1e3;
                }
                if req.clip_overlay {
                    let codes = self.capture_codes(&buffer, d)?;
                    let RenderData::U8(v) = &mut buffer.data else {
                        return Err(Error::Internal("el render de 8 bits no es de 8 bits".into()));
                    };
                    pintar_marca(v, &codes);
                }
                let total = t0.elapsed().as_secs_f64() * 1e3;
                let overlay = (total - render - convert - histogram).max(0.0);
                *self.last_view_ms.lock().expect("etapas de la vista") =
                    Some(TiemposVista { render, convert, histogram, overlay, total });
                let buffer = Arc::new(buffer);
                let h = contado.map_or_else(|| HistogramaVista::PorContar(buffer.clone()), HistogramaVista::Contado);
                let mut recientes = self.last_histogram.lock().expect("histograma");
                recientes.retain(|(doc, _)| doc != d.as_ref());
                if recientes.len() >= HISTOGRAMAS_RECIENTES {
                    recientes.pop_front();
                }
                recientes.push_back(((**d).clone(), h));
                drop(recientes);
                Ok(SharedView { buffer, icc: perfiles::profile(VIEW_SPACE) })
            }
        }
    }

    fn render_v2(
        &self,
        d: &Develop,
        max_side: u32,
        bits: u8,
        space: OutputSpace,
        cancel: &AtomicBool,
    ) -> Result<RenderBuffer> {
        self.render_v2_en(d, Caja::Lado(max_side), bits, space, cancel, Mirada::default())
    }

    /// Calcula ya, en el pool de fondo y esperándolo (sólo la CPU), los modelos de ruido de toda la foto que necesitará el primer borrador de un
    /// arrastre del ruido de color a `max_side` px (T038), y los deja donde ese revelado por la GPU los toma en vez de
    /// calcularlos (`lightcraft_gpu::prewarm_noise`, parche de CedarLabs): las mismas funciones sobre el mismo plan, el mismo
    /// resultado. Con el documento tal cual salvo, si su ruido de color está a 0, ése a 25 (el modelo no depende de su valor,
    /// sólo de que esté puesto). `true` si calculó algo; `false` si ya estaba, la sesión no usa la GPU o el documento no es de
    /// 0.2. Con la herramienta de recorte abierta (`recortar` apagado), el de la vista sin recortar.
    pub fn precalentar_ruido(&self, doc: &Document, max_side: u32, recortar: bool) -> Result<bool> {
        let Document::V2(d) = doc else { return Ok(false) };
        if !self.gpu.load(Ordering::Relaxed) {
            return Ok(false);
        }
        self.comprobar(d)?;
        let src = self.source_for(d);
        let req = peticion(&src, d, Caja::Lado(max_side), VIEW_SPACE, OutputDepth::U8, recortar);
        let mut ajustes = d.effective();
        if ajustes.detail.nr_color == 0.0 {
            ajustes.detail.nr_color = 25.0;
        }
        // En el pool de fondo (QoS `utility`, `fondo`): sus hilos no quitan CPU a la vista.
        Ok(crate::fondo::de_fondo(|| lightcraft_gpu::prewarm_noise(&src, &self.fuente(d), &ajustes, &req, &self.cache)))
    }

    /// La vista de la herramienta de recorte (I13.5, G3): la foto entera, orientada y volteada, sin el recorte ni su
    /// ángulo (`apply_crop` apagado, como el revelado de Lightcraft con su herramienta abierta), a 8 bits en el espacio de
    /// la vista. Sólo el revelado de 0.2 tiene recorte.
    pub fn render_sin_recorte(&self, doc: &Document, max_side: u32, cancel: &AtomicBool) -> Result<Rendered<'_>> {
        let Document::V2(d) = doc else {
            return Err(Error::InvalidEdit("el recorte es del revelado de 0.2".into()));
        };
        let buffer = self.render_v2_en(
            d,
            Caja::Lado(max_side),
            8,
            VIEW_SPACE,
            cancel,
            Mirada { recortar: false, ..Mirada::default() },
        )?;
        Ok(Rendered { buffer, icc: perfiles::profile(VIEW_SPACE) })
    }

    /// La vista con la máscara `id` pintada encima de uno de los [`COLORES_MASCARA`] (T069, M3), con la cobertura con la que el
    /// revelado aplica sus ajustes (`Overlay::Mask` de Lightcraft, con su opacidad de fábrica). No toca el histograma: es el de la foto.
    pub fn render_mascara(
        &self,
        doc: &Document,
        id: u32,
        color: usize,
        max_side: u32,
        cancel: &AtomicBool,
    ) -> Result<Rendered<'_>> {
        let Document::V2(d) = doc else {
            return Err(Error::InvalidEdit("las máscaras son del revelado de 0.2".into()));
        };
        let color = *COLORES_MASCARA
            .get(color)
            .ok_or_else(|| Error::InvalidEdit(format!("no hay ningún color {color} para ver una máscara")))?;
        let encima = u16::try_from(id).map(|id| lightcraft_pipeline::Overlay::Mask {
            id,
            view: lightcraft_pipeline::MaskView::Color,
            color,
            opacity: 50,
        });
        let (Ok(encima), true) = (encima, d.develop.masks.iter().any(|m| m.id == id)) else {
            return Err(Error::InvalidEdit(format!("no hay ninguna máscara {id}")));
        };
        self.render_encima(doc, encima, max_side, cancel)
    }

    /// La vista que ayuda a mover un deslizador (T088), la de Lightcraft al arrastrarlo con ⌥: en los de la luz, lo que se quema o se
    /// pierde; en los de enfoque y ruido, lo que miran. `None` si ese control no tiene ninguna. No toca el histograma.
    pub fn vista_de_control(id: &str) -> Option<lightcraft_pipeline::Overlay> {
        lightcraft_pipeline::Overlay::for_control(id)
    }

    /// [`Session::vista_de_control`] del control `id`, revelada.
    pub fn render_control(&self, doc: &Document, id: &str, max_side: u32, cancel: &AtomicBool) -> Result<Rendered<'_>> {
        let encima = Self::vista_de_control(id)
            .ok_or_else(|| Error::InvalidEdit(format!("el control «{id}» no tiene una vista propia")))?;
        self.render_encima(doc, encima, max_side, cancel)
    }

    /// Las motas en negativo (T088), la «Visualize Spots» de Lightcraft: blanco donde algo pequeño destaca de lo de alrededor y
    /// negro lo demás. `sensibilidad`, de 0 a 100: con más, las más tenues.
    pub fn render_motas(
        &self,
        doc: &Document,
        sensibilidad: u8,
        max_side: u32,
        cancel: &AtomicBool,
    ) -> Result<Rendered<'_>> {
        if sensibilidad > 100 {
            return Err(Error::InvalidEdit(format!("la sensibilidad va de 0 a 100, y es {sensibilidad}")));
        }
        self.render_encima(doc, lightcraft_pipeline::Overlay::Spots(sensibilidad), max_side, cancel)
    }

    /// La vista de 8 bits con lo que Lightcraft pinta encima.
    fn render_encima(
        &self,
        doc: &Document,
        encima: lightcraft_pipeline::Overlay,
        max_side: u32,
        cancel: &AtomicBool,
    ) -> Result<Rendered<'_>> {
        let Document::V2(d) = doc else {
            return Err(Error::InvalidEdit("esas vistas son del revelado de 0.2".into()));
        };
        let mirada = Mirada { encima, ..Mirada::default() };
        let buffer = self.render_v2_en(d, Caja::Lado(max_side), 8, VIEW_SPACE, cancel, mirada)?;
        Ok(Rendered { buffer, icc: perfiles::profile(VIEW_SPACE) })
    }

    /// El cuentagotas de los rangos (T069, M5): el color de la escena en el punto (`x`, `y`) de la vista recortada, de 0 a 1, en el
    /// rango que diga `p` ([`crate::rangos::poner`]). Se lee como lo hace Lightcraft (`mask.sampleColor`): la media de 3 × 3
    /// píxeles de la foto a 384 de lado, sin el grano. Devuelve el documento y la máscara elegida después.
    pub fn pick_range(
        &self,
        d: &Develop,
        activa: Option<u32>,
        x: f64,
        y: f64,
        p: &serde_json::Value,
    ) -> Result<(Develop, Option<u32>)> {
        self.comprobar(d)?;
        let (src, info, s) = (self.source_for(d), self.fuente(d), d.effective());
        let en = en_la_foto(&src, &info, &s, x, y)?;
        let req = lightcraft_pipeline::RenderRequest::fit(384, 384);
        let lab = lightcraft_pipeline::color_range_sample(&src, &info, &s, &req, en)
            .ok_or_else(|| Error::InvalidEdit("el punto está fuera de la foto".into()))?;
        crate::rangos::poner(d, src.width as u32, src.height as u32, activa, lab, p)
    }

    /// Lo que se ve en el punto (`x`, `y`) de la vista de `d`, de 0 a 1 (T086): la media de sus 3 × 3 píxeles, revelados a 16 bits en
    /// sRGB al tamaño de esa vista. Hace falta que se esté enseñando, a 8 bits y sin nada pintado encima.
    pub fn read_point(&self, d: &Develop, x: f64, y: f64) -> Result<Punto> {
        self.comprobar(d)?;
        let (w, h) = self.vista_de(d).map(|v| (v.width as usize, v.height as usize)).ok_or_else(|| {
            Error::InvalidEdit("no se está enseñando esta foto sin marcas encima: no hay valores que leer".into())
        })?;
        let dentro = |t: f64| (0.0..=1.0).contains(&t);
        if !dentro(x) || !dentro(y) || w == 0 || h == 0 {
            return Err(Error::InvalidEdit(format!("el punto ({x}, {y}) está fuera de la foto")));
        }
        let (cx, cy) = (((x * w as f64) as usize).min(w - 1), ((y * h as f64) as usize).min(h - 1));
        let m = leer::margen(w.max(h));
        let tramo = |c: usize, n: usize, m: usize| (c.saturating_sub(m), (c + m + 1).min(n));
        let efectivo = d.effective();
        // La claridad y la neblina miran la foto entera: de un trozo, Lightcraft estima la neblina con una miniatura de 384 px y la
        // claridad con otra rejilla, y en una foto con grano el valor se va de 1 a 3 niveles. De los demás controles, ninguno.
        let entera = efectivo.effects.clarity != 0.0
            || efectivo.effects.dehaze != 0.0
            || efectivo.masks.iter().any(|m| m.adjust.clarity != 0.0 || m.adjust.dehaze != 0.0);
        let ((x0, x1), (y0, y1)) = if entera { ((0, w), (0, h)) } else { (tramo(cx, w, m), tramo(cy, h, m)) };
        let src = self.source_for(d);
        let window = (!entera).then_some(PixelWindow { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
        let req = peticion(&src, d, Caja::Exacta(w, h), OutputSpace::Srgb, OutputDepth::U16, true);
        let req = lightcraft_pipeline::RenderRequest { window, ..req };
        // Con sus propias etapas guardadas: leer un punto no echa las de la vista.
        let r = render_cached(&src, &self.fuente(d), &efectivo, &req, &self.cache_punto);
        let Some(DeepSamples::U16(v)) = r.deep.map(|d| d.samples) else {
            return Err(Error::Internal("Lightcraft no devolvió el render de 16 bits".into()));
        };
        let (ancho, canales) = (x1 - x0, v.len() / ((x1 - x0) * (y1 - y0)));
        if canales < 3 || v.len() != canales * ancho * (y1 - y0) {
            return Err(Error::Internal("el render del punto no cuadra con su tamaño".into()));
        }
        let ((ax, bx), (ay, by)) = (tramo(cx, w, 1), tramo(cy, h, 1));
        let mut suma = [0.0f32; 3];
        for i in (ay..by).flat_map(|b| (ax..bx).map(move |a| (b - y0) * ancho + a - x0)) {
            (0..3).for_each(|c| suma[c] += f32::from(v[i * canales + c]));
        }
        let n = ((bx - ax) * (by - ay)) as f32 * 65_535.0;
        Ok(leer::punto(suma.map(|s| s / n)))
    }

    /// Lo que la película quita de luz en el punto (`x`, `y`) de la vista, de 0 a 1, sobre su base (T086): es del negativo, y no
    /// cambia con los ajustes de la foto. `None` si no se sabe cuál es la base: ni se ha elegido ni se ve en el borde.
    pub fn film_density(&self, d: &Develop, x: f64, y: f64) -> Result<Option<Densidad>> {
        self.comprobar(d)?;
        let Some(n) = &d.interpretation.negative else {
            return Err(Error::InvalidEdit("la densidad es de un negativo, y el material es otro".into()));
        };
        let elegida = if n.advanced { n.base } else { None };
        let Some(base) = elegida.or_else(|| self.base_del_escaneo(d)) else { return Ok(None) };
        let luz = encuadre::color_del_escaneo(&self.working_for(d), &d.develop, x, y)?;
        let sobre_base = [0, 1, 2].map(|c| tecnico::densidad(luz[c], base[c]));
        let sin_imagen = sobre_base.iter().all(|v| *v < tecnico::SIN_IMAGEN);
        Ok(Some(Densidad { sobre_base, sin_imagen, elegida: elegida.is_some() }))
    }

    /// La base de la película que se ve en el borde del escaneo, con las comprobaciones del técnico (T060). Se guarda la última:
    /// se pregunta con cada movimiento del puntero y sólo cambia con el encuadre.
    fn base_del_escaneo(&self, d: &Develop) -> Option<[f64; 3]> {
        let clave = (d.interpretation.assign, d.interpretation.material, d.develop.orientation, d.develop.crop);
        let mut guardada = self.base.lock().expect("base de la película");
        if let Some((k, b)) = &*guardada
            && *k == clave
        {
            return *b;
        }
        let b = if d.interpretation.material == Material::NegativeColour {
            self.read_negative(d).ok().map(|l| l.base)
        } else {
            let src = self.working_for(d);
            let entero =
                lightcraft_develop::DevelopSettings { orientation: d.develop.orientation, ..Default::default() };
            let mide = |s| encuadre::a_medir(&src, s, 0.0).map(encuadre::sin_ruido);
            mide(&entero).ok().zip(mide(&d.develop).ok()).and_then(|(e, r)| tecnico::base_bn_de(&e, &r))
        };
        *guardada = Some((clave, b));
        b
    }

    /// La vista de 8 bits de `d` que se está enseñando, si aún la tiene quien la pidió.
    fn vista_de(&self, d: &Develop) -> Option<Arc<RenderBuffer>> {
        let vistas = self.vistas.lock().expect("vistas");
        vistas.iter().rev().find(|(v, _)| v == d).and_then(|(_, b)| b.upgrade())
    }

    /// La muestra de `d` que miden la forma de onda y el vectorscopio: de su vista, o de un revelado pequeño si no se está
    /// enseñando sin marcas.
    fn muestra_de(&self, d: &Develop) -> Result<lightcraft_raster::Rgba8> {
        if let Some(v) = self.vista_de(d) {
            return Ok(leer::muestra(&v));
        }
        Ok(leer::muestra(&self.render_v2(d, HISTOGRAM_SIDE, 8, VIEW_SPACE, &AtomicBool::new(false))?))
    }

    /// La forma de onda de `d`, en sRGB (T086).
    pub fn waveform(&self, d: &Develop) -> Result<Waveform> {
        Ok(Waveform::of_srgb8(&self.muestra_de(d)?))
    }

    /// El vectorscopio de `d`, en sRGB (T086).
    pub fn vectorscope(&self, d: &Develop) -> Result<Vectorscope> {
        Ok(Vectorscope::of_srgb8(&self.muestra_de(d)?))
    }

    /// Cuántos píxeles hay de cada L*, a* y b* en `d` (T095): una casilla por unidad, y el 0 de a* y b* en la 128.
    pub fn lab_histogram(&self, d: &Develop) -> Result<LabHistogram> {
        Ok(LabHistogram::of(&self.muestra_de(d)?, &ScopeSpace::SRGB))
    }

    /// El color que hay en el punto (`x`, `y`) de la vista recortada, de 0 a 1, donde actúa la herramienta (T081).
    pub fn color_at(&self, d: &Develop, x: f64, y: f64, etapa: color_punto::Etapa) -> Result<color_punto::Color> {
        self.comprobar(d)?;
        let (src, info) = (self.source_for(d), self.fuente(d));
        let en = en_la_foto(&src, &info, &d.effective(), x, y)?;
        color_punto::medir(&src, &info, d, en, etapa)
    }

    /// La vista de 8 bits con lo que alcanza el color por punto `i` como es (sin su ajuste) y lo demás en gris y más oscuro (T081). Se
    /// mide donde el punto actúa, no sobre la imagen acabada. No toca el histograma: es el de la foto.
    pub fn render_alcance(&self, doc: &Document, i: usize, max_side: u32, cancel: &AtomicBool) -> Result<Rendered<'_>> {
        let Document::V2(d) = doc else {
            return Err(Error::InvalidEdit("el color por punto es del revelado de 0.2".into()));
        };
        self.comprobar(d)?;
        if d.renders_bw() {
            return Err(Error::InvalidEdit(color_punto::MOTIVO_BN.into()));
        }
        let d = d.con_encendida(crate::inspector::COLOR_PUNTO);
        let mut sin = d.clone().into_owned();
        let Some(p) = sin.develop.point_colors.get_mut(i) else {
            return Err(Error::InvalidEdit(format!("no hay ningún color cogido con el número {i}")));
        };
        (p.hue_shift, p.sat_shift, p.lum_shift, p.variance) = Default::default();
        let caja = Caja::Lado(max_side);
        let mut buffer = self.render_v2_en(&sin, caja, 8, VIEW_SPACE, cancel, Mirada::default())?;
        let src = self.source_for(&d);
        let req = peticion(&src, &d, caja, VIEW_SPACE, OutputDepth::U8, true);
        let [pesos, _] = lightcraft_pipeline::colorops::point_range(&src, &self.fuente(&d), &d.effective(), &req, i)
            .map_err(Error::InvalidEdit)?;
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if (pesos.width, pesos.height) != (buffer.width as usize, buffer.height as usize) {
            return Err(Error::InvalidEdit("el alcance y la vista no miden lo mismo".into()));
        }
        color_punto::apagar_lo_demas(&mut buffer.data, &pesos.data);
        Ok(Rendered { buffer, icc: perfiles::profile(VIEW_SPACE) })
    }

    /// `render_v2` en una caja: un lado máximo (0, el tamaño del original) o un tamaño exacto de salida (el de `Resize`
    /// sobre el tamaño recortado, como la exportación de Lightcraft; I13.4, X1). Con `recortar` apagado, la foto entera sin
    /// el recorte (la vista de la herramienta de recorte, I13.5, G3). Con `vista`, una salida de 8 bits va por la GPU si la
    /// sesión la tiene encendida (I13.6, F2); la exportación la pide sin `vista`: siempre por la CPU.
    fn render_v2_en(
        &self,
        d: &Develop,
        caja: Caja,
        bits: u8,
        space: OutputSpace,
        cancel: &AtomicBool,
        Mirada { recortar, vista, encima }: Mirada,
    ) -> Result<RenderBuffer> {
        self.comprobar(d)?;
        if bits != 8 && bits != 16 {
            return Err(Error::InvalidEdit(format!("salida de {bits} bits")));
        }
        // Rec.2020 lo codifica el motor con su curva (perfiles::trc, DT025) desde la salida lineal de Lightcraft.
        let own = perfiles::encoded_by_engine(space);
        let depth = match bits {
            _ if own => OutputDepth::F32Linear,
            8 => OutputDepth::U8,
            _ => OutputDepth::U16,
        };
        let src = self.source_for(d);
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let req =
            lightcraft_pipeline::RenderRequest { overlay: encima, ..peticion(&src, d, caja, space, depth, recortar) };
        self.renders.fetch_add(1, Ordering::Relaxed);
        let ajustes = d.effective();
        let info = &self.fuente(d);
        let gpu = vista && depth == OutputDepth::U8 && self.gpu.load(Ordering::Relaxed);
        let t_render = Instant::now();
        let r = match gpu.then(|| lightcraft_gpu::try_render(&src, info, &ajustes, &req, Some(&self.cache))) {
            Some(Ok(r)) => {
                self.gpu_renders.fetch_add(1, Ordering::Relaxed);
                *self.gpu_fallback.lock().expect("motivo de la GPU") = None;
                r
            }
            Some(Err(f)) => {
                // Como el motor de Lightcraft (`develop_image`): lo que la GPU no hace, lo hace la CPU, y se apunta por qué.
                let motivo = match f {
                    lightcraft_gpu::Fallback::Failed(por) => por,
                    lightcraft_gpu::Fallback::NotTried => lightcraft_gpu::unavailable_reason()
                        .unwrap_or_else(|| "la GPU no hace esta vista (`lightcraft_gpu::handles`)".into()),
                };
                *self.gpu_fallback.lock().expect("motivo de la GPU") = Some(motivo);
                render_cached(&src, info, &ajustes, &req, &self.cache)
            }
            None => render_cached(&src, info, &ajustes, &req, &self.cache),
        };
        let ms_render = t_render.elapsed().as_secs_f64() * 1e3;
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let t_convert = Instant::now();
        let (width, height) = (r.image.width as u32, r.image.height as u32);
        if own {
            let deep = r.deep.ok_or_else(|| Error::Internal("Lightcraft no devolvió el render lineal".into()))?;
            let DeepSamples::F32(v) = deep.samples else {
                return Err(Error::Internal("Lightcraft devolvió otro tipo de muestras".into()));
            };
            if (deep.width as u32, deep.height as u32) != (width, height) || v.len() != deep.width * deep.height * 3 {
                return Err(Error::Internal("el render lineal no cuadra con su tamaño".into()));
            }
            let data = encode_linear(&v, deep.width, perfiles::trc(space), bits);
            return Ok(RenderBuffer { width, height, channels: 4, data });
        }
        let data = match depth {
            OutputDepth::U8 => {
                RenderData::U8(r.image.data.into_iter().flat_map(|[r, g, b, _]| [r, g, b, 255]).collect())
            }
            _ => {
                let deep =
                    r.deep.ok_or_else(|| Error::Internal("Lightcraft no devolvió el render de 16 bits".into()))?;
                let DeepSamples::U16(v) = deep.samples else {
                    return Err(Error::Internal("Lightcraft devolvió otro tipo de muestras".into()));
                };
                if (deep.width as u32, deep.height as u32) != (width, height) || v.len() != deep.width * deep.height * 3
                {
                    return Err(Error::Internal("el render de 16 bits no cuadra con su tamaño".into()));
                }
                RenderData::U16(v.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], u16::MAX]).collect())
            }
        };
        if vista {
            *self.etapas_render.lock().expect("etapas del render") =
                (ms_render, t_convert.elapsed().as_secs_f64() * 1e3);
        }
        Ok(RenderBuffer { width, height, channels: 4, data })
    }

    /// Mide el escaneo como negativo (la base y los puntos negro y blanco) dentro del recorte, con `border` de cada lado
    /// fuera, como Lightcraft (T041), y devuelve el documento con la medida dentro. Se mide una vez: cada render la usa tal cual, también la exportación (I10).
    pub fn measure_negative(&self, d: &Develop, border: f64) -> Result<Develop> {
        let Some(n) = &d.interpretation.negative else {
            return Err(Error::InvalidEdit("medir un negativo en un documento cuyo material es digital".into()));
        };
        let src = self.working_for(d);
        let dentro = encuadre::sin_ruido(encuadre::a_medir(&src, &d.develop, border)?);
        let m = lightcraft_pipeline::negative::measure(&dentro, border, n.measure_neutral)
            .map_err(|e| Error::InvalidEdit(format!("no se puede medir el negativo: {e}")))?;
        let mut out = d.clone();
        if let Some(n) = out.interpretation.negative.as_mut() {
            n.measured = Some(m);
        }
        out.validate()?;
        Ok(out)
    }

    /// «Recortar al fotograma» (T097): `d` con el recorte y el giro que dejan sólo el fotograma que hay en el escaneo de un negativo de
    /// 35 mm con margen, vuelto a medir dentro. Se busca en el escaneo entero, sea cual sea su recorte. Si no se ve con seguridad, por
    /// qué, y la foto se queda como está.
    pub fn crop_to_frame(&self, d: &Develop) -> Result<std::result::Result<Develop, Motivo>> {
        self.comprobar(d)?;
        let bn = match d.interpretation.material {
            Material::NegativeColour => false,
            Material::NegativeBw => true,
            _ => return Err(Error::InvalidEdit("recortar al fotograma es de un negativo".into())),
        };
        let src = self.working_for(d);
        let src = match d.develop.orientation {
            lightcraft_geom::Orientation::Normal => src,
            o => Arc::new(src.oriented(o)),
        };
        let elegida = d.interpretation.negative.as_ref().and_then(|n| n.base);
        let ppi = self.engine.resolution().map(|r| r.ppi().0);
        let f = match fotograma::halla(&src, ppi, bn, elegida) {
            Ok(f) => f,
            Err(m) => return Ok(Err(m)),
        };
        let mut out = d.clone();
        out.develop.crop.geometry = f.recorte(src.width, src.height);
        self.measure_negative(&out, DEFAULT_BORDER).map(Ok)
    }

    /// Lo que se lee en un negativo color: la base de su película y las densidades de la foto (T060). La base es la elegida con
    /// el cuentagotas o, sin ella, la que se ve en el borde del escaneo entero (el recorte suele dejarlo fuera); la foto que
    /// se lee es la del recorte.
    pub fn read_negative(&self, d: &Develop) -> Result<Lectura> {
        self.comprobar(d)?;
        let n = self.negativo_color(d)?;
        let src = self.working_for(d);
        let entero = lightcraft_develop::DevelopSettings { orientation: d.develop.orientation, ..Default::default() };
        let entero = encuadre::sin_ruido(encuadre::a_medir(&src, &entero, 0.0)?);
        let recorte = encuadre::sin_ruido(encuadre::a_medir(&src, &d.develop, 0.0)?);
        tecnico::lee_escaneo(&entero, &recorte, if n.advanced { n.base } else { None })
    }

    fn negativo_color<'a>(&self, d: &'a Develop) -> Result<&'a lightcraft_develop::Negative> {
        match (&d.interpretation.negative, d.interpretation.material) {
            (Some(n), Material::NegativeColour) => Ok(n),
            _ => Err(Error::InvalidEdit("la copia de laboratorio es de un negativo color".into())),
        }
    }

    /// Juzga un negativo color como lo haría un técnico de laboratorio (T060): qué le pasa a la película, qué le pasa a la
    /// conversión de ahora y si se propone la copia de [`Self::with_lab_print`]. No cambia nada.
    pub fn judge_negative(&self, d: &Develop) -> Result<Juicio> {
        let lectura = self.read_negative(d)?;
        let ahora = self.negativo_color(d)?;
        let copia = self.lab_print_of(d, &lectura)?;
        let mut hallazgos = tecnico::hallazgos(&lectura, ahora, self.negativo_color(&copia)?);
        // Dos vistas pequeñas por la CPU, aparte de la que se mira: ni gastan su caché ni cuentan como suyas.
        let (src, cache) = (self.source_for(d), StageCache::default());
        let tapado = |d: &Develop| -> Result<[f64; 2]> {
            let req = peticion(&src, d, Caja::Lado(480), VIEW_SPACE, OutputDepth::U16, true);
            match render_cached(&src, &self.fuente(d), &d.effective(), &req, &cache).deep {
                Some(b) => match b.samples {
                    DeepSamples::U16(v) => Ok(tecnico::tapado(&v, b.width, lectura.foto)),
                    _ => Err(Error::Internal("Lightcraft devolvió otro tipo de muestras".into())),
                },
                None => Err(Error::Internal("Lightcraft no devolvió el render de 16 bits".into())),
            }
        };
        hallazgos.extend(tecnico::tapados(&lectura, tapado(d)?, tapado(&copia)?));
        let propone = hallazgos.iter().any(|h| h.arregla);
        Ok(Juicio { lectura, hallazgos, propone, preset: propone && d.sin_aspecto() })
    }

    /// `d` con la copia que haría un laboratorio (T060): su medida en lugar de la que haya, los controles del negativo a cero
    /// y, si la foto aún no tiene un aspecto, el preset «Noritsu», con el que se sacó la regla. El tipo de película, el tono y
    /// el aspecto elegidos, y todo lo demás, se quedan.
    pub fn with_lab_print(&self, d: &Develop) -> Result<Develop> {
        self.lab_print_of(d, &self.read_negative(d)?)
    }

    fn lab_print_of(&self, d: &Develop, lectura: &Lectura) -> Result<Develop> {
        let mut i = d.interpretation.clone();
        i.negative = Some(tecnico::negativo(self.negativo_color(d)?, lectura));
        let out = d.with_interpretation(i)?;
        if d.sin_aspecto() { out.with_preset(tecnico::PRESET, 100.0) } else { Ok(out) }
    }

    /// El cuentagotas de la base (I13.2, D7; `develop.negativePick` de Lightcraft con `target: base`): el color del
    /// escaneo (el negativo, antes de convertir) alrededor del punto (`x`, `y`) de la vista, de 0 a 1 con el recorte, la
    /// orientación, los volteos y el enderezado, es la base de la película. Pasa la conversión a «Avanzada» y, si el
    /// escaneo no está medido, lo mide antes, como Lightcraft. Un punto fuera de 0..1 es el borde más cercano.
    ///
    /// Como en Lightcraft, el punto se lleva al escaneo con la orientación y el recorte (sin corrección de lente ni
    /// perspectiva, que cambian lo que se lee y no son de la película), y se promedia un vecindario de una doscientosava
    /// parte del lado largo (de 2 a 32 píxeles de radio) en sRGB lineal acotado (`scan_colour_mean`).
    pub fn pick_negative_base(&self, d: &Develop, x: f64, y: f64) -> Result<Develop> {
        self.pick_negative(d, x, y, false)
    }

    /// El cuentagotas del punto gris (B1; `develop.negativePick` de Lightcraft con `target: gray`): lo mismo que el de la
    /// base, y el color leído es lo que debe salir gris. Sólo en un negativo color.
    pub fn pick_negative_gray(&self, d: &Develop, x: f64, y: f64) -> Result<Develop> {
        self.pick_negative(d, x, y, true)
    }

    /// Cómo equilibra la medida el color (B1; el `balance` de `develop.negative` de Lightcraft): `neutral`, la media de la
    /// escena gris; si no, la escena con su color. Como en Lightcraft, cambiarlo vuelve a medir el escaneo. Sólo en un
    /// negativo color: el positivo de un B/N es gris.
    pub fn with_negative_balance(&self, d: &Develop, neutral: bool) -> Result<Develop> {
        self.comprobar(d)?;
        if d.interpretation.material != Material::NegativeColour {
            return Err(Error::InvalidEdit(
                "el equilibrio de la medida es de la conversión de un negativo color".into(),
            ));
        }
        let mut out = d.clone();
        let n = out.interpretation.negative.as_mut().expect("un negativo color lleva su conversión");
        if n.measure_neutral == neutral {
            return Ok(out);
        }
        n.measure_neutral = neutral;
        self.measure_negative(&out, DEFAULT_BORDER)
    }

    fn pick_negative(&self, d: &Develop, x: f64, y: f64, gris: bool) -> Result<Develop> {
        self.comprobar(d)?;
        let Some(n) = &d.interpretation.negative else {
            return Err(Error::InvalidEdit("la base se elige en un negativo, y el material es otro".into()));
        };
        if !(x.is_finite() && y.is_finite()) {
            return Err(Error::InvalidEdit(format!("el punto ({x}, {y}) no es un número")));
        }
        let color = encuadre::color_del_escaneo(&self.working_for(d), &d.develop, x, y)?;
        let mut out = if n.measured.is_none() { self.measure_negative(d, DEFAULT_BORDER)? } else { d.clone() };
        if let Some(n) = out.interpretation.negative.as_mut() {
            n.advanced = true;
            if gris {
                n.gray = Some(color);
            } else {
                n.base = Some(color);
            }
        }
        out.validate()?;
        Ok(out)
    }

    /// La imagen que recibe Lightcraft: la de trabajo o, en una diapositiva con el velo medido, la de trabajo con el negro
    /// de cada canal restado y acotada en 0 (lo que adoptó la v2 del experimento de I11). Se guarda para la medida con que
    /// se hizo: la caché de Lightcraft distingue las fuentes por su `Arc`, así que una medida nueva no reutiliza etapas
    /// de la anterior.
    fn source_for(&self, d: &Develop) -> Arc<Rgb32f> {
        let Some(m) = d.interpretation.slide else {
            return self.working_for(d);
        };
        let a = d.interpretation.assign;
        let mut guardada = self.slide_source.lock().expect("fuente de la diapositiva");
        if let Some((aa, mm, src)) = &*guardada
            && *aa == a
            && *mm == m
        {
            return src.clone();
        }
        let w = self.working_for(d);
        let b = m.black.map(|v| v as f32);
        let data = w.data.par_iter().map(|p| [0, 1, 2].map(|c| (p[c] - b[c]).max(0.0))).collect();
        let src = Arc::new(Rgb32f { width: w.width, height: w.height, data });
        *guardada = Some((a, m, src.clone()));
        src
    }

    /// `crop.autoStraighten` (I13.5, G4, DT048): el documento con el ángulo de recorte que nivela la foto, y el ángulo;
    /// sin líneas en que fiarse, el mismo documento y `None`. Analiza la imagen que recibe Lightcraft, reducida como su
    /// vista previa ([`geometria::fuente_de_analisis`]).
    pub fn auto_enderezar(&self, d: &Develop) -> Result<(Develop, Option<f64>)> {
        let src = self.source_for(d);
        geometria::auto_enderezar(d, src.width as u32, src.height as u32, &geometria::fuente_de_analisis(&src))
    }

    /// `geometry.upright` (I13.5, G4, DT048): la corrección de perspectiva del modo de `p` (`{"mode": …}`), guardada en
    /// el documento, con su nota si corrige menos de lo que dice.
    pub fn perspectiva(&self, d: &Develop, p: &serde_json::Value) -> Result<geometria::Correccion> {
        let src = self.source_for(d);
        geometria::perspectiva(d, src.width as u32, src.height as u32, &geometria::fuente_de_analisis(&src), p)
    }

    /// «Auto» de la luz (T079): la exposición y los tonos que pide lo que hay dentro del recorte.
    pub fn auto_light(&self, d: &Develop) -> Result<Develop> {
        self.comprobar(d)?;
        automatico::luz_automatica(&self.source_for(d), &self.fuente(d), d)
    }

    /// El balance de blancos automático (T079).
    pub fn auto_balance(&self, d: &Develop) -> Result<Develop> {
        self.comprobar(d)?;
        automatico::balance_automatico(self.engine.image(), &self.source_for(d), &self.fuente(d), d)
    }

    /// La luz y el balance en una orden (T100): el balance sólo si hay una dominante clara.
    pub fn auto_fix(&self, d: &Develop) -> Result<Develop> {
        self.comprobar(d)?;
        automatico::luz_y_balance(self.engine.image(), &self.source_for(d), &self.fuente(d), d)
    }

    /// El cuentagotas del balance (T079): lo que hay en el punto (`x`, `y`) de la vista, de 0 a 1, sale gris. Donde no se puede
    /// leer un color, error.
    pub fn pick_balance(&self, d: &Develop, x: f64, y: f64) -> Result<automatico::Balance> {
        self.pick_balance_sized(d, x, y, 0.0)
    }

    /// Igual, midiendo un cuadro de `part` lados largos de la foto (`PARTE_CUENTAGOTAS`); 0, el de siempre.
    pub fn pick_balance_sized(&self, d: &Develop, x: f64, y: f64, part: f64) -> Result<automatico::Balance> {
        self.comprobar(d)?;
        automatico::balance_en(self.engine.image(), &self.source_for(d), &self.fuente(d), d, (x, y), part)
    }

    /// Los píxeles que tiene de lado el cuadro que mide el cuentagotas con `part`.
    pub fn balance_side(&self, part: f64) -> Result<u32> {
        let i = self.engine.image();
        Ok(2 * automatico::radio(i.width as usize, i.height as usize, part)? as u32 + 1)
    }

    /// La mezcla del blanco y negro según los colores de la foto (T079); la foto pasa a blanco y negro.
    pub fn auto_bw_mix(&self, d: &Develop) -> Result<Develop> {
        self.comprobar(d)?;
        automatico::mezcla_bn_automatica(&self.source_for(d), &self.fuente(d), d)
    }

    /// Cuántos píxeles de lo que hay dentro del recorte entran en cada nivel (256) de la curva de puntos `canal` (T080): lo que se
    /// dibuja detrás de ella. No depende de esa curva ni de lo que va después.
    pub fn curve_histogram(&self, d: &Develop, canal: &str) -> Result<Vec<u32>> {
        self.comprobar(d)?;
        curva::histograma(&self.source_for(d), &self.fuente(d), d, canal)
    }

    /// Por qué sitio de la curva `canal`, de 0 a 1, entra lo que hay en el punto (`x`, `y`) de la vista, de 0 a 1 (T080).
    pub fn curve_input(&self, d: &Develop, canal: &str, x: f64, y: f64) -> Result<f64> {
        self.comprobar(d)?;
        curva::valor_en(&self.source_for(d), &self.fuente(d), d, canal, x, y)
    }

    /// Mide el velo de una diapositiva en la franja de `border` de cada lado (la montura): el negro de cada canal (la media),
    /// en Rec.2020 lineal. Si la franja no parece una montura (oscura y uniforme), es un error que
    /// lo dice, no una medida: restar una zona con imagen hundiría las sombras.
    pub fn measure_slide(&self, d: &Develop, border: f64) -> Result<Develop> {
        if d.interpretation.material != Material::PositiveColour {
            return Err(Error::InvalidEdit("medir el velo en un documento que no es una diapositiva".into()));
        }
        if !(border > 0.0 && border < 0.5) {
            return Err(Error::InvalidEdit(format!("borde {border}: ha de estar entre 0 y 0,5")));
        }
        let img = self.working_for(d);
        let (w, h) = (img.width, img.height);
        let (bw, bh) = (((w as f64 * border).round() as usize).max(1), ((h as f64 * border).round() as usize).max(1));
        let franja: Vec<[f32; 3]> = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter(|&(x, y)| x < bw || x >= w - bw || y < bh || y >= h - bh)
            .map(|(x, y)| img.data[y * w + x])
            .collect();
        let n = franja.len() as f64;
        let black: [f64; 3] = std::array::from_fn(|c| franja.iter().map(|p| p[c] as f64).sum::<f64>() / n);
        // La luminancia de Rec.2020 (ITU-R BT.2020).
        let y = [0.2627, 0.6780, 0.0593];
        let mut luma: Vec<f64> = franja.iter().map(|p| (0..3).map(|c| y[c] * p[c] as f64).sum()).collect();
        luma.sort_by(|a, b| a.total_cmp(b));
        let (p10, p90) = (luma[luma.len() / 10], luma[luma.len() * 9 / 10]);
        if black.iter().any(|&v| v > SLIDE_MAX_BLACK) || p90 - p10 > SLIDE_MAX_SPREAD {
            return Err(Error::InvalidEdit(format!(
                "la franja del {:.0} % de cada lado no parece una montura (negro {:.4} {:.4} {:.4}, apertura {:.4}): \
                 el velo se mide en una zona sin imagen, oscura y uniforme",
                border * 100.0,
                black[0],
                black[1],
                black[2],
                p90 - p10
            )));
        }
        let mut out = d.clone();
        out.interpretation.slide = Some(SlideMeasure { black });
        out.validate()?;
        Ok(out)
    }

    /// El mapa de lo no capturado al tamaño de un render de `max_side` (0, el original). Lo del original (un canal en el
    /// código máximo, o en 0) se cuenta en el original y manda sobre lo del revelado. Arriba basta un píxel
    /// del bloque (no se esconde una mancha pequeña); abajo, más de la mitad (un píxel suelto en 0 puede ser ruido). Con geometría
    /// (recorte, giro, perspectiva, orientación u óptica), el original pasa por la misma transformación que el revelado
    /// (I13.5, G5, `contar_con_geometria`).
    pub fn capture_map(&self, doc: &Document, max_side: u32) -> Result<CaptureMap> {
        let Document::V2(d) = doc else {
            return Err(Error::InvalidEdit("el mapa de lo no capturado es del proceso 2".into()));
        };
        // La vista de 8 bits, la que enseña la app: lo que se ve en 255 o en 0 es lo que se marca.
        let buf = self.render_v2(d, max_side, 8, VIEW_SPACE, &AtomicBool::new(false))?;
        let codes = self.capture_codes(&buf, d)?;
        let mut counts = [0u64; 5];
        for &c in &codes {
            counts[c as usize] += 1;
        }
        // De la foto entera, también con recorte (T035).
        // Un RAW no tiene un tope en 1: lo que pasa de ahí es margen, y lo negativo, ruido del sensor.
        let fuera = |p: &&[f32; 3]| !self.is_raw() && outside_working_gamut(p);
        let outside_working_gamut = self.working_for(d).data.par_iter().filter(fuera).count() as u64;
        Ok(CaptureMap { width: buf.width, height: buf.height, codes, counts, outside_working_gamut })
    }

    /// Si la geometría es neutra: sin recorte, giro, perspectiva, orientación ni óptica que mueva píxeles, el original y la
    /// vista casan por bloques de píxeles enteros.
    fn geometria_neutra(&self, d: &Develop) -> bool {
        let s = &d.visible().develop;
        let def = crate::documento::por_defecto();
        // La óptica, como la mira Lightcraft: deforma si mueve píxeles (distorsión, aberración cromática, perfil con
        // datos de objetivo, que un escaneo no trae); el viñeteo y el desflecado no mueven nada.
        let (w0, h0) = (self.engine.image().width as f64, self.engine.image().height as f64);
        let optica = lightcraft_pipeline::optics::Warp::from_settings(w0, h0, s, None).moves_pixels();
        s.geometry.is_identity() && s.crop == def.crop && s.orientation == def.orientation && !optica
    }

    /// Los códigos de `capture` de una vista de 8 bits (RGBX), píxel a píxel: lo del original manda, y donde no hay nada
    /// suyo, lo del revelado. Fuera de la foto no se marca nada.
    fn capture_codes(&self, buf: &RenderBuffer, d: &Develop) -> Result<Vec<u8>> {
        let RenderData::U8(v) = &buf.data else {
            return Err(Error::Internal("el render de 8 bits no es de 8 bits".into()));
        };
        let original = self.marca_del_original(d, buf.width as usize, buf.height as usize);
        let codes = original.par_iter().zip(v.as_chunks::<4>().0).map(|(&c, p)| match c {
            FUERA_DE_LA_FOTO => capture::OK,
            capture::OK if p[..3].contains(&255) => capture::RENDER_HIGH,
            capture::OK if p[..3].contains(&0) => capture::RENDER_LOW,
            c => c,
        });
        Ok(codes.collect())
    }

    /// Lo del original en una vista de `rw` × `rh`, de lo guardado o contándolo (T035). Con la geometría neutra, cada píxel de
    /// la vista mira su bloque de píxeles del original; con geometría (I13.5, G5), los píxeles del original cuyo centro cae en
    /// él por la transformación del revelado.
    fn marca_del_original(&self, d: &Develop, rw: usize, rh: usize) -> Arc<Vec<u8>> {
        let img = self.engine.image();
        let (w, h) = (img.width as usize, img.height as usize);
        let geometria =
            (!self.geometria_neutra(d)).then(|| Frame::with_lens(w.max(1), h.max(1), &d.effective(), true, None));
        {
            let mut marcas = self.marcas.lock().expect("marcas");
            if let Some(i) = marcas.iter().position(|m| (m.ancho, m.alto) == (rw, rh) && m.geometria == geometria) {
                let m = marcas.remove(i);
                let codes = m.codes.clone();
                marcas.push(m);
                return codes;
            }
        }
        self.marcas_contadas.fetch_add(1, Ordering::Relaxed);
        let codes = Arc::new(match &geometria {
            None => self.contar_por_bloques(rw, rh),
            Some(f) => self.contar_con_geometria(f, rw, rh),
        });
        let mut marcas = self.marcas.lock().expect("marcas");
        // una por tamaño: moviendo la geometría, la de antes ya no sirve
        marcas.retain(|m| (m.ancho, m.alto) != (rw, rh));
        if marcas.len() >= MARCAS_GUARDADAS {
            marcas.remove(0);
        }
        marcas.push(MarcaDelOriginal { geometria, ancho: rw, alto: rh, codes: codes.clone() });
        codes
    }

    /// Lo del original con la geometría neutra, por bloques de píxeles enteros.
    fn contar_por_bloques(&self, rw: usize, rh: usize) -> Vec<u8> {
        let img = self.engine.image();
        let (w, h) = (img.width as usize, img.height as usize);
        let ch = img.channels as usize;
        let color = if ch >= 3 { 3 } else { 1 };
        let max = img.depth().max();
        let code = |i: usize| -> u32 {
            match &img.pixels {
                Pixels::U8(p) => p[i] as u32,
                Pixels::U16(p) => p[i] as u32,
            }
        };
        (0..rw * rh)
            .into_par_iter()
            .map(|r| {
                let (rx, ry) = (r % rw, r / rw);
                let (x0, x1) = (rx * w / rw, ((rx + 1) * w / rw).max(rx * w / rw + 1));
                let (y0, y1) = (ry * h / rh, ((ry + 1) * h / rh).max(ry * h / rh + 1));
                let (mut alto, mut bajos, mut total) = (false, 0usize, 0usize);
                for y in y0..y1.min(h) {
                    for x in x0..x1.min(w) {
                        let i = (y * w + x) * ch;
                        alto |= (0..color).any(|c| code(i + c) == max);
                        bajos += (0..color).any(|c| code(i + c) == 0) as usize;
                        total += 1;
                    }
                }
                if alto {
                    capture::SOURCE_HIGH
                } else if 2 * bajos > total {
                    capture::SOURCE_LOW
                } else {
                    capture::OK
                }
            })
            .collect()
    }

    /// Lo del original con geometría (I13.5, G5, DT050): el `Frame` del revelado de Lightcraft (orientación, volteos,
    /// recorte, giro, perspectiva y óptica). Cada píxel del original cuenta en el píxel de la vista donde cae su centro
    /// (`mask_to_out`, sobre la foto antes de la deformación): recortado arriba si alguno lo está, abajo si lo está más de la
    /// mitad. Cuenta también el píxel del original bajo su centro (`out_to_mask`), el que la vista enseña ahí, si su centro
    /// no cayó ya en él: con giro a resolución completa la cuadrícula cae torcida y puede caer en el vecino, y al ampliar no
    /// cae ninguno. Sin ninguno de los dos, está fuera de la foto y no hay nada que marcar (ni lo del revelado).
    fn contar_con_geometria(&self, frame: &Frame, rw: usize, rh: usize) -> Vec<u8> {
        use std::sync::atomic::AtomicU32;
        let img = self.engine.image();
        let (w, h) = (img.width as usize, img.height as usize);
        let ch = img.channels as usize;
        let color = if ch >= 3 { 3 } else { 1 };
        let max = img.depth().max();
        let code = |i: usize| -> u32 {
            match &img.pixels {
                Pixels::U8(p) => p[i] as u32,
                Pixels::U16(p) => p[i] as u32,
            }
        };
        // alto y bajo de un píxel del original
        let clase = |x: usize, y: usize| -> (bool, bool) {
            let i = (y * w + x) * ch;
            ((0..color).any(|c| code(i + c) == max), (0..color).any(|c| code(i + c) == 0))
        };
        let orient = frame.orient;
        let foto = frame.for_mask(true);
        let a_vista = foto.mask_to_out(rw, rh);
        let a_foto = foto.out_to_mask(rw, rh);
        // el píxel de la vista donde cae el centro del píxel (x, y) del original
        let vista_de = |x: usize, y: usize| -> Option<usize> {
            let n = fuente_a_orientada(orient, ((x as f64 + 0.5) / w as f64, (y as f64 + 0.5) / h as f64));
            let q = a_vista(lightcraft_geom::Point::new(n.0, n.1))?;
            (q.x >= 0.0 && q.y >= 0.0 && q.x < rw as f64 && q.y < rh as f64).then(|| q.y as usize * rw + q.x as usize)
        };
        // adelante: los centros de los píxeles del original
        let altos: Vec<AtomicU32> = (0..rw * rh).map(|_| AtomicU32::new(0)).collect();
        let bajos: Vec<AtomicU32> = (0..rw * rh).map(|_| AtomicU32::new(0)).collect();
        let total: Vec<AtomicU32> = (0..rw * rh).map(|_| AtomicU32::new(0)).collect();
        (0..h).into_par_iter().for_each(|y| {
            for x in 0..w {
                let Some(r) = vista_de(x, y) else { continue };
                let (alto, bajo) = clase(x, y);
                total[r].fetch_add(1, Ordering::Relaxed);
                if alto {
                    altos[r].fetch_add(1, Ordering::Relaxed);
                }
                if bajo {
                    bajos[r].fetch_add(1, Ordering::Relaxed);
                }
            }
        });
        (0..rw * rh)
            .into_par_iter()
            .map(|r| {
                let (mut n_altos, mut n_bajos, mut n) = (
                    altos[r].load(Ordering::Relaxed),
                    bajos[r].load(Ordering::Relaxed),
                    total[r].load(Ordering::Relaxed),
                );
                // y el píxel del original bajo el centro de éste, que es el que la vista enseña aquí, si su centro no ha
                // caído ya en él (con giro, a resolución completa, puede caer en el vecino)
                let m = a_foto.apply(lightcraft_geom::Point::new((r % rw) as f64 + 0.5, (r / rw) as f64 + 0.5));
                let s = lightcraft_pipeline::redeye::oriented_to_source(orient, m);
                let (sx, sy) = ((s.x * w as f64).floor(), (s.y * h as f64).floor());
                if sx >= 0.0 && sy >= 0.0 && sx < w as f64 && sy < h as f64 {
                    let (x, y) = (sx as usize, sy as usize);
                    if vista_de(x, y) != Some(r) {
                        let (a, b) = clase(x, y);
                        (n_altos, n_bajos, n) = (n_altos + a as u32, n_bajos + b as u32, n + 1);
                    }
                }
                if n == 0 {
                    // fuera de la foto: nada que marcar (ni lo del revelado: allí no hay foto)
                    return FUERA_DE_LA_FOTO;
                }
                let (alto, bajo) = (n_altos > 0, 2 * n_bajos > n);
                if alto {
                    capture::SOURCE_HIGH
                } else if bajo {
                    capture::SOURCE_LOW
                } else {
                    capture::OK
                }
            })
            .collect()
    }

    /// Histograma del revelado. En el proceso 2 es el de la vista más reciente de este documento entre las últimas
    /// [`HISTOGRAMAS_RECIENTES`] (la app lo pide justo después de revelar), o el de un render de `HISTOGRAM_SIDE` px si no,
    /// siempre en el espacio de la vista. El
    /// recorte de origen se cuenta en el original y se expresa sobre esos píxeles; el del revelado es todo píxel de salida
    /// en el límite (incluye el que ya venía recortado).
    pub fn histogram(&self, doc: &Document) -> Result<Histogram> {
        let d = match doc {
            Document::V1(d) => return self.engine.histogram(d),
            Document::V2(d) => d,
        };
        let reciente =
            self.last_histogram.lock().expect("histograma").iter().rev().find(|(v, _)| v == d.as_ref()).cloned();
        match reciente {
            Some((_, HistogramaVista::Contado(h))) => return Ok(h),
            Some((_, HistogramaVista::PorContar(vista))) => {
                // Sin el cerrojo: la vista siguiente no espera a esta cuenta.
                let h = self.histogram_of(&vista);
                let mut recientes = self.last_histogram.lock().expect("histograma");
                // Sólo si sigue siendo esa vista: otra del mismo documento puede haber ocupado su sitio.
                let suya = |g: &HistogramaVista| matches!(g, HistogramaVista::PorContar(b) if Arc::ptr_eq(b, &vista));
                if let Some((_, g)) = recientes.iter_mut().find(|(_, g)| suya(g)) {
                    *g = HistogramaVista::Contado(h.clone());
                }
                return Ok(h);
            }
            None => {}
        }
        let buf = self.render_v2(d, HISTOGRAM_SIDE, 16, VIEW_SPACE, &AtomicBool::new(false))?;
        Ok(self.histogram_of(&buf))
    }

    /// El histograma de un búfer de la vista (RGBX, en `VIEW_SPACE`), con el recorte de origen.
    ///
    /// Reescrito en I13.6 (T036): costaba 6,9 ms en cada vista de 2560 px, dentro del tiempo del motor. Da las mismas cuentas
    /// al bit que la versión de antes (el juez, `tests/histograma_vista.rs`): las tablas de decodificación, una vez por
    /// proceso; sin un iterador dinámico por píxel ni un vector por fila; y la casilla de L* por la tabla de celdas
    /// ([`casilla_lstar_rapida`]), que llama a `cbrt` sólo en las celdas que cruzan el borde de una casilla.
    fn histogram_of(&self, buf: &RenderBuffer) -> Histogram {
        let y = VIEW_SPACE.rgb_space().luma();
        let fila = 4 * buf.width as usize;
        // Bloques de filas, no filas: un vector de cuentas por bloque.
        let bloque = fila * 32;
        let suma = |mut a: Vec<u64>, b: Vec<u64>| {
            a.iter_mut().zip(b).for_each(|(x, y)| *x += y);
            a
        };
        let t = match &buf.data {
            RenderData::U8(v) => {
                let decode = decode_vista(255);
                v.par_chunks(bloque.max(4))
                    .map(|b| contar_histograma(b, 255, 0, decode, y))
                    .reduce(|| vec![0; N_HISTO], suma)
            }
            RenderData::U16(v) => {
                let decode = decode_vista(65_535);
                v.par_chunks(bloque.max(4))
                    .map(|b| contar_histograma(b, 65_535, 8, decode, y))
                    .reduce(|| vec![0; N_HISTO], suma)
            }
        };
        let pixels = buf.width as u64 * buf.height as u64;
        let src = self.source_clip.get_or_init(|| source_clip(self.engine.image()));
        let total = self.engine.image().pixel_count() as f64;
        let clip = (0..3)
            .map(|c| {
                let (hi, lo) = src[c.min(src.len() - 1)];
                ClipCounts {
                    source_high: (hi as f64 / total * pixels as f64).round() as u64,
                    source_low: (lo as f64 / total * pixels as f64).round() as u64,
                    process_high: t[1024 + c],
                    process_low: t[1027 + c],
                }
            })
            .collect();
        Histogram {
            channels: 3,
            pixels,
            rgb: (0..3).map(|c| t[c * 256..(c + 1) * 256].to_vec()).collect(),
            luma: t[768..1024].to_vec(),
            luma_pixels: pixels,
            clip,
        }
    }

    /// Exporta a resolución completa sin convertir: en el proceso 2, al espacio del documento (`export_space_for`).
    pub fn export(
        &self,
        doc: &Document,
        dest: &Path,
        format: ExportFormat,
        cancel: &AtomicBool,
    ) -> Result<ExportReport> {
        self.export_in(doc, dest, format, None, cancel)
    }

    /// Exporta a resolución completa y, si se pide `to`, **convierte** a ese espacio (I12, DT025): los mismos colores
    /// con otros números. Sin pedirlo, sale en el espacio del documento. El proceso 1 no convierte (DT004): pedírselo es
    /// un error que lo dice.
    pub fn export_in(
        &self,
        doc: &Document,
        dest: &Path,
        format: ExportFormat,
        to: Option<StandardSpace>,
        cancel: &AtomicBool,
    ) -> Result<ExportReport> {
        self.export_with_options(doc, dest, format, to, &ExportOptions::default(), cancel)
    }

    /// Exporta con una receta (I13.4, X4, DT038): sus parámetros, leídos como los lee Lightcraft. Una receta que no se
    /// entiende es un error que dice por qué, sin tocar el destino.
    pub fn export_recipe(
        &self,
        doc: &Document,
        dest: &Path,
        recipe: &serde_json::Value,
        cancel: &AtomicBool,
    ) -> Result<ExportReport> {
        let s = ExportSettings::from_params(recipe)
            .map_err(|e| Error::InvalidEdit(format!("receta de exportación: {e}")))?;
        self.export_with_options(doc, dest, s.format, s.space, &s.options, cancel)
    }

    /// `export_in` con las opciones de salida (I13.4): el tamaño y el enfoque de salida de Lightcraft (DT037) y la política
    /// de metadatos. Con las de por defecto es la exportación de antes, byte a byte. El proceso 1 no tiene tamaño ni
    /// enfoque; la política de metadatos, sí.
    pub fn export_with_options(
        &self,
        doc: &Document,
        dest: &Path,
        format: ExportFormat,
        to: Option<StandardSpace>,
        opciones: &ExportOptions,
        cancel: &AtomicBool,
    ) -> Result<ExportReport> {
        self.encode_with_options(doc, format, to, opciones, Some(dest), cancel)?.write(dest, cancel)
    }

    /// La exportación de [`Session::export_with_options`] codificada y sin escribir (I13.4, X5): un lote codifica sus fotos
    /// en paralelo y las escribe en orden. Con `dest`, se niega antes de revelar a uno que sea el original (sin él, lo dice
    /// [`Encoded::write`] al escribir).
    pub fn encode_with_options(
        &self,
        doc: &Document,
        format: ExportFormat,
        to: Option<StandardSpace>,
        opciones: &ExportOptions,
        dest: Option<&Path>,
        cancel: &AtomicBool,
    ) -> Result<Encoded> {
        self.encode_with_datos(doc, format, to, opciones, &Datos::default(), dest, cancel)
    }

    /// [`Session::encode_with_options`] con lo que se ha escrito a mano de la foto en lugar de lo que diga el fichero (T018).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_with_datos(
        &self,
        doc: &Document,
        format: ExportFormat,
        to: Option<StandardSpace>,
        opciones: &ExportOptions,
        datos: &Datos,
        dest: Option<&Path>,
        cancel: &AtomicBool,
    ) -> Result<Encoded> {
        if opciones.metadata == MetadataPolicy::None && opciones.rights.as_ref().is_some_and(|r| !r.is_empty()) {
            // Lightcraft lo rechaza igual: sin metadatos, los derechos no irían a ninguna parte (y no se diría).
            return Err(Error::InvalidEdit("los derechos no se escriben con la política de metadatos «nada»".into()));
        }
        let meta = self.metadatos.con(datos).para_opciones(format, opciones);
        let d = match doc {
            Document::V1(_) if opciones.resize.is_some() || opciones.sharpen != SharpenFor::None => {
                return Err(Error::InvalidEdit(
                    "el tamaño y el enfoque de salida son del revelado de 0.2; un documento de 0.1 exporta a resolución \
                     completa y sin enfocar"
                        .into(),
                ));
            }
            // El proceso 1 lleva los mismos metadatos; los píxeles, los del motor de 0.1 (A7).
            Document::V1(d) if to.is_none() => {
                if let Some(dest) = dest {
                    self.engine.check_destination(dest)?;
                }
                return self.engine.encode_with(d, format, &meta, cancel);
            }
            Document::V1(_) => {
                return Err(Error::InvalidEdit(
                    "convertir a otro espacio es del revelado de 0.2; un documento de 0.1 exporta con el perfil del \
                     original"
                        .into(),
                ));
            }
            Document::V2(d) => d,
        };
        if let Some(dest) = dest {
            self.engine.check_destination(dest)?;
        }
        let space = self.export_space_for(d, to);
        let bits = if format.out_max() == 65_535 { 16 } else { 8 };
        let caja = match opciones.resize {
            Some(r) => {
                let (ow, oh) = self.export_size(d, &r);
                Caja::Exacta(ow, oh)
            }
            None => Caja::Lado(0),
        };
        let mut buf = self.render_v2_en(d, caja, bits, space, cancel, Mirada { vista: false, ..Mirada::default() })?;
        let (w, h) = (buf.width as usize, buf.height as usize);
        match &mut buf.data {
            RenderData::U8(v) => output_sharpen_u8(v, w, h, opciones.sharpen, opciones.sharpen_amount),
            RenderData::U16(v) => output_sharpen_u16(v, w, h, opciones.sharpen, opciones.sharpen_amount),
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if opciones.gray_if_neutral
            && let Some(gris) = neutral_to_gray(&buf, perfiles::luminance_weights(space))
        {
            let perfil = format!("Gris ({})", space.label());
            return self.engine.encode_export(&gris, perfiles::gray_profile(space), &perfil, format, &meta);
        }
        self.engine.encode_export(&buf, perfiles::profile(space), space.label(), format, &meta)
    }

    /// El tamaño de salida de un documento con `r`: el de Lightcraft (`export::output_size`), sobre su tamaño recortado
    /// a resolución completa, en píxeles enteros antes de escalar.
    pub fn export_size(&self, d: &Develop, r: &Resize) -> (usize, usize) {
        let src = self.source_for(d);
        let (w, h) = lightcraft_pipeline::native_output_size(src.width.max(1), src.height.max(1), &d.effective());
        r.apply(w.round().max(1.0), h.round().max(1.0))
    }

    /// El espacio de la exportación del proceso 2 sin asignar ni convertir: el estándar del original o Display P3.
    pub fn export_space(&self) -> OutputSpace {
        // La copia de un RAW va en el espacio de trabajo; la cámara no pidió ninguno.
        if self.is_raw() {
            return VIEW_SPACE;
        }
        perfiles::standard_space(&self.engine.image().color).unwrap_or(VIEW_SPACE)
    }

    /// El espacio de la exportación de un documento: el pedido (convertir); si no, el asignado (asignar no convierte:
    /// los números vuelven a ser los del original); si no, `export_space`.
    pub fn export_space_for(&self, d: &Develop, to: Option<StandardSpace>) -> OutputSpace {
        match to.or(d.interpretation.assign) {
            Some(s) => s.output(),
            None => self.export_space(),
        }
    }
}

/// Dónde cabe un revelado: un lado máximo (0, el del original) o un tamaño exacto de salida.
#[derive(Clone, Copy, Debug)]
enum Caja {
    Lado(u32),
    Exacta(usize, usize),
}

/// La petición de Lightcraft para revelar `d` sobre `src` en `caja`. El tamaño a resolución completa es el del recorte,
/// orientado (`export::output_size` de Lightcraft), no el del original: con éste, un recorte salía ampliado al tamaño entero y
/// una foto girada, estirada (I13.5, G1). Con `recortar` apagado, la foto entera sin el recorte (G3).
fn peticion(
    src: &Rgb32f,
    d: &Develop,
    caja: Caja,
    space: OutputSpace,
    depth: OutputDepth,
    recortar: bool,
) -> lightcraft_pipeline::RenderRequest {
    let (nw, nh) = if recortar {
        lightcraft_pipeline::native_output_size(src.width.max(1), src.height.max(1), &d.effective())
    } else {
        crate::recorte::tamano_sin_recorte(src.width as u32, src.height as u32, &d.effective())
    };
    let (w, h) = (nw.round().max(1.0) as usize, nh.round().max(1.0) as usize);
    let base = match caja {
        Caja::Exacta(ew, eh) => lightcraft_pipeline::RenderRequest::exact(ew, eh),
        Caja::Lado(max_side) if max_side == 0 || max_side as usize >= w.max(h) => {
            lightcraft_pipeline::RenderRequest::exact(w, h)
        }
        Caja::Lado(max_side) => lightcraft_pipeline::RenderRequest::fit(max_side as usize, max_side as usize),
    };
    lightcraft_pipeline::RenderRequest { space, depth, apply_crop: recortar, ..base }
}

/// El punto (`x`, `y`) de la vista recortada, de 0 a 1, en la foto entera.
fn en_la_foto(
    src: &Arc<lightcraft_raster::Rgb32f>,
    info: &SourceInfo,
    ajustes: &lightcraft_develop::DevelopSettings,
    x: f64,
    y: f64,
) -> Result<lightcraft_geom::Point> {
    if !((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)) {
        return Err(Error::InvalidEdit(format!("el punto ({x}, {y}) está fuera de la foto")));
    }
    let marco = lightcraft_pipeline::frame_for(src, info, ajustes, true);
    // el borde de la vista es del último píxel
    let dentro = |v: f64| v.min(1.0 - 1e-6);
    Ok(marco.out_to_norm(1, 1).apply(lightcraft_geom::Point::new(dentro(x), dentro(y))))
}

/// Con qué se ve una máscara: rojo, verde, azul, amarillo y blanco (`OVERLAY_COLORS` de Lightcraft). En una foto muy roja, el rojo no
/// se ve.
pub const COLORES_MASCARA: [[u8; 3]; 5] =
    [[230, 30, 40], [40, 200, 70], [40, 110, 240], [250, 210, 30], [255, 255, 255]];

/// Cómo se mira un revelado (`render_v2_en`).
#[derive(Clone, Copy)]
struct Mirada {
    recortar: bool,
    vista: bool,
    encima: lightcraft_pipeline::Overlay,
}

impl Default for Mirada {
    fn default() -> Self {
        Mirada { recortar: true, vista: true, encima: lightcraft_pipeline::Overlay::None }
    }
}

/// Codifica RGB lineal (0..1) con `trc` a RGBA de 8 o 16 bits: como Lightcraft, 16 bits redondeando al más cercano y 8
/// con el tramado ordenado de Bayer 8×8 (`finish::enc`, que deja 255 desde 254,9 para que el blanco no baje).
pub(crate) fn encode_linear(v: &[f32], width: usize, trc: lightcraft_pipeline::OutputTrc, bits: u8) -> RenderData {
    let e = |x: f32| trc.encode(x.clamp(0.0, 1.0));
    if bits == 16 {
        let q = |x: f32| (e(x) * 65535.0 + 0.5) as u16;
        return RenderData::U16(
            v.as_chunks::<3>().0.iter().flat_map(|p| [q(p[0]), q(p[1]), q(p[2]), u16::MAX]).collect(),
        );
    }
    RenderData::U8(
        v.as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .flat_map(|(i, p)| {
                let d = bayer8(i % width, i / width);
                let q = |x: f32| {
                    let y = e(x) * 255.0;
                    if y >= 254.9 { 255 } else { (y + d).clamp(0.0, 255.0) as u8 }
                };
                [q(p[0]), q(p[1]), q(p[2]), 255]
            })
            .collect(),
    )
}

/// El umbral del tramado ordenado de Bayer 8×8 en `(x, y)`, en 0..1: la matriz de índices por la recurrencia de Bayer
/// (M₂ₙ = [4Mₙ, 4Mₙ+2; 4Mₙ+3, 4Mₙ+1]): cada par de bits (x ⊕ y, y), del más bajo al más alto, de más a menos peso.
pub(crate) fn bayer8(x: usize, y: usize) -> f32 {
    let (x, y) = (x & 7, y & 7);
    let xy = x ^ y;
    let mut m = 0;
    for bit in 0..3 {
        m = (m << 2) | (((xy >> bit) & 1) << 1) | ((y >> bit) & 1);
    }
    (m as f32 + 0.5) / 64.0
}

/// Píxeles de cada canal en el código máximo y en 0.
/// Por bloque: [r 256 | g 256 | b 256 | L* 256 | alto r, g, b | bajo r, g, b].
const N_HISTO: usize = 256 * 4 + 6;

/// Las cuentas del histograma de un trozo de píxeles RGBX (`max` 255 o 65.535; `shift`, lo que baja un valor a su casilla
/// de 256). La luminancia lineal se suma en el mismo orden que antes, para que cada casilla de L* salga igual al bit.
fn contar_histograma<T: Copy + Into<usize>>(px: &[T], max: usize, shift: u32, decode: &[f64], y: [f64; 3]) -> Vec<u64> {
    let mut h = vec![0u64; N_HISTO];
    let tabla = tabla_lstar();
    for p in px.as_chunks::<4>().0 {
        let (r, g, b) = (p[0].into(), p[1].into(), p[2].into());
        h[r >> shift] += 1;
        h[256 + (g >> shift)] += 1;
        h[512 + (b >> shift)] += 1;
        for (c, v) in [r, g, b].into_iter().enumerate() {
            if v == max {
                h[1024 + c] += 1;
            }
            if v == 0 {
                h[1027 + c] += 1;
            }
        }
        let lin = 0f64 + y[0] * decode[r] + y[1] * decode[g] + y[2] * decode[b];
        h[768 + casilla_lstar_rapida(lin, tabla)] += 1;
    }
    h
}

/// La decodificación de la curva de `VIEW_SPACE` para cada valor de 8 o de 16 bits (`max` 255 o 65.535), una vez por proceso.
fn decode_vista(max: usize) -> &'static [f64] {
    static U8: OnceLock<Vec<f64>> = OnceLock::new();
    static U16: OnceLock<Vec<f64>> = OnceLock::new();
    let tabla = if max == 255 { &U8 } else { &U16 };
    tabla.get_or_init(|| (0..=max).map(|i| VIEW_SPACE.trc().decode(i as f32 / max as f32) as f64).collect())
}

/// La casilla de L* (0–255) de una luminancia lineal, como la contaba el histograma: `lstar` de la luminancia recortada a
/// 0..1, de 0–100 a 0–255 y redondeada.
pub(crate) fn casilla_lstar(lin: f64) -> usize {
    ((lstar(lin.clamp(0.0, 1.0)) / 100.0 * 255.0).round() as usize).min(255)
}

/// Celdas de la tabla de L*: 2¹⁶ sobre 0..1 de luminancia lineal.
const CELDAS_LSTAR: usize = 1 << 16;
/// Una celda que cruza el borde de una casilla: se calcula con `cbrt`.
const CELDA_DUDOSA: u16 = u16::MAX;

/// Para cada celda [c/2¹⁶, (c+1)/2¹⁶) de luminancia, su casilla de L* si sus dos extremos dan la misma (la casilla es
/// monótona en la luminancia: dentro, todas dan esa), o `CELDA_DUDOSA`. Una vez por proceso.
fn tabla_lstar() -> &'static [u16] {
    static TABLA: OnceLock<Vec<u16>> = OnceLock::new();
    TABLA.get_or_init(|| {
        (0..CELDAS_LSTAR)
            .map(|c| {
                let desde = c as f64 / CELDAS_LSTAR as f64;
                // el último valor de la celda: el anterior a su borde de arriba (positivo, así que un bit menos)
                let hasta = f64::from_bits(((c + 1) as f64 / CELDAS_LSTAR as f64).to_bits() - 1);
                let (a, b) = (casilla_lstar(desde), casilla_lstar(hasta));
                if a == b { a as u16 } else { CELDA_DUDOSA }
            })
            .collect()
    })
}

/// [`casilla_lstar`] por la tabla de celdas: la misma casilla, sin `cbrt` salvo en las celdas dudosas y fuera de 0..1.
/// Multiplicar por 2¹⁶ es exacto, así que la celda es exactamente la de la luminancia.
fn casilla_lstar_rapida(lin: f64, tabla: &[u16]) -> usize {
    if (0.0..1.0).contains(&lin) {
        let k = tabla[(lin * CELDAS_LSTAR as f64) as usize];
        if k != CELDA_DUDOSA {
            return k as usize;
        }
    }
    casilla_lstar(lin)
}

fn source_clip(img: &Image) -> Vec<(u64, u64)> {
    let ch = img.channels as usize;
    let max = img.depth().max();
    let mut out = vec![(0u64, 0u64); ch];
    let mut count = |c: usize, v: u32| {
        if v == max {
            out[c].0 += 1;
        }
        if v == 0 {
            out[c].1 += 1;
        }
    };
    match &img.pixels {
        Pixels::U8(v) => v.iter().enumerate().for_each(|(i, &x)| count(i % ch, x as u32)),
        Pixels::U16(v) => v.iter().enumerate().for_each(|(i, &x)| count(i % ch, x as u32)),
    }
    out
}

/// Coordenadas normalizadas del original → de la foto orientada: la inversa de `redeye::oriented_to_source` de Lightcraft
/// (que gira primero y voltea después): se deshace el volteo y luego cada cuarto de vuelta.
fn fuente_a_orientada(o: lightcraft_geom::Orientation, (mut u, mut v): (f64, f64)) -> (f64, f64) {
    let (flip, turns) = o.to_parts();
    if flip {
        u = 1.0 - u;
    }
    for _ in 0..turns {
        // la inversa de (u, v) → (v, 1 − u)
        (u, v) = (1.0 - v, u);
    }
    (u, v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lightcraft_pipeline::OutputTrc;

    #[test]
    fn el_tramado_es_la_matriz_de_bayer_8x8() {
        let fila0: Vec<u32> = (0..8).map(|x| (bayer8(x, 0) * 64.0 - 0.5).round() as u32).collect();
        assert_eq!(fila0, [0, 32, 8, 40, 2, 34, 10, 42]);
        let fila1: Vec<u32> = (0..8).map(|x| (bayer8(x, 1) * 64.0 - 0.5).round() as u32).collect();
        assert_eq!(fila1, [48, 16, 56, 24, 50, 18, 58, 26]);
        let mut todos: Vec<u32> = (0..64).map(|i| (bayer8(i % 8, i / 8) * 64.0 - 0.5).round() as u32).collect();
        todos.sort();
        assert_eq!(todos, (0..64).collect::<Vec<_>>());
        assert_eq!(bayer8(3, 5), bayer8(11, 13), "se repite cada 8");
    }

    #[test]
    fn codificar_la_lineal_con_gamma_2_4() {
        let t = OutputTrc::Gamma(2.4);
        // Lo esperado, calculado aparte en f64: 0,25^(1/2,4)·65535 = 36780,3; 0,5 → 49095,8; 0,75 → 58132,0.
        let v = [0.25, 0.5, 0.75, -0.2, 1.3, 0.0];
        let RenderData::U16(d) = encode_linear(&v, 2, t, 16) else { panic!() };
        assert_eq!(d, [36780, 49096, 58132, 65535, 0, 65535, 0, 65535]);
        // 8 bits: el blanco no baja con el tramado, el negro no sube, y la media de un bloque es el valor sin tramar.
        let gris = vec![0.18946f32; 64 * 3];
        let RenderData::U8(d) = encode_linear(&gris, 8, t, 8) else { panic!() };
        let media = d.chunks(4).map(|p| p[0] as f64).sum::<f64>() / 64.0;
        assert!((media - 127.5).abs() < 0.6, "media {media}");
        let RenderData::U8(d) = encode_linear(&[1.0; 192], 8, t, 8) else { panic!() };
        assert!(d.iter().all(|&c| c == 255));
        let RenderData::U8(d) = encode_linear(&[0.0; 192], 8, t, 8) else { panic!() };
        assert!(d.chunks(4).all(|p| p[..3] == [0, 0, 0]));
    }

    /// La casilla de L* por la tabla de celdas es la de `cbrt` en todas las luminancias que puede dar una vista de 8 bits
    /// (las 256³ combinaciones de r, g y b; T036), y en luminancias al azar, en los bordes de las celdas y fuera de 0..1.
    #[test]
    fn la_casilla_de_lstar_por_la_tabla_es_la_de_cbrt() {
        let (tabla, d, y) = (tabla_lstar(), decode_vista(255), VIEW_SPACE.rgb_space().luma());
        let mut distintas = 0u64;
        for r in 0..256 {
            for g in 0..256 {
                for b in 0..256 {
                    let lin = 0f64 + y[0] * d[r] + y[1] * d[g] + y[2] * d[b];
                    distintas += u64::from(casilla_lstar_rapida(lin, tabla) != casilla_lstar(lin));
                }
            }
        }
        assert_eq!(distintas, 0, "de 256³ luminancias de 8 bits");
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        for c in 0..CELDAS_LSTAR {
            let borde = c as f64 / CELDAS_LSTAR as f64;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let azar = (x >> 11) as f64 / (1u64 << 53) as f64;
            for lin in [borde, f64::from_bits(borde.to_bits().max(1) - 1), azar, -azar, 1.0 + azar, 1.0, f64::NAN] {
                assert_eq!(casilla_lstar_rapida(lin, tabla), casilla_lstar(lin), "luminancia {lin:e}");
            }
        }
        let dudosas = tabla.iter().filter(|&&k| k == CELDA_DUDOSA).count();
        assert!((1..=512).contains(&dudosas), "celdas dudosas: {dudosas} de {CELDAS_LSTAR}");
    }
}
