//! Exportar donde no se puede, o con nombres que el disco no admite (T090, R4). Lo que necesita un disco de verdad (lleno, quitado a
//! mitad) lo prueba `examples/romper_exportar.rs`.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use cedar_develop::lote::{Batch, BatchExtras, BatchItem, Conflict, Film, Outcome, export_batch_with};
use cedar_develop::nombres::{Facts, Naming, file_name_for, subfolder_for};
use cedar_develop::receta::ExportSettings;
use cedar_develop::{Develop, Document, Session};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::tone::{RenderBuffer, RenderData};
use proptest::prelude::*;

fn dir() -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("cedar-dificil-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn foto(p: &Path, k: u8) {
    let data = RenderData::U8((0..64u8).map(|i| if i % 4 == 3 { 255 } else { i.wrapping_mul(k + 3) }).collect());
    let buf = RenderBuffer { width: 4, height: 4, channels: 4, data };
    std::fs::write(p, encode(&buf, &cedar_engine::icc::srgb_profile(), ExportFormat::Tiff8).unwrap()).unwrap();
}

fn ajustes(naming: &str, subfolder: &str) -> ExportSettings {
    ExportSettings {
        format: ExportFormat::Jpeg { quality: 80 },
        space: None,
        options: Default::default(),
        naming: Naming { naming: naming.into(), subfolder: subfolder.into(), ..Naming::default() },
    }
}

fn exportar(
    v: &[PathBuf],
    dir: &Path,
    s: &ExportSettings,
    films: &[Film],
    tras: &mut dyn FnMut(usize),
) -> Result<Vec<Outcome>, cedar_engine::Error> {
    let items: Vec<_> =
        v.iter().map(|p| BatchItem { source: p.clone(), document: Document::from(Develop::neutral()) }).collect();
    let b = Batch { items: &items, dir, settings: s, conflict: Conflict::Overwrite, protect: &[], lanes: Some(1) };
    let r = export_batch_with(
        &b,
        &BatchExtras { films, ..BatchExtras::default() },
        &AtomicBool::new(false),
        &mut |k, _| tras(k),
    )?;
    Ok(r.entries.into_iter().map(|e| e.outcome).collect())
}

fn ficheros(d: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    for p in std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()) {
        if p.is_dir() { v.extend(ficheros(&p)) } else { v.push(p) }
    }
    v
}

/// E2: no se puede escribir. Dice qué foto y por qué, en español, y no deja nada.
#[test]
fn donde_no_se_puede_escribir_se_dice() {
    type Prepara = fn(&Path);
    let casos: [(&str, &str, &str, Prepara); 4] = [
        ("sin permiso", "", "a.jpg: no hay permiso", |d| {
            std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o555)).unwrap();
        }),
        ("una carpeta en su sitio", "", "a.jpg: ahí hay una carpeta con ese nombre", |d| {
            std::fs::create_dir_all(d.join("a.jpg/dentro")).unwrap();
        }),
        ("un fichero donde va la subcarpeta", "sub", "sub: ahí hay un fichero con ese nombre", |d| {
            std::fs::write(d.join("sub"), "de alguien").unwrap();
        }),
        ("un fichero en vez de la carpeta", "", "destino: ahí hay un fichero con ese nombre", |d| {
            std::fs::remove_dir(d).unwrap();
            std::fs::write(d, "de alguien").unwrap();
        }),
    ];
    for (que, sub, quiere, prepara) in casos {
        let d = dir();
        let (o, destino) = (d.join("a.tif"), d.join("destino"));
        foto(&o, 1);
        std::fs::create_dir(&destino).unwrap();
        prepara(&destino);
        let antes = ficheros(&d);
        let dice = match exportar(&[o], &destino, &ajustes("", sub), &[], &mut |_| {}) {
            Err(e) => e.to_string(),
            Ok(v) => match &v[0] {
                Outcome::Failed { error, .. } => error.clone(),
                o => panic!("{que}: {o:?}"),
            },
        };
        let _ = std::fs::set_permissions(&destino, std::fs::Permissions::from_mode(0o755));
        assert!(dice.contains(quiere) && !dice.contains("os error"), "{que}: «{dice}»");
        assert_eq!(ficheros(&d), antes, "{que}: deja algo");
    }
}

/// E5: la carpeta del lote desaparece a mitad (un disco que se quita). No se hace otra en su sitio, y se dice en cada foto.
#[test]
fn si_la_carpeta_desaparece_no_se_hace_otra() {
    let d = dir();
    let v: Vec<PathBuf> = (0..6u8).map(|k| d.join(format!("foto_{k}.tif"))).collect();
    v.iter().enumerate().for_each(|(k, p)| foto(p, k as u8));
    let destino = d.join("destino");
    let r = exportar(&v, &destino, &ajustes("", "sub"), &[], &mut |k| {
        if k == 2 {
            std::fs::remove_dir_all(&destino).unwrap();
        }
        // Dicho en la primera, las que quedan ni se abren: aunque su original tampoco esté, el motivo es la carpeta.
        if k == 3 {
            v[4..].iter().for_each(|p| std::fs::remove_file(p).unwrap());
        }
    })
    .unwrap();
    for (k, o) in r.iter().enumerate() {
        match o {
            Outcome::Exported(_) if k < 2 => {}
            Outcome::Failed { error, code: 1 } if k >= 2 => {
                assert!(error.contains(&format!("foto_{k}.tif")) && error.contains("ya no está"), "{k}: {error}");
            }
            o => panic!("{k}: {o:?}"),
        }
    }
    assert!(!destino.exists(), "se ha hecho otra carpeta");
}

/// Un nombre que mide lo máximo que admite el disco se puede escribir: el temporal no puede medir más que él.
#[test]
fn un_nombre_del_largo_maximo_se_escribe() {
    let d = dir();
    let o = d.join("a.tif");
    foto(&o, 1);
    let s = Session::open(&o).unwrap();
    for n in [240, 250, 255] {
        let a = d.join(format!("{}.jpg", "a".repeat(n - 4)));
        let r = s.export(
            &Document::from(Develop::neutral()),
            &a,
            ExportFormat::Jpeg { quality: 80 },
            &AtomicBool::new(false),
        );
        assert!(r.is_ok() && a.is_file(), "{n}: {r:?}");
    }
    assert_eq!(ficheros(&d).len(), 4, "sobra algo");
}

/// Un nombre largo se recorta sin tocar los demás, y deja sitio para el número del lote.
#[test]
fn los_nombres_se_recortan_solo_si_hace_falta() {
    let nombre = |n: &str, f: ExportFormat| {
        let f2 = Facts { file_name: "x.tif".into(), ..Facts::default() };
        file_name_for(&Naming { naming: n.into(), ..Naming::default() }, None, &f2, 1, f)
    };
    let jpg = ExportFormat::Jpeg { quality: 80 };
    assert_eq!(nombre(&"a".repeat(244), jpg), format!("{}.jpg", "a".repeat(244)));
    assert_eq!(nombre(&"a".repeat(245), jpg), format!("{}.jpg", "a".repeat(244)));
    assert_eq!(nombre(&"ñ".repeat(200), jpg), format!("{}.jpg", "ñ".repeat(122)));
    // 243 letras, un espacio y más: no acaba en espacio.
    assert_eq!(nombre(&format!("{} bcd", "a".repeat(243)), jpg), format!("{}.jpg", "a".repeat(243)));
    let sub = |s: &str| {
        let f2 = Facts { file_name: "x.tif".into(), roll: "r".repeat(300), ..Facts::default() };
        subfolder_for(&Naming { subfolder: s.into(), ..Naming::default() }, None, &f2, 1, "2026-12-24T18:00")
    };
    assert_eq!(sub("uno/dos"), "uno/dos");
    assert_eq!(sub(&"a".repeat(300)), "a".repeat(255));
    assert_eq!(sub("{carrete}/b"), format!("{}/b", "r".repeat(255)));
    let larga = sub(&[&"a".repeat(200)[..]; 9].join("/"));
    assert_eq!(larga, [&"a".repeat(200)[..]; 2].join("/"));
}

/// Un carácter que el disco no conoce (Unicode no lo tiene asignado) sale como `_`; los raros que sí conoce, tal cual.
#[test]
#[cfg(target_os = "macos")]
fn un_caracter_que_el_disco_no_admite_se_cambia() {
    let d = dir();
    let v = [d.join("a.tif"), d.join("b.tif")];
    v.iter().enumerate().for_each(|(k, p)| foto(p, k as u8));
    let salen = |nombre: &str, sub: &str| -> Vec<String> {
        let destino = d.join("destino");
        let r = exportar(&v, &destino, &ajustes(nombre, sub), &[], &mut |_| {}).unwrap();
        assert!(r.iter().all(|o| matches!(o, Outcome::Exported(_))), "{r:?}");
        let mut s: Vec<String> = ficheros(&destino)
            .iter()
            .map(|p| p.strip_prefix(&destino).unwrap().to_string_lossy().into_owned())
            .collect();
        s.sort();
        std::fs::remove_dir_all(&destino).unwrap();
        s
    };
    assert_eq!(salen("ñ\u{3d000}😀", "x/é\u{14647}"), ["x/é_/ñ_😀-2.jpg", "x/é_/ñ_😀.jpg"]);
    let raro = "e\u{301}ẞ 👨\u{200d}👩 ❤\u{fe0f} \u{202e}a\u{f8ff} क्षि";
    assert_eq!(salen(raro, ""), [format!("{raro}-2.jpg"), format!("{raro}.jpg")]);
}

/// Un texto con lo que más daño puede hacer en un nombre.
fn raro() -> impl Strategy<Value = String> {
    let trozo = prop_oneof![
        prop::sample::select(vec![
            "{name}",
            "{seq}",
            "{carrete}",
            "{fotograma}",
            "{emulsion}",
            "{folder}",
            "{date:%Y/%m}",
            "{",
            "}",
            "/",
            "..",
            "../..",
            ".",
            "\\",
            ":",
            "\0",
            "\n",
            " ",
            "~",
            "*",
            "\"",
            "😀",
            "👨‍👩‍👧",
            "é",
            "e\u{301}",
            "ẞ",
            "\u{202e}",
            "\u{feff}",
            "a",
        ])
        .prop_map(str::to_string),
        any::<char>().prop_map(String::from),
    ];
    let veces = prop_oneof![4 => Just(1usize), 1 => 1usize..400];
    prop::collection::vec((trozo, veces).prop_map(|(t, n)| t.repeat(n)), 0..6).prop_map(|v| v.concat())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, failure_persistence: None, ..ProptestConfig::default() })]

    /// E4: con cualquier plantilla y cualquier carrete, cada foto acaba dentro de la carpeta, entera y sin pisar a otra.
    #[test]
    fn cualquier_nombre_acaba_en_su_carpeta(nombre in raro(), sub in raro(), roll in raro(), emulsion in raro()) {
        let d = dir();
        let v: Vec<PathBuf> = (0..2u8).map(|k| d.join(format!("foto_{k}.tif"))).collect();
        v.iter().enumerate().for_each(|(k, p)| foto(p, k as u8));
        let films = vec![Film { roll, frame: Some(7), emulsion }; 2];
        let destino = d.join("destino");
        let r = exportar(&v, &destino, &ajustes(&nombre, &sub), &films, &mut |_| {}).unwrap();
        let raiz = std::fs::canonicalize(&destino).unwrap();
        for o in &r {
            let Outcome::Exported(x) = o else { return Err(TestCaseError::fail(format!("{o:?}"))) };
            prop_assert!(std::fs::canonicalize(&x.path).unwrap().starts_with(&raiz), "fuera: {}", x.path);
            prop_assert_eq!(Session::open(Path::new(&x.path)).unwrap().info().width, 4);
        }
        prop_assert_eq!(ficheros(&destino).len(), 2);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
