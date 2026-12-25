//! Los RAW de una cámara (T067, DT091): respuesta conocida, margen por encima del blanco, y que nada se tome por otra cosa.
//!
//! El mosaico sale de una escena de color conocido: cada parche, en Rec.2020 lineal, pasa a los números de la cámara con la
//! matriz y el balance puestos aquí, se queda con un color por píxel y se escribe como DNG. Lo que devuelve la sesión se
//! compara con la escena.

use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Interpretation, Session, StandardSpace, capture, metadatos, raw};
use cedar_engine::codec::ExportFormat;
use cedar_engine::edit::EditDocument;
use cedar_engine::pipeline::{self, RenderRequest};
use cedar_engine::tone::RenderData;
use lightcraft_color::{D65, Mat3, REC2020, Xy, bradford};
use lightcraft_geom::Orientation;
use lightcraft_raw::{BlackLevel, Cfa, ColorData, Metadata, Opcode, RawData, RawFormat, RawImage, Rect, dngwrite};
use proptest::prelude::*;

/// El lado de un parche, y la rejilla: 6 × 4.
const LADO: usize = 60;
const COLUMNAS: usize = 6;
const FILAS: usize = 4;
const NEGRO: f64 = 512.0;
const BLANCO: f64 = 16_383.0;

/// Una matriz XYZ → cámara de mentira pero creíble: la forma de las de los DNG (la diagonal manda, con cruces).
const CAMARA: Mat3 = Mat3([[0.95, -0.35, -0.08], [-0.42, 1.24, 0.19], [-0.07, 0.17, 0.58]]);

/// La luz de la escena: unos 5000 K, para que el balance y la adaptación cuenten.
fn luz() -> Xy {
    Xy::new(0.3457, 0.3585)
}

/// Lo que da la cámara para un color de la escena (Rec.2020 lineal, ya adaptado a D65), y su neutro, el del balance. La
/// cuenta es la de la especificación del DNG, hecha aquí aparte.
fn a_camara(c: [f64; 3]) -> [f64; 3] {
    let m = CAMARA.mul(&bradford(D65, luz())).mul(&REC2020.to_xyz());
    let mayor = neutro_sin_escala().into_iter().fold(0.0, f64::max);
    m.apply(c).map(|v| v / mayor)
}

fn neutro_sin_escala() -> [f64; 3] {
    CAMARA.apply(luz().to_xyz())
}

/// Un color por parche: seis grises, colores de dentro de la gama y, en la última fila, los que haga falta probar.
fn escena(extra: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let mut v: Vec<[f64; 3]> = [0.02, 0.05, 0.18, 0.4, 0.7, 0.9].map(|g| [g; 3]).to_vec();
    v.extend([[0.45, 0.10, 0.06], [0.12, 0.38, 0.09], [0.07, 0.10, 0.42], [0.60, 0.48, 0.08], [0.40, 0.12, 0.36]]);
    v.extend([[0.10, 0.40, 0.45], [0.42, 0.30, 0.23], [0.13, 0.16, 0.05], [0.03, 0.05, 0.09], [0.55, 0.50, 0.45]]);
    v.extend([[0.30, 0.22, 0.05], [0.20, 0.26, 0.30]]);
    let n = COLUMNAS * FILAS - v.len() - extra.len();
    v.extend(std::iter::repeat_n([0.18; 3], n));
    v.extend(extra);
    v
}

/// El RAW de una escena, con un marco de `margen` píxeles tapados alrededor. Lleva ruido (±40 códigos de 16.383, siempre
/// el mismo): sin él, los miles de números idénticos del parche más claro son lo que Lightcraft toma por un sensor que se
/// satura por debajo de su blanco (`raw::saturation`), y los sube.
fn camara(colores: &[[f64; 3]], cfa: Cfa, giro: Orientation, margen: usize) -> RawImage {
    assert_eq!(colores.len(), COLUMNAS * FILAS);
    let (w, h) = (COLUMNAS * LADO + 2 * margen, FILAS * LADO + 2 * margen);
    let numeros: Vec<[f64; 3]> = colores.iter().map(|c| a_camara(*c)).collect();
    let mut datos = vec![0u16; w * h];
    let mut azar = 0x2545_F491_4F6C_DD1Du64;
    for y in 0..h {
        for x in 0..w {
            let dentro = (margen..w - margen).contains(&x) && (margen..h - margen).contains(&y);
            let v = if dentro {
                let i = (y - margen) / LADO * COLUMNAS + (x - margen) / LADO;
                let canal = cfa.pattern[(y % cfa.height) * cfa.width + x % cfa.width] as usize;
                numeros[i][canal]
            } else {
                0.0
            };
            azar ^= azar << 13;
            azar ^= azar >> 7;
            azar ^= azar << 17;
            let ruido = (azar >> 32) as f64 / u32::MAX as f64 * 80.0 - 40.0;
            datos[y * w + x] = (NEGRO + v * (BLANCO - NEGRO) + ruido).round().clamp(0.0, BLANCO) as u16;
        }
    }
    let mayor = neutro_sin_escala().into_iter().fold(0.0, f64::max);
    RawImage {
        format: RawFormat::Dng,
        width: w,
        height: h,
        cpp: 1,
        data: RawData::U16(datos),
        cfa: Some(cfa),
        bits: 14,
        black: BlackLevel {
            repeat_rows: 1,
            repeat_cols: 1,
            values: vec![NEGRO as f32],
            delta_h: vec![],
            delta_v: vec![],
        },
        white: vec![BLANCO as f32],
        active_area: Rect::new(margen, margen, w - 2 * margen, h - 2 * margen),
        crop: Rect::new(0, 0, w - 2 * margen, h - 2 * margen),
        orientation: giro,
        color: ColorData {
            illuminant: [21, 0],
            color_matrix: [Some(CAMARA), None],
            as_shot_neutral: Some(neutro_sin_escala().map(|v| v / mayor)),
            ..ColorData::default()
        },
        wb_multipliers: None,
        linearized: false,
        pixel_aspect: 1.0,
        opcodes: Default::default(),
        metadata: Metadata {
            make: Some("CEDAR".into()),
            model: Some("De mentira".into()),
            iso: Some(400),
            orientation: Some(giro),
            ..Metadata::default()
        },
        lens_metadata: Default::default(),
    }
}

fn dng(r: &RawImage) -> Vec<u8> {
    dngwrite::write_dng(r, &Default::default()).unwrap()
}

/// Un RAF como los de la X-T30 II, sin comprimir: la cabecera, el JPEG de la cámara con sus datos y su giro, y los números
/// del sensor con el balance de la toma. Escrito aquí a partir de la descripción del formato, no con el código que lo lee.
///
/// `objetivo`: las tablas de distorsión y de viñeteo del objetivo, cada una con su radio y su tanto por ciento.
fn raf(r: &RawImage, objetivo: Option<[&[(f64, f64)]; 2]>) -> Vec<u8> {
    let RawData::U16(datos) = &r.data else { unreachable!() };
    let (w, h, a) = (r.width as u32, r.height as u32, r.active_area);
    let ifd = |entradas: &[(u16, u16, u32, u32)]| {
        let mut b = (entradas.len() as u16).to_le_bytes().to_vec();
        for (etiqueta, tipo, cuantos, valor) in entradas {
            b.extend([etiqueta.to_le_bytes(), tipo.to_le_bytes()].concat());
            b.extend([cuantos.to_le_bytes(), valor.to_le_bytes()].concat());
        }
        b.extend([0; 4]);
        b
    };
    // El bloque del sensor: un TIFF cuyo primer directorio apunta a otro con los datos.
    let neutro = r.color.as_shot_neutral.unwrap();
    let balance = [1.0, neutro[1] / neutro[0], neutro[1] / neutro[2]].map(|v| (v * 3020.0).round() as u32);
    // Las tablas, en fracciones con signo: la media diagonal entre el número de puntos, los radios y los valores.
    let diagonal = (a.width as f64).hypot(a.height as f64) / 2.0;
    let tablas: Vec<Vec<f64>> = objetivo
        .iter()
        .flatten()
        .map(|t| {
            let radios = t.iter().map(|p| p.0);
            std::iter::once(diagonal / t.len() as f64).chain(radios).chain(t.iter().map(|p| p.1)).collect()
        })
        .collect();
    let entradas = 7 + tablas.len() as u32;
    let (dentro, balance_en) = (26u32, 26 + 2 + entradas * 12 + 4);
    let mut tabla_en = balance_en + 12;
    let mut sitios = Vec::new();
    for (etiqueta, t) in [0xf00b, 0xf010].into_iter().zip(&tablas) {
        sitios.push((etiqueta, 10, t.len() as u32, tabla_en));
        tabla_en += 8 * t.len() as u32;
    }
    let sensor_en = tabla_en;
    let mut bloque = b"II*\0\x08\0\0\0".to_vec();
    bloque.extend(ifd(&[(0xf000, 13, 1, dentro)]));
    let mut sensor = vec![
        (0xf001, 4, 1, w),
        (0xf002, 4, 1, h),
        (0xf003, 4, 1, r.bits),
        (0xf007, 4, 1, sensor_en),
        (0xf008, 4, 1, w * h * 2),
        (0xf00a, 4, 1, NEGRO as u32),
        (0xf00e, 4, 3, balance_en),
    ];
    sensor.extend(sitios);
    sensor.sort_by_key(|e| e.0);
    bloque.extend(ifd(&sensor));
    balance.iter().for_each(|v| bloque.extend(v.to_le_bytes()));
    for v in tablas.iter().flatten() {
        bloque.extend([((v * 1e6).round() as i32).to_le_bytes(), 1_000_000i32.to_le_bytes()].concat());
    }
    assert_eq!(bloque.len() as u32, sensor_en);
    datos.iter().for_each(|v| bloque.extend(v.to_le_bytes()));
    // Los registros: el recorte (arriba, izquierda; alto, ancho) y el dibujo del mosaico, que va del revés.
    let par = |a: usize, b: usize| [(a as u16).to_be_bytes(), (b as u16).to_be_bytes()].concat();
    let mosaico: Vec<u8> = r.cfa.as_ref().unwrap().pattern.iter().rev().copied().collect();
    let registros = [(0x0110u16, par(a.y, a.x)), (0x0111, par(a.height, a.width)), (0x0131, mosaico)];
    let mut directorio = (registros.len() as u32).to_be_bytes().to_vec();
    for (etiqueta, v) in &registros {
        directorio.extend([etiqueta.to_be_bytes(), (v.len() as u16).to_be_bytes()].concat());
        directorio.extend(v);
    }
    // El JPEG de la cámara: el de prueba, con un Exif delante. Es otra foto, y así se ve si se abre él.
    let (marca, modelo) = (b"FUJIFILM\0\0", b"X-T30 II\0\0");
    let mut exif = b"II*\0\x08\0\0\0".to_vec();
    exif.extend(ifd(&[
        (0x010f, 2, 9, 8 + 2 + 36 + 4),
        (0x0110, 2, 9, 8 + 2 + 36 + 4 + 10),
        (0x0112, 3, 1, r.orientation.to_exif() as u32),
    ]));
    exif.extend(marca.iter().chain(modelo));
    let prueba = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/srgb_q90.jpg")).unwrap();
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe1];
    jpeg.extend((exif.len() as u16 + 8).to_be_bytes());
    jpeg.extend(b"Exif\0\0");
    jpeg.extend(exif);
    jpeg.extend(&prueba[2..]);

    let mut f = b"FUJIFILMCCD-RAW 0201FF389501X-T30 II".to_vec();
    f.resize(160, 0);
    let mut en = 84;
    for parte in [&jpeg, &directorio, &bloque] {
        let desde = f.len() as u32;
        f[en..en + 8].copy_from_slice(&[desde.to_be_bytes(), (parte.len() as u32).to_be_bytes()].concat());
        f.extend(parte);
        en += 8;
    }
    f
}

/// El RAF de prueba (`fixtures/xtrans.raf`), que también abre la app en su comprobación: la escena, con la cámara de pie.
fn raf_de_prueba() -> Vec<u8> {
    raf(&camara(&escena(&[]), Cfa::xtrans(), Orientation::Rotate90, 6), None)
}

/// La media de la mitad central de un parche en la imagen de trabajo.
fn parche(s: &Session, i: usize) -> [f64; 3] {
    let img = s.working();
    let (x0, y0) = (i % COLUMNAS * LADO + LADO / 4, i / COLUMNAS * LADO + LADO / 4);
    let mut suma = [0f64; 3];
    for y in y0..y0 + LADO / 2 {
        for x in x0..x0 + LADO / 2 {
            let p = img.data[y * img.width + x];
            (0..3).for_each(|c| suma[c] += p[c] as f64);
        }
    }
    suma.map(|v| v / (LADO * LADO / 4) as f64)
}

/// R1: el color de cada parche vuelve, en los dos mosaicos, también con el sensor girado y con su marco tapado.
#[test]
fn el_color_de_la_escena_vuelve() {
    let colores = escena(&[]);
    for (que, cfa, giro, margen) in [
        ("Bayer", Cfa::bayer("RGGB").unwrap(), Orientation::Normal, 0),
        ("Bayer con marco", Cfa::bayer("GBRG").unwrap(), Orientation::Rotate90, 8),
        ("X-Trans", Cfa::xtrans(), Orientation::Normal, 0),
        ("X-Trans con marco", Cfa::xtrans(), Orientation::Rotate270, 7),
    ] {
        let bytes = dng(&camara(&colores, cfa, giro, margen));
        assert_eq!(raw::formato(&bytes), Some("DNG"), "{que}");
        assert_eq!(metadatos::giro(&bytes), giro, "{que}: el giro de la cámara");
        let s = Session::from_bytes(&bytes).unwrap();
        let i = s.info();
        let esperado = ((COLUMNAS * LADO) as u32, (FILAS * LADO) as u32, "DNG", 16);
        assert_eq!((i.width, i.height, i.format, i.bits), esperado, "{que}");
        let mut peor = 0f64;
        for (k, c) in colores.iter().enumerate() {
            let p = parche(&s, k);
            let e = (0..3).map(|j| (p[j] - c[j]).abs()).fold(0.0, f64::max);
            assert!(e <= 0.005, "{que}, parche {k}: {p:?} y era {c:?}");
            peor = peor.max(e);
        }
        eprintln!("{que}: error máximo {peor:.5}");
    }
}

/// R1 y R3 en un RAF: abre los números del sensor y no el JPEG de dentro, con su recorte, su giro, sus datos y sus grises
/// neutros. El color sale de la matriz medida para el sensor (el fichero no la trae), y la nota lo dice.
#[test]
fn un_raf_de_la_xt30_ii() {
    let ruta = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/xtrans.raf");
    let b = raf_de_prueba();
    if std::env::var_os("CEDAR_ESCRIBE_RAF").is_some() {
        std::fs::write(ruta, &b).unwrap();
    }
    assert!(
        std::fs::read(ruta).unwrap() == b,
        "el fichero de prueba no es el que se fabrica aquí (CEDAR_ESCRIBE_RAF=1)"
    );
    assert_eq!((raw::formato(&b), metadatos::giro(&b)), (Some("RAF"), Orientation::Rotate90));
    let s = Session::from_bytes(&b).unwrap();
    let i = s.info();
    assert_eq!((i.width, i.height, i.format), ((COLUMNAS * LADO) as u32, (FILAS * LADO) as u32, "RAF"));
    assert_eq!(i.color_source, "camera-raw");
    assert!(i.notes.iter().any(|n| n.contains("X-T30 II") && n.contains("X-T3.")), "{:?}", i.notes);
    let grises: Vec<[f64; 3]> = (0..6).map(|k| parche(&s, k)).collect();
    // La escala la pone el blanco que se lee de los números (no lo trae el RAF): se mira que sea la misma en todos.
    let escala = grises[2][1] / 0.18;
    for (g, v) in grises.iter().zip([0.02, 0.05, 0.18, 0.4, 0.7, 0.9]) {
        assert!(g.iter().all(|x| (x / escala - v).abs() <= 0.005), "gris {v}: {g:?}, escala {escala}");
    }
    let (rojo, verde, azul) = (parche(&s, 6), parche(&s, 7), parche(&s, 8));
    assert!(rojo[0] > rojo[1].max(rojo[2]) && verde[1] > verde[0].max(verde[2]) && azul[2] > azul[0].max(azul[1]));
    let m = lightcraft_meta::extract(&b);
    assert_eq!((m.make.as_deref(), m.model.as_deref()), (Some("FUJIFILM"), Some("X-T30 II")));
}

/// Lo que hace un objetivo, dicho por quien prueba: de dónde del sensor viene cada punto de la foto derecha (a qué radio, en
/// fracciones de la distancia del centro a la esquina más lejana, por el que se divide) y cuánta luz le falta ahí.
struct Objetivo<'a> {
    centro: (f64, f64),
    norma: f64,
    radio: &'a dyn Fn(f64) -> f64,
    ganancia: &'a dyn Fn(f64) -> f64,
}

/// Comprueba que cada píxel de la foto abierta tiene el color del parche del que viene, con la luz que le faltaba. Los que
/// caen cerca de un filo no se miran: ahí el mosaico mezcla. Dice cuántos se han mirado y cuánto se movió el que más.
fn esta_corregida(s: &Session, colores: &[[f64; 3]], escala: f64, o: &Objetivo, que: &str) -> (usize, f64) {
    let img = s.working();
    let (mut mirados, mut movido) = (0, 0f64);
    for y in 0..img.height {
        for x in 0..img.width {
            let (dx, dy) = (x as f64 - o.centro.0, y as f64 - o.centro.1);
            let r = dx.hypot(dy) / o.norma;
            let de = (o.radio)(r);
            let f = if r > 0.0 { de / r } else { 1.0 };
            let (sx, sy) = (o.centro.0 + dx * f, o.centro.1 + dy * f);
            if sx < 0.0 || sy < 0.0 || sx > (img.width - 1) as f64 || sy > (img.height - 1) as f64 {
                continue;
            }
            let lejos = |v: f64| (5.0..=(LADO - 6) as f64).contains(&(v % LADO as f64));
            if !(lejos(sx) && lejos(sy)) {
                continue;
            }
            let k = sy as usize / LADO * COLUMNAS + sx as usize / LADO;
            let g = (o.ganancia)(de);
            let p = img.data[y * img.width + x];
            for c in 0..3 {
                let (hay, debe) = (p[c] as f64, colores[k][c] * escala * g);
                assert!(
                    (hay - debe).abs() <= 0.02 * escala,
                    "{que}: ({x}, {y}) viene de ({sx:.1}, {sy:.1}): {hay} y debe ser {debe}"
                );
            }
            mirados += 1;
            movido = movido.max((sx - x as f64).hypot(sy - y as f64));
        }
    }
    (mirados, movido)
}

/// La distorsión y el viñeteo del objetivo se corrigen con lo que trae el fichero, alrededor del centro del sensor y no del
/// recorte, y con la luz que falta donde se tomó cada punto. Lo quemado se marca donde se ve.
#[test]
fn el_objetivo_se_corrige_con_lo_que_trae_el_fichero() {
    let k = [0.9, 0.07, 0.02, -0.005];
    let v = [0.5, 0.2, 0.0, 0.0, 0.0];
    let radio = |r: f64| r * (k[0] + r * r * (k[1] + r * r * (k[2] + r * r * k[3])));
    let ganancia = |r: f64| 1.0 + v[0] * r * r + v[1] * r.powi(4);
    // El último parche quema el sensor.
    let colores = escena(&[[1.6; 3]]);
    let (w, h) = (COLUMNAS * LADO, FILAS * LADO);
    let distorsion = Opcode::WarpRectilinear { planes: vec![[k[0], k[1], k[2], k[3], 0.0, 0.0]], center: [0.5, 0.5] };
    let vineteo = Opcode::FixVignetteRadial { k: v, center: [0.5, 0.5] };
    for (que, recorte, giro, lista) in [
        ("entera", Rect::new(0, 0, w, h), Orientation::Normal, vec![vineteo.clone(), distorsion.clone()]),
        // Un recorte descentrado, que empieza en un parche: el centro del objetivo no se mueve con él.
        (
            "recortada",
            Rect::new(LADO, 0, w - LADO, h - LADO),
            Orientation::Rotate90,
            vec![distorsion.clone(), vineteo.clone()],
        ),
    ] {
        let mut r = camara(&colores, Cfa::bayer("RGGB").unwrap(), giro, 0);
        r.crop = recorte;
        r.opcodes.list3 = lista;
        let s = Session::from_bytes(&dng(&r)).unwrap();
        let i = s.info();
        assert_eq!((i.width as usize, i.height as usize), (recorte.width, recorte.height), "{que}");
        assert!(i.notes.iter().any(|n| n.contains("objetivo")), "{que}: {:?}", i.notes);
        // La misma cuenta, con la foto recortada puesta en su sitio.
        let centro = ((w - 1) as f64 / 2.0, (h - 1) as f64 / 2.0);
        let en_su_sitio = |x: usize, y: usize| {
            let (dx, dy) = ((x + recorte.x) as f64 - centro.0, (y + recorte.y) as f64 - centro.1);
            let r = dx.hypot(dy) / centro.0.hypot(centro.1);
            let f = if r > 0.0 { radio(r) / r } else { 1.0 };
            (centro.0 + dx * f, centro.1 + dy * f, ganancia(radio(r)))
        };
        let mapa = s.capture_map(&Document::from(Develop::neutral()), 0).unwrap();
        let (img, mut mirados, mut quemados, mut movido) = (s.working(), 0, 0, 0f64);
        for y in 0..img.height {
            for x in 0..img.width {
                let (sx, sy, g) = en_su_sitio(x, y);
                let lejos = |v: f64| (5.0..=(LADO - 6) as f64).contains(&(v % LADO as f64));
                if sx < recorte.x as f64 || sy < recorte.y as f64 || !(lejos(sx) && lejos(sy)) {
                    continue;
                }
                let parche = sy as usize / LADO * COLUMNAS + sx as usize / LADO;
                let codigo = mapa.codes[y * img.width + x];
                assert_eq!(codigo == capture::SOURCE_HIGH, parche == 23, "{que}: ({x}, {y}), parche {parche}");
                mirados += 1;
                movido = movido.max((sx - (x + recorte.x) as f64).hypot(sy - (y + recorte.y) as f64));
                if parche == 23 {
                    quemados += 1;
                    continue;
                }
                let p = img.data[y * img.width + x];
                for c in 0..3 {
                    let debe = colores[parche][c] * g;
                    assert!(
                        (p[c] as f64 - debe).abs() <= 0.02,
                        "{que}: ({x}, {y}) viene de ({sx:.1}, {sy:.1}): {p:?}, canal {c}, {debe}"
                    );
                }
            }
        }
        // Que se haya mirado algo, y que la corrección sea de las que se ven.
        eprintln!("{que}: {mirados} píxeles mirados, {quemados} quemados, hasta {movido:.1} px de corrección");
        assert!(mirados > img.width * img.height / 2 && movido > 8.0);
        // El parche quemado es el último: el recorte lo deja fuera.
        assert!(if recorte.height == h { quemados > 1000 } else { quemados == 0 }, "{que}: {quemados}");
    }
}

/// Un RAF trae sus tablas: la distorsión en tanto por ciento del radio y la luz que llega en tanto por ciento de la del
/// centro. La foto sale derecha y llenando el cuadro; una cámara que no se ha comprobado se deja como está.
#[test]
fn un_raf_con_las_tablas_de_su_objetivo() {
    let radios: Vec<f64> = (0..=10).map(|i| i as f64 / 10.0).collect();
    let d: Vec<(f64, f64)> = radios.iter().map(|r| (*r, -6.0 * r * r)).collect();
    let luz: Vec<(f64, f64)> = radios.iter().map(|r| (*r, 100.0 - 30.0 * r * r)).collect();
    let r = camara(&escena(&[]), Cfa::xtrans(), Orientation::Normal, 6);
    let sin = Session::from_bytes(&raf(&r, None)).unwrap();
    let s = Session::from_bytes(&raf(&r, Some([&d, &luz]))).unwrap();
    assert!(!sin.info().notes.iter().any(|n| n.contains("objetivo")), "{:?}", sin.info().notes);
    assert!(s.info().notes.iter().any(|n| n.contains("objetivo")), "{:?}", s.info().notes);
    let lineal = |t: &[(f64, f64)], r: f64| {
        let i = ((r * 10.0) as usize).min(9);
        t[i].1 + (t[i + 1].1 - t[i].1) * (r * 10.0 - i as f64)
    };
    // De dónde viene un radio de la foto: lo que dice la tabla en el sensor, con el aumento que llena el cuadro (el lado
    // corto, que es lo más cerca del borde, no se sale).
    let (w, h) = ((COLUMNAS * LADO - 1) as f64, (FILAS * LADO - 1) as f64);
    let resuelve = |z: f64, r: f64| (0..60).fold(z * r, |s, _| z * r * (1.0 + lineal(&d, s) / 100.0));
    let borde = h / w.hypot(h);
    let aumento = (0..60).fold(1.0, |z, _| 1.0 / (1.0 + lineal(&d, resuelve(z, borde)) / 100.0));
    let o = Objetivo {
        centro: (w / 2.0, h / 2.0),
        norma: w.hypot(h) / 2.0,
        radio: &|r| resuelve(aumento, r),
        ganancia: &|r| 100.0 / lineal(&luz, r),
    };
    // La escala la pone el blanco que se lee de los números: la del RAF sin tablas.
    let escala = parche(&sin, 2)[1] / 0.18;
    let colores: Vec<[f64; 3]> = (0..COLUMNAS * FILAS).map(|k| parche(&sin, k).map(|v| v / escala)).collect();
    let (mirados, movido) = esta_corregida(&s, &colores, escala, &o, "RAF");
    eprintln!("RAF: {mirados} píxeles mirados, hasta {movido:.1} px de corrección");
    assert!(mirados > COLUMNAS * FILAS * LADO * LADO / 2 && movido > 4.0);
}

/// Una película fotografiada en RAW se revela como su escaneo: los mismos números dan la misma foto por los dos caminos. Y
/// una escena, no: lleva la curva de cámara.
#[test]
fn una_pelicula_en_raw_es_un_escaneo() {
    let s =
        Session::from_bytes(&dng(&camara(&escena(&[]), Cfa::bayer("RGGB").unwrap(), Orientation::Normal, 0))).unwrap();
    let dir = std::env::temp_dir().join(format!("cedar_raw_escaneo_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // El escaneo: la copia de 16 bits del RAW, escrita como un TIFF con su perfil.
    let tif = dir.join("escaneo.tif");
    s.engine().export(&EditDocument::default(), &tif, ExportFormat::Tiff16, &AtomicBool::new(false)).unwrap();
    let e = Session::open(&tif).unwrap();
    assert!(!e.is_raw());
    // Dentro de los parches: en el filo entre dos, el mosaico se interpola por debajo de cero, y eso no cabe en un TIFF de
    // enteros (medido: 57 de 86.400 píxeles, todos en un filo, hasta 12 niveles en el negativo color).
    let filo = |k: usize| {
        [k % (COLUMNAS * LADO) % LADO, k / (COLUMNAS * LADO) % LADO].iter().any(|v| !(3..LADO - 3).contains(v))
    };
    let peor = |a: &[u8], b: &[u8]| (0..a.len()).filter(|k| !filo(k / 4)).map(|k| a[k].abs_diff(b[k])).max().unwrap();
    for i in [Interpretation::negative_colour(), Interpretation::negative_bw(), Interpretation::positive_colour()] {
        let d = Develop::neutral().with_interpretation(i.clone()).unwrap();
        let p = peor(&vista(&s, &d), &vista(&e, &d));
        assert!(p <= 2, "{:?}: {p} niveles", i.material);
    }
    let d = Develop::neutral();
    assert!(peor(&vista(&s, &d), &vista(&e, &d)) > 10, "una escena en RAW lleva la curva de la cámara");
    std::fs::remove_dir_all(&dir).ok();
}

fn vista(s: &Session, d: &Develop) -> Vec<u8> {
    let req = RenderRequest { max_side: 0, bits: 8, clip_overlay: false };
    match s.render(&Document::from(d.clone()), req, &AtomicBool::new(false)).unwrap().buffer.data {
        RenderData::U8(v) => v,
        _ => unreachable!(),
    }
}

/// R2: dos grises por encima del blanco (1,2 y 1,4), con el verde del sensor en su tope y los otros dos por debajo, siguen
/// siendo dos: la imagen de trabajo los guarda y se ven al bajar la exposición. El mapa dice que ahí se quemó algo; y de un
/// rojo que pasa de 1 sólo por el balance, sin quemar el sensor, no.
#[test]
fn lo_que_pasa_del_blanco_no_se_pierde() {
    let rojo = [1.3, 0.35, 0.3];
    assert!(a_camara(rojo).iter().all(|v| *v < 0.95), "{:?} quema el sensor", a_camara(rojo));
    let colores = escena(&[rojo, [1.2; 3], [1.4; 3]]);
    let s = Session::from_bytes(&dng(&camara(&colores, Cfa::xtrans(), Orientation::Normal, 0))).unwrap();
    let (a, b) = (parche(&s, 22), parche(&s, 23));
    assert!((a[1] - 1.2).abs() < 0.05 && (b[1] - 1.4).abs() < 0.05, "{a:?} y {b:?}");
    let mut d = Develop::neutral();
    d.set("light.exposure", -1.5).unwrap();
    let v = vista(&s, &d);
    let ancho = COLUMNAS * LADO;
    let en = |i: usize| v[((i / COLUMNAS * LADO + LADO / 2) * ancho + i % COLUMNAS * LADO + LADO / 2) * 4 + 1] as i32;
    assert!(en(23) - en(22) >= 5, "{} y {}", en(22), en(23));
    assert!(en(23) < 255);
    let mapa = s.capture_map(&Document::from(Develop::neutral()), 0).unwrap();
    let codigo = |i: usize| mapa.codes[(i / COLUMNAS * LADO + LADO / 2) * ancho + i % COLUMNAS * LADO + LADO / 2];
    assert_eq!((codigo(22), codigo(23)), (capture::SOURCE_HIGH, capture::SOURCE_HIGH));
    assert_ne!(codigo(2), capture::SOURCE_HIGH, "un gris medio no está quemado");
    assert!((parche(&s, 21)[0] - 1.3).abs() < 0.01, "el rojo, {:?}", parche(&s, 21));
    assert_ne!(codigo(21), capture::SOURCE_HIGH, "el rojo pasa de 1 por el balance: el sensor lo capturó");
    assert_eq!(mapa.outside_working_gamut, 0, "el margen de un RAW no es color fuera de la gama");
}

/// El cuentagotas y el balance automático (T079) leen lo que pasa del blanco si el sensor lo captó: sólo es «quemado» lo que él quemó.
/// Un naranja de luz 1,3 en rojo, que en un JPEG no se podría leer.
#[test]
fn el_balance_lee_lo_que_pasa_del_blanco() {
    let (claro, quemado) = ([1.25, 0.90, 0.68], [6.0; 3]);
    assert!(a_camara(claro).iter().all(|v| *v < 0.95), "{:?} quema el sensor", a_camara(claro));
    let r = camara(&escena(&[claro, quemado]), Cfa::xtrans(), Orientation::Normal, 0);
    let s = Session::from_bytes(&dng(&r)).unwrap();
    let en = |i: usize| {
        let medio = |n: usize, de: usize| (n as f64 + 0.5) / de as f64;
        (medio(i % COLUMNAS, COLUMNAS), medio(i / COLUMNAS, FILAS))
    };
    let n = COLUMNAS * FILAS;
    assert!(parche(&s, n - 2)[0] > 1.1, "el parche no pasa del blanco: {:?}", parche(&s, n - 2));
    let (x, y) = en(n - 2);
    let b = s.pick_balance(&Develop::neutral(), x, y).unwrap();
    assert!(
        b.documento.develop.wb.temp < 6000.0 && b.resto.is_none(),
        "{:?}, resto {:?}",
        b.documento.develop.wb,
        b.resto
    );
    // lo mismo, más oscuro, pide el mismo balance
    let r = camara(&escena(&[claro.map(|v| v / 4.0), quemado]), Cfa::xtrans(), Orientation::Normal, 0);
    let oscuro = Session::from_bytes(&dng(&r)).unwrap().pick_balance(&Develop::neutral(), x, y).unwrap();
    let (a, o) = (b.documento.develop.wb, oscuro.documento.develop.wb);
    assert!((a.temp - o.temp).abs() < 60.0 && (a.tint - o.tint).abs() <= 2.0, "claro {a:?} y oscuro {o:?}");
    // y donde el sensor quemó, no
    let (x, y) = en(n - 1);
    let e = s.pick_balance(&Develop::neutral(), x, y).unwrap_err().to_string();
    assert!(e.contains("quemada"), "{e}");
}

/// R5: el original no se toca; la exportación sale derecha, en Display P3 y con los datos de la cámara.
#[test]
fn la_exportacion_de_un_raw() {
    let dir = std::env::temp_dir().join(format!("cedar_raw_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (de, a) = (dir.join("foto.dng"), dir.join("foto.tif"));
    std::fs::write(&de, dng(&camara(&escena(&[]), Cfa::xtrans(), Orientation::Rotate90, 0))).unwrap();
    let antes = std::fs::read(&de).unwrap();
    let s = Session::open(&de).unwrap();
    let mut d = Develop::neutral();
    d.develop.orientation = metadatos::giro(&antes);
    let r = s.export(&Document::from(d), &a, ExportFormat::Tiff16, &AtomicBool::new(false)).unwrap();
    assert_eq!((r.width, r.height), ((FILAS * LADO) as u32, (COLUMNAS * LADO) as u32), "derecha");
    assert_eq!(r.profile, "Display P3");
    assert_eq!(std::fs::read(&de).unwrap(), antes, "el original");
    let escrito = std::fs::read(&a).unwrap();
    let m = lightcraft_meta::extract(&escrito);
    assert_eq!((m.make.as_deref(), m.model.as_deref(), m.iso), (Some("CEDAR"), Some("De mentira"), Some(400)));
    assert_eq!(metadatos::giro(&escrito), Orientation::Normal);
    assert!(pipeline::Session::open(&a).is_ok());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_un_raw_no_se_le_cambia_el_perfil() {
    let s = Session::from_bytes(&dng(&camara(&escena(&[]), Cfa::xtrans(), Orientation::Normal, 0))).unwrap();
    assert!(s.is_raw());
    let mut d = Develop::neutral();
    d.interpretation.assign = Some(StandardSpace::AdobeRgb);
    let req = RenderRequest { max_side: 200, bits: 8, clip_overlay: false };
    let e = s.render(&Document::from(d), req, &AtomicBool::new(false)).err().expect("se aceptó").to_string();
    assert!(e.contains("un RAW no lleva perfil"), "{e}");
}

/// Un TIFF de 8 bits corriente con la etiqueta que dice «soy un DNG»: lo que un lector de TIFF ve en un DNG con la
/// miniatura delante.
fn dng_con_miniatura_delante() -> Vec<u8> {
    let mut c = std::io::Cursor::new(Vec::new());
    let mut e = tiff::encoder::TiffEncoder::new(&mut c).unwrap();
    let mut i = e.new_image::<tiff::encoder::colortype::RGB8>(64, 48).unwrap();
    i.encoder().write_tag(tiff::tags::Tag::Unknown(50706), &[1u8, 4, 0, 0][..]).unwrap();
    i.write_data(&[90u8; 64 * 48 * 3]).unwrap();
    c.into_inner()
}

#[test]
fn un_raw_nunca_se_abre_como_su_miniatura() {
    match Session::from_bytes(&dng_con_miniatura_delante()) {
        Ok(s) => panic!("se abrió como una foto de {} × {}", s.info().width, s.info().height),
        Err(e) => assert!(e.to_string().contains("RAW"), "{e}"),
    }
}

/// R3, al revés: lo que no es un RAW no se toma por uno. Los ficheros de prueba y, si están, unos escaneos de verdad.
#[test]
fn un_fichero_corriente_no_es_un_raw() {
    let mut mirados = 0;
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let casa = std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Pictures/CedarScan"));
    let mut pila: Vec<_> = std::iter::once(fixtures).chain(casa).collect();
    while let Some(d) = pila.pop() {
        for f in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = f.path();
            let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            if p.is_dir() {
                pila.push(p);
            } else if ["tif", "tiff", "jpg", "png"].contains(&ext.as_str()) {
                assert_eq!(raw::formato(&std::fs::read(&p).unwrap()), None, "{}", p.display());
                mirados += 1;
            }
        }
    }
    eprintln!("{mirados} ficheros");
    assert!(mirados >= 10, "sólo {mirados}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// R4: cortado por cualquier sitio o con bytes cambiados, da una imagen de su tamaño o un error; nunca se cae.
    #[test]
    fn un_raw_estropeado_no_tumba_nada(corte in 0.0f64..1.0, cambios in prop::collection::vec((0.0f64..1.0, any::<u8>()), 0..6), entero: bool) {
        let mut b = dng(&camara(&escena(&[]), Cfa::xtrans(), Orientation::Normal, 0));
        let n = b.len();
        for (d, v) in cambios {
            b[((n as f64 * d * d * d) as usize).min(n - 1)] = v;
        }
        if !entero {
            b.truncate((n as f64 * corte) as usize);
        }
        if let Err(e) = Session::from_bytes(&b) {
            prop_assert!(!e.to_string().is_empty());
        }
    }
}

/// R4, sin azar: medio RAW no se abre, y lo que empieza como un RAF y no lo es dice que era un RAW.
#[test]
fn medio_raw_es_un_error() {
    let b = dng(&camara(&escena(&[]), Cfa::xtrans(), Orientation::Normal, 0));
    assert!(Session::from_bytes(&b[..b.len() / 2]).is_err());
    let mut raf = b"FUJIFILMCCD-RAW 0201FF389501X-T30 II".to_vec();
    raf.resize(4096, 0);
    let e = Session::from_bytes(&raf).err().expect("se abrió").to_string();
    assert!(e.contains("RAW (RAF)"), "{e}");
}
