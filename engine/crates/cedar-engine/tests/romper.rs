//! Ficheros que mienten y ficheros enormes (T090). Los que encontró `examples/romper.rs` de `cedar-develop`, y su contrario: lo que
//! se rechaza por el tamaño no puede llevarse por delante una foto grande de verdad.

use std::io::Cursor;

use cedar_engine::codec::decode;
use cedar_engine::image::Pixels;

/// Un PNG correcto de 1 × 1 al que se le cambia el tamaño de la cabecera, con su suma de control rehecha.
fn png_que_dice(w: u32, h: u32, color: png::ColorType) -> Vec<u8> {
    let mut v = Vec::new();
    let mut e = png::Encoder::new(&mut v, 1, 1);
    e.set_color(color);
    e.set_depth(png::BitDepth::Sixteen);
    e.write_header().unwrap().write_image_data(&vec![7; 2 * color.samples()]).unwrap();
    v[16..20].copy_from_slice(&w.to_be_bytes());
    v[20..24].copy_from_slice(&h.to_be_bytes());
    let mut c = u32::MAX;
    for &b in &v[12..29] {
        c ^= b as u32;
        (0..8).for_each(|_| c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 });
    }
    v[29..33].copy_from_slice(&(!c).to_be_bytes());
    v
}

/// Un TIFF de RGB de 16 bits, liso y con Deflate: ocupa unos KB aunque mida como un escaneo entero.
fn tiff_liso(w: u32, h: u32, valor: u16) -> Vec<u8> {
    use tiff::encoder::{Compression, DeflateLevel, TiffEncoder, colortype::RGB16};
    let mut v = Cursor::new(Vec::new());
    let mut e = TiffEncoder::new(&mut v).unwrap().with_compression(Compression::Deflate(DeflateLevel::Fast));
    e.write_image::<RGB16>(w, h, &vec![valor; w as usize * h as usize * 3]).unwrap();
    v.into_inner()
}

fn jpeg_liso(w: u16, h: u16) -> Vec<u8> {
    let mut v = Vec::new();
    jpeg_encoder::Encoder::new(&mut v, 80)
        .encode(&vec![90; w as usize * h as usize], w, h, jpeg_encoder::ColorType::Luma)
        .unwrap();
    v
}

/// De unos bytes que decían medir 2.147 millones por lado, el motor pedía la memoria antes de mirar si cabían en el fichero, y
/// la app se cerraba de golpe: quedarse sin memoria no es un pánico que se pueda atrapar.
#[test]
fn un_png_que_miente_sobre_su_tamano_se_rechaza_sin_pedir_la_memoria() {
    for (w, h) in [
        (5_000_000, 0x7FFF_FFFF),
        (0x7FFF_FFFF, 0x7FFF_FFFF),
        (0x7FFF_FFFF, 1),
        (1, 0x7FFF_FFFF),
        (200_000, 200_000),
        (20_000, 20_000),
    ] {
        for color in [png::ColorType::Rgba, png::ColorType::Grayscale] {
            let e = decode(&png_que_dice(w, h, color)).expect_err(&format!("{w} × {h}")).to_string();
            assert!(e.contains(&w.to_string()) && e.contains(&h.to_string()), "no dice qué mide: {e}");
        }
    }
    assert!(decode(&png_que_dice(1, 1, png::ColorType::Rgb)).is_ok());
}

/// Lo mismo, con un TIFF y un JPEG a los que se les cambia el alto.
#[test]
fn un_tiff_y_un_jpeg_que_mienten_se_rechazan() {
    let t = tiff_liso(64, 64, 9);
    let ifd = u32::from_le_bytes(t[4..8].try_into().unwrap()) as usize;
    let n = u16::from_le_bytes(t[ifd..ifd + 2].try_into().unwrap()) as usize;
    let mut cambiados = 0;
    for tag in [256u16, 257] {
        let mut v = t.clone();
        let o = (0..n).map(|i| ifd + 2 + 12 * i).find(|&o| u16::from_le_bytes([t[o], t[o + 1]]) == tag).unwrap();
        v[o + 2..o + 12].copy_from_slice(&[4, 0, 1, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0x7F]);
        assert!(decode(&v).is_err(), "etiqueta {tag}");
        cambiados += 1;
    }
    assert_eq!(cambiados, 2);
    let mut j = jpeg_liso(16, 16);
    let sof = j.windows(2).position(|b| b == [0xFF, 0xC0]).unwrap();
    j[sof + 5..sof + 9].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
    let e = decode(&j).unwrap_err().to_string();
    assert!(e.contains("65535"), "{e}");
}

/// Un fotograma de 35 mm a 6400 ppp en 48 bits son 329 MB: la librería de TIFF se planta en 256 si no se le dice nada.
#[test]
fn un_fotograma_a_6400_ppp_en_48_bits_se_abre() {
    let v = tiff_liso(9071, 6047, 513);
    assert!(v.len() < 4 << 20, "{} bytes", v.len());
    let (img, _) = decode(&v).unwrap();
    assert_eq!((img.width, img.height, img.channels), (9071, 6047, 3));
    let Pixels::U16(p) = &img.pixels else { panic!("no es de 16 bits") };
    assert_eq!(p.len(), 9071 * 6047 * 3);
    assert!(p.iter().step_by(997).all(|&x| x == 513) && *p.last().unwrap() == 513);
}

/// Una panorámica de más de 16.384 píxeles, y lo más que admite un JPEG.
#[test]
fn un_jpeg_larguisimo_se_abre() {
    for (w, h) in [(20_000, 16), (16, 20_000), (65_535, 8)] {
        let (img, _) = decode(&jpeg_liso(w, h)).unwrap_or_else(|e| panic!("{w} × {h}: {e}"));
        assert_eq!((img.width, img.height), (w as u32, h as u32));
    }
}

/// Un fichero cortado lo dice con esas palabras, y no con las de la librería. De un JPEG se enseña lo que hay, que puede ser casi toda
/// la foto, pero avisando: salía con el final liso, y nadie decía nada.
#[test]
fn un_fichero_cortado_dice_que_esta_cortado() {
    let t = tiff_liso(300, 200, 40_000);
    let j = jpeg_liso(300, 200);
    let mut p = Vec::new();
    let mut e = png::Encoder::new(&mut p, 300, 200);
    e.set_color(png::ColorType::Grayscale);
    let azar: Vec<u8> = (0..60_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    e.write_header().unwrap().write_image_data(&azar).unwrap();
    for (que, v) in [("TIFF", t), ("JPEG", j), ("PNG", p)] {
        let avisos = |v: &[u8]| decode(v).map(|(i, _)| i.notes.join(" "));
        assert!(!avisos(&v).unwrap().contains("cortado"), "{que} entero");
        // A un PNG sin sus últimos bytes no le falta nada de la foto.
        let casi = if que == "PNG" { v.len() / 4 } else { v.len() - 3 };
        for parte in [20, v.len() / 3, v.len() / 2, casi] {
            let dice = avisos(&v[..parte]).unwrap_or_else(|e| e.to_string());
            assert!(dice.contains("cortado"), "{que}, {parte} de {} bytes: {dice}", v.len());
        }
        // Algunas cámaras y móviles ponen cosas detrás de la foto.
        let detras = [v.as_slice(), &[0; 700], b"SEFT"].concat();
        assert!(!avisos(&detras).unwrap().contains("cortado"), "{que} con algo detrás");
    }
}

/// Un TIFF con perfil que no se puede leer se abre, pero lo dice: se abría como si no llevara ninguno, con otros colores y sin avisar.
#[test]
fn un_perfil_ilegible_se_dice() {
    let bien = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/p3_16.tif")).unwrap();
    assert!(!decode(&bien).unwrap().0.notes.join(" ").contains("no se puede leer"));
    assert_eq!(&bien[..2], b"MM", "este test lee y escribe con el byte alto delante");
    let ifd = u32::from_be_bytes(bien[4..8].try_into().unwrap()) as usize;
    let n = u16::from_be_bytes(bien[ifd..ifd + 2].try_into().unwrap()) as usize;
    let o = (0..n)
        .map(|i| ifd + 2 + 12 * i)
        .find(|&o| u16::from_be_bytes([bien[o], bien[o + 1]]) == 34675)
        .expect("lleva perfil");
    // Que empieza fuera del fichero, y que mide más que él.
    for (donde, x) in [(o + 8, 0x7FFF_FFF0u32), (o + 4, 0x7FFF_FFF0)] {
        let mut v = bien.clone();
        v[donde..donde + 4].copy_from_slice(&x.to_be_bytes());
        let (img, _) = decode(&v).unwrap();
        assert!(img.notes.join(" ").contains("perfil de color que no se puede leer"), "{:?}", img.notes);
    }
}

/// Los tamaños de dentro de un perfil también mienten: una curva de 2.000 millones de puntos pedía 16 GB y cerraba la app, y un nombre
/// o un color más cortos que su propia cabecera eran un error interno. Con cada longitud y cada tamaño que caben en el perfil.
#[test]
fn un_perfil_que_miente_por_dentro_da_un_error_y_no_una_caida() {
    use cedar_engine::icc::{parse, srgb_profile};
    let bien = srgb_profile();
    assert!(parse(&bien).is_ok());
    let n = u32::from_be_bytes(bien[128..132].try_into().unwrap()) as usize;
    let raros = [0, 1, 2, 3, 4, 7, 8, 11, 12, 19, 0x7FFF, 0xFFFF_FFFF, 0x7FFF_FFFF, 0x8000_0000];
    let (mut errores, mut casos) = (0, 0);
    for etiqueta in 0..n {
        let o = 132 + 12 * etiqueta;
        let donde = u32::from_be_bytes(bien[o + 4..o + 8].try_into().unwrap()) as usize;
        for tipo in [b"curv", b"para", b"desc", b"mluc", b"text", b"XYZ "] {
            // El tamaño que dice la tabla, y cada palabra de la etiqueta.
            for sitio in [o + 8, donde + 8, donde + 12, donde + 16, donde + 20, donde + 24] {
                for x in raros {
                    let mut v = bien.clone();
                    v[donde..donde + 4].copy_from_slice(tipo);
                    v[sitio..sitio + 4].copy_from_slice(&u32::to_be_bytes(x));
                    errores += usize::from(parse(&v).is_err());
                    casos += 1;
                }
            }
        }
    }
    assert!(errores > casos / 2 && errores < casos, "{errores} de {casos}: no se está probando lo que se quería");
}

/// Con nombre de foto puede haber una carpeta, una tubería (de la que se espera para siempre), un fichero vacío o uno sin permiso.
/// Cada uno dice lo que le pasa, con su nombre, y ninguno se queda esperando.
#[test]
fn lo_que_no_es_una_foto_se_dice_y_no_se_espera() {
    use std::os::unix::fs::PermissionsExt;
    let d = std::env::temp_dir().join(format!("cedar_romper_rutas_{}", std::process::id()));
    std::fs::create_dir_all(d.join("carpeta.jpg")).unwrap();
    std::fs::write(d.join("vacia.jpg"), b"").unwrap();
    std::fs::write(d.join("cerrada.jpg"), jpeg_liso(16, 16)).unwrap();
    std::fs::set_permissions(d.join("cerrada.jpg"), std::fs::Permissions::from_mode(0o000)).unwrap();
    assert!(std::process::Command::new("mkfifo").arg(d.join("tuberia.jpg")).status().unwrap().success());
    // De un tamaño que no puede tener una foto, sin ocupar disco.
    std::fs::File::create(d.join("enorme.tif")).unwrap().set_len(40 << 30).unwrap();
    std::os::unix::fs::symlink(d.join("no_esta.jpg"), d.join("enlace_roto.jpg")).unwrap();
    for (nombre, dice) in [
        ("carpeta.jpg", "carpeta"),
        ("vacia.jpg", "vacío"),
        ("cerrada.jpg", "permiso"),
        ("tuberia.jpg", "no es un fichero"),
        ("enorme.tif", "40 GB"),
        ("enlace_roto.jpg", "no está"),
        ("no_esta.jpg", "no está"),
    ] {
        let (tx, rx) = std::sync::mpsc::channel();
        let ruta = d.join(nombre);
        std::thread::spawn(move || {
            tx.send(cedar_engine::pipeline::Session::open(&ruta).map(|_| ()).map_err(|e| e.to_string()))
        });
        let r = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap_or_else(|_| panic!("{nombre}: se queda esperando"));
        let e = r.expect_err(nombre);
        assert!(e.contains(nombre) && e.contains(dice), "{nombre}: {e}");
    }
    std::fs::set_permissions(d.join("cerrada.jpg"), std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::remove_dir_all(&d).unwrap();
}
