//! Ficheros escritos por ImageIO (`scripts/generar_fixtures.swift`), no por el motor: los valores que tienen que salir
//! se conocen exactos, así que leerlos es una prueba diferencial contra un codificador ajeno.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cedar_engine::codec::ExportFormat;
use cedar_engine::edit::EditDocument;
use cedar_engine::image::Pixels;
use cedar_engine::pipeline::Session;

const W: usize = 240;
const H: usize = 160;

/// La misma fórmula que el generador.
fn valor(x: usize, y: usize, c: usize, max: u32) -> u32 {
    if x < 16 && y < 16 {
        return max;
    }
    if x < 16 && y >= H - 16 {
        return 0;
    }
    let fx = x as f64 / (W - 1) as f64;
    let fy = y as f64 / (H - 1) as f64;
    let v = [fx, fy, 0.5 * (fx + (1.0 - fy))][c % 3];
    (v * max as f64).round() as u32
}

fn ruta(n: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(n)
}

fn muestras(p: &Pixels) -> Vec<u32> {
    match p {
        Pixels::U8(v) => v.iter().map(|&x| x as u32).collect(),
        Pixels::U16(v) => v.iter().map(|&x| x as u32).collect(),
    }
}

fn esperado(canales: usize, max: u32) -> Vec<u32> {
    (0..H).flat_map(|y| (0..W).flat_map(move |x| (0..canales).map(move |c| valor(x, y, c, max)))).collect()
}

#[test]
fn sin_perdida_se_leen_exactos_con_su_perfil() {
    for (f, canales, bits, perfil) in [
        ("p3_16.tif", 3usize, 16u8, "Display P3"),
        ("adobe_8.tif", 3, 8, "Adobe RGB"),
        ("srgb_8.png", 3, 8, "sRGB"), // ImageIO escribe el trozo `sRGB`, sin perfil: sRGB declarado
        ("gris_16.png", 1, 16, "Gray"),
    ] {
        let s = Session::open(&ruta(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
        let info = s.info();
        assert_eq!(
            (info.width, info.height, info.channels, info.bits),
            (W as u32, H as u32, canales as u8, bits),
            "{f}"
        );
        let fuente = if f == "srgb_8.png" { "declared-srgb" } else { "embedded" };
        assert_eq!(info.color_source, fuente, "{f}: {info:?}");
        assert!(info.profile.contains(perfil), "{f}: perfil «{}»", info.profile);
        let max = if bits == 16 { 65_535 } else { 255 };
        let got = muestras(&s.image().pixels);
        let exp = esperado(canales, max);
        let malas = got.iter().zip(&exp).filter(|(a, b)| a != b).count();
        assert_eq!(malas, 0, "{f}: {malas} muestras distintas de lo que escribió ImageIO");
    }
}

#[test]
fn jpeg_de_imageio_dentro_de_la_tolerancia_de_la_compresion() {
    let s = Session::open(&ruta("srgb_q90.jpg")).unwrap();
    // ImageIO no incrusta perfil en un JPEG sRGB: lo declara con ColorSpace = 1 en el EXIF.
    assert_eq!(s.info().color_source, "declared-srgb");
    let got = muestras(&s.image().pixels);
    let exp = esperado(3, 255);
    let difs: Vec<u32> = got.iter().zip(&exp).map(|(a, b)| a.abs_diff(*b)).collect();
    let media = difs.iter().sum::<u32>() as f64 / difs.len() as f64;
    let max = *difs.iter().max().unwrap();
    // Calidad 0,9 con submuestreo de croma: los bordes duros del parche son lo peor.
    assert!(media < 1.5 && max <= 40, "media {media:.2}, máximo {max}");
}

#[test]
fn la_exportacion_neutra_reproduce_cada_fichero() {
    let d = std::env::temp_dir().join(format!("cedar-fixtures-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let no = AtomicBool::new(false);
    for (f, fmt) in [
        ("p3_16.tif", ExportFormat::Tiff16),
        ("adobe_8.tif", ExportFormat::Tiff8),
        ("gris_16.png", ExportFormat::Tiff16),
    ] {
        let s = Session::open(&ruta(f)).unwrap();
        let dest = d.join(format!("{f}.tif"));
        s.export(&EditDocument::default(), &dest, fmt, &no).unwrap();
        let r = Session::open(&dest).unwrap();
        assert_eq!(r.image().pixels, s.image().pixels, "{f}");
        assert_eq!(r.icc(), s.icc(), "{f}: el perfil viaja intacto");
    }
}
