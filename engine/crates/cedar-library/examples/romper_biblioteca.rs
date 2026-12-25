//! Intenta reventar la biblioteca (T090, R3), siempre sobre copias de una de mentira que hace aquí mismo.
//!
//! `cargo run --release -p cedar-library --example romper_biblioteca -- danar CASOS [SEMILLA]` la corta y le cambia bytes;
//! `… -- matar VECES [SEMILLA]` mata a otro proceso (`kill -9`) mientras guarda, y mira qué queda; `… -- recuperar VECES`, lo mismo
//! mientras se recupera una copia; `… -- abrir` mide lo que tarda.
//!
//! Cada caso sale de su número y de la semilla, así que se repite solo: `ROMPER_CASO=N` corre sólo ése y dice qué cambió.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use cedar_develop::{Develop, Document};
use cedar_engine::pipeline::ImageInfo;
use cedar_library::{Flag, Library, Mark, RollFields, copias};

struct Azar(u64);

impl Azar {
    fn nuevo(semilla: u64, caso: u64) -> Self {
        Azar(semilla.wrapping_mul(1_000_003).wrapping_add(caso))
    }
    fn n(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn hasta(&mut self, n: usize) -> usize {
        (self.n() % n.max(1) as u64) as usize
    }
}

fn info(k: usize) -> ImageInfo {
    ImageInfo {
        path: Some(format!("/fotos/de mentira/{k:04}.tif")),
        format: "tiff",
        width: 6000,
        height: 4000,
        channels: 3,
        bits: 16,
        sha256: format!("{k:064x}"),
        file_bytes: 144_000_000,
        color_source: "embedded",
        profile: "sRGB".into(),
        trc: "sRGB".into(),
        notes: vec![],
        engine: "de mentira",
    }
}

fn doc(ev: f64) -> Document {
    let mut d = Develop::neutral();
    d.set("light.exposure", ev).expect("la exposición existe");
    Document::from(d)
}

/// Una biblioteca con de todo: carretes, versiones, historial, marcas y fotos quitadas.
fn hacer(ruta: &Path, fotos: usize, pasos: usize) {
    let lib = Library::open(ruta).expect("biblioteca nueva");
    let carretes: Vec<i64> = (0..3)
        .map(|k| {
            let c = RollFields { name: format!("Carrete {k}"), ..Default::default() };
            lib.create_roll(&c).expect("carrete").id
        })
        .collect();
    let mut ids = vec![];
    for k in 0..fotos {
        let f = lib.import(&info(k), (k % 4 < 3).then(|| carretes[k % 4])).expect("foto").id;
        for p in 0..pasos {
            let nombre = ["Exposición", "Contraste", "Recorte"][p % 3];
            lib.save_edit_step(f, &doc(((k * 7 + p) % 390) as f64 * 0.01 + 0.01), Some(nombre)).expect("paso");
        }
        if k % 5 == 0 {
            lib.create_version(f, "Otra", &doc(1.0)).expect("versión");
        }
        ids.push(f);
    }
    lib.set_marks(&[Mark { id: ids[0], rating: 4, flag: Flag::Pick }]).expect("marcas");
    lib.remove_frames(&[ids[fotos - 1], ids[fotos - 2]]).expect("quitar");
}

/// Todo lo que la app puede enseñar de una biblioteca, por trozos. Un error en cualquiera es «se ha dicho».
fn foto(lib: &Library) -> Result<BTreeMap<String, String>, String> {
    let e = |e: cedar_engine::Error| e.to_string();
    let mut m = BTreeMap::new();
    m.insert("carretes".into(), format!("{:?}", lib.rolls().map_err(e)?));
    let fotos = lib.frames(None).map_err(e)?;
    m.insert("fotos".into(), format!("{fotos:?}"));
    for f in &fotos {
        for v in lib.versions(f.id).map_err(e)? {
            let h = lib.history(v.id).map_err(e)?;
            m.insert(format!("versión {}", v.id), format!("{v:?} {}", lib.load_version(v.id).map_err(e)?.to_json()));
            for s in &h {
                let d = if s.seq == 0 { String::new() } else { lib.load_step(v.id, s.seq).map_err(e)?.to_json() };
                m.insert(format!("paso {}.{}", v.id, s.seq), format!("{s:?} {d}"));
            }
        }
    }
    Ok(m)
}

fn quitar(ruta: &Path) {
    for s in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{s}", ruta.display()));
    }
}

fn danar(carpeta: &Path, casos: u64, semilla: u64) -> bool {
    let base = carpeta.join("base.sqlite");
    hacer(&base, 24, 12);
    // Sin restos del WAL: lo que se daña es el fichero entero.
    let buena = foto(&Library::open(&base).unwrap()).expect("la buena se lee");
    let bytes = std::fs::read(&base).unwrap();
    if let Some(d) = std::env::var_os("ROMPER_GUARDAR") {
        std::fs::copy(&base, d).expect("guardada");
    }
    println!("biblioteca de {} KB, {} trozos que comparar", bytes.len() / 1024, buena.len());
    let ruta = carpeta.join("caso.sqlite");
    let mut cuenta: BTreeMap<&str, u64> = BTreeMap::new();
    let mut ejemplos: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut peor = Duration::ZERO;
    let solo: Option<u64> = std::env::var("ROMPER_CASO").ok().and_then(|s| s.parse().ok());
    for caso in solo.map_or(0..casos, |c| c..c + 1) {
        let mut r = Azar::nuevo(semilla, caso);
        let mut b = bytes.clone();
        let que = match r.hasta(7) {
            0 => {
                b.truncate(r.hasta(b.len()));
                "cortada"
            }
            1 => {
                let n = 1 + r.hasta(4);
                b.truncate(b.len() - 4096 * n);
                "sin sus últimas páginas"
            }
            2 => {
                let p = r.hasta(b.len() / 4096);
                b[p * 4096..(p + 1) * 4096].fill(0);
                "una página a cero"
            }
            3 => {
                let k = r.hasta(100);
                b[k] = r.n() as u8;
                "la cabecera"
            }
            4 => {
                let (p, o) = (r.hasta(b.len() / 4096), r.hasta(40));
                b[p * 4096 + o] ^= 1 << r.hasta(8);
                "el principio de una página"
            }
            // Una cifra por otra dentro de un texto (T091): lo que SQLite no ve.
            5 => {
                let k = loop {
                    let k = r.hasta(b.len());
                    if b[k].is_ascii_digit() && b[k.saturating_sub(40)..k].contains(&b'"') {
                        break k;
                    }
                };
                b[k] = b'0' + (b[k] - b'0' + 1 + r.hasta(9) as u8) % 10;
                "una cifra de un texto"
            }
            _ => {
                for _ in 0..1 + r.hasta(8) {
                    let k = r.hasta(b.len());
                    b[k] = r.n() as u8;
                }
                "bytes sueltos"
            }
        };
        if b == bytes {
            *cuenta.entry("no cambió nada").or_default() += 1;
            continue;
        }
        quitar(&ruta);
        std::fs::write(&ruta, &b).unwrap();
        let t = Instant::now();
        let (al_abrir, res) = match Library::open(&ruta) {
            Err(e) => (true, Err(e.to_string())),
            Ok(l) => (false, foto(&l)),
        };
        let tardo = t.elapsed();
        peor = peor.max(tardo);
        let tocada = std::fs::read(&ruta).map_or(true, |d| d != b);
        let clase = match &res {
            _ if tardo > Duration::from_secs(10) => "CUELGUE",
            Err(_) if tocada => "SE DICE, PERO SE HA ESCRITO EN ELLA",
            Err(_) if al_abrir => "se dice al abrir",
            Err(_) => "se dice al abrir esa foto",
            Ok(m) if *m == buena => "se abre con todo",
            Ok(m) if m.len() < buena.len() => "SE CALLA QUE FALTA ALGO",
            Ok(_) => "SE CALLA QUE ALGO ES DISTINTO",
        };
        *cuenta.entry(clase).or_default() += 1;
        let ej = ejemplos.entry(clase).or_default();
        if ej.len() < 3 || solo.is_some() {
            let detalle = match &res {
                Err(e) => e.clone(),
                Ok(m) => buena
                    .iter()
                    .find(|(k, v)| m.get(*k) != Some(v))
                    .map(|(k, v)| {
                        let suyo = m.get(k).cloned().unwrap_or("(no está)".into());
                        let p = v.bytes().zip(suyo.bytes()).take_while(|(a, b)| a == b).count().saturating_sub(12);
                        let trozo = |s: &str| s.chars().skip(p).take(60).collect::<String>();
                        format!("{k}: «{}» → «{}»", trozo(v), trozo(&suyo))
                    })
                    .unwrap_or_default(),
            };
            ej.push(format!("caso {caso}, {que}: {}", detalle.chars().take(170).collect::<String>()));
        }
    }
    quitar(&ruta);
    for (c, n) in &cuenta {
        println!("{n:>7}  {c}");
        for e in ejemplos.get(c).into_iter().flatten() {
            println!("           {e}");
        }
    }
    println!("el más lento, {:.0} ms", peor.as_secs_f64() * 1e3);
    !cuenta.keys().any(|k| k.chars().next().is_some_and(char::is_uppercase))
}

/// El que guarda sin parar: dice cada revelado antes de guardarlo y cuando ya está guardado.
fn hijo(ruta: &Path, semilla: u64) {
    let lib = Library::open(ruta).expect("biblioteca");
    let fotos: Vec<i64> = lib.frames(None).unwrap().iter().map(|f| f.id).collect();
    let mut r = Azar::nuevo(semilla, 0);
    let mut salida = std::io::stdout().lock();
    loop {
        let (f, k) = (fotos[r.hasta(fotos.len())], r.hasta(100_000));
        writeln!(salida, "va {f} {k}").unwrap();
        salida.flush().unwrap();
        lib.save_edit_step(f, &doc(k as f64 * 1e-5 * 4.0 + 0.001), Some("Exposición")).unwrap();
        writeln!(salida, "ya {f} {k}").unwrap();
        salida.flush().unwrap();
    }
}

fn matar(carpeta: &Path, veces: u64, semilla: u64) -> bool {
    let ruta = carpeta.join("matar.sqlite");
    hacer(&ruta, 24, 12);
    let ev = |k: usize| doc(k as f64 * 1e-5 * 4.0 + 0.001).to_json();
    let actual = |lib: &Library| -> BTreeMap<i64, String> {
        lib.frames(None).unwrap().iter().map(|f| (f.id, lib.load_edit(f.id).unwrap().unwrap().to_json())).collect()
    };
    let mut debe = actual(&Library::open(&ruta).unwrap());
    let (mut guardados, mut a_medias, mut el_nuevo, mut mal) = (0u64, 0u64, 0u64, 0u64);
    for vez in 0..veces {
        let mut r = Azar::nuevo(semilla ^ 0xdead, vez);
        let mut h = Command::new(std::env::current_exe().unwrap())
            .args(["_hijo", ruta.to_str().unwrap(), &(semilla + vez).to_string()])
            .stdout(Stdio::piped())
            .spawn()
            .expect("hijo");
        let sale = BufReader::new(h.stdout.take().unwrap());
        // A destiempo: tras unos cuantos guardados y un pelín más.
        let (tras, espera) = (r.hasta(30), Duration::from_micros(r.hasta(1500) as u64));
        let (tx, rx) = std::sync::mpsc::channel();
        let lector = std::thread::spawn(move || {
            let mut lineas = vec![];
            for l in sale.lines().map_while(Result::ok) {
                lineas.push(l);
                let _ = tx.send(());
            }
            lineas
        });
        for _ in 0..=tras * 2 {
            let _ = rx.recv_timeout(Duration::from_secs(10));
        }
        std::thread::sleep(espera);
        h.kill().expect("kill -9");
        let _ = h.wait();
        let mut pendiente: Option<(i64, usize)> = None;
        for l in lector.join().unwrap() {
            let t: Vec<&str> = l.split(' ').collect();
            let (f, k) = (t[1].parse::<i64>().unwrap(), t[2].parse::<usize>().unwrap());
            match t[0] {
                "va" => pendiente = Some((f, k)),
                _ => {
                    debe.insert(f, ev(k));
                    guardados += 1;
                    pendiente = None;
                }
            }
        }
        let lib = match Library::open(&ruta) {
            Ok(l) => l,
            Err(e) => {
                println!("vez {vez}: no se abre: {e}");
                return false;
            }
        };
        let hay = actual(&lib);
        if let Some((f, k)) = pendiente {
            a_medias += 1;
            if hay[&f] == ev(k) && debe[&f] != ev(k) {
                el_nuevo += 1;
                debe.insert(f, ev(k));
            }
        }
        if hay != debe {
            mal += 1;
            println!("vez {vez}: una foto no tiene ni el último guardado ni el que se guardaba");
            debe = hay;
        }
        for f in lib.frames(None).unwrap() {
            for v in lib.versions(f.id).unwrap() {
                let p = lib.history(v.id).unwrap();
                if p.iter().filter(|s| s.current).count() != 1 {
                    mal += 1;
                    println!("vez {vez}: la versión {} no tiene un paso puesto, y sólo uno", v.id);
                }
            }
        }
    }
    quitar(&ruta);
    println!(
        "{veces} muertes · {guardados} revelados dados por guardados · {a_medias} a medias, de ellos {el_nuevo} ya estaban · {mal} mal"
    );
    mal == 0
}

/// Mata a quien está recuperando una copia. Quede como quede: la copia sigue ahí, lo dañado también, y se puede repetir.
fn recuperar(carpeta: &Path, veces: u64, semilla: u64) -> bool {
    let (origen, base) = (carpeta.join("origen"), carpeta.join("origen/biblioteca.sqlite"));
    std::fs::create_dir_all(&origen).unwrap();
    hacer(&base, 200, 12);
    let copia = copias::copy_if_due(&base).unwrap().expect("la copia");
    let nombre = copia.file_name().unwrap().to_owned();
    let buena = foto(&Library::open(&base).unwrap()).unwrap();
    let mut rota = std::fs::read(&base).unwrap();
    rota.truncate(rota.len() / 2);
    let auxiliar = vec![7u8; 300_000];
    let mut cuenta: BTreeMap<&str, u64> = BTreeMap::new();
    let mut tardo = 0u64;
    for vez in 0..=veces {
        let d = carpeta.join("caso");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let ruta = d.join("biblioteca.sqlite");
        std::fs::write(&ruta, &rota).unwrap();
        std::fs::write(d.join("biblioteca.sqlite-wal"), &auxiliar).unwrap();
        std::fs::copy(&copia, d.join(&nombre)).unwrap();
        let t = Instant::now();
        let mut h = Command::new(std::env::current_exe().unwrap())
            .args(["_recupera", ruta.to_str().unwrap(), d.join(&nombre).to_str().unwrap()])
            .spawn()
            .expect("hijo");
        if vez == 0 {
            // La primera, entera: lo que tarda, para matar a las demás en cualquier punto.
            assert!(h.wait().unwrap().success());
            tardo = t.elapsed().as_micros() as u64;
        } else {
            std::thread::sleep(Duration::from_micros(Azar::nuevo(semilla, vez).n() % (tardo + tardo / 8)));
            let _ = h.kill();
            let _ = h.wait();
        }
        let hay = |b: &[u8], fin: &str| {
            std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().path()).any(|p| {
                p.to_str().unwrap().ends_with(fin)
                    && !p.to_str().unwrap().ends_with(".recuperada")
                    && std::fs::read(&p).unwrap() == b
            })
        };
        let entera = Library::open(&ruta).ok().and_then(|l| foto(&l).ok()).is_some_and(|f| f == buena);
        let que = if !hay(&rota, ".sqlite") {
            "SE HA PERDIDO LA DAÑADA"
        } else if !hay(&auxiliar, "-wal") {
            "SE HA PERDIDO SU AUXILIAR"
        } else if entera {
            "ya recuperada"
        } else {
            // A medias: se tiene que poder repetir con lo que hay.
            let c = copias::copies(&ruta).unwrap();
            match c.first().map(|c| copias::restore(&ruta, Path::new(&c.path))) {
                Some(Ok(_)) if foto(&Library::open(&ruta).unwrap()).unwrap() == buena => "a medias, y se repite bien",
                _ => "A MEDIAS Y NO SE PUEDE REPETIR",
            }
        };
        *cuenta.entry(que).or_default() += 1;
    }
    println!("recuperar tarda {:.0} ms", tardo as f64 / 1e3);
    for (c, n) in &cuenta {
        println!("{n:>7}  {c}");
    }
    !cuenta.keys().any(|k| k.starts_with("SE") || k.starts_with("A M"))
}

fn abrir(carpeta: &Path) -> bool {
    let ruta = carpeta.join("mil.sqlite");
    hacer(&ruta, 1000, 30);
    let mut ms: Vec<f64> = (0..9)
        .map(|_| {
            let t = Instant::now();
            let lib = Library::open(&ruta).unwrap();
            let n = lib.frames(None).unwrap().len();
            assert_eq!(n, 998);
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    println!(
        "{} MB: abrirla y listar sus fotos, {:.1} ms de mediana",
        std::fs::metadata(&ruta).unwrap().len() >> 20,
        ms[4]
    );
    if let Some(d) = std::env::var_os("ROMPER_GUARDAR") {
        std::fs::copy(&ruta, d).expect("guardada");
    }
    quitar(&ruta);
    true
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |k: usize, d: u64| a.get(k).and_then(|s| s.parse().ok()).unwrap_or(d);
    if a.first().map(String::as_str) == Some("_hijo") {
        return hijo(&PathBuf::from(&a[1]), n(2, 1));
    }
    if a.first().map(String::as_str) == Some("_recupera") {
        copias::restore(Path::new(&a[1]), Path::new(&a[2])).expect("recuperar");
        return;
    }
    let carpeta = std::env::temp_dir().join(format!("romper-biblioteca-{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).expect("carpeta");
    let bien = match a.first().map(String::as_str) {
        Some("danar") => danar(&carpeta, n(1, 1000), n(2, 1)),
        Some("matar") => matar(&carpeta, n(1, 200), n(2, 1)),
        Some("recuperar") => recuperar(&carpeta, n(1, 100), n(2, 1)),
        Some("abrir") => abrir(&carpeta),
        _ => {
            eprintln!(
                "romper_biblioteca danar CASOS [SEMILLA] | matar VECES [SEMILLA] | recuperar VECES [SEMILLA] | abrir"
            );
            false
        }
    };
    let _ = std::fs::remove_dir_all(&carpeta);
    std::process::exit(if bien { 0 } else { 1 });
}
