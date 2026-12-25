//! Exportar por lotes (I13.4, X5, DT039): las fotos elegidas, con una receta, a una carpeta o junto a cada original, con
//! el nombre y la subcarpeta de la receta (X8, DT042, en `nombres`).
//!
//! Portado de Lightcraft en el commit 8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023 (MIT/Apache-2.0): el reparto en carriles
//! y su cola (`crates/engine/src/export/batch.rs`: `export_parallelism`, `Queue`), la elección del nombre y los conflictos
//! (`place.rs`: `Placer`) y el nombre de cada fichero (`params.rs`: `ExportOptions::file_name_for` con el nombre por
//! defecto). Lo caro (abrir el original, revelar y codificar) va en paralelo; el nombre y la escritura, en el orden del lote
//! y en el hilo que llama, así que el lote da los mismos ficheros con un carril que con cuatro. Las diferencias con
//! Lightcraft, aprobadas antes de comparar, están en DT039.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use cedar_engine::codec::ExportFormat;
use cedar_engine::pipeline::{Encoded, ExportReport};
use cedar_engine::{CARACTER_NO_ADMITIDO, Error, Result, motivo};
use serde::{Deserialize, Serialize};

use crate::datos::Datos;
use crate::nombres::{DestinationMode, Facts, Naming, local_civil, subfolder_for};
use crate::receta::ExportSettings;
use crate::{Document, Session};

/// Qué hacer si el fichero ya existe (su `Conflict`). Vale para los ficheros que ya estaban: un nombre que cogió una foto
/// anterior del mismo lote se numera siempre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Conflict {
    /// Añadir `-2`, `-3`… al nombre.
    #[default]
    Unique,
    /// Escribir encima (nunca de un original).
    Overwrite,
    /// Dejar el que hay y saltar la foto.
    Skip,
}

/// Una foto del lote: su original y su documento de revelado.
#[derive(Debug, Clone)]
pub struct BatchItem {
    pub source: PathBuf,
    pub document: Document,
}

/// Lo que pasó con una foto del lote.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    /// Escrita: el informe de su exportación.
    Exported(ExportReport),
    /// El fichero ya estaba y la política era omitir.
    Skipped { path: String },
    /// No se pudo: el mensaje y el código de error del motor.
    Failed { error: String, code: i32 },
    /// Se canceló antes de escribirla.
    Cancelled {},
}

/// El informe de una foto: su original y lo que pasó.
#[derive(Debug, Clone, Serialize)]
pub struct BatchEntry {
    pub source: String,
    #[serde(flatten)]
    pub outcome: Outcome,
}

/// El informe del lote: uno por foto, en su orden; cuántas fotos se revelaron a la vez como mucho (`peak`) frente al
/// límite (`lanes`); y si se canceló.
#[derive(Debug, Clone, Serialize)]
pub struct BatchReport {
    pub entries: Vec<BatchEntry>,
    pub lanes: usize,
    pub peak: usize,
    pub cancelled: bool,
}

/// Lo que la biblioteca sabe del carrete de una foto, para las fichas `{carrete}`, `{fotograma}` y `{emulsion}` (X8,
/// DT042); vacío para una foto suelta.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Film {
    pub roll: String,
    pub frame: Option<i64>,
    pub emulsion: String,
}

/// Lo que un lote sabe además de sus fotos (X8): el carrete de cada una, en su orden (vacío, ninguna en un carrete), y la
/// hora local del lote para `{date}` y `{hour}` en la subcarpeta (`None`, la del reloj al empezar).
#[derive(Debug, Clone, Copy, Default)]
pub struct BatchExtras<'a> {
    pub films: &'a [Film],
    /// Lo que se ha escrito a mano de cada foto, en su orden (vacío, de ninguna; T018).
    pub datos: &'a [Datos],
    pub now: Option<&'a str>,
}

/// Un lote: qué fotos, a qué carpeta, con qué receta y qué hacer con un fichero que ya existe.
#[derive(Debug, Clone, Copy)]
pub struct Batch<'a> {
    pub items: &'a [BatchItem],
    /// La carpeta del lote; con «junto al original» (`sameAsOriginal` en la receta), no se usa.
    pub dir: &'a Path,
    pub settings: &'a ExportSettings,
    pub conflict: Conflict,
    /// Originales sobre los que nunca se escribe, además de los del lote (la app pasa los de su biblioteca).
    pub protect: &'a [PathBuf],
    /// Cuántas fotos se revelan a la vez: `None`, el límite de Lightcraft ([`export_parallelism`]); con un número, entre
    /// 1 y 4 y nunca más que fotos.
    pub lanes: Option<usize>,
}

/// Cuántas fotos de un lote de `n` se revelan a la vez (su `export_parallelism`): cada revelado ya reparte sus filas entre
/// todos los núcleos, y los demás llenan los huecos mientras uno abre o codifica.
pub fn export_parallelism(n: usize) -> usize {
    let cores = std::thread::available_parallelism().map_or(1, |c| c.get());
    (cores / 4).clamp(1, 4).min(n.max(1))
}

/// Los carriles de un lote de `n` fotos: los pedidos entre 1 y 4 y nunca más que fotos; sin pedir, [`export_parallelism`].
pub fn lanes_for(n: usize, requested: Option<usize>) -> usize {
    requested.map_or_else(|| export_parallelism(n), |l| l.clamp(1, 4).min(n.max(1)))
}

/// El nombre del fichero exportado del original `original` con el nombre por defecto, `{name}` (el `file_name_for` de
/// Lightcraft, X5): el nombre sin la extensión, con los caracteres que un nombre no puede llevar cambiados por `_` y sin
/// puntos delante (no sería un fichero oculto), y la extensión del formato. Si no queda nada, el nombre tal cual hasta su
/// último punto. Con plantilla, [`crate::nombres::file_name_for`].
pub fn file_name_for(original: &str, format: ExportFormat) -> String {
    let f = Facts { file_name: original.to_string(), ..Facts::default() };
    crate::nombres::file_name_for(&Naming::default(), None, &f, 1, format)
}

/// Exporta un lote. Un fallo de una foto va en su informe y el lote sigue; `cancel` no empieza más fotos y no escribe
/// ninguna que no estuviera escrita (las que quedan dicen `cancelled`). `progress(hechas, total)` se llama tras cada foto,
/// en el hilo que llama. Error sólo si no se puede crear la carpeta. Sin carretes y con la hora del reloj:
/// [`export_batch_with`].
pub fn export_batch(b: &Batch<'_>, cancel: &AtomicBool, progress: &mut dyn FnMut(usize, usize)) -> Result<BatchReport> {
    export_batch_with(b, &BatchExtras::default(), cancel, progress)
}

/// [`export_batch`] con los carretes de las fotos y la hora del lote (X8). Cada foto va a la carpeta del lote o a la de su
/// original, más su subcarpeta, que se crea al escribir; su nombre y su subcarpeta salen de la receta, de los metadatos del
/// original (leídos al abrirlo), de su carrete y de su posición en el lote. Error si `films` no está vacío y no tiene una
/// por foto.
pub fn export_batch_with(
    b: &Batch<'_>,
    x: &BatchExtras<'_>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<BatchReport> {
    let n = b.items.len();
    if !x.films.is_empty() && x.films.len() != n {
        return Err(Error::InvalidEdit(format!("{} carretes para {n} fotos", x.films.len())));
    }
    let lanes = lanes_for(n, b.lanes);
    let s = b.settings;
    let junto = s.naming.destination_mode == DestinationMode::SameAsOriginal;
    if !junto {
        if b.dir.as_os_str().is_empty() {
            return Err(Error::InvalidEdit("el lote va a una carpeta y no se dio ninguna".into()));
        }
        std::fs::create_dir_all(b.dir).map_err(|e| Error::Io(format!("{}: {}", b.dir.display(), motivo(&e))))?;
    }
    // La hora del lote se lee una vez: todo el lote va a la misma carpeta con fecha.
    let now = x.now.map_or_else(|| local_civil(std::time::SystemTime::now()), str::to_string);
    let creator = s.options.rights.as_ref().and_then(|r| r.creator.as_deref());
    let originals: Vec<&Path> =
        b.items.iter().map(|i| i.source.as_path()).chain(b.protect.iter().map(PathBuf::as_path)).collect();
    let mut placer = Placer::new(b.dir, b.conflict, Disk::native(), &originals);
    // La carpeta del lote, que estaba al empezar, ya no está (se quitó el disco): no se hace otra, y las que quedan no se revelan.
    let ida = AtomicBool::new(false);
    let se_fue = |i: usize| {
        let nombre = b.items[i].source.file_name().unwrap_or_default().to_string_lossy();
        Error::Io(format!("{nombre}: la carpeta «{}» ya no está", b.dir.display()))
    };
    let job_foto = |i: usize| -> Result<(Encoded, Facts)> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if ida.load(Ordering::Relaxed) {
            return Err(se_fue(i));
        }
        let it = &b.items[i];
        let session = Session::open(&it.source)?;
        let mut f = Facts::of_path(&it.source);
        let sin = Datos::default();
        let datos = x.datos.get(i).unwrap_or(&sin);
        session.metadatos().con(datos).para_nombres(&mut f);
        if f.date.is_empty() {
            // Sin fecha de la toma, la de su última modificación en la hora local, como fecha Lightcraft al importar.
            f.date = std::fs::metadata(&it.source).and_then(|m| m.modified()).map(local_civil).unwrap_or_default();
        }
        if let Some(film) = x.films.get(i) {
            f.roll = film.roll.clone();
            f.frame = film.frame;
            f.emulsion = film.emulsion.clone();
        }
        let e = session.encode_with_datos(&it.document, s.format, s.space, &s.options, datos, None, cancel)?;
        Ok((e, f))
    };
    // Cada foto, en el pool de fondo (T037, §18.2): su render reparte las filas allí, con QoS `utility`, y no en el pool
    // global, que es el de la vista; mismas particiones de rayon, mismos bytes.
    let job = |i: usize| crate::fondo::de_fondo(|| job_foto(i));
    let mut outcomes: Vec<Option<Outcome>> = vec![None; n];
    let mut done = 0;
    let peak = in_order(n, lanes, &job, &mut |_| !cancel.load(Ordering::Relaxed), &mut |i, r| {
        let outcome = r.and_then(|(e, f)| {
            if !junto && !b.dir.is_dir() {
                ida.store(true, Ordering::Relaxed);
                return Err(se_fue(i));
            }
            let name = crate::nombres::file_name_for(&s.naming, creator, &f, i + 1, s.format);
            let base = if junto { b.items[i].source.parent().unwrap_or(Path::new("")) } else { b.dir };
            let sub = subfolder_for(&s.naming, creator, &f, i + 1, &now);
            let mut coloca = |sub: &str, name: &str| {
                let folder = if sub.is_empty() { base.to_path_buf() } else { base.join(sub) };
                match placer.destination_in(&folder, name)? {
                    Destination::Skip(p) => Ok(Outcome::Skipped { path: p.display().to_string() }),
                    Destination::Write(p) => {
                        std::fs::create_dir_all(&folder)
                            .map_err(|e| Error::Io(format!("{}: {}", folder.display(), motivo(&e))))?;
                        let written = e.write(&p, cancel);
                        // Escrito, aunque después el original no cuadre (`Internal`): el nombre ya es del lote.
                        if matches!(written, Ok(_) | Err(Error::Internal(_))) {
                            placer.written(&p);
                        }
                        written.map(Outcome::Exported)
                    }
                }
            };
            match coloca(&sub, &name) {
                Err(Error::Io(m)) if m.ends_with(CARACTER_NO_ADMITIDO) => {
                    coloca(&lo_que_admite(base, &sub), &lo_que_admite(base, &name))
                }
                r => r,
            }
        });
        outcomes[i] = Some(match outcome {
            Ok(o) => o,
            Err(Error::Cancelled) => Outcome::Cancelled {},
            Err(e) => Outcome::Failed { error: e.to_string(), code: e.code() },
        });
        done += 1;
        progress(done, n);
    });
    let entries: Vec<BatchEntry> = b
        .items
        .iter()
        .zip(outcomes)
        .map(|(it, o)| BatchEntry {
            source: it.source.display().to_string(),
            outcome: o.unwrap_or(Outcome::Cancelled {}),
        })
        .collect();
    let cancelled = entries.iter().any(|e| matches!(e.outcome, Outcome::Cancelled {}));
    Ok(BatchReport { entries, lanes, peak, cancelled })
}

/// `s` con los caracteres que el disco de `dir` no admite en un nombre cambiados por `_`. Se le pregunta a él, uno a uno: el
/// del Mac rechaza lo que Unicode no tenía asignado en su versión, y no hay tabla que coincida con la suya (T090). Sólo se
/// llega aquí cuando ya ha rechazado el nombre entero.
fn lo_que_admite(dir: &Path, s: &str) -> String {
    let admite = |c: char| {
        let p = dir.join(format!(".{c}.cedarlabs-tmp"));
        match std::fs::File::create_new(&p) {
            Ok(_) => std::fs::remove_file(&p).is_ok(),
            Err(e) => motivo(&e) != CARACTER_NO_ADMITIDO,
        }
    };
    s.chars().map(|c| if c.is_ascii() || admite(c) { c } else { '_' }).collect()
}

// ── Dónde va cada fichero (su `Placer`) ─────────────────────────────────────────────────────────────────────────────

/// Lo que el lote pregunta al disco: qué fichero hay en una ruta (dispositivo e inodo), o `None` si no hay ninguno. Dos
/// nombres son el mismo fichero si el disco dice el mismo: en APFS, `Sunset.jpg` y `sunset.jpg`, o `Café.jpg` compuesto y
/// descompuesto (DT039, diferencia 3).
#[derive(Clone, Copy)]
pub(crate) struct Disk<'a> {
    pub identity: &'a dyn Fn(&Path) -> Option<(u64, u64)>,
}

impl Disk<'static> {
    pub(crate) fn native() -> Disk<'static> {
        fn identity(p: &Path) -> Option<(u64, u64)> {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata(p).ok().map(|m| (m.dev(), m.ino()))
        }
        Disk { identity: &identity }
    }
}

/// Dónde va una foto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Destination {
    Write(PathBuf),
    Skip(PathBuf),
}

/// El nombre de cada fichero del lote, en orden: numera lo que ya cogió el lote y, según la política, lo que ya estaba; y
/// nunca escribe sobre un original.
pub(crate) struct Placer<'a> {
    /// La carpeta del lote, para [`Placer::destination`] (los tests de X5); el lote pasa la de cada foto.
    #[cfg_attr(not(test), allow(dead_code))]
    dir: &'a Path,
    conflict: Conflict,
    disk: Disk<'a>,
    taken: HashSet<PathBuf>,
    taken_ids: HashSet<(u64, u64)>,
    originals: HashSet<(u64, u64)>,
}

impl<'a> Placer<'a> {
    pub(crate) fn new(dir: &'a Path, conflict: Conflict, disk: Disk<'a>, originals: &[&Path]) -> Placer<'a> {
        let originals = originals.iter().filter_map(|p| (disk.identity)(p)).collect();
        Placer { dir, conflict, disk, taken: HashSet::new(), taken_ids: HashSet::new(), originals }
    }

    /// Si `p` es un fichero que ya escribió este lote (con ese nombre o con otro que el disco toma por el mismo).
    fn in_batch(&self, p: &Path) -> bool {
        self.taken.contains(p) || (self.disk.identity)(p).is_some_and(|id| self.taken_ids.contains(&id))
    }

    fn on_disk(&self, p: &Path) -> bool {
        (self.disk.identity)(p).is_some()
    }

    /// Dónde va el fichero `name` en la carpeta del lote: [`Placer::destination_in`].
    #[cfg(test)]
    pub(crate) fn destination(&self, name: &str) -> Result<Destination> {
        self.destination_in(self.dir, name)
    }

    /// Dónde va el fichero `name` en la carpeta `dir`: el nombre que ya cogió el lote se numera siempre; con `Unique`,
    /// también el que ya estaba; con `Skip`, uno que ya estaba se omite. Error si el resultado es un original.
    pub(crate) fn destination_in(&self, dir: &Path, name: &str) -> Result<Destination> {
        let path = dir.join(name);
        let clash = |p: &Path| self.in_batch(p) || (self.conflict == Conflict::Unique && self.on_disk(p));
        let free = if !clash(&path) {
            path.clone()
        } else {
            let (stem, ext) = name.rsplit_once('.').map_or((name, None), |(a, b)| (a, Some(b)));
            let numbered = |n: usize| dir.join(ext.map_or(format!("{stem}-{n}"), |x| format!("{stem}-{n}.{x}")));
            (2..1_000_000)
                .map(numbered)
                .find(|p| !clash(p))
                .ok_or_else(|| Error::Io(format!("{}: no queda un nombre libre", path.display())))?
        };
        if self.conflict == Conflict::Skip && self.on_disk(&free) {
            return Ok(Destination::Skip(free));
        }
        if (self.disk.identity)(&free).is_some_and(|id| self.originals.contains(&id)) {
            return Err(Error::WouldOverwriteOriginal(free.display().to_string()));
        }
        Ok(Destination::Write(free))
    }

    /// Apunta que el lote escribió `p`.
    pub(crate) fn written(&mut self, p: &Path) {
        if let Some(id) = (self.disk.identity)(p) {
            self.taken_ids.insert(id);
        }
        self.taken.insert(p.to_path_buf());
    }
}

// ── Revelar en paralelo, colocar en orden (su `Queue`) ──────────────────────────────────────────────────────────────

/// Corre `job(i)` para `i` en `0..n` con hasta `lanes` a la vez (el hilo que llama es uno) y pasa cada resultado a
/// `place(i, …)` en orden, en el hilo que llama; `keep_going(i)` se pregunta antes de esperar a la `i` y, si dice que no,
/// no se coloca ni se empieza ninguna más. Un carril no empieza una foto más de `lanes` por delante de la última colocada,
/// así que nunca hay más de `lanes` hechas esperando turno. Un pánico en `job` es el error de esa foto. Devuelve cuántas
/// corrieron a la vez como mucho.
pub(crate) fn in_order<T: Send>(
    n: usize,
    lanes: usize,
    job: &(dyn Fn(usize) -> Result<T> + Sync),
    keep_going: &mut dyn FnMut(usize) -> bool,
    place: &mut dyn FnMut(usize, Result<T>),
) -> usize {
    let queue = Queue {
        lane: Mutex::new(Lane { next: 0, placed: 0, stop: false, done: HashMap::new() }),
        cv: Condvar::new(),
        ahead: lanes.max(1),
        n,
        job,
        running: AtomicUsize::new(0),
        peak: AtomicUsize::new(0),
    };
    if lanes <= 1 || n <= 1 {
        for i in 0..n {
            if !keep_going(i) {
                break;
            }
            let r = queue.run(i);
            place(i, r);
        }
        return queue.peak.load(Ordering::SeqCst);
    }
    std::thread::scope(|sc| {
        // para los carriles salga como salga este hilo del ámbito: con un pánico en `place`, se quedarían esperando y el
        // `join` del ámbito no volvería nunca
        let _stop = StopOnDrop(&queue);
        for k in 1..lanes {
            let q = &queue;
            // un carril que no arranca deja sus fotos a los demás (y a este hilo)
            if std::thread::Builder::new().name(format!("exportar-{k}")).spawn_scoped(sc, move || q.work()).is_err() {
                break;
            }
        }
        for i in 0..n {
            if !keep_going(i) {
                break;
            }
            let r = queue.result(i);
            place(i, r);
        }
    });
    queue.peak.load(Ordering::SeqCst)
}

struct Queue<'a, T> {
    lane: Mutex<Lane<T>>,
    cv: Condvar,
    ahead: usize,
    n: usize,
    job: &'a (dyn Fn(usize) -> Result<T> + Sync),
    running: AtomicUsize,
    peak: AtomicUsize,
}

struct Lane<T> {
    /// La siguiente foto por empezar.
    next: usize,
    /// Las colocadas hasta ahora.
    placed: usize,
    stop: bool,
    done: HashMap<usize, Result<T>>,
}

struct StopOnDrop<'q, 'a, T>(&'q Queue<'a, T>);

impl<T> Drop for StopOnDrop<'_, '_, T> {
    fn drop(&mut self) {
        self.0.stop();
    }
}

impl<T> Queue<'_, T> {
    fn lock(&self) -> MutexGuard<'_, Lane<T>> {
        self.lane.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'g>(&self, g: MutexGuard<'g, Lane<T>>) -> MutexGuard<'g, Lane<T>> {
        self.cv.wait(g).unwrap_or_else(PoisonError::into_inner)
    }

    /// La foto `i`, contando cuántas corren a la vez; un pánico es su error.
    fn run(&self, i: usize) -> Result<T> {
        let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (self.job)(i))).unwrap_or_else(|p| {
            let why = p
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| p.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            Err(Error::Internal(format!("la foto {} del lote hizo fallar el motor: {why}", i + 1)))
        });
        self.running.fetch_sub(1, Ordering::SeqCst);
        r
    }

    fn finish(&self, i: usize, r: Result<T>) {
        self.lock().done.insert(i, r);
        self.cv.notify_all();
    }

    /// Un carril: corre fotos hasta que no quedan o el lote para.
    fn work(&self) {
        loop {
            let mut l = self.lock();
            let i = loop {
                if l.stop || l.next >= self.n {
                    return;
                }
                if l.next < l.placed.saturating_add(self.ahead) {
                    let i = l.next;
                    l.next += 1;
                    break i;
                }
                l = self.wait(l);
            };
            drop(l);
            let r = self.run(i);
            self.finish(i, r);
        }
    }

    /// El resultado de la foto `i`, esperándolo; mientras, este hilo corre la siguiente sin empezar de la ventana (la `i`
    /// si nadie la ha empezado). En Lightcraft sólo corre la `i`: con dos carriles, este hilo esperaba casi siempre
    /// (DT039, diferencia 7).
    fn result(&self, i: usize) -> Result<T> {
        let mut l = self.lock();
        loop {
            if let Some(r) = l.done.remove(&i) {
                l.placed = i + 1;
                drop(l);
                self.cv.notify_all();
                return r;
            }
            if l.next < self.n && l.next < l.placed.saturating_add(self.ahead) {
                let j = l.next;
                l.next += 1;
                drop(l);
                let r = self.run(j);
                self.finish(j, r);
                l = self.lock();
                continue;
            }
            l = self.wait(l);
        }
    }

    fn stop(&self) {
        self.lock().stop = true;
        self.cv.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::hash::{DefaultHasher, Hash, Hasher};

    /// Cómo junta los nombres un disco «ciego» de mentira, como APFS: sin caja y con las formas Unicode de estos casos.
    fn fold(s: &str) -> String {
        s.replace("e\u{301}", "\u{e9}")
            .replace("\u{1112}\u{1161}\u{11ab}\u{1100}\u{1161}\u{11bc}", "\u{d55c}\u{ac15}")
            .to_lowercase()
    }

    fn hash(s: &str) -> u64 {
        let mut h = DefaultHasher::new();
        s.hash(&mut h);
        h.finish()
    }

    /// El `export_on_disk` de los tests de Lightcraft: `batch` (nombre, bytes) a `out` en un disco de mentira que tiene
    /// `before` y junta o no (`blind`) los nombres; el disco después, ordenado, y si alguna foto se omitió o falló.
    fn export_on_disk(
        blind: bool,
        before: &[(&str, &[u8])],
        batch: &[(&str, &[u8])],
        conflict: Conflict,
        originals: &[&str],
    ) -> (Vec<(String, Vec<u8>)>, bool) {
        let same = |a: &str, b: &str| if blind { fold(a) == fold(b) } else { a == b };
        let disk = RefCell::new(before.iter().map(|(p, b)| (p.to_string(), b.to_vec())).collect::<Vec<_>>());
        let identity = |p: &Path| {
            let p = p.to_str().unwrap();
            disk.borrow().iter().find(|(q, _)| same(q, p)).map(|(q, _)| (0, hash(q)))
        };
        let originals: Vec<&Path> = originals.iter().map(Path::new).collect();
        let mut placer = Placer::new(Path::new("out"), conflict, Disk { identity: &identity }, &originals);
        let mut missed = false;
        for (name, bytes) in batch {
            match placer.destination(name) {
                Ok(Destination::Write(p)) => {
                    let ps = p.to_str().unwrap().to_string();
                    {
                        let mut d = disk.borrow_mut();
                        // un disco ciego escribe en el fichero que ya hay con el otro nombre, y conserva ese nombre
                        match d.iter_mut().find(|(q, _)| same(q, &ps)) {
                            Some(f) => f.1 = bytes.to_vec(),
                            None => d.push((ps, bytes.to_vec())),
                        }
                    }
                    placer.written(&p);
                }
                Ok(Destination::Skip(_)) | Err(_) => missed = true,
            }
        }
        drop(placer);
        let mut d = disk.into_inner();
        d.sort();
        (d, missed)
    }

    const POLITICAS: [Conflict; 3] = [Conflict::Overwrite, Conflict::Skip, Conflict::Unique];

    /// Dos fotos del lote con el mismo nombre llegan las dos, con cualquier política (su
    /// `photos_of_one_batch_with_the_same_name_never_replace_or_skip_each_other`).
    #[test]
    fn dos_del_lote_con_el_mismo_nombre_no_se_pisan_ni_se_omiten() {
        for c in POLITICAS {
            let (disk, missed) =
                export_on_disk(false, &[], &[("IMG_0001.jpg", b"raw"), ("IMG_0001.jpg", b"jpg")], c, &[]);
            assert!(!missed, "{c:?}: {disk:?}");
            assert_eq!(
                disk,
                [
                    ("out/IMG_0001-2.jpg".to_string(), b"jpg".to_vec()),
                    ("out/IMG_0001.jpg".to_string(), b"raw".to_vec())
                ],
                "{c:?}"
            );
        }
    }

    /// La política sigue valiendo para lo que ya estaba (su `the_conflict_policy_still_applies_to_files_already_on_disk`).
    #[test]
    fn la_politica_vale_para_lo_que_ya_estaba() {
        let antes: &[(&str, &[u8])] = &[("out/a.jpg", b"old")];
        let (d, m) = export_on_disk(false, antes, &[("a.jpg", b"new")], Conflict::Overwrite, &[]);
        assert_eq!((d, m), (vec![("out/a.jpg".into(), b"new".to_vec())], false), "sobrescribir");
        let (d, m) = export_on_disk(false, antes, &[("a.jpg", b"new")], Conflict::Skip, &[]);
        assert_eq!((d, m), (vec![("out/a.jpg".into(), b"old".to_vec())], true), "omitir");
        let (d, m) = export_on_disk(false, antes, &[("a.jpg", b"new")], Conflict::Unique, &[]);
        assert_eq!(
            (d, m),
            (vec![("out/a-2.jpg".into(), b"new".to_vec()), ("out/a.jpg".into(), b"old".to_vec())], false),
            "numerar"
        );
        let (d, _) = export_on_disk(false, &[("out/noext", b"old")], &[("noext", b"new")], Conflict::Unique, &[]);
        assert_eq!(d[0].0, "out/noext", "sin extensión: {d:?}");
        assert_eq!(d[1], ("out/noext-2".into(), b"new".to_vec()));
    }

    /// En un disco que junta caja y formas Unicode, dos nombres del lote que sólo difieren en eso son uno: el segundo se
    /// numera con cualquier política, también si ya había un fichero de antes (sus
    /// `photos_of_one_batch_whose_names_differ_only_in_case…` y `…_in_unicode_form_never_replace_or_skip_each_other`).
    #[test]
    fn en_un_disco_ciego_dos_nombres_que_son_uno_llegan_los_dos() {
        let pares = [
            ("Sunset.jpg", "sunset.jpg"),
            ("\u{212a}.jpg", "k.jpg"),
            ("\u{3f4}.jpg", "\u{3b8}.jpg"),
            ("\u{1e9e}.jpg", "\u{df}.jpg"),
            ("Caf\u{e9}.jpg", "Cafe\u{301}.jpg"),
            ("\u{d55c}\u{ac15}.jpg", "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1161}\u{11bc}.jpg"),
        ];
        for (first, second) in pares {
            assert_eq!(fold(first), fold(second), "el disco de mentira junta {first:?} y {second:?}");
            let at = format!("out/{first}");
            for c in POLITICAS {
                for before in [&[][..], &[(at.as_str(), &b"old"[..])][..]] {
                    if c == Conflict::Skip && !before.is_empty() {
                        continue;
                    }
                    let (disk, missed) = export_on_disk(true, before, &[(first, b"one"), (second, b"two")], c, &[]);
                    let ours = disk.iter().filter(|(_, b)| b.as_slice() != b"old").count();
                    assert!(!missed, "{first:?} {c:?} {before:?}: {disk:?}");
                    assert_eq!(ours, 2, "{first:?} {c:?} {before:?}: las dos fotos: {disk:?}");
                }
            }
        }
    }

    /// En un disco que distingue caja y formas, son dos ficheros: ninguna foto se numera y la política vale para el que ya
    /// estaba (sus `on_a_case_sensitive_disk…` y `on_a_disk_that_tells_unicode_forms_apart…`).
    #[test]
    fn en_un_disco_que_distingue_son_dos_ficheros() {
        for (first, second) in
            [("Sunset.jpg", "sunset.jpg"), ("IMG_0001.JPG", "img_0001.jpg"), ("Caf\u{e9}.jpg", "Cafe\u{301}.jpg")]
        {
            let at = |n: &str| format!("out/{n}");
            for c in [Conflict::Overwrite, Conflict::Skip] {
                for before in [&[][..], &[(at(second).as_str(), &b"old"[..])][..]] {
                    let (disk, _) = export_on_disk(false, before, &[(first, b"one"), (second, b"two")], c, &[]);
                    let kept =
                        if c == Conflict::Skip && !before.is_empty() { b"old".to_vec() } else { b"two".to_vec() };
                    let mut want = vec![(at(first), b"one".to_vec()), (at(second), kept)];
                    want.sort();
                    assert_eq!(disk, want, "{c:?} {before:?}");
                }
            }
        }
    }

    /// Nunca sobre un original: sobrescribir uno es el error de esa foto; numerar y omitir no lo tocan.
    #[test]
    fn nunca_sobre_un_original() {
        let antes: &[(&str, &[u8])] = &[("out/x.jpg", b"original")];
        let (d, m) = export_on_disk(false, antes, &[("x.jpg", b"new")], Conflict::Overwrite, &["out/x.jpg"]);
        assert_eq!((d, m), (vec![("out/x.jpg".into(), b"original".to_vec())], true), "sobrescribir");
        let (d, _) = export_on_disk(false, antes, &[("x.jpg", b"new")], Conflict::Unique, &["out/x.jpg"]);
        assert_eq!(d.len(), 2, "numerar: {d:?}");
        let (d, m) = export_on_disk(true, antes, &[("X.JPG", b"new")], Conflict::Overwrite, &["out/x.jpg"]);
        assert_eq!((d, m), (vec![("out/x.jpg".into(), b"original".to_vec())], true), "en otra caja, en un disco ciego");
    }

    /// En el disco de verdad (APFS en el Mac, que junta caja y formas; o uno que las distingue), dos exportaciones con
    /// «sobrescribir» de nombres que sólo difieren en caja o en forma Unicode dejan las dos fotos en dos ficheros (su
    /// `names_keep_both_photos_on_the_real_disk`).
    #[test]
    fn en_el_disco_de_verdad_quedan_las_dos_fotos() {
        let pares = [
            ("latin", "Sunset.jpg", "sunset.jpg"),
            ("greek", "Φως.jpg", "ΦΩΣ.jpg"),
            ("kelvin", "\u{212a}.jpg", "k.jpg"),
            ("theta", "\u{3f4}.jpg", "\u{3b8}.jpg"),
            ("sharp-s", "\u{1e9e}.jpg", "\u{df}.jpg"),
            ("forma", "Caf\u{e9}.jpg", "Cafe\u{301}.jpg"),
        ];
        for (tag, first, second) in pares {
            let dir = std::env::temp_dir().join(format!("cedar-lote-disco-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            for round in 0..2 {
                let mut placer = Placer::new(&dir, Conflict::Overwrite, Disk::native(), &[]);
                for (name, bytes) in [(first, b"one"), (second, b"two")] {
                    let Ok(Destination::Write(p)) = placer.destination(name) else { panic!("{tag} {name}") };
                    std::fs::write(&p, bytes).unwrap();
                    placer.written(&p);
                }
                let mut on_disk: Vec<Vec<u8>> =
                    std::fs::read_dir(&dir).unwrap().map(|f| std::fs::read(f.unwrap().path()).unwrap()).collect();
                on_disk.sort();
                assert_eq!(on_disk, [b"one".to_vec(), b"two".to_vec()], "{first} y {second}, vuelta {round}");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// El límite de Lightcraft (núcleos / 4, de 1 a 4, nunca más que fotos) y los carriles pedidos, con el mismo tope.
    #[test]
    fn los_carriles_de_un_lote() {
        let cores = std::thread::available_parallelism().map_or(1, |c| c.get());
        let lc = match cores {
            0..=7 => 1,
            8..=11 => 2,
            12..=15 => 3,
            _ => 4,
        };
        assert_eq!(export_parallelism(100), lc, "{cores} núcleos");
        assert_eq!((export_parallelism(1), export_parallelism(0)), (1, 1));
        assert_eq!(lanes_for(100, None), lc);
        for (n, pedido, sale) in [(10, 8, 4), (2, 4, 2), (10, 0, 1), (0, 3, 1), (5, 3, 3)] {
            assert_eq!(lanes_for(n, Some(pedido)), sale, "{n} fotos, {pedido} pedidos");
        }
    }

    // ── La cola ──

    /// Cada foto se corre una vez y se coloca en orden; nunca corren más que los carriles; parar no coloca ni empieza
    /// más que las de la ventana; un pánico es el error de su foto.
    #[test]
    fn la_cola_coloca_en_orden_y_respeta_los_carriles() {
        use proptest::prelude::*;
        let cfg = ProptestConfig { cases: 64, failure_persistence: None, ..ProptestConfig::default() };
        proptest!(cfg, |(n in 0usize..30, lanes in 1usize..=4, stop in proptest::option::of(0usize..30),
                         boom in proptest::option::of(0usize..30), ms in proptest::collection::vec(0u64..3, 30))| {
            let runs: Vec<AtomicUsize> = (0..n).map(|_| AtomicUsize::new(0)).collect();
            let job = |i: usize| -> Result<usize> {
                runs[i].fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(ms[i]));
                if boom == Some(i) {
                    panic!("prueba");
                }
                Ok(i * 10)
            };
            let mut placed = Vec::new();
            let k = stop.map_or(n, |s| s.min(n));
            let peak = in_order(n, lanes, &job, &mut |i| i < k, &mut |i, r| placed.push((i, r.ok())));
            let want: Vec<(usize, Option<usize>)> = (0..k).map(|i| (i, (boom != Some(i)).then_some(i * 10))).collect();
            prop_assert_eq!(placed, want);
            prop_assert!(peak <= lanes, "pico {} con {} carriles", peak, lanes);
            for (i, r) in runs.iter().enumerate() {
                let r = r.load(Ordering::SeqCst);
                prop_assert!(r <= 1, "la {} corrió {} veces", i, r);
                prop_assert!(i >= k || r == 1, "la {} se colocó sin correr", i);
            }
            let total: usize = runs.iter().map(|r| r.load(Ordering::SeqCst)).sum();
            prop_assert!(total <= n.min(k + lanes), "{} corridas para {} colocadas con {} carriles", total, k, lanes);
        });
    }

    /// Con dos carriles, dos fotos corren a la vez: cada una espera a ver otra en marcha (o 3 s). Las dos primeras se ven
    /// siempre. Al final pueden correr solas las dos últimas, y es el diseño: si este hilo empieza la 3.ª cuando la 2.ª ya
    /// terminó pero aún no está colocada, la 3.ª espera sola, y la 4.ª no puede empezar hasta colocar la 2.ª (la ventana de
    /// memoria es «colocadas + carriles», DT039); después la 4.ª, la última, también corre sola. Pasaba 1 de cada 40 vueltas
    /// con la CPU llena (18-dic); este test exigía «como mucho una sola» y fallaba así.
    #[test]
    fn con_dos_carriles_corren_dos_a_la_vez() {
        let running = AtomicUsize::new(0);
        let traza = std::sync::Mutex::new(Vec::new());
        let job = |i: usize| -> Result<()> {
            running.fetch_add(1, Ordering::SeqCst);
            let t = std::time::Instant::now();
            while running.load(Ordering::SeqCst) < 2 && t.elapsed() < std::time::Duration::from_secs(3) {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            let sola = running.load(Ordering::SeqCst) < 2;
            let hilo = std::thread::current().name().unwrap_or("-").to_string();
            traza.lock().unwrap().push((i, hilo, sola));
            // espera a que la otra también la haya visto antes de irse
            std::thread::sleep(std::time::Duration::from_millis(20));
            running.fetch_sub(1, Ordering::SeqCst);
            Ok(())
        };
        let peak = in_order(4, 2, &job, &mut |_| true, &mut |_, r| r.unwrap());
        let traza = traza.into_inner().unwrap();
        assert_eq!(peak, 2, "{traza:?}");
        assert!(traza.iter().all(|(i, _, sola)| !sola || *i >= 2), "las dos primeras han de verse: {traza:?}");
    }
}
