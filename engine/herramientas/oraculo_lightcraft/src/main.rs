//! Escribe en la salida estándar la tabla del oráculo (DT037): el tamaño de salida de `Resize` en casos de los 8 modos y
//! el enfoque de salida de `output_sharpen` (8 bits) y `output_sharpen_deep` (16 bits) sobre unas imágenes fijas.
//! Todo determinista: los casos y las imágenes salen de bucles y de un generador congruencial con semilla fija.

use lightcraft_engine::export::{
    DeepImage, DeepSamples, ExportOptions, OutputSpace, Resize, ResizeMode, SharpenAmount, SharpenFor, builtin_presets,
    output_sharpen, output_sharpen_deep,
};
use lightcraft_raster::Rgba8;
use serde_json::{Value, json};

const MODOS: [(ResizeMode, &str); 8] = [
    (ResizeMode::LongEdge, "longEdge"),
    (ResizeMode::ShortEdge, "shortEdge"),
    (ResizeMode::Width, "width"),
    (ResizeMode::Height, "height"),
    (ResizeMode::WidthHeight, "widthHeight"),
    (ResizeMode::Dimensions, "dimensions"),
    (ResizeMode::Megapixels, "megapixels"),
    (ResizeMode::Percent, "percent"),
];
const DESTINOS: [(SharpenFor, &str); 4] = [
    (SharpenFor::None, "none"),
    (SharpenFor::Screen, "screen"),
    (SharpenFor::Matte, "matte"),
    (SharpenFor::Glossy, "glossy"),
];
const CANTIDADES: [(SharpenAmount, &str); 3] =
    [(SharpenAmount::Low, "low"), (SharpenAmount::Standard, "standard"), (SharpenAmount::High, "high")];

/// Generador congruencial (el de Numerical Recipes): sólo para que las imágenes tengan ruido reproducible.
struct Lcg(u32);
impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0 >> 8
    }
}

fn tamaños() -> Vec<Value> {
    let lados: [(f64, f64); 12] = [
        (1.0, 1.0),
        (240.0, 160.0),
        (160.0, 240.0),
        (6000.0, 4000.0),
        (4000.0, 6000.0),
        (3.0, 70_000.0),
        (100_000.0, 2.0),
        (1080.0, 1080.0),
        (8256.0, 5504.0),
        (37.0, 23.0),
        (0.0, 50.0),
        (65_535.0, 65_535.0),
    ];
    let valores: [f32; 11] = [0.0, 0.5, 1.0, 33.3, 50.0, 100.0, 1080.0, 2048.0, 4000.0, 20_000.0, 1e6];
    let altos: [u32; 4] = [0, 100, 2048, 70_000];
    let mut out = Vec::new();
    for &(w, h) in &lados {
        for &(modo, nombre) in &MODOS {
            for &value in &valores {
                for &height in &altos {
                    for dont_enlarge in [true, false] {
                        let r = Resize { mode: modo, value, height, dont_enlarge };
                        let (ow, oh) = r.apply(w, h);
                        out.push(json!({
                            "w": w, "h": h, "mode": nombre, "value": value, "height": height, "dont_enlarge": dont_enlarge,
                            "scale": r.scale(w, h), "out": [ow, oh],
                        }));
                    }
                }
            }
        }
    }
    out
}

/// Una imagen de `w × h` con un borde fuerte, un degradado y ruido, en valores de 0 a `max`.
fn imagen(w: usize, h: usize, max: f64, semilla: u32) -> Vec<[f64; 3]> {
    let mut g = Lcg(semilla);
    (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let borde = if x * 3 > w + y { 0.8 } else { 0.15 };
            let grad = y as f64 / h.max(1) as f64 * 0.2;
            let mut c = [0.0; 3];
            for (k, v) in c.iter_mut().enumerate() {
                let ruido = (g.next() % 1000) as f64 / 1000.0 * 0.12 - 0.06;
                *v = ((borde + grad + ruido + 0.03 * k as f64).clamp(0.0, 1.0) * max).round();
            }
            c
        })
        .collect()
}

fn enfoques() -> Value {
    let mut casos = Vec::new();
    for (w, h, semilla) in [(19usize, 13usize, 7u32), (2, 7, 11), (64, 3, 13)] {
        let i8 = imagen(w, h, 255.0, semilla);
        let i16 = imagen(w, h, 65_535.0, semilla + 1);
        let a8: Vec<[u8; 4]> =
            i8.iter().enumerate().map(|(i, p)| [p[0] as u8, p[1] as u8, p[2] as u8, (200 + i % 56) as u8]).collect();
        let a16: Vec<u16> = i16.iter().flat_map(|p| p.map(|v| v as u16)).collect();
        let mut salidas = Vec::new();
        for &(destino, nd) in &DESTINOS {
            for &(cantidad, nc) in &CANTIDADES {
                let mut img = Rgba8 { width: w, height: h, data: a8.clone() };
                output_sharpen(&mut img, destino, cantidad);
                let mut deep =
                    DeepImage { width: w, height: h, space: OutputSpace::Srgb, samples: DeepSamples::U16(a16.clone()) };
                output_sharpen_deep(&mut deep, destino, cantidad);
                let DeepSamples::U16(s16) = deep.samples else { unreachable!() };
                salidas.push(json!({
                    "for": nd, "amount": nc,
                    "rgba8": img.data.iter().flat_map(|p| p.to_vec()).collect::<Vec<u8>>(),
                    "rgb16": s16,
                }));
            }
        }
        casos.push(json!({
            "width": w, "height": h,
            "rgba8": a8.iter().flat_map(|p| p.to_vec()).collect::<Vec<u8>>(),
            "rgb16": a16,
            "salidas": salidas,
        }));
    }
    Value::Array(casos)
}

/// Los parámetros de `app.export` que se prueban como receta (DT038): las de fábrica, cada clave de una receta con valores
/// buenos y malos, combinaciones de tamaño y algunas claves de Lightcraft que una receta de CedarLabs no admite.
fn parametros() -> Vec<Value> {
    let mut v: Vec<Value> = builtin_presets().into_iter().map(|p| p.params).collect();
    let mut con = |extra: Value| {
        for formato in ["jpeg", "tiff"] {
            let mut p = json!({"format": formato, "colorSpace": "srgb"});
            for (k, x) in extra.as_object().expect("objeto") {
                p[k] = x.clone();
            }
            v.push(p);
        }
    };
    con(json!({}));
    // Formatos y alias.
    for f in ["jpg", "JPEG", "tif", "TIFF", "png", "webp", "original", "dng", "bmp", ""] {
        con(json!({"format": f}));
    }
    con(json!({"format": 7}));
    // Calidad.
    for q in [json!(1), json!(50), json!(100), json!(0), json!(101), json!(92.5), json!("92"), json!(null), json!(-3)] {
        con(json!({"quality": q}));
    }
    // Profundidad.
    for b in [json!(8), json!(16), json!(10), json!(32), json!(12), json!("16"), json!(null)] {
        con(json!({"bitDepth": b}));
    }
    // Espacio.
    for s in [
        "srgb",
        "sRGB",
        "displayP3",
        "p3",
        "Display P3",
        "adobeRgb",
        "Adobe RGB (1998)",
        "proPhoto",
        "ProPhoto RGB",
        "rec2020",
        "bt2020",
        "lab",
        "original",
        "",
    ] {
        con(json!({"colorSpace": s}));
    }
    con(json!({"colorSpace": null}));
    // Tamaño: una clave suelta, ancho y alto con y sin `fit`, «no ampliar», y el objeto `resize`.
    for k in ["longEdge", "shortEdge", "width", "height", "megapixels", "percent"] {
        for x in [json!(0), json!(1), json!(50.5), json!(2048), json!(70_000), json!(-1), json!("2048"), json!(2e9)] {
            con(json!({k: x}));
        }
        con(json!({k: 1200, "dontEnlarge": false}));
        con(json!({k: 1200, "dontEnlarge": true}));
        con(json!({k: 1200, "dontEnlarge": "no"}));
    }
    for fit in [json!(null), json!("dimensions"), json!("widthHeight"), json!("WIDTHHEIGHT"), json!("cover")] {
        con(json!({"width": 1080, "height": 1350, "fit": fit}));
        con(json!({"width": 1080, "height": 1350, "fit": fit, "dontEnlarge": false}));
    }
    con(json!({"longEdge": 1000, "shortEdge": 500}));
    con(json!({"longEdge": 0, "percent": 50}));
    con(json!({"megapixels": 2, "percent": 50}));
    con(json!({"width": 0, "height": 800}));
    for (_, m) in MODOS {
        con(json!({"resize": {"mode": m, "value": 1200, "height": 900}}));
        con(json!({"resize": {"mode": m, "value": 1200, "height": 900, "dontEnlarge": false}}));
        con(json!({"resize": {"mode": m, "value": 0}}));
    }
    con(json!({"resize": {"mode": "longEdge", "value": 1200, "dontEnlarge": false}, "dontEnlarge": true}));
    con(json!({"resize": {"mode": "longEdge", "value": 1200}, "longEdge": 500}));
    con(json!({"resize": {"mode": "longEdge"}}));
    con(json!({"resize": {"mode": "diagonal", "value": 100}}));
    con(json!({"resize": {"mode": "longEdge", "value": 100, "valor": 3}}));
    con(json!({"resize": 2048}));
    // Enfoque y metadatos.
    for s in ["none", "screen", "matte", "glossy", "Glossy", "x"] {
        con(json!({"sharpen": s}));
    }
    for s in ["low", "standard", "high", "HIGH", "max"] {
        con(json!({"sharpen": "screen", "sharpenAmount": s}));
    }
    for m in ["all", "allExceptCamera", "allexceptcamera", "copyright", "none", "some"] {
        con(json!({"metadata": m}));
        con(json!({"metadata": m, "removeLocation": true}));
    }
    con(json!({"removeLocation": "yes"}));
    // Derechos.
    for r in [
        json!({"creator": "Ana"}),
        json!({"copyright": "© Ana", "copyrightStatus": "copyrighted"}),
        json!({"copyrightStatus": "publicDomain"}),
        json!({"copyrightStatus": "public domain"}),
        json!({"copyrightStatus": "unknown"}),
        json!({"copyrightStatus": ""}),
        json!({"copyrightStatus": "libre"}),
        json!({"usageTerms": "Uso personal", "copyrightUrl": "https://example.org"}),
        json!({"creator": null}),
        json!({"creator": ""}),
        json!({}),
        json!({"autor": "Ana"}),
        json!({"creator": 3}),
        json!("Ana"),
    ] {
        con(json!({"rights": r.clone()}));
        con(json!({"rights": r, "metadata": "copyright"}));
    }
    con(json!({"rights": {"creator": "Ana"}, "metadata": "none"}));
    con(json!({"rights": {"creator": null}, "metadata": "none"}));
    // Claves que no son de una receta de CedarLabs, una mal escrita y nulos.
    for (k, x) in [
        ("naming", json!("{name}")),
        ("conflict", json!("skip")),
        ("ppi", json!(300)),
        ("subfolder", json!("web")),
        ("watermark", json!("© Ana")),
        ("hdr", json!(true)),
        ("tiffCompression", json!("lzw")),
        ("qualty", json!(90)),
        ("sharpen", json!(null)),
        ("metadata", json!(null)),
        ("rights", json!(null)),
    ] {
        con(json!({k: x}));
    }
    // Nombres, número de inicio, destino y subcarpeta (DT042): tipos, rangos, mayúsculas y fichas que CedarLabs no llena.
    for n in [
        json!("{name}-{seq:4}"),
        json!(""),
        json!("  "),
        json!(7),
        json!("{typo}"),
        json!("{rating}"),
        json!("a\u{0}b"),
    ] {
        con(json!({"naming": n}));
    }
    for s in [json!(0), json!(1), json!(999_999), json!(1_000_000), json!(-1), json!("5"), json!(2.5), json!(7)] {
        con(json!({"startNumber": s}));
    }
    for d in [
        json!("specificFolder"),
        json!("sameAsOriginal"),
        json!("SAMEASORIGINAL"),
        json!(" sameAsOriginal"),
        json!("junto"),
        json!(1),
    ] {
        con(json!({"destinationMode": d}));
    }
    for s in [
        json!(""),
        json!("web/{date:%Y}"),
        json!("../x"),
        json!("/abs//y/./z"),
        json!("a\\b:c"),
        json!(" x / y "),
        json!(3),
        json!("{album}"),
        json!("{camera}/{title}"),
    ] {
        con(json!({"subfolder": s}));
    }
    con(
        json!({"naming": "{date:%Y%m%d}_{seq}", "startNumber": 12, "destinationMode": "sameAsOriginal", "subfolder": "x"}),
    );
    v
}

/// Lo que Lightcraft hace con cada parámetro: si `validate` lo acepta y, si sí, lo que lee `from_json` de las opciones que
/// tiene una receta de CedarLabs.
fn recetas() -> Value {
    let fabrica: Vec<Value> =
        builtin_presets().into_iter().map(|p| json!({"name": p.name, "params": p.params})).collect();
    let casos: Vec<Value> = parametros()
        .into_iter()
        .map(|p| {
            let valida = ExportOptions::validate("oraculo", &p).is_ok();
            let opciones = valida.then(|| {
                let o = serde_json::to_value(ExportOptions::from_json(&p)).expect("json");
                let mut sel = serde_json::Map::new();
                for k in [
                    "format",
                    "quality",
                    "bitDepth",
                    "colorSpace",
                    "resize",
                    "sharpen",
                    "sharpenAmount",
                    "metadata",
                    "removeLocation",
                    "rights",
                    "naming",
                    "startNumber",
                    "destinationMode",
                    "subfolder",
                ] {
                    sel.insert(k.into(), o.get(k).cloned().unwrap_or(Value::Null));
                }
                Value::Object(sel)
            });
            json!({"params": p, "valida": valida, "opciones": opciones})
        })
        .collect();
    json!({
        "lightcraft": "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023",
        "generador": "engine/herramientas/oraculo_lightcraft (recetas)",
        "fabrica": fabrica,
        "casos": casos,
    })
}

/// Los nombres de los originales con los que se juzga el nombre de un fichero exportado (DT039): con varios puntos, sin
/// extensión, ocultos, sólo puntos, caracteres que un nombre no puede llevar, espacios, Unicode compuesto y descompuesto,
/// mayúsculas y nombres de dispositivo de Windows (la diferencia aprobada 6).
const NOMBRES: [&str; 26] = [
    "IMG_0001.CR2",
    "DSC_0815.NEF",
    "foto.tif",
    "foto.final.tif",
    "noext",
    ".oculto.tif",
    ".tif",
    "...tif",
    "..",
    "a:b.tif",
    "a*b?c.jpg",
    "\"Hola\" <y> |adiós|.png",
    "dos\nlíneas\tcon tab.tif",
    " espacio .tif",
    "fin.",
    "Caf\u{e9}.tif",
    "Cafe\u{301}.tif",
    "Φως.dng",
    "ΦΩΣ.DNG",
    "CON.tif",
    "con.notas.tif",
    "LPT1.jpg",
    "carrete 3 - 12.tiff",
    "x.TIF",
    "sin extensión.",
    "a\\b.tif",
];

/// El nombre que pone Lightcraft al fichero exportado de cada original, con el nombre por defecto (`{name}`), en JPEG y en
/// TIFF.
fn nombres() -> Value {
    use lightcraft_catalog::{Photo, PhotoId, Source};
    use lightcraft_engine::export::ExportFormat;
    let casos: Vec<Value> = NOMBRES
        .iter()
        .map(|n| {
            let p = Photo::new(PhotoId(1), Source::Demo { scene: 0 }, n, "", 1, 1, "2026-01-01T00:00:00");
            let con = |format| ExportOptions { format, ..Default::default() }.file_name_for(&p, 1);
            json!({"original": n, "jpeg": con(ExportFormat::Jpeg), "tiff": con(ExportFormat::Tiff)})
        })
        .collect();
    json!({
        "lightcraft": "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023",
        "generador": "engine/herramientas/oraculo_lightcraft (nombres)",
        "casos": casos,
    })
}

/// Una foto con la que se juzgan las plantillas (DT042): su ruta, su fecha (de captura, o la de importación si no hay) y
/// los metadatos que llenan las fichas.
struct FotoPlantilla {
    path: &'static str,
    captured: Option<&'static str>,
    imported: &'static str,
    camera: &'static str,
    lens: &'static str,
    iso: Option<u32>,
    title: &'static str,
    creator: &'static str,
}

/// Fotos con lo que rompe un nombre: separadores y reservados en los metadatos, puntos delante, nombres de dispositivo de
/// Windows, Unicode, fechas con precisión de mes y con zona, sin carpeta, sin fecha de captura y un título de 300 bytes.
fn fotos_plantillas() -> Vec<FotoPlantilla> {
    let f = |path, captured, camera, lens, iso, title, creator| FotoPlantilla {
        path,
        captured,
        imported: "2026-12-18T10:20:30",
        camera,
        lens,
        iso,
        title,
        creator,
    };
    let largo: &'static str = Box::leak(format!("{} fin", "palabra larga ".repeat(22)).into_boxed_str());
    vec![
        f(
            "/Volumes/Fotos/Viaje 2026/IMG_0042.CR3",
            Some("2026-01-14T05:58:48"),
            "Canon EOS R5",
            "RF24-70mm F2.8 L IS USM",
            Some(400),
            "Puesta de sol",
            "Ana Pérez",
        ),
        f("/Users/x/Carretes/Carrete 12/scan 007.tif", None, "Nikon SUPER COOLSCAN 5000 ED", "", None, "", ""),
        f(
            "/a/.ocultos/...oculto.tif",
            Some("1999-07-04T23:59:59+02:00"),
            "AF-S/DX",
            "Φως 50",
            Some(3200),
            "a/b: c? <d> |e| \"f\" *g*",
            ".",
        ),
        f("/x/CON/CON.tif", Some("2026-02"), "lpt1", "aux", Some(100), "CON", "nul.notas"),
        f("/x/y/largo.tif", Some("2026-03-01T12:00:00.250Z"), "", "", None, largo, "  espacios  "),
        f("noext", None, "", "", None, "...y después", ""),
        f("/x/Cafe\u{301}/Cafe\u{301}.tif", Some("2026-05-17T08:09:10"), "Ñandú Cam", "", Some(0), "Ñandú", "Zoë"),
    ]
}

fn foto_lightcraft(i: usize, f: &FotoPlantilla) -> lightcraft_catalog::Photo {
    use lightcraft_catalog::{Photo, PhotoId, Source};
    let nombre = f.path.rsplit('/').next().unwrap_or(f.path);
    let mut p = Photo::new(PhotoId(i as u64 + 1), Source::File { path: f.path.into() }, nombre, "", 1, 1, f.imported);
    p.captured = f.captured.map(str::to_string);
    p.meta.camera = f.camera.into();
    p.meta.lens = f.lens.into();
    p.meta.iso = f.iso;
    p.meta.title = f.title.into();
    p.meta.creator = f.creator.into();
    p
}

/// Las plantillas de nombre: las fichas de `craft-naming` con y sin argumento, mayúsculas y espacios, separadores, puntos y
/// llaves sueltas; las que dejan una ficha sin llenar (`{typo}`, `{rating}`, `{hour}`) son para la diferencia 1 de DT042.
const PLANTILLAS_NOMBRE: [&str; 34] = [
    "{name}",
    "",
    "   ",
    "{name}-{seq}",
    "{seq:4}_{name}",
    "{n:1}{n:9}{n:0}",
    "{seq:12}",
    "{seq:x}",
    "{date}",
    "{date:%Y-%m-%d_%H%M%S}",
    "{date:%B %b %y %%}",
    "{folder}/{name}",
    "{camera} {lens} ISO{iso}",
    "{title}",
    "{creator}",
    "{ext}",
    "{num}",
    "{NAME}",
    "{ Name }",
    "{filename}",
    ".{title}",
    "{title}.{ext}",
    "a{b",
    "x}y",
    "{date:%Y/%m}",
    "...",
    "{iso}{iso}",
    "{creator}{title}",
    " {name} ",
    "{name}.",
    "{typo}",
    "{rating}",
    "{hour}",
    "{name}{album}",
];

/// Las plantillas de subcarpeta: las de nombre que cuentan en una carpeta, `{date}` y `{hour}` a secas (la hora del lote),
/// niveles vacíos, `.` y `..`, rutas absolutas, puntos delante, un formato de fecha con `/` y prefijos sin cerrar.
const PLANTILLAS_SUBCARPETA: [&str; 32] = [
    "",
    "web",
    "a/b",
    "../x",
    "/abs//y/./z",
    "a\\b:c",
    "{date}",
    "{hour}",
    "{date}_{hour}",
    "{date:%Y}/{date:%m}",
    "{date:%Y/%m}",
    "{camera}/{title}",
    ".archivo-{date:%Y}",
    "{title}",
    "{creator}",
    "{folder}/{seq:3}",
    "{seq}",
    "{name}",
    "{num}",
    "{iso}",
    "{lens}",
    "  {title}  /  x ",
    "a//b",
    "{date:%Y/{title}",
    "x/{title}/y",
    "{ext}",
    "{date:%Y/}",
    "{date:%Y/}}",
    "{camera}{lens}",
    "{name}/..",
    "{typo}",
    "{rating}",
];

/// Los nombres y las subcarpetas de Lightcraft para cada foto, plantilla, número de inicio y posición en el lote, con y sin
/// el creador de la receta (que también llena `{creator}`). La subcarpeta sale de `prepare_batch` (su `subfolder_for` no es
/// público), con el formato `Original` para que no abra los ficheros, y con la hora del lote: se repite hasta que el minuto
/// es el mismo antes y después, y se apunta.
fn plantillas() -> Value {
    use lightcraft_catalog::Op;
    use lightcraft_engine::export::{ExportFormat, RightsOverride, prepare_batch};
    let fotos = fotos_plantillas();
    let creador = |c: bool| {
        c.then(|| Box::new(RightsOverride { creator: Some(" María / López ".into()), ..Default::default() }))
    };
    let mut nombres = Vec::new();
    let mut k = 0usize;
    for (i, f) in fotos.iter().enumerate() {
        let p = foto_lightcraft(i, f);
        for t in PLANTILLAS_NOMBRE {
            for (inicio, seq) in [(1u32, 1usize), (7, 12), (0, 1000), (999_999, 2)] {
                for c in [false, true] {
                    if c && !t.contains("creator") {
                        continue;
                    }
                    let (format, ext) =
                        if k % 2 == 0 { (ExportFormat::Jpeg, "jpeg") } else { (ExportFormat::Tiff, "tiff") };
                    k += 1;
                    let o = ExportOptions {
                        format,
                        naming: t.into(),
                        start_number: inicio,
                        rights: creador(c),
                        ..Default::default()
                    };
                    nombres.push(json!({
                        "foto": i, "plantilla": t, "inicio": inicio, "seq": seq, "creador": c, "formato": ext,
                        "nombre": o.file_name_for(&p, seq),
                    }));
                }
            }
        }
    }
    let ahora = |s: &lightcraft_engine::Session| {
        let _ = s;
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        lightcraft_engine::import::local_civil(secs)[..16].to_string()
    };
    let mut s = lightcraft_engine::Session::new();
    let mut ids = Vec::new();
    for (i, f) in fotos.iter().enumerate() {
        let p = foto_lightcraft(i, f);
        ids.push(p.id);
        s.catalog.apply(Op::AddPhoto { photo: Box::new(p) }).expect("añadir la foto");
    }
    let (subcarpetas, hora) = loop {
        let antes = ahora(&s);
        let mut v = Vec::new();
        for t in PLANTILLAS_SUBCARPETA {
            for inicio in [1u32, 7, 0] {
                for c in [false, true] {
                    if c && !t.contains("creator") {
                        continue;
                    }
                    let o = ExportOptions {
                        format: ExportFormat::Original,
                        subfolder: t.into(),
                        start_number: inicio,
                        rights: creador(c),
                        ..Default::default()
                    };
                    let hechas = prepare_batch(&mut s, &ids, &o).expect("prepare_batch");
                    let carpetas: Vec<&str> = hechas.iter().map(|h| h.subfolder.as_str()).collect();
                    v.push(json!({"plantilla": t, "inicio": inicio, "creador": c, "subcarpetas": carpetas}));
                }
            }
        }
        if ahora(&s) == antes {
            break (v, antes);
        }
    };
    let fotos: Vec<Value> = fotos
        .iter()
        .map(|f| {
            json!({
                "path": f.path, "captured": f.captured, "imported": f.imported, "camera": f.camera, "lens": f.lens,
                "iso": f.iso, "title": f.title, "creator": f.creator,
            })
        })
        .collect();
    json!({
        "lightcraft": "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023",
        "generador": "engine/herramientas/oraculo_lightcraft (plantillas)",
        "creador": " María / López ",
        "hora_del_lote": hora,
        "fotos": fotos,
        "nombres": nombres,
        "subcarpetas": subcarpetas,
    })
}

/// Generador determinista (xorshift64) para las secuencias de recorte: la tabla lleva las órdenes, así que CedarLabs no
/// necesita reproducir el sorteo.
struct Sorteo(u64);

impl Sorteo {
    fn sig(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn unif(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * (self.sig() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn entre(&mut self, n: usize) -> usize {
        (self.sig() % n as u64) as usize
    }
    /// Una coordenada normalizada, también algo fuera de la foto, con 4 decimales.
    fn coord(&mut self) -> f64 {
        (self.unif(-0.3, 1.3) * 1e4).round() / 1e4
    }
    fn angulo(&mut self) -> f64 {
        (self.unif(-55.0, 55.0) * 100.0).round() / 100.0
    }
}

const ASAS: [&str; 9] = ["topLeft", "topRight", "bottomRight", "bottomLeft", "top", "right", "bottom", "left", "move"];
const PROPORCIONES: [&str; 14] = [
    "original", "free", "current", "toggle", "1x1", "4x5", "8.5x11", "5x7", "2x3", "4x3", "16x9", "16x10", "3x", "0x5",
];

/// Una orden de recorte al azar, con parámetros buenos y malos (los malos, para ver que los dos los rechazan).
fn orden_recorte(r: &mut Sorteo) -> (&'static str, Value) {
    match r.entre(16) {
        0 | 1 => {
            let rect = json!([r.coord(), r.coord(), r.coord(), r.coord()]);
            match r.entre(5) {
                0 => ("crop.set", json!({"rect": rect})),
                1 => ("crop.set", json!({"angle": r.angulo()})),
                2 => ("crop.set", json!({"rect": rect, "angle": r.angulo()})),
                3 => ("crop.set", json!({"rect": [0.2, 0.2, 0.2 + r.unif(0.0, 0.03), 0.9]})),
                _ => ("crop.set", json!({"rect": [0.1, 0.2, 0.3]})),
            }
        }
        2..=4 => {
            let asa = if r.entre(2) == 0 { json!(ASAS[r.entre(9)]) } else { json!(r.entre(10)) };
            let mut p = json!({"handle": asa, "from": [r.coord(), r.coord()], "to": [r.coord(), r.coord()]});
            if r.entre(3) == 0 {
                p["keepRatio"] = json!(true);
            }
            if r.entre(5) == 0 {
                p["start"] = json!([r.coord(), r.coord(), r.coord(), r.coord()]);
            }
            ("crop.drag", p)
        }
        5 | 6 => {
            let mut p = json!({"from": [r.coord(), r.coord()], "to": [r.coord(), r.coord()]});
            if r.entre(3) == 0 {
                p["keepRatio"] = json!(true);
            }
            ("crop.box", p)
        }
        7..=9 => {
            let mut p = json!({"angle": r.angulo()});
            match r.entre(4) {
                0 => {
                    let (x0, y0) = (r.unif(0.0, 0.5), r.unif(0.0, 0.5));
                    let (x1, y1) = (x0 + r.unif(0.01, 0.5), y0 + r.unif(0.01, 0.5));
                    let q = |v: f64| (v * 1e4).round() / 1e4;
                    p["from"] = json!({"rect": [q(x0), q(y0), q(x1), q(y1)], "angle": r.angulo()});
                }
                1 if r.entre(3) == 0 => p["from"] = json!({"rect": [0.5, 0.5, 0.4, 0.6], "angle": 3}),
                _ => {}
            }
            ("crop.straighten", p)
        }
        10 | 11 => {
            let mut p = match r.entre(4) {
                0 => {
                    let par = [r.unif(0.02, 30.0), r.unif(0.02, 30.0)].map(|v| (v * 100.0).round() / 100.0);
                    json!({"aspect": par})
                }
                _ => json!({"aspect": PROPORCIONES[r.entre(14)]}),
            };
            match r.entre(6) {
                0 => p["orientation"] = json!("crop"),
                1 => p["orientation"] = json!("given"),
                2 if r.entre(4) == 0 => p["orientation"] = json!("sideways"),
                _ => {}
            }
            ("crop.aspect", p)
        }
        12 => ("crop.rotateAspect", json!({})),
        13 => (["photo.rotateLeft", "photo.rotateRight"][r.entre(2)], json!({})),
        14 => (["photo.flipHorizontal", "photo.flipVertical"][r.entre(2)], json!({})),
        _ => ("crop.reset", json!({})),
    }
}

/// Lo que se compara de un revelado: el recorte, la orientación, la geometría y las reparaciones que giran con la foto.
fn estado_recorte(d: &lightcraft_develop::DevelopSettings) -> Value {
    json!({
        "crop": d.crop, "orientation": d.orientation, "geometry": d.geometry,
        "masks": d.masks, "spots": d.spots, "red_eye": d.red_eye,
    })
}

/// El recorte (I13.5, G1, DT044): secuencias de órdenes `crop.*` y `photo.rotate*`/`flip*` en una `Session` de Lightcraft
/// con una foto de cada tamaño y estado inicial, y el recorte, la orientación y la geometría tras cada orden.
fn recorte() -> Value {
    use lightcraft_catalog::{Op, Photo, Source};
    let tamaños = [(3000u32, 2000u32), (2000, 3000), (4000, 4000), (6000, 1000), (1200, 1801), (37, 4000)];
    let iniciales = [
        json!({}),
        json!({"orientation": "Rotate90"}),
        json!({"orientation": "Rotate270", "crop": {"flip_h": true}}),
        json!({"crop": {"aspect": [300, 200]}}),
        json!({"crop": {"geometry": {"rect": {"x0": 0.1, "y0": 0.15, "x1": 0.7, "y1": 0.8}, "angle": 12.5}}}),
        json!({"geometry": {"constrain_crop": true, "rotate": 7.5}}),
        json!({"orientation": "Rotate90", "geometry": {"constrain_crop": true, "vertical": 20.0, "scale": 90.0}}),
        json!({"crop": {"geometry": {"rect": {"x0": 0.4, "y0": 0.4, "x1": 0.405, "y1": 0.41}, "angle": 0.0}}}),
        // las reparaciones giran con la foto: una máscara del marco corregido (antigua) y otra sobre la foto, un punto de
        // clonar y un ojo rojo, con perspectiva para que los dos marcos no coincidan
        json!({
            "geometry": {"vertical": 15.0},
            "masks": [
                {"id": 1, "components": [{"shape": {"kind": "linear", "start": {"x": 0.1, "y": 0.2}, "end": {"x": 0.6, "y": 0.9}}}],
                 "adjust": {"exposure": 0.5}},
                {"id": 2, "components": [{"shape": {"kind": "linear", "start": {"x": 0.7, "y": 0.1}, "end": {"x": 0.2, "y": 0.4}}}],
                 "adjust": {"exposure": -0.5}, "on_photo": true},
            ],
            "spots": [{"mode": "clone", "points": [{"x": 0.25, "y": 0.35}], "source_offset": {"x": 0.1, "y": -0.05}}],
            "red_eye": [{"center": {"x": 0.6, "y": 0.3}, "rx": 0.02, "ry": 0.015, "pupil_size": 50.0, "darken": 50.0, "pet": false}],
        }),
        // en dos pasos: «Restringir al recorte» se enciende a la vez que se cambia el recorte (lo reencaja igual)
        json!([
            {"geometry": {"rotate": 6.0}},
            {"geometry": {"rotate": 6.0, "constrain_crop": true},
             "crop": {"geometry": {"rect": {"x0": 0.0, "y0": 0.0, "x1": 0.9, "y1": 0.8}, "angle": 0.0}}},
        ]),
        json!({
            "orientation": "Rotate90",
            "geometry": {"constrain_crop": true, "horizontal": -12.0},
            "masks": [{"id": 3, "components": [{"shape": {"kind": "linear", "start": {"x": 0.5, "y": 0.0}, "end": {"x": 0.5, "y": 1.0}}}]}],
        }),
    ];
    let mut r = Sorteo(0x5eed_cedf_1a85_0001);
    let mut casos = Vec::new();
    for (ancho, alto) in tamaños {
        for inicial in &iniciales {
            for _ in 0..8 {
                let mut s = lightcraft_engine::Session::new();
                let id = s.catalog.alloc_photo_id();
                let p = Photo::new(id, Source::Demo { scene: 0 }, "LC.JPG", "JPEG", ancho, alto, "2026-12-18T00:00:00");
                s.catalog.apply(Op::AddPhoto { photo: Box::new(p) }).expect("foto");
                s.selection = lightcraft_engine::Selection::single(id);
                // un estado inicial es un revelado entero, o varios guardados uno tras otro
                let pasos_iniciales = inicial.as_array().cloned().unwrap_or_else(|| vec![inicial.clone()]);
                for v in pasos_iniciales {
                    let d: lightcraft_develop::DevelopSettings = serde_json::from_value(v).expect("inicial");
                    s.set_develop(id, d, "Inicial").expect("inicial");
                }
                let estado0 = estado_recorte(&s.develop_of(id).expect("revelado"));
                let mut pasos = Vec::new();
                for _ in 0..1 + r.entre(6) {
                    let (orden, p) = orden_recorte(&mut r);
                    // los parámetros, por el mismo texto que leerá CedarLabs
                    let p: Value = serde_json::from_str(&p.to_string()).expect("json");
                    let error = s.execute(orden, &p).is_err();
                    let estado = estado_recorte(&s.develop_of(id).expect("revelado"));
                    pasos.push(json!({"orden": orden, "params": p, "error": error, "estado": estado}));
                }
                casos.push(
                    json!({"ancho": ancho, "alto": alto, "inicial": inicial, "estado0": estado0, "pasos": pasos}),
                );
            }
        }
    }
    json!({
        "lightcraft": "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023",
        "generador": "engine/herramientas/oraculo_lightcraft recorte",
        "casos": casos,
    })
}

/// Una forma de máscara al azar para `mask.add` y `mask.addComponent` (las cinco que se dibujan a mano), a menudo con
/// parámetros que faltan (toman el valor de Lightcraft) y alguna que no existe.
fn forma_mascara(r: &mut Sorteo) -> Value {
    let q = |v: f64| (v * 1e4).round() / 1e4;
    let mut p = match r.entre(11) {
        0 | 1 => json!({"kind": "linear", "start": [r.coord(), r.coord()], "end": [r.coord(), r.coord()]}),
        2 => json!({"kind": "linear"}),
        3 | 4 => {
            json!({"kind": "radial", "center": [r.coord(), r.coord()], "rx": q(r.unif(0.0, 0.6)), "ry": q(r.unif(0.0, 0.6)),
            "angle": r.angulo(), "feather": q(r.unif(-5.0, 110.0)), "invert": r.entre(2) == 0})
        }
        5 => json!({"kind": "radial", "center": "medio"}),
        6 => json!({"kind": "brush"}),
        7 => {
            json!({"kind": "luminanceRange", "lo": q(r.unif(-0.2, 1.2)), "hi": q(r.unif(-0.2, 1.2)), "loFeather": q(r.unif(0.0, 0.5)),
            "hiFeather": q(r.unif(0.0, 0.5))})
        }
        8 => {
            let n = if r.entre(15) == 0 { 70 } else { r.entre(4) };
            let m: Vec<Value> =
                (0..n).map(|_| json!([q(r.unif(0.0, 1.0)), q(r.unif(-0.3, 0.3)), q(r.unif(-0.3, 0.3))])).collect();
            json!({"kind": "colorRange", "samples": m, "refine": q(r.unif(0.0, 100.0))})
        }
        9 => json!({}),
        _ => json!({"kind": "triangulo"}),
    };
    if r.entre(5) == 0 {
        p["name"] = json!("Cielo");
    }
    p
}

/// La forma entera de `mask.update`, como la escribe el documento (o rota).
fn forma_entera(r: &mut Sorteo) -> Value {
    let q = |v: f64| (v * 1e4).round() / 1e4;
    let mut pt = || json!({"x": r.coord(), "y": r.coord()});
    let (a, b) = (pt(), pt());
    match r.entre(7) {
        0 | 1 => json!({"kind": "linear", "start": a, "end": b}),
        2 | 3 => {
            json!({"kind": "radial", "center": a, "rx": q(r.unif(0.0, 0.6)), "ry": q(r.unif(0.0, 0.6)), "angle": r.angulo(),
            "feather": 50.0, "invert": false})
        }
        4 => {
            json!({"kind": "luminanceRange", "lo": 0.2, "hi": q(r.unif(0.2, 1.0)), "lo_feather": 0.1, "hi_feather": 0.1})
        }
        5 => json!({"kind": "brush", "strokes": [{"points": [a, b], "size": 0.05, "erase": true}]}),
        _ => json!({"kind": "radial", "center": a}),
    }
}

/// Una orden de máscaras al azar (T069, M1), con parámetros buenos y malos; `hay`, los números de las máscaras de la foto
/// (sin ellos, casi todas las órdenes serían un «no hay esa máscara» y la tabla juzgaría poco).
fn orden_mascara(r: &mut Sorteo, hay: &[u32]) -> (&'static str, Value) {
    let una = |r: &mut Sorteo| {
        if hay.is_empty() || r.entre(8) == 0 { json!(r.entre(6)) } else { json!(hay[r.entre(hay.len())]) }
    };
    let q = |v: f64| (v * 1e4).round() / 1e4;
    let (orden, mut p) = match r.entre(26) {
        0..=3 => ("mask.add", forma_mascara(r)),
        4 | 5 => {
            let mut p = forma_mascara(r);
            match r.entre(5) {
                0 => {}
                1 => p["op"] = json!("xor"),
                n => p["op"] = json!(["add", "subtract", "intersect"][n - 2]),
            }
            if r.entre(3) == 0 {
                p["invert"] = json!(true);
            }
            ("mask.addComponent", p)
        }
        6..=9 => {
            let n = r.entre(5);
            let mut p = json!({"points": (0..n).map(|_| json!([r.coord(), r.coord()])).collect::<Vec<_>>()});
            for (k, a, b) in
                [("size", 0.0, 0.2), ("feather", -5.0, 110.0), ("flow", 0.0, 100.0), ("density", 0.0, 100.0)]
            {
                if r.entre(2) == 0 {
                    p[k] = json!(q(r.unif(a, b)));
                }
            }
            // `connect` parte la recta en hasta 64 trozos: pocas, que la tabla no pese
            for (k, de) in [("erase", 3), ("autoMask", 3), ("connect", 5), ("continue", 3)] {
                if r.entre(de) == 0 {
                    p[k] = json!(true);
                }
            }
            match r.entre(9) {
                0 | 4 | 5 => p["pressure"] = json!((0..n).map(|_| q(r.unif(-0.2, 1.2))).collect::<Vec<_>>()),
                1 => p["pressure"] = json!([0.5]),
                2 if r.entre(3) == 0 => p["pressure"] = json!(["fuerte"]),
                3 if r.entre(3) == 0 => p = json!({}),
                _ => {}
            }
            ("mask.brushStroke", p)
        }
        10 | 11 => {
            let mut p = json!({"shape": forma_entera(r)});
            if r.entre(2) == 0 {
                p["component"] = json!([0, 0, 0, 1, 2][r.entre(5)]);
            }
            ("mask.update", p)
        }
        12 => ("mask.refine", json!({"value": q(r.unif(-20.0, 130.0))})),
        13..=15 => {
            const LOCALES: [&str; 21] = [
                "exposure",
                "contrast",
                "highlights",
                "shadows",
                "whites",
                "blacks",
                "temp",
                "tint",
                "texture",
                "clarity",
                "dehaze",
                "hue",
                "saturation",
                "sharpness",
                "noise",
                "moire",
                "defringe",
                "color_hue",
                "color_sat",
                "amount",
                "lens_blur",
            ];
            let mut v = json!({});
            for _ in 0..1 + r.entre(3) {
                v[LOCALES[r.entre(21)]] = json!(q(r.unif(-250.0, 400.0)));
            }
            match r.entre(8) {
                0 => ("mask.adjust", json!({"values": {"exposure": "mucha"}})),
                1 if r.entre(2) == 0 => ("mask.adjust", json!({})),
                _ => ("mask.adjust", json!({"values": v})),
            }
        }
        16 => ("mask.select", json!({"id": if r.entre(8) == 0 { Value::Null } else { una(r) }})),
        17 => ("mask.delete", json!({})),
        18 if r.entre(2) == 0 => ("mask.deleteAll", json!({})),
        18 | 19 => ("mask.rename", if r.entre(4) == 0 { json!({}) } else { json!({"name": "  Cara "}) }),
        20 => ("mask.invert", json!({})),
        21 => ("mask.visible", if r.entre(2) == 0 { json!({}) } else { json!({"visible": r.entre(2) == 0}) }),
        22 => ("mask.duplicate", if r.entre(2) == 0 { json!({}) } else { json!({"invert": true}) }),
        23 | 24 => {
            let mut p = json!({"component": ([0, 0, 0, 1, 2][r.entre(5)]), "action": (["invert", "duplicate", "delete", "rename", "op", "borrar"][r.entre(6)])});
            if r.entre(2) == 0 {
                p["name"] = json!(["  ", " Nariz "][r.entre(2)]);
            }
            if r.entre(3) > 0 {
                p["op"] = json!(["add", "subtract", "intersect", "xor"][if r.entre(8) == 0 { 3 } else { r.entre(3) }]);
            }
            if r.entre(12) == 0 {
                p["component"] = Value::Null;
            }
            ("mask.component", p)
        }
        _ => (
            "mask.move",
            [json!({"to": r.entre(5)}), json!({"delta": r.entre(5) as i64 - 2}), json!({})][r.entre(3)].clone(),
        ),
    };
    // a veces, la máscara por su número (también una que no está, o un número roto) en vez de la elegida
    if orden != "mask.select" && orden != "mask.add" && orden != "mask.deleteAll" && r.entre(4) == 0 {
        p["id"] = match r.entre(12) {
            0 => json!(-1),
            1 => json!("una"),
            2 => Value::Null,
            _ => una(r),
        };
    }
    (orden, p)
}

/// Lo que se compara tras una orden de máscaras: ellas, la elegida, el foco del desenfoque (que sigue a la suya) y el recorte.
fn estado_mascaras(d: &lightcraft_develop::DevelopSettings, activa: Option<u32>) -> Value {
    json!({"masks": d.masks, "activa": activa, "foco": d.lens_blur.focus_mask, "crop": d.crop})
}

/// Las máscaras (T069, M1): secuencias de órdenes `mask.*` en una `Session` de Lightcraft, y su estado tras cada una.
fn mascaras() -> Value {
    use lightcraft_catalog::{Op, Photo, Source};
    let lineal = |id: u32, sobre: bool| {
        json!({"id": id, "name": format!("Mask {id}"), "on_photo": sobre, "adjust": {"exposure": 0.5},
            "components": [{"shape": {"kind": "linear", "start": {"x": 0.1, "y": 0.2}, "end": {"x": 0.6, "y": 0.9}}}]})
    };
    let iniciales = [
        json!({}),
        json!({"orientation": "Rotate90", "crop": {"flip_h": true}}),
        json!({"geometry": {"vertical": 15.0}, "masks": [lineal(1, false), lineal(4, true)], "lens_blur": {"focus_mask": 4}}),
        json!({"geometry": {"constrain_crop": true, "rotate": 7.5}, "masks": [lineal(2, true), lineal(u32::MAX, true)]}),
        // el foco del desenfoque, en una máscara que ya no está y cuyo número se llevará la siguiente
        json!({"masks": [lineal(4, true)], "lens_blur": {"focus_mask": 5}}),
    ];
    let mut r = Sorteo(0x5eed_cedf_4a5c_0069);
    let mut casos = Vec::new();
    for (ancho, alto) in [(3000u32, 2000u32), (2000, 3000), (4000, 4000)] {
        for inicial in &iniciales {
            for _ in 0..36 {
                let mut s = lightcraft_engine::Session::new();
                let id = s.catalog.alloc_photo_id();
                let p = Photo::new(id, Source::Demo { scene: 0 }, "LC.JPG", "JPEG", ancho, alto, "2026-12-23T00:00:00");
                s.catalog.apply(Op::AddPhoto { photo: Box::new(p) }).expect("foto");
                s.selection = lightcraft_engine::Selection::single(id);
                let d: lightcraft_develop::DevelopSettings = serde_json::from_value(inicial.clone()).expect("inicial");
                s.set_develop(id, d, "Inicial").expect("inicial");
                let estado0 = estado_mascaras(&s.develop_of(id).expect("revelado"), s.active_mask);
                let (mut pasos, mut previo) = (Vec::new(), estado0.clone());
                for _ in 0..2 + r.entre(9) {
                    let hay: Vec<u32> = s.develop_of(id).expect("revelado").masks.iter().map(|m| m.id).collect();
                    // con la foto sin máscaras, casi siempre se empieza por crear una
                    let (orden, p) = if hay.is_empty() && r.entre(4) > 0 {
                        ("mask.add", forma_mascara(&mut r))
                    } else {
                        orden_mascara(&mut r, &hay)
                    };
                    let p: Value = serde_json::from_str(&p.to_string()).expect("json");
                    let error = s.execute(orden, &p).is_err();
                    let estado = estado_mascaras(&s.develop_of(id).expect("revelado"), s.active_mask);
                    let mut paso = json!({"orden": orden, "params": p, "error": error});
                    // sin `estado`: sigue el de antes (la mitad de la tabla sería repetida)
                    if estado != previo {
                        paso["estado"] = estado.clone();
                        previo = estado;
                    }
                    pasos.push(paso);
                }
                casos.push(
                    json!({"ancho": ancho, "alto": alto, "inicial": inicial, "estado0": estado0, "pasos": pasos}),
                );
            }
        }
    }
    json!({
        "lightcraft": "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023",
        "generador": "engine/herramientas/oraculo_lightcraft mascaras",
        "casos": casos,
    })
}

/// Una orden de los deslizadores de «Geometría» y «Óptica» (G4, T034): un `develop.set` dentro de su rango, encender o
/// apagar «Restringir al recorte» (`develop.merge`), o una orden de recorte que lo pone a prueba.
fn orden_deslizador(r: &mut Sorteo) -> (&'static str, Value) {
    const CONTROLES: [(&str, f64, f64); 9] = [
        // la óptica también deforma (T034): `optics.distortion` reencaja el recorte restringido; el viñeteo, no
        ("optics.distortion", -100.0, 100.0),
        ("optics.vignetting", -100.0, 100.0),
        ("geometry.vertical", -100.0, 100.0),
        ("geometry.horizontal", -100.0, 100.0),
        ("geometry.rotate", -10.0, 10.0),
        ("geometry.aspect", -100.0, 100.0),
        ("geometry.scale", 50.0, 150.0),
        ("geometry.offsetX", -100.0, 100.0),
        ("geometry.offsetY", -100.0, 100.0),
    ];
    match r.entre(10) {
        0..=5 => {
            let (id, a, b) = CONTROLES[r.entre(CONTROLES.len())];
            ("develop.set", json!({"control": id, "value": (r.unif(a, b) * 10.0).round() / 10.0}))
        }
        6 | 7 => ("develop.merge", json!({"settings": {"geometry": {"constrain_crop": r.entre(3) != 0}}})),
        8 => ("crop.straighten", json!({"angle": (r.unif(-20.0, 20.0) * 100.0).round() / 100.0})),
        _ => {
            let (x0, y0) = (r.unif(0.0, 0.4), r.unif(0.0, 0.4));
            let q = |v: f64| (v * 1e4).round() / 1e4;
            ("crop.set", json!({"rect": [q(x0), q(y0), q(x0 + r.unif(0.2, 0.6)), q(y0 + r.unif(0.2, 0.6))]}))
        }
    }
}

/// G4: los deslizadores de «Geometría» y «Restringir al recorte» en su `Session` (sin píxeles): secuencias de órdenes y
/// el recorte y la geometría tras cada una, para juzgar que en CedarLabs pasan por lo mismo que su `set_develop`.
fn deslizadores() -> Vec<Value> {
    secuencias(0x5eed_cedf_1a85_0004, orden_deslizador)
}

/// T034: la perspectiva guiada (`geometry.guides`), con líneas de más, añadidas, repetidas y mal escritas, mezclada con lo
/// que ya tiene su oráculo.
fn orden_guiada(r: &mut Sorteo) -> (&'static str, Value) {
    if r.entre(3) == 0 {
        return orden_deslizador(r);
    }
    let q = |v: f64| (v * 1e4).round() / 1e4;
    let lineas: Vec<Value> = (0..r.entre(6))
        .map(|_| {
            let (x, y) = (r.unif(-0.1, 1.1), r.unif(-0.1, 1.1));
            match r.entre(12) {
                0 => json!([q(x), q(y), 0.5]),
                1 => json!([q(x), "arriba", 0.5, 0.5]),
                2 => json!(null),
                3 => json!([q(x), q(y), q(x), q(y)]),
                // casi vertical, casi horizontal o cualquiera
                4..=7 => json!([q(x), q(y), q(x + r.unif(-0.1, 0.1)), q(y + r.unif(0.2, 0.7))]),
                8 | 9 => json!([q(x), q(y), q(x + r.unif(0.2, 0.7)), q(y + r.unif(-0.1, 0.1))]),
                _ => json!([q(x), q(y), q(r.unif(0.0, 1.0)), q(r.unif(0.0, 1.0))]),
            }
        })
        .collect();
    let p = match r.entre(8) {
        0 => json!({"guides": lineas}),
        1 => json!({"guides": lineas, "add": "sí"}),
        2 => json!({"add": true}),
        n => json!({"guides": lineas, "add": n % 2 == 1}),
    };
    ("geometry.guides", p)
}

fn secuencias(semilla: u64, orden: fn(&mut Sorteo) -> (&'static str, Value)) -> Vec<Value> {
    use lightcraft_catalog::{Op, Photo, Source};
    let tamaños = [(3000u32, 2000u32), (2000, 3000), (1200, 1801)];
    let iniciales = [
        json!({}),
        json!({"orientation": "Rotate90"}),
        json!({"crop": {"geometry": {"rect": {"x0": 0.1, "y0": 0.15, "x1": 0.7, "y1": 0.8}, "angle": 12.5}}}),
        json!({"geometry": {"constrain_crop": true, "vertical": 20.0}}),
    ];
    let mut r = Sorteo(semilla);
    let mut casos = Vec::new();
    for (ancho, alto) in tamaños {
        for inicial in &iniciales {
            for _ in 0..8 {
                let mut s = lightcraft_engine::Session::new();
                let id = s.catalog.alloc_photo_id();
                let p = Photo::new(id, Source::Demo { scene: 0 }, "LC.JPG", "JPEG", ancho, alto, "2026-12-20T00:00:00");
                s.catalog.apply(Op::AddPhoto { photo: Box::new(p) }).expect("foto");
                s.selection = lightcraft_engine::Selection::single(id);
                let d: lightcraft_develop::DevelopSettings = serde_json::from_value(inicial.clone()).expect("inicial");
                s.set_develop(id, d, "Inicial").expect("inicial");
                let estado0 = estado_recorte(&s.develop_of(id).expect("revelado"));
                let mut pasos = Vec::new();
                for _ in 0..2 + r.entre(6) {
                    let (orden, p) = orden(&mut r);
                    let p: Value = serde_json::from_str(&p.to_string()).expect("json");
                    let error = s.execute(orden, &p).is_err();
                    let estado = estado_recorte(&s.develop_of(id).expect("revelado"));
                    pasos.push(json!({"orden": orden, "params": p, "error": error, "estado": estado}));
                }
                casos.push(
                    json!({"ancho": ancho, "alto": alto, "inicial": inicial, "estado0": estado0, "pasos": pasos}),
                );
            }
        }
    }
    casos
}

/// G4 (I13.5): el «Auto» del ángulo (`crop.autoStraighten`) y la corrección de perspectiva (`geometry.upright`) en su
/// `Session`, sobre fotos reales importadas con sus decodificadores, desde varios revelados de partida. Por cada foto, la
/// fuente de vista previa que analiza (medidas y suma, para comparar la entrada de CedarLabs con la suya).
fn geometria(carpeta: &str) -> Value {
    use lightcraft_engine::media::SourceLevel;
    let fotos = [
        "geometria/horizonte_m6.png",
        "geometria/horizonte_m45.png",
        "geometria/horizonte_p3.png",
        "geometria/verticales_m4.png",
        "geometria/perspectiva.png",
        "geometria/manchas.png",
        "geometria/horizonte_grande_m45.png",
        "p3_16.tif",
        "srgb_q90.jpg",
        "negativo_bn_16.tif",
    ];
    let iniciales = [
        json!({}),
        json!({"orientation": "Rotate90"}),
        json!({"crop": {"geometry": {"rect": {"x0": 0.1, "y0": 0.1, "x1": 0.8, "y1": 0.9}, "angle": 2.0}}}),
        json!({"geometry": {"constrain_crop": true, "vertical": 10.0}}),
    ];
    let estado = |d: &lightcraft_develop::DevelopSettings| {
        let v = serde_json::to_value(d).expect("revelado");
        json!({"crop": v["crop"], "geometry": v["geometry"], "orientation": v["orientation"]})
    };
    let mut casos = Vec::new();
    for f in fotos {
        let ruta = format!("{carpeta}/{f}");
        let abrir = |inicial: &Value| {
            let mut s = lightcraft_engine::Session::new().with_fs();
            let r = s.execute("library.import", &json!({"paths": [ruta]})).expect("importar");
            let id = r["imported"][0].as_u64().expect("importada");
            s.execute("library.select", &json!({"ids": [id], "active": id})).expect("elegir");
            let id = lightcraft_catalog::PhotoId(id);
            let d: lightcraft_develop::DevelopSettings = serde_json::from_value(inicial.clone()).expect("inicial");
            s.set_develop(id, d, "Inicial").expect("inicial");
            (s, id)
        };
        let (mut s, id) = abrir(&json!({}));
        let src = s.source_now(id, SourceLevel::Preview).expect("fuente");
        let suma: f64 = src.data.iter().map(|p| p[0] as f64 + p[1] as f64 + p[2] as f64).sum();
        let fuente = json!({"ancho": src.width, "alto": src.height, "suma": suma});
        let mut auto = Vec::new();
        for inicial in &iniciales {
            let (mut s, id) = abrir(inicial);
            let antes = estado(&s.develop_of(id).expect("revelado"));
            let r = s.execute("crop.autoStraighten", &json!({}));
            let despues = estado(&s.develop_of(id).expect("revelado"));
            auto.push(json!({"inicial": inicial, "antes": antes, "resultado": r.as_ref().ok(), "error": r.is_err(), "despues": despues}));
        }
        let mut upright = Vec::new();
        for (inicial, modo) in [
            (json!({}), "auto"),
            (json!({}), "level"),
            (json!({}), "vertical"),
            (json!({}), "full"),
            (json!({}), "off"),
            (json!({"geometry": {"constrain_crop": true}}), "full"),
            (json!({"orientation": "Rotate90"}), "auto"),
        ] {
            let (mut s, id) = abrir(&inicial);
            let r = s.execute("geometry.upright", &json!({"mode": modo}));
            let despues = estado(&s.develop_of(id).expect("revelado"));
            upright.push(json!({"inicial": inicial, "modo": modo, "resultado": r.as_ref().ok(), "error": r.is_err(), "despues": despues}));
        }
        casos.push(json!({"foto": f, "fuente": fuente, "auto": auto, "upright": upright}));
    }
    // las escenas de demostración: su fuente sale de `lightcraft_scenes` y no de un decodificador, así que CedarLabs puede
    // dar a su port la misma imagen al bit (`render_fit(2560)`) y juzgarlo sin tolerancia
    let mut escenas = Vec::new();
    for sc in lightcraft_scenes::demo_library() {
        let abrir = |inicial: &Value| {
            use lightcraft_catalog::{Op, Photo, Source};
            let mut s = lightcraft_engine::Session::new();
            let id = s.catalog.alloc_photo_id();
            let p = Photo::new(
                id,
                Source::Demo { scene: sc.id },
                "DEMO.JPG",
                "JPEG",
                sc.width,
                sc.height,
                "2026-12-20T00:00:00",
            );
            s.catalog.apply(Op::AddPhoto { photo: Box::new(p) }).expect("foto");
            s.selection = lightcraft_engine::Selection::single(id);
            let d: lightcraft_develop::DevelopSettings = serde_json::from_value(inicial.clone()).expect("inicial");
            s.set_develop(id, d, "Inicial").expect("inicial");
            (s, id)
        };
        let (mut s, id) = abrir(&json!({}));
        let src = s.source_now(id, SourceLevel::Preview).expect("fuente");
        let suma: f64 = src.data.iter().map(|p| p[0] as f64 + p[1] as f64 + p[2] as f64).sum();
        let fuente = json!({"ancho": src.width, "alto": src.height, "suma": suma});
        let mut auto = Vec::new();
        for inicial in [json!({}), json!({"orientation": "Rotate90"})] {
            let (mut s, id) = abrir(&inicial);
            let r = s.execute("crop.autoStraighten", &json!({}));
            let despues = estado(&s.develop_of(id).expect("revelado"));
            auto.push(
                json!({"inicial": inicial, "resultado": r.as_ref().ok(), "error": r.is_err(), "despues": despues}),
            );
        }
        let mut upright = Vec::new();
        for modo in ["auto", "level", "vertical", "full"] {
            let (mut s, id) = abrir(&json!({}));
            let r = s.execute("geometry.upright", &json!({"mode": modo}));
            let despues = estado(&s.develop_of(id).expect("revelado"));
            upright.push(json!({"inicial": {}, "modo": modo, "resultado": r.as_ref().ok(), "error": r.is_err(), "despues": despues}));
        }
        escenas.push(json!({"escena": sc.id, "nombre": sc.name, "ancho": sc.width, "alto": sc.height, "fuente": fuente, "auto": auto, "upright": upright}));
    }
    json!({
        "lightcraft": "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023",
        "generador": "engine/herramientas/oraculo_lightcraft geometria",
        "casos": casos,
        "escenas": escenas,
        "deslizadores": deslizadores(),
    })
}

/// Una orden de la curva de puntos al azar (T080), con parámetros buenos y malos.
fn orden_curva(r: &mut Sorteo) -> (&'static str, Value) {
    let q = |v: f64| (v * 1e4).round() / 1e4;
    let canal = |r: &mut Sorteo| ["master", "rgb", "red", "green", "blue"][r.entre(5)];
    match r.entre(12) {
        0..=5 => {
            let n = r.entre(7);
            // el cuadro, y un poco fuera de él; sin entradas repetidas, que no es lo que se compara
            let puntos: Vec<Value> = (0..n).map(|_| json!([q(r.unif(-0.1, 1.1)), q(r.unif(-0.1, 1.1))])).collect();
            let mut p = json!({"channel": canal(r), "points": puntos});
            match r.entre(14) {
                0 => p["channel"] = json!("alfa"),
                1 => p = json!({"channel": "red"}),
                2 => p = json!({"points": puntos}),
                3 => p["points"] = json!([[0.0, 0.0], [1.0, 1.0]]),
                4 => p["points"] = json!([[0.0, 0.1], [0.5], ["a", 0.2], [0.8, 0.7], [1.0, 1.0]]),
                _ => {}
            }
            ("develop.curve", p)
        }
        6..=8 => {
            let c =
                ["all", "point", "parametric", "master", "rgb", "luma", "red", "green", "blue", "alfa"][r.entre(10)];
            ("curve.reset", if r.entre(8) == 0 { json!({}) } else { json!({"channel": c}) })
        }
        _ => {
            let n = ["Linear", "Medium Contrast", "Strong Contrast", " strong contrast ", "Otra", ""][r.entre(6)];
            ("curve.applyPreset", json!({"name": n}))
        }
    }
}

/// Las órdenes de la curva de puntos en su `Session`, y por dónde de la curva entra un punto de la foto (`develop.targeted`).
fn curva(carpeta: &str) -> Value {
    use lightcraft_catalog::{Op, Photo, Source};
    let mut r = Sorteo(0x5eed_cedf_c0a7_0080);
    let iniciales = [
        json!({}),
        json!({"curve": {"highlights": 20.0, "lights": -15.0, "darks": 30.0, "shadows": -40.0, "split_mid": 40.0, "refine_saturation": 60.0}}),
        json!({"curve": {"master": [{"x": 0.0, "y": 0.05}, {"x": 0.4, "y": 0.5}, {"x": 1.0, "y": 0.9}], "blue": [{"x": 0.0, "y": 0.1}, {"x": 1.0, "y": 1.0}]}}),
    ];
    let mut casos = Vec::new();
    for inicial in &iniciales {
        for _ in 0..60 {
            let mut s = lightcraft_engine::Session::new();
            let id = s.catalog.alloc_photo_id();
            let p = Photo::new(id, Source::Demo { scene: 0 }, "LC.JPG", "JPEG", 3000, 2000, "2026-12-24T00:00:00");
            s.catalog.apply(Op::AddPhoto { photo: Box::new(p) }).expect("foto");
            s.selection = lightcraft_engine::Selection::single(id);
            let mut d: lightcraft_develop::DevelopSettings = serde_json::from_value(inicial.clone()).expect("inicial");
            // unos ajustes sin `process` son del proceso 1, que aplica la curva en otro sitio
            d.process = lightcraft_develop::ProcessVersion::LATEST;
            s.set_develop(id, d, "Inicial").expect("inicial");
            let mut pasos = Vec::new();
            for _ in 0..2 + r.entre(8) {
                let (orden, p) = orden_curva(&mut r);
                let p: Value = serde_json::from_str(&p.to_string()).expect("json");
                let error = s.execute(orden, &p).is_err();
                let curve = serde_json::to_value(&s.develop_of(id).expect("revelado").curve).expect("curva");
                pasos.push(json!({"orden": orden, "params": p, "error": error, "curve": curve}));
            }
            casos.push(json!({"inicial": inicial, "pasos": pasos}));
        }
    }
    let ajustes = [
        json!({}),
        json!({"light": {"exposure": 0.7, "contrast": -20.0}, "curve": {"lights": 25.0}}),
        json!({"crop": {"geometry": {"rect": {"x0": 0.2, "y0": 0.1, "x1": 0.9, "y1": 0.7}, "angle": 5.0}}, "orientation": "Rotate90"}),
    ];
    let mut toques = Vec::new();
    for f in ["srgb_q90.jpg", "p3_16.tif", "geometria/manchas.png", "gris_16.png"] {
        for inicial in &ajustes {
            for canal in ["master", "red", "green", "blue"] {
                for _ in 0..4 {
                    let (x, y) = ((r.unif(0.02, 0.98) * 1e4).round() / 1e4, (r.unif(0.02, 0.98) * 1e4).round() / 1e4);
                    let mut s = lightcraft_engine::Session::new().with_fs();
                    let v =
                        s.execute("library.import", &json!({"paths": [format!("{carpeta}/{f}")]})).expect("importar");
                    let id = v["imported"][0].as_u64().expect("importada");
                    s.execute("library.select", &json!({"ids": [id], "active": id})).expect("elegir");
                    let id = lightcraft_catalog::PhotoId(id);
                    let mut d: lightcraft_develop::DevelopSettings =
                        serde_json::from_value(inicial.clone()).expect("inicial");
                    // unos ajustes sin `process` son del proceso 1, que aplica la curva en otro sitio
                    d.process = lightcraft_develop::ProcessVersion::LATEST;
                    s.set_develop(id, d, "Inicial").expect("inicial");
                    // su `x` e `y` son de la foto orientada sin recortar; las nuestras, de la vista
                    let src = s.source_now(id, lightcraft_engine::media::SourceLevel::Thumb).expect("fuente");
                    let d = s.develop_of(id).expect("revelado");
                    let marco = lightcraft_pipeline::frame_for(&src, &s.source_info(id), &d, true);
                    let en = marco.out_to_norm(1, 1).apply(lightcraft_geom::Point::new(x, y));
                    s.execute(
                        "develop.targeted",
                        &json!({"target": "curve", "channel": canal, "x": en.x, "y": en.y, "delta": 20.0}),
                    )
                    .expect("targeted");
                    let c = serde_json::to_value(&s.develop_of(id).expect("revelado").curve).expect("curva");
                    toques.push(
                        json!({"foto": f, "inicial": inicial, "canal": canal, "x": x, "y": y, "puntos": c[canal]}),
                    );
                }
            }
        }
    }
    json!({
        "lightcraft": "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023",
        "generador": "engine/herramientas/oraculo_lightcraft curva",
        "casos": casos,
        "toques": toques,
    })
}

/// El color por punto y arrastrar sobre la foto (T081) en su `Session`, sobre fotos importadas con sus decodificadores: de cada
/// paso, el color que midió y cómo quedan los puntos, el mezclador y la mezcla B/N.
fn color(carpeta: &str) -> Value {
    use lightcraft_pipeline::colorops::{ColorInput, sample};
    let mut r = Sorteo(0x5eed_cedf_c010_0081);
    let q = |v: f64| (v * 1e4).round() / 1e4;
    let iniciales = [
        json!({}),
        json!({"light": {"exposure": 0.4, "contrast": 20.0}, "color": {"vibrance": 40.0, "saturation": 25.0}, "curve": {"lights": 25.0}, "mixer": {"blue": {"hue": 30.0, "sat": 20.0, "lum": -10.0}}}),
        json!({"crop": {"geometry": {"rect": {"x0": 0.2, "y0": 0.1, "x1": 0.9, "y1": 0.7}, "angle": 5.0}}, "orientation": "Rotate90"}),
        // el mezclador gira los tonos antes de la mezcla B/N: lo que mide `develop.targeted` no es el color de la foto
        json!({"treatment": "bw", "bw_mix": {"red": 30.0}, "mixer": {"red": {"hue": 80.0}, "yellow": {"hue": -90.0}, "blue": {"hue": 100.0, "sat": 40.0}}}),
        json!({"point_colors": [
            {"lum": 0.6, "chroma": 0.12, "hue": 40.0, "hue_shift": 60.0, "range": 80.0},
            {"lum": 0.5, "chroma": 0.1, "hue": 250.0},
            {"lum": 0.4, "chroma": 0.08, "hue": 140.0, "sat_shift": -50.0, "lum_shift": 40.0}]}),
    ];
    let campos = ["hueShift", "satShift", "lumShift", "variance", "range", "hueRange", "satRange", "lumRange"];
    let mut casos = Vec::new();
    for f in ["srgb_q90.jpg", "p3_16.tif", "adobe_8.tif", "geometria/manchas.png", "gris_16.png"] {
        for inicial in &iniciales {
            for _ in 0..3 {
                let mut s = lightcraft_engine::Session::new().with_fs();
                let v = s.execute("library.import", &json!({"paths": [format!("{carpeta}/{f}")]})).expect("importar");
                let id = v["imported"][0].as_u64().expect("importada");
                s.execute("library.select", &json!({"ids": [id], "active": id})).expect("elegir");
                let id = lightcraft_catalog::PhotoId(id);
                let mut d: lightcraft_develop::DevelopSettings =
                    serde_json::from_value(inicial.clone()).expect("inicial");
                d.process = lightcraft_develop::ProcessVersion::LATEST;
                s.set_develop(id, d, "Inicial").expect("inicial");
                let src = s.source_now(id, lightcraft_engine::media::SourceLevel::Thumb).expect("fuente");
                let entera = s.source_now(id, lightcraft_engine::media::SourceLevel::Preview).expect("fuente");
                let mut pasos = Vec::new();
                for _ in 0..14 {
                    let d = s.develop_of(id).expect("revelado");
                    let n = d.point_colors.len();
                    let (x, y) = (q(r.unif(0.01, 0.99)), q(r.unif(0.01, 0.99)));
                    // su `x` e `y` son de la foto orientada sin recortar; las nuestras, de la vista
                    let marco = lightcraft_pipeline::frame_for(&src, &s.source_info(id), &d, true);
                    let en = marco.out_to_norm(1, 1).apply(lightcraft_geom::Point::new(x, y));
                    let bn = d.treatment == lightcraft_develop::Treatment::Bw;
                    let mide_en = |src: &lightcraft_raster::Rgb32f, e: ColorInput| {
                        let [l, c, h] = sample(src, &s.source_info(id), &d, en, e).expect("muestra");
                        json!({"lum": l as f64, "chroma": c as f64, "hue": (h as f64).to_degrees().rem_euclid(360.0)})
                    };
                    // sus órdenes miden en una miniatura de 512 px; `entera`, la misma cuenta sobre toda la foto
                    let mide = |e| json!([mide_en(&src, e), mide_en(&entera, e)]);
                    let (orden, suyos, nuestros, medido) = match r.entre(10) {
                        0..=3 => {
                            let p = json!({"x": en.x, "y": en.y});
                            ("pointColor.pick", p, json!({"x": x, "y": y}), mide(ColorInput::Point))
                        }
                        4 => {
                            let p = json!({"index": r.entre(n + 2)});
                            ("pointColor.delete", p.clone(), p, Value::Null)
                        }
                        5 | 6 if n > 0 => {
                            let campo = campos[r.entre(8)];
                            let v = q(r.unif(if campo.contains("ange") { 0.0 } else { -100.0 }, 100.0));
                            let p = json!({"control": format!("pointColor.{}.{campo}", r.entre(n)), "value": v});
                            ("develop.set", p.clone(), p, Value::Null)
                        }
                        _ => {
                            let que = ["hue", "sat", "lum"][r.entre(3)];
                            let delta = q(r.unif(-90.0, 90.0));
                            (
                                "develop.targeted",
                                json!({"target": que, "x": en.x, "y": en.y, "delta": delta}),
                                json!({"target": que, "x": x, "y": y, "delta": delta}),
                                mide(if bn { ColorInput::Bw } else { ColorInput::Mixer }),
                            )
                        }
                    };
                    let error = s.execute(orden, &suyos).is_err();
                    let v = serde_json::to_value(&*s.develop_of(id).expect("revelado")).expect("revelado");
                    // sólo lo que esa orden toca
                    let mezcla = orden == "develop.targeted";
                    let de = |k: &str, va: bool| if va { v[k].clone() } else { Value::Null };
                    pasos.push(json!({
                        "orden": orden, "params": nuestros, "medido": medido[0], "entera": medido[1], "error": error,
                        "point_colors": de("point_colors", !mezcla), "mixer": de("mixer", mezcla), "bw_mix": de("bw_mix", mezcla),
                    }));
                }
                casos.push(json!({"foto": f, "inicial": inicial, "pasos": pasos}));
            }
        }
    }
    json!({
        "lightcraft": "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023",
        "generador": "engine/herramientas/oraculo_lightcraft color",
        "casos": casos,
        "lisos": lisos(),
    })
}

/// Lo que sale en el centro de cada una de las 24 casillas lisas de una carta con hasta ocho puntos de color y otros ajustes: donde
/// no hay grano ni bordes, el revelado de CedarLabs (que mira además la foto sin grano) tiene que dar lo mismo.
fn lisos() -> Vec<Value> {
    use lightcraft_color::perceptual::{lab_to_lch, lch_to_lab, oklab_from_2020, oklab_to_2020};
    let mut r = Sorteo(0x5eed_cedf_c010_0082);
    let q = |v: f64| (v * 1e4).round() / 1e4;
    // la misma carta que `tests/color_punto_grano.rs`: seis tonos por cuatro (dos cromas y dos luces), en casillas de 400 px
    let colores: Vec<[f32; 3]> = (0..24)
        .map(|i| {
            let (tono, croma, luz) = (i % 6, [0.05, 0.11][i / 6 % 2], [0.45, 0.7][i / 12]);
            oklab_to_2020(lch_to_lab([luz, croma, (20.0 + 60.0 * tono as f32).to_radians()]))
        })
        .collect();
    let carta = lightcraft_raster::Rgb32f::from_fn(2400, 1600, |x, y| colores[y / 400 * 6 + x / 400]);
    let otros = [
        json!({}),
        json!({"color": {"vibrance": 35.0, "saturation": 20.0}}),
        json!({"mixer": {"blue": {"hue": 30.0, "sat": 20.0, "lum": -10.0}, "orange": {"sat": -30.0}}, "light": {"exposure": 0.3}}),
        json!({"grading": {"shadows": {"hue": 220.0, "sat": 20.0, "lum": 5.0}, "global": {"hue": 40.0, "sat": 10.0, "lum": 0.0}}}),
        json!({"treatment": "bw", "bw_mix": {"red": 30.0, "blue": -40.0}}),
    ];
    let mut casos = Vec::new();
    for k in 0..40 {
        let mut ajustes = otros[k % otros.len()].clone();
        let puntos: Vec<Value> = (0..1 + r.entre(8))
            .map(|_| {
                // alrededor de un color de la carta
                let [l, c, h] = lab_to_lch(oklab_from_2020(colores[r.entre(24)]));
                let mut p = json!({
                    "lum": q(l as f64 + r.unif(-0.05, 0.05)),
                    "chroma": q((c as f64 + r.unif(-0.03, 0.03)).max(0.0)),
                    "hue": q((h as f64).to_degrees() + r.unif(-12.0, 12.0)),
                });
                for campo in ["hue_shift", "sat_shift", "lum_shift", "variance"] {
                    p[campo] = json!(q(r.unif(-60.0, 60.0)));
                }
                for campo in ["range", "hue_range", "sat_range", "lum_range"] {
                    p[campo] = json!(q(r.unif(20.0, 100.0)));
                }
                p
            })
            .collect();
        ajustes["point_colors"] = json!(puntos);
        let mut d: lightcraft_develop::DevelopSettings = serde_json::from_value(ajustes.clone()).expect("ajustes");
        d.process = lightcraft_develop::ProcessVersion::LATEST;
        let req = lightcraft_pipeline::RenderRequest::fit(2400, 2400);
        let v = lightcraft_pipeline::render(&carta, &lightcraft_pipeline::SourceInfo::default(), &d, &req);
        assert_eq!((v.image.width, v.image.height), (2400, 1600));
        let sale: Vec<[u8; 3]> = (0..24)
            .map(|i| {
                let p = v.image.data[(i / 6 * 400 + 200) * 2400 + i % 6 * 400 + 200];
                [p[0], p[1], p[2]]
            })
            .collect();
        casos.push(json!({"ajustes": ajustes, "sale": sale}));
    }
    casos
}

/// Lo automático (T079): `develop.auto`, `develop.wb` con `auto` y `develop.autoBwMix` en su `Session`, sobre fotos importadas
/// con sus decodificadores, desde varios revelados de partida.
fn automatico(carpeta: &str) -> Value {
    let fotos = [
        "srgb_q90.jpg",
        "srgb_8.png",
        "p3_16.tif",
        "adobe_8.tif",
        "meta_camara.jpg",
        "geometria/horizonte_m6.png",
        "geometria/verticales_m4.png",
        "geometria/perspectiva.png",
        "geometria/manchas.png",
        "geometria/horizonte_grande_m45.png",
        "gris_16.png",
    ];
    let iniciales = [
        json!({}),
        json!({"wb": {"mode": "custom", "temp": 5200.0, "tint": 12.0}, "light": {"exposure": 0.7, "contrast": -20.0}}),
        json!({"orientation": "Rotate90", "channelMixer": {"green": {"red": 40.0, "green": 60.0, "blue": 0.0}}}),
    ];
    let mut casos = Vec::new();
    for f in fotos {
        let ruta = format!("{carpeta}/{f}");
        for inicial in &iniciales {
            let hacer = |orden: &str, p: Value| {
                let mut s = lightcraft_engine::Session::new().with_fs();
                let r = s.execute("library.import", &json!({"paths": [ruta]})).expect("importar");
                let id = r["imported"][0].as_u64().expect("importada");
                s.execute("library.select", &json!({"ids": [id], "active": id})).expect("elegir");
                let id = lightcraft_catalog::PhotoId(id);
                let d: lightcraft_develop::DevelopSettings = serde_json::from_value(inicial.clone()).expect("inicial");
                s.set_develop(id, d, "Inicial").expect("inicial");
                s.execute(orden, &p).expect(orden);
                let v = serde_json::to_value(&*s.develop_of(id).expect("revelado")).expect("revelado");
                json!({"light": v["light"], "color": v["color"], "wb": v["wb"], "treatment": v["treatment"], "bw_mix": v["bw_mix"]})
            };
            // Sus órdenes miden una miniatura de 512 px que hace su decodificador. Las mismas cuentas sobre su fuente de 2.560,
            // que en estas fotos es la foto entera (menos la de 3.600):
            let entera = {
                let mut s = lightcraft_engine::Session::new().with_fs();
                let r = s.execute("library.import", &json!({"paths": [ruta]})).expect("importar");
                let id = lightcraft_catalog::PhotoId(r["imported"][0].as_u64().expect("importada"));
                let src = s.source_now(id, lightcraft_engine::media::SourceLevel::Preview).expect("fuente");
                let info = s.source_info(id);
                let d: lightcraft_develop::DevelopSettings = serde_json::from_value(inicial.clone()).expect("inicial");
                let (t, matiz) = lightcraft_pipeline::auto::auto_wb(&src, &info);
                json!({
                    "ancho": src.width,
                    "exposicion": lightcraft_pipeline::auto::auto_tone(&src, &info, &d).exposure,
                    "balance": [t, matiz],
                    "mezcla": lightcraft_pipeline::auto::auto_bw_mix(&src, &info, &d),
                })
            };
            casos.push(json!({
                "foto": f,
                "inicial": inicial,
                "entera": entera,
                "auto": hacer("develop.auto", json!({})),
                "balance": hacer("develop.wb", json!({"mode": "auto"})),
                "mezcla": hacer("develop.autoBwMix", json!({})),
            }));
        }
    }
    json!({
        "lightcraft": "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023",
        "generador": "engine/herramientas/oraculo_lightcraft automatico",
        "casos": casos,
    })
}

/// Sumar a varias fotos (`develop.quickAdjust`) e igualar la exposición por los datos de la toma (`develop.matchExposure`), T085:
/// dos fotos con sus ajustes y sus datos, la primera activa, y lo que deja en cada una.
fn varias(carpeta: &str) -> Value {
    use lightcraft_catalog::{Op, PhotoId};
    let sesion = |ajustes: &[Value; 2], tomas: &[(&str, f32, u32); 2]| {
        let mut s = lightcraft_engine::Session::new().with_fs();
        let rutas = [format!("{carpeta}/srgb_8.png"), format!("{carpeta}/srgb_q90.jpg")];
        let r = s.execute("library.import", &json!({"paths": rutas})).expect("importar");
        let ids: Vec<u64> = r["imported"].as_array().expect("dos").iter().map(|v| v.as_u64().expect("id")).collect();
        assert_eq!(ids.len(), 2);
        for (i, id) in ids.iter().enumerate() {
            let id = PhotoId(*id);
            let mut m = s.catalog.photo(id).expect("foto").meta.clone();
            (m.shutter, m.aperture, m.iso) = (tomas[i].0.into(), Some(tomas[i].1), Some(tomas[i].2));
            s.commit("Datos", Op::SetMeta { id, meta: Box::new(m) }).expect("datos");
            let d: lightcraft_develop::DevelopSettings = serde_json::from_value(ajustes[i].clone()).expect("ajustes");
            s.set_develop(id, d, "Inicial").expect("inicial");
        }
        s.execute("library.select", &json!({"ids": ids, "active": ids[0]})).expect("elegir");
        (s, ids)
    };
    let mut azar = Lcg(0x085);
    let controles = [
        ("light.exposure", 5.0),
        ("light.contrast", 100.0),
        ("light.highlights", 100.0),
        ("light.shadows", 100.0),
        ("light.whites", 100.0),
        ("light.blacks", 100.0),
        ("effects.clarity", 100.0),
        ("color.vibrance", 100.0),
    ];
    let mut entre = |tope: f64| (azar.next() as f64 / (1u32 << 24) as f64 * 2.0 - 1.0) * tope;
    let mut ajustes = || {
        let mut d = lightcraft_develop::DevelopSettings::default();
        for (id, tope) in controles {
            // con dos decimales, que se leen iguales en los dos lados
            let v = (entre(tope) * 100.0).round() / 100.0;
            assert!(lightcraft_develop::controls::set(&mut d, id, v));
        }
        serde_json::to_value(d).expect("ajustes")
    };
    let valores = |s: &lightcraft_engine::Session, id: u64| {
        let d = s.develop_of(PhotoId(id)).expect("revelado");
        let v = controles.map(|(c, _)| (c.to_string(), json!(lightcraft_develop::controls::get(&d, c).expect(c))));
        Value::Object(v.into_iter().collect())
    };
    let tomas =
        [("1/100", 4.0f32, 100u32), ("1/450", 5.6, 160), ("1/8", 2.8, 6400), ("2.5", 11.0, 200), ("1/4000", 1.4, 50)];
    let (mut sumas, mut igualadas) = (Vec::new(), Vec::new());
    for (id, tope) in controles {
        for parte in [1.0 / 15.0, -1.0 / 5.0, 0.8] {
            let (aj, cuanto) = ([ajustes(), ajustes()], tope * parte);
            let (mut s, ids) = sesion(&aj, &[tomas[0], tomas[1]]);
            let antes = [valores(&s, ids[0]), valores(&s, ids[1])];
            s.execute("develop.quickAdjust", &json!({"control": id, "delta": cuanto})).expect("sumar");
            let despues = [valores(&s, ids[0]), valores(&s, ids[1])];
            sumas.push(json!({"control": id, "cuanto": cuanto, "antes": antes, "despues": despues}));
        }
    }
    for a in tomas {
        for b in tomas {
            let (mut s, ids) = sesion(&[ajustes(), ajustes()], &[a, b]);
            let antes = [valores(&s, ids[0]), valores(&s, ids[1])];
            s.execute("develop.matchExposure", &json!({})).expect("igualar");
            let despues = [valores(&s, ids[0]), valores(&s, ids[1])];
            igualadas.push(json!({"tomas": [[a.0, a.1, a.2], [b.0, b.1, b.2]], "antes": antes, "despues": despues}));
        }
    }
    json!({
        "lightcraft": "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023",
        "generador": "engine/herramientas/oraculo_lightcraft varias",
        "sumar": sumas,
        "igualar": igualadas,
    })
}

fn main() {
    let t = if std::env::args().nth(1).as_deref() == Some("recetas") {
        recetas()
    } else if std::env::args().nth(1).as_deref() == Some("nombres") {
        nombres()
    } else if std::env::args().nth(1).as_deref() == Some("plantillas") {
        plantillas()
    } else if std::env::args().nth(1).as_deref() == Some("recorte") {
        recorte()
    } else if std::env::args().nth(1).as_deref() == Some("mascaras") {
        mascaras()
    } else if std::env::args().nth(1).as_deref() == Some("guiada") {
        json!({
            "lightcraft": "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023",
            "generador": "engine/herramientas/oraculo_lightcraft guiada",
            "casos": secuencias(0x5eed_cedf_1a85_0034, orden_guiada),
        })
    } else if std::env::args().nth(1).as_deref() == Some("geometria") {
        geometria(&std::env::args().nth(2).unwrap_or_else(|| "../../fixtures".into()))
    } else if std::env::args().nth(1).as_deref() == Some("curva") {
        curva(&std::env::args().nth(2).unwrap_or_else(|| "../../fixtures".into()))
    } else if std::env::args().nth(1).as_deref() == Some("color") {
        color(&std::env::args().nth(2).unwrap_or_else(|| "../../fixtures".into()))
    } else if std::env::args().nth(1).as_deref() == Some("varias") {
        varias(&std::env::args().nth(2).unwrap_or_else(|| "../../fixtures".into()))
    } else if std::env::args().nth(1).as_deref() == Some("automatico") {
        automatico(&std::env::args().nth(2).unwrap_or_else(|| "../../fixtures".into()))
    } else {
        json!({
            "lightcraft": "8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023",
            "generador": "engine/herramientas/oraculo_lightcraft",
            "resize": tamaños(),
            "sharpen": enfoques(),
        })
    };
    println!("{}", serde_json::to_string(&t).expect("json"));
}
