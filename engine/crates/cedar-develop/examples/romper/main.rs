//! Intenta reventar el motor (T090).
//!
//! `cargo run --release -p cedar-develop --example romper -- FAMILIA CASOS [SEMILLA] [FICHERO…]`, y `FAMILIA` es `ficheros` (fotos
//! rotas), `presets` (los de Lightroom, rotos) o `ajustes` (órdenes de edición al azar y disparatadas, una detrás de otra).
//!
//! Un proceso manda y otro hace los casos, para que una caída de verdad (memoria, pila) o un cuelgue no acabe con la prueba: se
//! apunta el caso y se sigue por el siguiente. Cada caso sale de su número y de la semilla, así que se puede repetir solo, y con
//! `ROMPER_DONDE=1` dice dónde: `romper _hijo FAMILIA DESDE HASTA SEMILLA ESTADO GUARDAR FICHERO…`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

mod ajustes;
mod ficheros;
mod presets;

/// Lo que puede pedir un caso: un fichero de unos KB no puede llevarse la memoria del ordenador.
const TOPE: usize = 3 << 30;
/// Lo que tarda como mucho un caso.
const PLAZO: Duration = Duration::from_secs(10);

struct Contador;
static VIVO: AtomicUsize = AtomicUsize::new(0);
static PICO: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Contador {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let v = VIVO.fetch_add(l.size(), Ordering::Relaxed) + l.size();
        PICO.fetch_max(v, Ordering::Relaxed);
        if v > TOPE {
            VIVO.fetch_sub(l.size(), Ordering::Relaxed);
            return std::ptr::null_mut();
        }
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let v = VIVO.fetch_add(l.size(), Ordering::Relaxed) + l.size();
        PICO.fetch_max(v, Ordering::Relaxed);
        if v > TOPE {
            VIVO.fetch_sub(l.size(), Ordering::Relaxed);
            return std::ptr::null_mut();
        }
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        VIVO.fetch_sub(l.size(), Ordering::Relaxed);
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static MEMORIA: Contador = Contador;

/// Números al azar que se repiten con la misma semilla.
pub struct Azar(u64);

impl Azar {
    pub fn nuevo(semilla: u64, caso: u64) -> Self {
        Azar(semilla.wrapping_mul(1_000_003).wrapping_add(caso))
    }
    pub fn n(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn hasta(&mut self, n: usize) -> usize {
        (self.n() % n.max(1) as u64) as usize
    }
    /// De 0 a 1.
    pub fn uno(&mut self) -> f64 {
        (self.n() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn de<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.hasta(v.len())]
    }
}

/// Un mensaje sin sus números, para juntar los que son el mismo.
pub fn clase(t: &str) -> String {
    if let Some(i) = ["CRC error", "Unrecognized critical chunk"].iter().find_map(|x| t.find(x).map(|i| i + x.len())) {
        return t[..i].into();
    }
    let mut o = String::new();
    for c in t.chars().take(150) {
        if c.is_ascii_digit() {
            if !o.ends_with('#') {
                o.push('#');
            }
        } else {
            o.push(if c.is_control() { ' ' } else { c });
        }
    }
    o
}

fn hijo(a: &[String]) {
    let familia = a[0].as_str();
    let n = |i: usize| a[i].parse::<u64>().unwrap();
    let (desde, hasta, semilla) = (n(1), n(2), n(3));
    let (estado, guardar) = (Path::new(&a[4]), Path::new(&a[5]));
    let rutas = &a[6..];
    let bien: Vec<Vec<u8>> = rutas.iter().map(|f| std::fs::read(f).unwrap()).collect();
    let abiertas = if familia == "ajustes" { ajustes::sesiones(&bien) } else { Vec::new() };
    if std::env::var_os("ROMPER_DONDE").is_none() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let probando = guardar.join(format!("probando_{}", std::process::id()));
    for c in desde..hasta {
        std::fs::write(estado, c.to_string()).unwrap();
        let (que, v) = match familia {
            "ficheros" => {
                let (cual, que, v) = ficheros::romper(&bien, Azar::nuevo(semilla, c));
                (format!("{} · {que}", rutas[cual].rsplit('/').next().unwrap()), v)
            }
            "presets" => presets::romper(Azar::nuevo(semilla, c)),
            "ajustes" => (String::new(), Vec::new()),
            otra => panic!("no hay ninguna familia que se llame «{otra}»"),
        };
        // Antes de usarlo: de una caída no se vuelve para guardarlo.
        std::fs::write(&probando, &v).unwrap();
        let base = VIVO.load(Ordering::Relaxed);
        PICO.store(base, Ordering::Relaxed);
        let t = Instant::now();
        let r = catch_unwind(AssertUnwindSafe(|| match familia {
            "ficheros" => ficheros::usar(&v),
            "presets" => presets::usar(&v),
            _ => ajustes::caso(&abiertas, Azar::nuevo(semilla, c)),
        }));
        let (ms, mb) = (t.elapsed().as_millis(), PICO.load(Ordering::Relaxed).saturating_sub(base) >> 20);
        let r = match r {
            Ok(Ok(())) => "bien".to_string(),
            Ok(Err(e)) => clase(&e),
            Err(p) => {
                let m = p.downcast_ref::<String>().cloned().or(p.downcast_ref::<&str>().map(|s| s.to_string()));
                format!("PÁNICO {}", clase(&m.unwrap_or_default()))
            }
        };
        let raro = r.starts_with("PÁNICO") || r.starts_with("MAL") || ms > 2000 || mb > 600 + 40 * (v.len() >> 20);
        if raro {
            std::fs::rename(&probando, guardar.join(format!("caso_{c}"))).unwrap();
        }
        println!("{c}\t{}\t{ms}\t{mb}\t{r}\t{}", if raro { "!" } else { "." }, clase(&que));
    }
    let _ = std::fs::remove_file(&probando);
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().is_some_and(|x| x == "_hijo") {
        return hijo(&a[1..]);
    }
    let familia = a.first().expect("qué familia: ficheros, presets o ajustes").clone();
    let casos: u64 = a.get(1).and_then(|x| x.parse().ok()).expect("cuántos casos");
    let semilla: u64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(1);
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut rutas: Vec<PathBuf> = a.iter().skip(3).map(PathBuf::from).collect();
    if rutas.is_empty() {
        let todos = std::fs::read_dir(&fixtures).unwrap().map(|e| e.unwrap().path());
        rutas = todos.filter(|p| p.is_file() && p.extension().is_some_and(|e| e != "json")).collect();
        rutas.sort();
    }
    let guardar = std::env::temp_dir().join(format!("cedar_romper_{familia}_{semilla}"));
    std::fs::create_dir_all(&guardar).unwrap();
    let n = std::env::var("ROMPER_PROCESOS").ok().and_then(|x| x.parse().ok()).unwrap_or(4u64);
    let filas: Vec<Vec<String>> = std::thread::scope(|s| {
        let hilos: Vec<_> = (0..n)
            .map(|k| {
                let t = Trozo { familia: &familia, k, semilla, rutas: &rutas, guardar: &guardar };
                s.spawn(move || t.correr(casos * k / n, casos * (k + 1) / n))
            })
            .collect();
        hilos.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut cuentas: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let (mut raros, mut peor_ms, mut peor_mb) = (Vec::new(), 0u64, 0u64);
    for f in filas.iter().flatten() {
        let c: Vec<&str> = f.split('\t').collect();
        cuentas.entry(c[4].to_string()).or_insert((0, format!("{} ({})", c[0], c[5]))).0 += 1;
        peor_ms = peor_ms.max(c[2].parse().unwrap());
        peor_mb = peor_mb.max(c[3].parse().unwrap());
        if c[1] == "!" {
            raros.push(f.clone());
        }
    }
    let total: usize = filas.iter().map(Vec::len).sum();
    let mut v: Vec<_> = cuentas.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1.0));
    for (r, (n, ej)) in &v {
        println!("{n:6}  {r}   ej. {ej}");
    }
    println!(
        "\n{total} casos; el más lento, {peor_ms} ms; el que más memoria, {peor_mb} MB; raros {} en {}",
        raros.len(),
        guardar.display()
    );
    raros.iter().take(40).for_each(|f| println!("  {f}"));
    std::process::exit(i32::from(!raros.is_empty()));
}

/// Una parte de los casos, en un proceso aparte que se vuelve a lanzar si se cae o se cuelga.
struct Trozo<'a> {
    familia: &'a str,
    k: u64,
    semilla: u64,
    rutas: &'a [PathBuf],
    guardar: &'a Path,
}

impl Trozo<'_> {
    fn correr(&self, mut desde: u64, hasta: u64) -> Vec<String> {
        let estado = self.guardar.join(format!("estado_{}", self.k));
        let mut filas = Vec::new();
        while desde < hasta {
            let mut p = Command::new(std::env::current_exe().unwrap());
            p.args(["_hijo", self.familia]).args([desde, hasta, self.semilla].map(|x| x.to_string()));
            p.arg(&estado).arg(self.guardar).args(self.rutas);
            let mut h = p.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            let salida = BufReader::new(h.stdout.take().unwrap());
            let lector =
                std::thread::spawn(move || salida.lines().map_while(Result::ok).for_each(|l| tx.send(l).unwrap_or(())));
            let mut colgado = false;
            loop {
                match rx.recv_timeout(PLAZO) {
                    Ok(l) => {
                        desde = l.split('\t').next().unwrap().parse::<u64>().unwrap() + 1;
                        filas.push(l);
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        colgado = true;
                        h.kill().ok();
                        break;
                    }
                    Err(_) => break,
                }
            }
            let st = h.wait().unwrap();
            lector.join().unwrap();
            if colgado || !st.success() {
                let c: u64 = std::fs::read_to_string(&estado).unwrap().parse().unwrap();
                let que = if colgado { "SE CUELGA".to_string() } else { format!("SE CAE ({st})") };
                let probando = self.guardar.join(format!("probando_{}", h.id()));
                std::fs::rename(probando, self.guardar.join(format!("caso_{c}"))).unwrap();
                filas.push(format!("{c}\t!\t0\t0\t{que}\t"));
                eprintln!("caso {c}: {que}");
                desde = c + 1;
            }
        }
        filas
    }
}
