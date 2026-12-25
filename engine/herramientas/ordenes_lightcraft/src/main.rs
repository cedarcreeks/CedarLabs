use serde_json::{Value, json};

/// Todas las órdenes del registro de su motor: con ellas `inventario_lightcraft` comprueba que cada una tiene destino. Las que
/// sólo preguntan (`journal: false`) van aparte: no hacen nada a una foto.
fn ordenes() -> Value {
    let de = |cambian: bool| {
        let mut v: Vec<(&str, &str)> = lightcraft_engine::cmd::command_specs()
            .iter()
            .filter(|c| c.journal == cambian)
            .map(|c| (c.id, c.label))
            .collect();
        v.sort();
        v.into_iter().map(|(id, nombre)| json!([id, nombre])).collect::<Vec<_>>()
    };
    json!({
        "lightcraft": "3fce8cc399e982319f362c7d819221fd1b379562",
        "generador": "engine/herramientas/ordenes_lightcraft",
        "ordenes": de(true),
        "consultas": de(false),
    })
}

/// Ficheros sorteados de ajustes de máscara de Lightroom y de Camera Raw, y lo que lee de cada uno su `mask.importEffects` (T071).
fn locales() -> Value {
    const CAMPOS: [&str; 30] = [
        "Exposure2012", "Contrast2012", "Highlights2012", "Shadows2012", "Whites2012", "Blacks2012", "Clarity2012", "Texture",
        "Dehaze", "Temperature", "Tint", "Saturation", "Hue", "Sharpness", "LuminanceNoise", "Moire", "Defringe",
        "ToningSaturation", "ToningHue", "Exposure", "Contrast", "Clarity", "Grain", "ToningLuminance", "Brightness",
        "RefineSaturation", "CurveRefineSaturation", "PointColors", "MainCurve", "Inventado",
    ];
    let mut semilla = 71u32;
    let mut azar = |n: u32| {
        semilla = semilla.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (semilla >> 8) % n
    };
    let dir = std::env::temp_dir().join(format!("locales-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temporal");
    let mut s = lightcraft_engine::Session::new().with_fs();
    let mut out = Vec::new();
    for i in 0..240u32 {
        let forma = i % 6;
        let mut campos: Vec<(&str, String)> = Vec::new();
        for c in CAMPOS {
            if azar(3) != 0 {
                continue;
            }
            let v = match (c, azar(8)) {
                ("ToningHue", n) => (n * 47).to_string(),
                (_, 0) => "0".into(),
                (_, 1) => "1.5".into(),
                _ => format!("{:.3}", f64::from(azar(2001)) / 1000.0 - 1.0),
            };
            campos.push((c, v));
        }
        let lista = |c: &str| matches!(c, "PointColors" | "MainCurve");
        let (fichero, texto) = if forma < 2 {
            let mut v = String::new();
            for (c, x) in &campos {
                let c = c[..1].to_lowercase() + &c[1..];
                if c == "pointColors" || c == "mainCurve" {
                    v += &format!("\t\t{c} = {{ {{ hueShift = {x}, }}, }},\n");
                } else {
                    v += &format!("\t\t{c} = {x},\n");
                }
            }
            let titulo = if forma == 0 { format!("title = \"Local {i}\"") } else { format!("title = \"$$$/Presets/L{i}=Traducido {i}\"") };
            (format!("l{i}.lrtemplate"), format!("s = {{\n\tid = \"{i}\",\n\t{titulo},\n\ttype = \"LocalizedAdjustmentPreset\",\n\tvalue = {{\n{v}\t}},\n\tversion = 0,\n}}\n"))
        } else {
            let signo = |x: &str| if x.starts_with('-') || x == "0" { x.to_string() } else { format!("+{x}") };
            let atributos: String =
                campos.iter().filter(|(c, _)| !lista(c)).map(|(c, x)| format!(" crs:Local{c}=\"{}\"", signo(x))).collect();
            let listas: String = campos
                .iter()
                .filter(|(c, _)| lista(c))
                .map(|(c, x)| format!("<crs:Local{c}><rdf:Seq><rdf:li>0, {x}</rdf:li></rdf:Seq></crs:Local{c}>"))
                .collect();
            let nombre = format!("<crs:Name><rdf:Alt><rdf:li xml:lang=\"x-default\">Raw {i}</rdf:li></rdf:Alt></crs:Name>");
            let grupo = "<crs:Group><rdf:Alt><rdf:li xml:lang=\"x-default\">Kit</rdf:li></rdf:Alt></crs:Group>";
            let (cab, dentro) = match forma {
                2 => (format!(" crs:PresetType=\"Local\"{atributos}"), format!("{nombre}{grupo}{listas}")),
                3 => (atributos, format!("{nombre}{listas}")),
                4 => (
                    " crs:PresetType=\"local\"".to_string(),
                    format!("{nombre}<crs:MaskGroupBasedCorrections><rdf:Seq><rdf:li><rdf:Description crs:What=\"Correction\" crs:CorrectionAmount=\"1\"{atributos}>{listas}</rdf:Description></rdf:li></rdf:Seq></crs:MaskGroupBasedCorrections>"),
                ),
                _ => (format!(" crs:PresetType=\"Normal\" crs:Exposure2012=\"+0.50\"{atributos}"), nombre),
            };
            (format!("r{i}.xmp"), format!("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n<rdf:Description rdf:about=\"\" xmlns:crs=\"http://ns.adobe.com/camera-raw-settings/1.0/\"{cab}>{dentro}</rdf:Description></rdf:RDF></x:xmpmeta>"))
        };
        let ruta = dir.join(&fichero);
        std::fs::write(&ruta, &texto).expect("escribir");
        s.mask_effects.clear();
        let r = s.execute("mask.importEffects", &json!({"path": ruta.to_string_lossy()})).expect("importar");
        let leido = s.mask_effects.first().map(|e| {
            json!({"nombre": e.name, "grupo": e.group, "ajustes": e.adjust, "guarda": e.extra.keys().collect::<Vec<_>>()})
        });
        assert_eq!(leido.is_none(), !r["failed"].as_array().expect("failed").is_empty(), "{r}");
        out.push(json!({"fichero": fichero, "texto": texto, "leido": leido}));
    }
    std::fs::remove_dir_all(&dir).expect("limpiar");
    json!({
        "lightcraft": "3fce8cc399e982319f362c7d819221fd1b379562",
        "generador": "engine/herramientas/ordenes_lightcraft -- locales",
        "ficheros": out,
    })
}

fn main() {
    let v = if std::env::args().nth(1).as_deref() == Some("locales") { locales() } else { ordenes() };
    println!("{}", serde_json::to_string(&v).expect("json"));
}
