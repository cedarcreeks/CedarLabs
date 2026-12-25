//! Los ajustes de cámara que lleva un fichero de Fujifilm (T098): con los nombres de las fichas de T050, y qué receta son. Los valores que
//! guarda la cámara, de la tabla pública de ExifTool; con fotos de verdad se contrastó aparte (`docs/PENDIENTES.md`).

use cedar_develop::metadatos::Metadatos;
use cedar_develop::recetas_camara::{RECETAS, RecetaCamara};

/// Una nota de la cámara: cada etiqueta con sus valores, de 16 bits sin signo (`U`) o de 32 con signo (`I`).
#[derive(Clone, Debug)]
enum V {
    U(u16),
    I(Vec<i32>),
}

fn ifd(entradas: &[(u16, u16, Vec<u8>, u32)], en: usize) -> Vec<u8> {
    let mut v = (entradas.len() as u16).to_le_bytes().to_vec();
    let mut lejos: Vec<u8> = vec![];
    let datos = en + 2 + 12 * entradas.len() + 4;
    for (tag, tipo, b, n) in entradas {
        v.extend(tag.to_le_bytes());
        v.extend(tipo.to_le_bytes());
        v.extend(n.to_le_bytes());
        if b.len() <= 4 {
            let mut c = b.clone();
            c.resize(4, 0);
            v.extend(c);
        } else {
            v.extend(((datos + lejos.len()) as u32).to_le_bytes());
            lejos.extend(b);
        }
    }
    v.extend(0u32.to_le_bytes());
    v.extend(lejos);
    v
}

/// Un JPEG que sólo lleva los datos de la cámara `marca`, con esas notas.
fn foto(marca: &str, notas: &[(u16, V)]) -> Vec<u8> {
    let mut notas = notas.to_vec();
    notas.sort_by_key(|n| n.0);
    let entradas: Vec<_> = notas
        .iter()
        .map(|(t, v)| match v {
            V::U(x) => (*t, 3, x.to_le_bytes().to_vec(), 1),
            V::I(x) => (*t, 9, x.iter().flat_map(|x| x.to_le_bytes()).collect(), x.len() as u32),
        })
        .collect();
    // Las notas de otra marca llevan otra firma.
    let mut nota = if marca == "FUJIFILM" { b"FUJIFILM" } else { b"OTRACOSA" }.to_vec();
    nota.extend(12u32.to_le_bytes());
    nota.extend(ifd(&entradas, 12));
    let m = [marca.as_bytes(), b"\0"].concat();
    let largo_ifd0 = 2 + 24 + 4 + if m.len() > 4 { m.len() } else { 0 };
    let mut t = b"II*\0\x08\0\0\0".to_vec();
    t.extend(ifd(
        &[(0x010f, 2, m.clone(), m.len() as u32), (0x8769, 4, ((8 + largo_ifd0) as u32).to_le_bytes().to_vec(), 1)],
        8,
    ));
    assert_eq!(t.len(), 8 + largo_ifd0);
    let n = nota.len() as u32;
    t.extend(ifd(&[(0x927c, 7, nota, n)], 8 + largo_ifd0));
    let mut j = vec![0xff, 0xd8, 0xff, 0xe1];
    j.extend(((t.len() + 8) as u16).to_be_bytes());
    j.extend(b"Exif\0\0");
    j.extend(t);
    j.extend([0xff, 0xd9]);
    j
}

/// Lo que guardaría la cámara con los ajustes de una ficha.
fn notas_de(r: &RecetaCamara) -> Vec<(u16, V)> {
    let de = |menu: &str| r.ajustes.iter().find(|a| a.menu == menu).map(|a| a.valor);
    let num = |menu: &str| de(menu).unwrap().parse::<i32>().unwrap();
    let mut v = match de("FILM SIMULATION").unwrap() {
        "ACROS" => vec![(0x1003, V::U(0x500))],
        "ACROS+G FILTER" => vec![(0x1003, V::U(0x503))],
        "ETERNA/CINEMA" => vec![(0x1401, V::U(0x700))],
        "PRO Neg. Std" => vec![(0x1401, V::U(0x500))],
        otra => panic!("una simulación que esta prueba no sabe escribir: {otra}"),
    };
    if de("COLOR").is_some() {
        v.push((
            0x1003,
            V::U(match num("COLOR") {
                -3 => 0x4c0,
                4 => 0xe0,
                n => panic!("color {n}"),
            }),
        ));
    }
    let (fuerza, tamano) = de("GRAIN EFFECT").unwrap().split_once(", ").unwrap();
    v.push((0x1047, V::I(vec![if fuerza == "STRONG" { 64 } else { 32 }])));
    v.push((0x104c, V::U(if tamano == "LARGE" { 32 } else { 16 })));
    v.push((0x1048, V::I(vec![0])));
    v.push((0x104e, V::I(vec![0])));
    match de("WHITE BALANCE").unwrap() {
        "AUTO" => v.push((0x1002, V::U(0))),
        "DAYLIGHT" => v.push((0x1002, V::U(0x100))),
        k => {
            v.push((0x1002, V::U(0xff0)));
            v.push((0x1005, V::U(k.strip_suffix(" K").unwrap().parse().unwrap())));
        }
    }
    let (r_, b) = de("WB SHIFT").unwrap().split_once(", ").unwrap();
    v.push((0x100a, V::I([r_, b].map(|x| x[2..].parse::<i32>().unwrap() * 20).to_vec())));
    v.push((0x1402, V::U(1)));
    v.push((0x1403, V::U(de("DYNAMIC RANGE").unwrap().trim_end_matches('%').parse().unwrap())));
    v.push((0x1041, V::I(vec![-16 * num("TONE CURVE: HIGHLIGHTS")])));
    v.push((0x1040, V::I(vec![-16 * num("TONE CURVE: SHADOWS")])));
    v.push((
        0x1001,
        V::U(match num("SHARPNESS") {
            -1 => 0x82,
            0 => 3,
            n => panic!("nitidez {n}"),
        }),
    ));
    assert_eq!(num("HIGH ISO NR"), -4);
    v.push((0x100e, V::U(0x2e0)));
    v.push((0x100f, V::I(vec![1000 * num("CLARITY")])));
    v
}

fn cambia(n: &mut Vec<(u16, V)>, tag: u16, v: V) {
    n.retain(|x| x.0 != tag);
    n.push((tag, v));
}

/// Lo que no se guarda como un ajuste de la imagen: no se compara.
const FUERA: [&str; 3] = ["EXPOSURE COMPENSATION", "IMAGE SIZE", "IMAGE QUALITY"];

#[test]
fn una_foto_con_una_ficha_se_reconoce_y_dice_lo_mismo() {
    for r in &RECETAS {
        let f = Metadatos::leer(&foto("FUJIFILM", &notas_de(r)), None).ficha();
        let ve: Vec<_> = f.ajustes_camara.iter().map(|a| (a.menu, a.nombre, a.valor.as_str())).collect();
        let ficha: Vec<_> =
            r.ajustes.iter().filter(|a| !FUERA.contains(&a.menu)).map(|a| (a.menu, a.nombre, a.valor)).collect();
        assert_eq!(ve, ficha, "{}", r.nombre);
        let q = f.receta.unwrap_or_else(|| panic!("«{}» no se reconoce", r.nombre));
        assert_eq!((q.id, q.nombre, q.cambia.len()), (r.id, r.nombre, 0));
    }
}

#[test]
fn con_algo_cambiado_dice_que() {
    let mut n = notas_de(&RECETAS[0]);
    cambia(&mut n, 0x100f, V::I(vec![0]));
    let q = Metadatos::leer(&foto("FUJIFILM", &n), None).ficha().receta.unwrap();
    assert_eq!(q.id, "fuji.eggers");
    let c: Vec<_> = q.cambia.iter().map(|c| (c.nombre, c.valor.as_str(), c.ficha)).collect();
    assert_eq!(c, [("Claridad", "0", "+3")]);
    // Con dos, todavía; con tres ya es otra cosa.
    cambia(&mut n, 0x104c, V::U(16));
    assert_eq!(Metadatos::leer(&foto("FUJIFILM", &n), None).ficha().receta.unwrap().cambia.len(), 2);
    cambia(&mut n, 0x100e, V::U(0));
    let f = Metadatos::leer(&foto("FUJIFILM", &n), None).ficha();
    assert_eq!((f.receta, f.ajustes_camara.len()), (None, 12));
    // Con otra simulación nunca es la misma receta.
    let mut n = notas_de(&RECETAS[0]);
    cambia(&mut n, 0x1003, V::U(0x500));
    assert!(Metadatos::leer(&foto("FUJIFILM", &n), None).ficha().receta.is_none_or(|r| r.id != "fuji.eggers"));
    // A igual distancia de dos fichas, ninguna: Tri-X y Double-X se distinguen en el grano y en las sombras.
    let tri = RECETAS.iter().find(|r| r.id == "fuji.tri-x").unwrap();
    let mut n = notas_de(tri);
    cambia(&mut n, 0x1040, V::I(vec![-48]));
    assert_eq!(Metadatos::leer(&foto("FUJIFILM", &n), None).ficha().receta, None);
}

/// Cada código de la cámara sale con el nombre de su menú, no con el del lector: si Lightcraft cambia un nombre, se nota aquí.
#[test]
fn las_simulaciones_se_llaman_como_en_la_camara() {
    let ve = |t: u16, v: u16| {
        let f = Metadatos::leer(&foto("FUJIFILM", &[(t, V::U(v))]), None).ficha();
        assert_eq!(f.ajustes_camara[0].menu, "FILM SIMULATION", "{t:x} {v:x}");
        f.ajustes_camara[0].valor.clone()
    };
    for (v, n) in [
        (0x000, "PROVIA/STANDARD"),
        (0x120, "ASTIA/SOFT"),
        (0x200, "Velvia/VIVID"),
        (0x400, "Velvia/VIVID"),
        (0x500, "PRO Neg. Std"),
        (0x501, "PRO Neg. Hi"),
        (0x600, "CLASSIC CHROME"),
        (0x700, "ETERNA/CINEMA"),
        (0x800, "CLASSIC Neg."),
        (0x900, "ETERNA BLEACH BYPASS"),
        (0xa00, "NOSTALGIC Neg."),
        (0xb00, "REALA ACE"),
    ] {
        assert_eq!(ve(0x1401, v), n);
    }
    for (v, n) in [
        (0x300, "MONOCHROME"),
        (0x301, "MONOCHROME+R FILTER"),
        (0x302, "MONOCHROME+Ye FILTER"),
        (0x303, "MONOCHROME+G FILTER"),
        (0x310, "SEPIA"),
        (0x500, "ACROS"),
        (0x501, "ACROS+R FILTER"),
        (0x502, "ACROS+Ye FILTER"),
        (0x503, "ACROS+G FILTER"),
    ] {
        assert_eq!(ve(0x1003, v), n);
    }
    assert_eq!(ve(0x1401, 0x7777), "desconocido (30583)");
    // Las dos etiquetas a la vez: la del blanco y negro la nombra entera.
    let f = Metadatos::leer(&foto("FUJIFILM", &[(0x1401, V::U(0)), (0x1003, V::U(0x503))]), None).ficha();
    assert_eq!(f.ajustes_camara[0].valor, "ACROS+G FILTER");
    // Y con sólo la simulación no se dice de qué receta es: la comparten muchas.
    assert_eq!((f.ajustes_camara.len(), f.receta), (1, None));
}

#[test]
fn los_demas_valores_tambien() {
    let ve = |n: &[(u16, V)]| {
        let f = Metadatos::leer(&foto("FUJIFILM", n), None).ficha();
        f.ajustes_camara.iter().map(|a| format!("{}={}", a.menu, a.valor)).collect::<Vec<_>>().join(" | ")
    };
    assert_eq!(ve(&[(0x1047, V::I(vec![0])), (0x104c, V::U(0))]), "GRAIN EFFECT=OFF");
    assert_eq!(ve(&[(0x1047, V::I(vec![32]))]), "GRAIN EFFECT=WEAK");
    assert_eq!(
        ve(&[(0x1048, V::I(vec![64])), (0x104e, V::I(vec![32]))]),
        "COLOR CHROME EFFECT=STRONG | COLOR CHROME FX BLUE=WEAK"
    );
    assert_eq!(ve(&[(0x1041, V::I(vec![24]))]), "TONE CURVE: HIGHLIGHTS=-1.5");
    assert_eq!(
        ve(&[(0x1041, V::I(vec![-24])), (0x1040, V::I(vec![32]))]),
        "TONE CURVE: HIGHLIGHTS=+1.5 | TONE CURVE: SHADOWS=-2"
    );
    assert_eq!(ve(&[(0x1002, V::U(0)), (0x100a, V::I(vec![80, -100]))]), "WHITE BALANCE=AUTO | WB SHIFT=R +4, B -5");
    assert_eq!(ve(&[(0x1402, V::U(0))]), "DYNAMIC RANGE=AUTO");
    assert_eq!(ve(&[(0x1402, V::U(1)), (0x1403, V::U(400))]), "DYNAMIC RANGE=400%");
    assert_eq!(ve(&[(0x1443, V::U(1)), (0x1445, V::U(2))]), "D RANGE PRIORITY=STRONG");
    assert_eq!(
        ve(&[(0x1003, V::U(0xc0)), (0x1001, V::U(2)), (0x100e, V::U(0x2e0)), (0x100f, V::I(vec![-2000]))]),
        "COLOR=+3 | SHARPNESS=-2 | HIGH ISO NR=-4 | CLARITY=-2"
    );
}

#[test]
fn sin_esos_datos_no_dice_nada() {
    let otra = Metadatos::leer(&foto("Canon", &notas_de(&RECETAS[0])), None).ficha();
    let sin = Metadatos::leer(b"no es una foto", None).ficha();
    for f in [otra, sin, Metadatos::leer(&foto("FUJIFILM", &[]), None).ficha()] {
        assert!(f.ajustes_camara.is_empty() && f.receta.is_none(), "{f:?}");
    }
}

/// Un fichero roto no tumba la lectura, y si aun así dice una receta, es con las cuentas bien hechas.
#[test]
fn rota_no_se_cae_ni_inventa() {
    let buena = foto("FUJIFILM", &notas_de(&RECETAS[0]));
    let mira = |b: &[u8]| {
        let f = Metadatos::leer(b, None).ficha();
        let Some(q) = f.receta else { return };
        let r = RECETAS.iter().find(|r| r.id == q.id).unwrap();
        let de = |menu: &str| f.ajustes_camara.iter().find(|a| a.menu == menu).map(|a| a.valor.as_str());
        let iguales = r.ajustes.iter().filter(|a| de(a.menu) == Some(a.valor)).count();
        let distintos = r.ajustes.iter().filter(|a| de(a.menu).is_some_and(|v| v != a.valor)).count();
        assert!(q.cambia.len() == distintos && distintos <= 2 && iguales + distintos >= 8, "{q:?}");
        assert_eq!(de("FILM SIMULATION"), Some(r.ajustes[0].valor));
    };
    for n in 0..buena.len() {
        mira(&buena[..n]);
        for x in [0x01, 0x80, 0xff] {
            let mut b = buena.clone();
            b[n] ^= x;
            mira(&b);
        }
    }
}

/// La foto de prueba de la app: `srgb_q90.jpg` con las notas de «Eggers» y la claridad a 0. `CEDAR_REGENERAR_FOTO=1` la escribe.
#[test]
fn la_foto_de_prueba_es_esta() {
    let mut n = notas_de(&RECETAS[0]);
    cambia(&mut n, 0x100f, V::I(vec![0]));
    let datos = foto("FUJIFILM", &n);
    let en = |f: &str| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(f);
    let base = std::fs::read(en("srgb_q90.jpg")).unwrap();
    // Sin el fin de imagen de los datos ni el comienzo de la foto.
    let b = [&datos[..datos.len() - 2], &base[2..]].concat();
    if std::env::var_os("CEDAR_REGENERAR_FOTO").is_some() {
        std::fs::write(en("fuji_eggers.jpg"), &b).unwrap();
    }
    assert!(std::fs::read(en("fuji_eggers.jpg")).unwrap() == b, "fuji_eggers.jpg no es la que se escribe aquí");
    assert_eq!(Metadatos::leer(&b, None).ficha().receta.unwrap().cambia.len(), 1);
}
