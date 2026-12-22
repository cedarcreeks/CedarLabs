//! I13.5, G2 (DT045): las guías de composición del recorte, contra las de Lightcraft. El juez es su fichero tal cual
//! (`fixtures/lightcraft/crop_overlay.rs`, copia byte a byte de `crates/ui-egui/src/panels/crop_overlay.rs` en la rev
//! fijada, SHA-256 `5db25153…e702`), compilado aquí dentro con sus propios tests: enlazar su `ui-egui` para llamarlo traería
//! 161 crates más (egui, ring, aws-lc-sys, icu…; medido con `cargo tree`). Criterio escrito antes (`docs/ROADMAP.md`): las
//! polilíneas de cada guía, orientación y tamaño, iguales bit a bit; todas dentro del recorte.
//!
//! Diferencias aprobadas antes de comparar: ninguna.

use cedar_develop::guias::{self, GUIAS, Guia};
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};

/// Lo que el fichero de Lightcraft importa de su `crate::state`.
mod state {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum CropOverlay {
        Thirds,
        Grid,
        Golden,
        Diagonal,
        Triangle,
        Spiral,
        None,
    }
}

/// Su código, tal cual (y sus cuatro tests, que corren con éstos). Sin `rustfmt`: lo reformatearía y dejaría de ser el suyo.
#[rustfmt::skip]
#[allow(clippy::all, dead_code)]
#[path = "../../../fixtures/lightcraft/crop_overlay.rs"]
mod lightcraft;

use state::CropOverlay;

fn suya(g: Guia) -> CropOverlay {
    match g {
        Guia::Tercios => CropOverlay::Thirds,
        Guia::Rejilla => CropOverlay::Grid,
        Guia::Aurea => CropOverlay::Golden,
        Guia::Diagonal => CropOverlay::Diagonal,
        Guia::Triangulo => CropOverlay::Triangle,
        Guia::Espiral => CropOverlay::Spiral,
        Guia::Ninguna => CropOverlay::None,
    }
}

fn bits(p: &[Vec<(f32, f32)>]) -> Vec<Vec<(u32, u32)>> {
    p.iter().map(|l| l.iter().map(|(u, v)| (u.to_bits(), v.to_bits())).collect()).collect()
}

fn igual(g: Guia, o: u8, w: f32, h: f32) -> Result<(), String> {
    let (mia, suya) = (guias::trazos(g, o, w, h), lightcraft::paths(suya(g), o, w, h));
    if bits(&mia) == bits(&suya) { Ok(()) } else { Err(format!("{g:?} {o} {w}×{h}:\n  {mia:?}\n  {suya:?}")) }
}

#[test]
fn g2_las_guias_son_las_de_lightcraft_bit_a_bit() {
    let tamaños = [(3.0, 2.0), (2.0, 3.0), (1.0, 1.0), (16.0, 9.0), (6000.0, 4000.0), (37.0, 4000.0), (0.0, 0.0)];
    let mut n = 0;
    for &(g, _, _) in GUIAS {
        for o in 0..4 {
            for (w, h) in tamaños {
                igual(g, o, w, h).unwrap();
                n += 1;
            }
        }
    }
    assert_eq!(n, 7 * 4 * 7);
    // y 2.000 tamaños al azar de una muestra fija, también con orientaciones fuera de 0..4 (sólo cuentan dos bits)
    let config = Config { cases: 2000, failure_persistence: None, ..Config::default() };
    let rng = proptest::test_runner::TestRng::deterministic_rng(proptest::test_runner::RngAlgorithm::ChaCha);
    let mut r = TestRunner::new_with_rng(config, rng);
    r.run(&(0usize..7, any::<u8>(), 0.0f32..10_000.0, 0.0f32..10_000.0), |(i, o, w, h)| {
        igual(GUIAS[i].0, o, w, h).map_err(TestCaseError::fail)
    })
    .unwrap();
}

#[test]
fn g2_todas_dentro_del_recorte_y_los_ids_de_lightcraft() {
    for &(g, id, _) in GUIAS {
        assert_eq!(guias::guia(id), Some(g));
        for o in 0..4 {
            for (w, h) in [(3.0, 2.0), (2.0, 3.0), (1.0, 1.0), (16.0, 9.0)] {
                let p = guias::trazos(g, o, w, h);
                assert_eq!(p.is_empty(), g == Guia::Ninguna, "{g:?}");
                assert!(
                    p.iter().flatten().all(|&(u, v)| (-1e-4..=1.0001).contains(&u) && (-1e-4..=1.0001).contains(&v)),
                    "{g:?} {o} {w}×{h}"
                );
            }
        }
    }
    let ids: Vec<&str> = GUIAS.iter().map(|g| g.1).collect();
    assert_eq!(ids, ["thirds", "grid", "golden", "diagonal", "triangle", "spiral", "none"], "el orden de su menú");
    assert_eq!(guias::guia("otra"), None);
}

/// El juez es el de la rev fijada: la copia de `fixtures/` es, byte a byte, el `crop_overlay.rs` de la copia de Lightcraft
/// que compila cargo (la del commit de `engine/Cargo.lock`). Si la rev cambia y su fichero también, esto falla y hay que
/// volver a copiarlo y comparar (DT045).
#[test]
fn g2_el_juez_es_el_fichero_de_la_rev_fijada() {
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let lock = std::fs::read_to_string(raiz.join("engine/Cargo.lock")).unwrap();
    let sha = lock
        .lines()
        .filter_map(|l| l.strip_prefix("source = \"git+https://github.com/storytold/lightcraft"))
        .filter_map(|l| l.rsplit_once('#').map(|(_, s)| s.trim_end_matches('"').to_string()))
        .next()
        .expect("Cargo.lock fija Lightcraft a un commit");
    assert!(sha.starts_with(&cedar_develop::LIGHTCRAFT_REV[..7]), "{sha} frente a {}", cedar_develop::LIGHTCRAFT_REV);
    let cargo = std::env::var_os("CARGO_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cargo"));
    let suyo = std::fs::read_dir(cargo.join("git/checkouts"))
        .unwrap()
        .flatten()
        .filter(|d| d.file_name().to_string_lossy().starts_with("lightcraft-"))
        .map(|d| d.path().join(&sha[..7]).join("crates/ui-egui/src/panels/crop_overlay.rs"))
        .find(|f| f.is_file())
        .expect("la copia de Lightcraft de la rev fijada (cargo fetch)");
    let copia = raiz.join("engine/fixtures/lightcraft/crop_overlay.rs");
    assert!(
        std::fs::read(&suyo).unwrap() == std::fs::read(&copia).unwrap(),
        "{} ≠ {}",
        copia.display(),
        suyo.display()
    );
}
