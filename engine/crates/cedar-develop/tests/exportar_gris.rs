//! Un blanco y negro se exporta en un canal si la receta lo pide (T012, DT104): de punta a punta, lo escrito se relee.
//! El criterio, en `docs/PENDIENTES.md`, es de antes del código.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use cedar_develop::salida::{ExportOptions, Resize, SharpenFor};
use cedar_develop::{Develop, Document, Material, Session, StandardSpace};
use cedar_engine::codec::ExportFormat;
use cedar_engine::icc::Model;
use cedar_engine::image::Pixels;
use cedar_engine::pipeline;
use serde_json::json;

#[path = "comun/prueba.rs"]
#[allow(dead_code)]
mod prueba;

const FORMATOS: [ExportFormat; 3] = [ExportFormat::Tiff16, ExportFormat::Tiff8, ExportFormat::Jpeg { quality: 95 }];

fn destino(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cedar-exportar-gris-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(n)
}

fn exportar(
    s: &Session,
    d: &Develop,
    f: ExportFormat,
    e: Option<StandardSpace>,
    o: &ExportOptions,
    n: &str,
) -> PathBuf {
    let p = destino(n);
    s.export_with_options(&Document::from(d.clone()), &p, f, e, o, &AtomicBool::new(false)).unwrap();
    p
}

fn gris() -> ExportOptions {
    ExportOptions { gray_if_neutral: true, ..Default::default() }
}

/// Los valores (a 16 bits, sin escalar los de 8) y los canales.
fn valores(p: &Path) -> (Vec<i64>, usize) {
    let s = pipeline::Session::open(p).unwrap();
    let i = s.image();
    let v: Vec<i64> = match &i.pixels {
        Pixels::U8(v) => v.iter().map(|x| *x as i64).collect(),
        Pixels::U16(v) => v.iter().map(|x| *x as i64).collect(),
    };
    let c = v.len() / (i.width * i.height) as usize;
    (v, c)
}

fn bn() -> Develop {
    Develop::neutral().with_material(Material::NegativeBw).unwrap()
}

/// (2) y (3): en cada espacio y formato, un canal, cada valor junto a los tres que sustituye, y pesa menos.
#[test]
fn un_blanco_y_negro_sale_en_un_canal() {
    let color = Develop::neutral();
    let casos = [
        ("negativo gris", prueba::tiff_negativo_bn_gris(), bn()),
        ("negativo en RGB, Tri-X", prueba::tiff_negativo_bn(), bn().with_preset("cl.tri-x", 100.0).unwrap()),
        ("color en B/N", prueba::tiff(), color.with_bw(true).unwrap()),
    ];
    for (n, bytes, d) in casos {
        let s = Session::from_bytes(&bytes).unwrap();
        for e in StandardSpace::ALL {
            for f in FORMATOS {
                let tres = exportar(&s, &d, f, Some(e), &ExportOptions::default(), "tres");
                let uno = exportar(&s, &d, f, Some(e), &gris(), "uno");
                let ((a, ca), (b, cb)) = (valores(&tres), valores(&uno));
                assert_eq!((ca, cb), (3, 1), "{n}, {e:?}, {f:?}");
                // El JPEG de tres canales pasa por YCbCr y submuestreo: ahí, el gris contra la luminancia ya redondeada.
                let tope = match f {
                    ExportFormat::Tiff16 => 64,
                    ExportFormat::Tiff8 => 1,
                    ExportFormat::Jpeg { .. } => 3,
                };
                let peor =
                    a.as_chunks::<3>().0.iter().zip(&b).flat_map(|(q, g)| q.iter().map(move |x| (x - g).abs())).max();
                assert!(peor <= Some(tope), "{n}, {e:?}, {f:?}: a {peor:?} del de tres canales");
                let (pa, pb) = (std::fs::metadata(&tres).unwrap().len(), std::fs::metadata(&uno).unwrap().len());
                assert!(pb < pa, "{n}, {e:?}, {f:?}: {pb} bytes frente a {pa}");
            }
        }
    }
}

/// (2) y (7): el perfil es gris y su curva, la del espacio: reabierto, cada valor es la misma luz.
#[test]
fn el_perfil_gris_lleva_la_curva_del_espacio() {
    let s = Session::from_bytes(&prueba::tiff_negativo_bn_gris()).unwrap();
    for e in StandardSpace::ALL {
        let luz = |o: &ExportOptions, n: &str| {
            let p = exportar(&s, &bn(), ExportFormat::Tiff16, Some(e), o, &format!("{n}_{e:?}.tif"));
            let i = pipeline::Session::open(&p).unwrap();
            let i = i.image();
            assert_eq!(matches!(i.color.model, Model::Gray { .. }), o.gray_if_neutral, "{e:?}: {:?}", i.color.model);
            (0..=64).map(|k| i.color.trc(0).to_linear(k as f64 / 64.0)).collect::<Vec<_>>()
        };
        let (a, b) = (luz(&ExportOptions::default(), "l3"), luz(&gris(), "l1"));
        for (k, (x, y)) in a.iter().zip(&b).enumerate() {
            assert!((x - y).abs() < 1e-9, "{e:?}, {k}/64: {x} en RGB y {y} en gris");
        }
    }
}

/// (1): con la opción, lo que tiene color sale como sin ella, byte a byte: una foto en color y un B/N virado lo mínimo.
#[test]
fn con_color_sale_como_siempre() {
    let virado = |z: &str, hue: f64, sat: f64| {
        let mut g = json!({});
        g[z] = json!({"hue": hue, "sat": sat, "lum": 0.0});
        bn().with_settings(&json!({ "grading": g }), 100.0).unwrap()
    };
    let color = Session::from_bytes(&prueba::tiff()).unwrap();
    let neg = Session::from_bytes(&prueba::tiff_negativo_bn_gris()).unwrap();
    let casos = [
        ("color", &color, Develop::neutral()),
        ("virado global a 40°", &neg, virado("global", 40.0, 1.0)),
        ("virado global a 220°", &neg, virado("global", 220.0, 1.0)),
        ("sombras a 40°", &neg, virado("shadows", 40.0, 1.0)),
        ("en 8 bits, sombras a 40°, 5 %", &neg, virado("shadows", 40.0, 5.0)),
    ];
    for (n, s, d) in casos {
        for f in FORMATOS {
            if (n.starts_with("vir") || n.starts_with("sombras")) && f != ExportFormat::Tiff16 {
                continue; // En 8 bits un virado del 1 % es un nivel, o ninguno: no se distingue del redondeo.
            }
            let a = std::fs::read(exportar(s, &d, f, None, &ExportOptions::default(), "c3")).unwrap();
            let b = std::fs::read(exportar(s, &d, f, None, &gris(), "c1")).unwrap();
            assert!(a == b, "{n}, {f:?}: la opción cambia una foto con color");
        }
    }
}

/// Un solo píxel de color, en una esquina, y la foto ya no es en blanco y negro.
#[test]
fn un_pixel_de_color_basta() {
    let foto = |tinte: f64| {
        prueba::tiff_rgb(|i| if i == 7 { [0.3 + tinte, 0.3, 0.3] } else { [0.1 + (i % 97) as f64 / 200.0; 3] })
    };
    for (tinte, canales) in [(0.0, 1), (0.05, 3)] {
        let s = Session::from_bytes(&foto(tinte)).unwrap();
        let p = exportar(&s, &Develop::neutral(), ExportFormat::Tiff16, None, &gris(), "px");
        assert_eq!(valores(&p).1, canales, "con {tinte} de rojo en un píxel");
    }
}

/// (4): el tamaño, el enfoque, los metadatos y la resolución, los de la exportación de tres canales.
#[test]
fn lo_demas_no_cambia() {
    let s = Session::from_bytes(&prueba::tiff_negativo_bn()).unwrap();
    let doc = Document::from(bn());
    let mut informes = Vec::new();
    for g in [false, true] {
        let o = ExportOptions {
            resize: Some(Resize::long_edge(120)),
            sharpen: SharpenFor::Glossy,
            gray_if_neutral: g,
            ..Default::default()
        };
        let p = destino("resto.tif");
        let r = s.export_with_options(&doc, &p, ExportFormat::Tiff16, None, &o, &AtomicBool::new(false)).unwrap();
        informes.push((r, valores(&p).0));
    }
    let ((a, va), (b, vb)) = (&informes[0], &informes[1]);
    assert_eq!((a.width, a.height, a.bits, &a.metadata), (b.width, b.height, b.bits, &b.metadata));
    assert_eq!(b.profile, format!("Gris ({})", a.profile), "el informe dice con qué salió");
    assert!(va.as_chunks::<3>().0.iter().zip(vb).all(|(q, g)| (q[1] - g).abs() <= 64), "el enfoque no es el mismo");
}

/// (5): negativos B/N de verdad, que no van al repo: los TIFF de la carpeta de `CEDAR_NEGATIVOS_BN`.
#[test]
#[ignore = "necesita CEDAR_NEGATIVOS_BN, una carpeta con escaneos de negativos en blanco y negro"]
fn los_negativos_de_verdad() {
    let carpeta = std::env::var("CEDAR_NEGATIVOS_BN").expect("CEDAR_NEGATIVOS_BN");
    let mut rutas: Vec<PathBuf> = std::fs::read_dir(carpeta).unwrap().map(|e| e.unwrap().path()).collect();
    rutas.retain(|r| r.extension().is_some_and(|x| x == "tif"));
    assert!(!rutas.is_empty(), "la carpeta no tiene TIFF");
    for (k, ruta) in rutas.iter().enumerate() {
        let s = Session::open(ruta).unwrap();
        for preset in [None, Some("cl.tri-x"), Some("cl.double-x"), Some("cl.eggers")] {
            let d = preset.map_or(bn(), |p| bn().with_preset(p, 100.0).unwrap());
            for f in FORMATOS {
                let o = ExportOptions { resize: Some(Resize::long_edge(900)), ..gris() };
                let p = exportar(&s, &d, f, None, &o, &format!("v{k}"));
                assert_eq!(valores(&p).1, 1, "{k}, {preset:?}, {f:?}");
            }
        }
    }
}
