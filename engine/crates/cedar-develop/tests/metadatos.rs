//! Los metadatos al exportar (I12, spec §27): M4 y M5 de `docs/TESTING.md`, escritos antes del código. M1–M2 los juzga
//! ImageIO en CedarChecks; M3 (las exportaciones de antes, idénticas), el diferencial contra 349edb0.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Session};
use cedar_engine::codec::{self, ExportFormat};
use cedar_engine::edit::EditDocument;

fn ruta(n: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(n)
}

fn tmp(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cedar_metadatos_{}_{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

const FORMATOS: [ExportFormat; 2] = [ExportFormat::Tiff16, ExportFormat::Jpeg { quality: 90 }];

fn nombre(f: ExportFormat) -> &'static str {
    match f {
        ExportFormat::Jpeg { .. } => "e.jpg",
        _ => "e.tif",
    }
}

/// `meta_camara.jpg` con su APP1 EXIF cortado a `corte` bytes (el segmento sigue bien formado: sólo el bloque se trunca).
fn camara_truncada(corte: usize) -> Vec<u8> {
    let b = std::fs::read(ruta("meta_camara.jpg")).unwrap();
    let i = b.windows(8).position(|w| w[0] == 0xFF && w[1] == 0xE1 && &w[4..8] == b"Exif").expect("sin APP1 EXIF");
    let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
    assert!(corte < len - 2, "el corte ha de quedar dentro del bloque");
    let mut c = b[..i + 2].to_vec();
    c.extend_from_slice(&((corte + 2) as u16).to_be_bytes());
    c.extend_from_slice(&b[i + 4..i + 4 + corte]);
    c.extend_from_slice(&b[i + 2 + len..]);
    c
}

fn pixeles(p: &Path) -> cedar_engine::image::Pixels {
    codec::decode(&std::fs::read(p).unwrap()).unwrap().0.pixels
}

/// M4: con el EXIF truncado la exportación sale, con los mismos píxeles, y el informe dice que no se pudo leer. Los cortes:
/// 12 bytes rompe la cabecera (Lightcraft da error); 200 y 400 los lee a medias sin decirlo (medido el 16-dic).
#[test]
fn m4_un_exif_truncado_se_exporta_igual_y_se_dice() {
    let dir = tmp("m4");
    let doc = Document::from(Develop::neutral());
    let no = AtomicBool::new(false);
    let sano = Session::open(&ruta("meta_camara.jpg")).unwrap();
    for f in FORMATOS {
        let ref_ = dir.join(format!("sano_{}", nombre(f)));
        let r = sano.export(&doc, &ref_, f, &no).unwrap();
        assert!(r.metadata_notes.is_empty(), "el original sano no lleva notas: {:?}", r.metadata_notes);
        for corte in [12, 200, 400] {
            let s = Session::from_bytes(&camara_truncada(corte)).unwrap();
            let dest = dir.join(format!("corte{corte}_{}", nombre(f)));
            let r = s.export(&doc, &dest, f, &no).unwrap_or_else(|e| panic!("corte {corte}, {f:?}: {e}"));
            assert_eq!(pixeles(&dest), pixeles(&ref_), "corte {corte}, {f:?}: los píxeles cambiaron");
            assert!(
                r.metadata_notes.iter().any(|n| n.starts_with("El EXIF del original no se pudo leer")),
                "corte {corte}, {f:?}: el informe no lo dice: {:?}",
                r.metadata_notes
            );
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// M5: el informe dice qué se conservó, con los nombres de Lightcraft. Lo esperado sale de lo que escribe
/// `scripts/generar_fixtures.swift`, no del código.
#[test]
fn m5_el_informe_dice_que_se_conservo() {
    let dir = tmp("m5");
    let no = AtomicBool::new(false);
    let casos: [(&str, &[&str]); 3] = [
        (
            "meta_camara.jpg",
            &[
                "make",
                "model",
                "lens_model",
                "capture_time",
                "exposure_time",
                "f_number",
                "iso",
                "focal_length",
                "gps",
                "artist",
                "copyright",
                "title",
                "caption",
                "keywords",
                "resolution",
            ],
        ),
        ("meta_escaner.tif", &["make", "model", "capture_time", "artist", "copyright", "caption", "resolution"]),
        ("srgb_q90.jpg", &[]),
    ];
    for (fx, esperado) in casos {
        let s = Session::open(&ruta(fx)).unwrap();
        for doc in [Document::from(Develop::neutral()), Document::V1(EditDocument::default())] {
            for f in FORMATOS {
                let dest = dir.join(format!("{fx}_{}", nombre(f)));
                let _ = std::fs::remove_file(&dest);
                let r = s.export(&doc, &dest, f, &no).unwrap();
                assert_eq!(r.metadata, esperado, "{fx}, {f:?}");
                assert!(r.metadata_notes.is_empty(), "{fx}: {:?}", r.metadata_notes);
            }
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}
