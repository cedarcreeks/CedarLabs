//! Lo que se escribe a mano de una foto (T018, DT145), en lo que se exporta, en su nombre y en lo que se enseña de ella.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use cedar_develop::datos::Datos;
use cedar_develop::lote::{Batch, BatchExtras, BatchItem, Conflict, Outcome, export_batch_with};
use cedar_develop::metadatos::Metadatos;
use cedar_develop::receta::ExportSettings;
use cedar_develop::{Develop, Document, Session};
use cedar_engine::pipeline::sha256_hex;
use lightcraft_meta::Metadata;
use serde_json::{Value, json};

fn ruta(f: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(f)
}

fn datos(j: Value) -> Datos {
    serde_json::from_value::<Datos>(j).unwrap().limpios().unwrap()
}

fn todos() -> Datos {
    datos(json!({
        "title": "Playa al alba", "caption": "Con marea baja.\nCádiz", "artist": "Ana Ñíguez", "copyright": "© Ana",
        "captured": "1987-06-21T19:05", "camera": "Olympus OM-1", "lens": "Zuiko 50 mm f/1,8",
    }))
}

/// Exporta `f` con `receta` y `d`, y devuelve el fichero escrito.
fn exportada(dir: &Path, f: &str, receta: Value, d: &[Datos]) -> PathBuf {
    let settings = ExportSettings::from_params(&receta).unwrap();
    let items = [BatchItem { source: ruta(f), document: Document::from(Develop::neutral()) }];
    let b = Batch { items: &items, dir, settings: &settings, conflict: Conflict::Unique, protect: &[], lanes: None };
    let x = BatchExtras { datos: d, now: Some("2026-12-25T20:00:00"), ..BatchExtras::default() };
    let r = export_batch_with(&b, &x, &AtomicBool::new(false), &mut |_, _| {}).unwrap();
    match &r.entries[0].outcome {
        Outcome::Exported(r) => PathBuf::from(&r.path),
        o => panic!("{f}: {o:?}"),
    }
}

fn leida(p: &Path) -> Metadata {
    lightcraft_meta::extract(&std::fs::read(p).unwrap())
}

fn carpeta(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cedar-datos-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn sin_nada_escrito_la_exportacion_es_la_misma() {
    let d = carpeta("nada");
    for f in ["meta_camara.jpg", "p3_16.tif", "fuji_eggers.jpg"] {
        for receta in [json!({"format": "jpeg"}), json!({"format": "tiff", "metadata": "allExceptCamera"})] {
            let bytes = |d: PathBuf| sha256_hex(&std::fs::read(d).unwrap());
            let sin = bytes(exportada(&d, f, receta.clone(), &[]));
            assert_eq!(bytes(exportada(&d, f, receta.clone(), &[Datos::default()])), sin, "{f} {receta}");
            assert_ne!(
                bytes(exportada(&d, f, receta.clone(), &[todos()])),
                sin,
                "{f} {receta}: no sale nada de lo escrito"
            );
        }
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// Un escaneo no dice nada de la foto: lo escrito sale entero, en el fichero y en su nombre, y el original no cambia.
#[test]
fn un_escaneo_sale_con_lo_que_se_ha_escrito() {
    let d = carpeta("escaneo");
    let antes = sha256_hex(&std::fs::read(ruta("p3_16.tif")).unwrap());
    for formato in ["jpeg", "tiff"] {
        let receta = json!({"format": formato, "naming": "{title}_{creator}_{date}_{camera}"});
        let p = exportada(&d, "p3_16.tif", receta, &[todos()]);
        let nombre = p.file_stem().unwrap().to_str().unwrap();
        assert_eq!(nombre, "Playa al alba_Ana Ñíguez_19870621_Olympus OM-1");
        let m = leida(&p);
        assert_eq!(
            [&m.title, &m.caption, &m.artist, &m.copyright, &m.model, &m.lens_model]
                .map(|t| t.as_deref().unwrap_or("-")),
            ["Playa al alba", "Con marea baja.\nCádiz", "Ana Ñíguez", "© Ana", "Olympus OM-1", "Zuiko 50 mm f/1,8"],
            "{formato}"
        );
        assert_eq!(m.capture_time.unwrap().to_iso(), "1987-06-21T19:05:00");
        assert_eq!(m.make, None, "{formato}: la cámara va entera en el modelo");
        assert!(m.film.is_empty(), "{formato}: no había otra cámara que apuntar: {:?}", m.film);
    }
    assert_eq!(sha256_hex(&std::fs::read(ruta("p3_16.tif")).unwrap()), antes);
    std::fs::remove_dir_all(&d).unwrap();
}

/// La fecha de un carrete viejo puede ser un año o un mes: sale así, y no con un día inventado.
#[test]
fn de_una_fecha_sale_lo_que_se_sabe() {
    let d = carpeta("fecha");
    for (escrita, iso, nombre) in [("1987", "1987", "19870000"), ("1987-06", "1987-06", "19870600")] {
        let p = exportada(
            &d,
            "meta_camara.jpg",
            json!({"format": "jpeg", "naming": "{date}"}),
            &[datos(json!({"captured": escrita}))],
        );
        assert_eq!(p.file_stem().unwrap(), nombre);
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(lightcraft_meta::extract(&bytes).capture_time.unwrap().to_iso(), iso);
        let e = lightcraft_meta::embedded(&bytes);
        let exif = lightcraft_meta::try_read_exif(lightcraft_meta::strip_exif_header(&e.exif.unwrap())).unwrap();
        assert_eq!(exif.capture_time, None, "el EXIF no sabe decir «{escrita}»: se inventaría el día");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// Con otra cámara que la del fichero, los datos de la toma son los de copiar el negativo: ni se exportan ni se enseñan. La misma
/// cámara, escrita de otra forma, no quita nada.
#[test]
fn con_otra_camara_no_salen_los_datos_de_la_copia() {
    let d = carpeta("camara");
    let original = leida(&ruta("meta_camara.jpg"));
    assert!(
        original.exposure_time.is_some()
            && original.iso.is_some()
            && original.f_number.is_some()
            && original.gps.is_some()
    );
    let toma = |m: &Metadata| (m.exposure_time, m.f_number, m.iso, m.focal_length, m.gps.is_some());

    let p = exportada(&d, "meta_camara.jpg", json!({"format": "jpeg"}), &[datos(json!({"camera": "Olympus OM-1"}))]);
    let m = leida(&p);
    assert_eq!((m.model.as_deref(), m.make.as_deref(), m.lens_model.as_deref()), (Some("Olympus OM-1"), None, None));
    assert_eq!(toma(&m), (None, None, None, None, false));
    assert_eq!(m.film.camera.as_deref(), Some("Olympus OM-1"));
    assert_eq!((&m.film.scan_camera, &m.film.scan_make), (&original.model, &original.make));
    assert_eq!(m.capture_time, original.capture_time, "la fecha no se quita: se ve en la hoja, y se cambia allí");

    let misma = original.model.clone().unwrap().to_lowercase();
    let p =
        exportada(&d, "meta_camara.jpg", json!({"format": "jpeg"}), &[datos(json!({"camera": misma, "lens": "Otro"}))]);
    let n = leida(&p);
    assert_eq!((n.model.as_deref(), n.lens_model.as_deref()), (Some(misma.as_str()), Some("Otro")));
    let de_antes = leida(&exportada(&d, "meta_camara.jpg", json!({"format": "jpeg"}), &[]));
    assert_eq!(toma(&n), toma(&de_antes));
    assert!(n.film.is_empty());

    let s = Session::open(&ruta("meta_camara.jpg")).unwrap();
    let f = s.metadatos().con(&datos(json!({"camera": "Olympus OM-1"}))).ficha();
    assert_eq!((f.camara.as_deref(), f.objetivo.as_deref()), (Some("Olympus OM-1"), None));
    assert_eq!(
        (f.exposicion, f.f, f.iso, f.focal, f.focal_35, f.compensacion, f.programa, f.flash),
        (None, None, None, None, None, None, None, None)
    );
    let fuji = Session::open(&ruta("fuji_eggers.jpg")).unwrap();
    assert!(!fuji.metadatos().ficha().ajustes_camara.is_empty());
    let f = fuji.metadatos().con(&datos(json!({"camera": "Olympus OM-1"}))).ficha();
    assert!(f.ajustes_camara.is_empty() && f.receta.is_none(), "enseña los ajustes de la Fuji en una Olympus");
    std::fs::remove_dir_all(&d).unwrap();
}

/// La receta manda igual que con lo del fichero: sus derechos, sobre los de la foto, y su política, sobre todo.
#[test]
fn la_receta_manda_sobre_lo_escrito() {
    let d = carpeta("receta");
    let sale = |r: Value| leida(&exportada(&d, "meta_camara.jpg", r, &[todos()]));
    let m = sale(json!({"format": "jpeg", "metadata": "allExceptCamera"}));
    assert_eq!((m.title.as_deref(), m.model.as_deref(), m.lens_model.as_deref()), (Some("Playa al alba"), None, None));
    assert!(m.film.is_empty(), "{:?}: la cámara sale por otro sitio", m.film);
    let m = sale(json!({"format": "jpeg", "metadata": "copyright"}));
    assert_eq!(
        (m.title, m.capture_time, m.artist.as_deref(), m.copyright.as_deref()),
        (None, None, Some("Ana Ñíguez"), Some("© Ana"))
    );
    let p = exportada(&d, "meta_camara.jpg", json!({"format": "jpeg", "metadata": "none"}), &[todos()]);
    let e = lightcraft_meta::embedded(&std::fs::read(&p).unwrap());
    assert!(e.exif.is_none() && e.xmp.is_none());
    let m = sale(json!({"format": "jpeg", "rights": {"creator": "Estudio", "copyright": ""}}));
    assert_eq!((m.artist.as_deref(), m.copyright), (Some("Estudio"), None));
    std::fs::remove_dir_all(&d).unwrap();
}

/// Por muchos datos que traiga el original, ponerlos es una cuenta y no una lectura: hacerlo dos veces es lo mismo.
#[test]
fn ponerlos_dos_veces_es_lo_mismo() {
    for f in ["meta_camara.jpg", "fuji_eggers.jpg", "p3_16.tif"] {
        let m = Metadatos::leer(&std::fs::read(ruta(f)).unwrap(), None);
        let una = m.con(&todos());
        assert_eq!(una.con(&todos()).ficha(), una.ficha(), "{f}");
        assert_eq!(m.con(&Datos::default()).para_exportar(), m.para_exportar(), "{f}");
    }
}
