//! Las recetas de exportación (I13.4, X4, DT038), juzgadas con la tabla que escribe el propio Lightcraft
//! (`engine/herramientas/oraculo_lightcraft recetas` → `engine/fixtures/oraculo_recetas.json`): para cada parámetro, si su
//! `ExportOptions::validate` lo acepta y lo que lee su `from_json`. Las diferencias aprobadas antes de comparar son las cuatro
//! de DT038, y cada una se reconoce por los parámetros, no por el resultado.

use std::collections::BTreeMap;

use cedar_develop::StandardSpace;
use cedar_develop::nombres::{DestinationMode, Naming};
use cedar_develop::receta::{ExportSettings, LIGHTCRAFT_ONLY_PARAMS, builtin_export_recipes};
use cedar_develop::salida::{
    CopyrightStatus, ExportOptions, MetadataPolicy, Resize, ResizeMode, Rights, SharpenAmount, SharpenFor,
};
use cedar_engine::codec::ExportFormat;
use proptest::prelude::*;
use serde_json::Value;

fn tabla() -> Value {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/oraculo_recetas.json");
    serde_json::from_slice(&std::fs::read(&p).expect("la tabla del oráculo")).expect("json")
}

#[test]
fn la_tabla_es_la_del_oraculo() {
    assert_eq!(tabla()["lightcraft"], cedar_develop::ORACULO_REV);
}

/// La diferencia aprobada (DT038) que explica un desacuerdo, mirando sólo los parámetros.
fn aprobada(p: &Value) -> Option<&'static str> {
    let o = p.as_object()?;
    let dado = |k: &str| o.get(k).filter(|v| !v.is_null());
    if let Some(f) = dado("format").and_then(Value::as_str)
        && !matches!(f.to_ascii_lowercase().as_str(), "jpeg" | "jpg" | "tiff" | "tif")
    {
        return Some("1: formato fuera de §27.2");
    }
    if o.iter().any(|(k, v)| !v.is_null() && LIGHTCRAFT_ONLY_PARAMS.contains(&k.as_str())) {
        return Some("2: clave que aún no es de una receta");
    }
    if matches!(dado("bitDepth").and_then(Value::as_i64), Some(10 | 32)) {
        return Some("3: bitDepth 10 o 32");
    }
    if dado("colorSpace").and_then(Value::as_str).is_some_and(|s| s.eq_ignore_ascii_case("original")) {
        return Some("4: colorSpace original");
    }
    // Las fichas que la tabla usa y CedarLabs no sabe llenar, por su texto (no con la comprobación que se juzga).
    let sin_llenar = |k: &str| {
        dado(k).and_then(Value::as_str).is_some_and(|t| ["{typo}", "{rating}", "{album}"].iter().any(|f| t.contains(f)))
    };
    if sin_llenar("naming") || sin_llenar("subfolder") {
        return Some("5: ficha que CedarLabs no sabe llenar (DT042, 1)");
    }
    None
}

fn json<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap()
}

/// Lo que nuestra lectura da, con la forma de lo que el oráculo apunta de Lightcraft. `None` en el espacio: el del original.
fn diferencias(lc: &Value, s: &ExportSettings, p: &Value) -> Vec<String> {
    let mut d = Vec::new();
    let mut igual = |k: &str, nuestro: Value| {
        if lc[k] != nuestro {
            d.push(format!("{k}: Lightcraft {} y CedarLabs {nuestro}", lc[k]));
        }
    };
    match s.format {
        ExportFormat::Jpeg { quality } => {
            igual("format", "jpeg".into());
            igual("quality", quality.into());
        }
        ExportFormat::Tiff8 | ExportFormat::Tiff16 => {
            igual("format", "tiff".into());
            let lc_bits = lc["bitDepth"].as_i64().unwrap_or(16);
            let nuestro = if s.format == ExportFormat::Tiff8 { 8 } else { 16 };
            if lc_bits != nuestro {
                d.push(format!("bitDepth: Lightcraft {lc_bits} y CedarLabs {nuestro}"));
            }
        }
    }
    if p.get("colorSpace").is_some_and(|v| !v.is_null()) {
        let nuestro = s.space.map_or(Value::Null, |e| json(&e.output()));
        if lc["colorSpace"] != nuestro {
            d.push(format!("colorSpace: Lightcraft {} y CedarLabs {nuestro}", lc["colorSpace"]));
        }
    } else if s.space.is_some() {
        d.push("sin colorSpace ha de ser el del original (DT038, 4)".into());
    }
    let o = &s.options;
    let mut igual = |k: &str, nuestro: Value| {
        if lc[k] != nuestro {
            d.push(format!("{k}: Lightcraft {} y CedarLabs {nuestro}", lc[k]));
        }
    };
    igual("resize", json(&o.resize));
    igual("sharpen", json(&o.sharpen));
    igual("sharpenAmount", json(&o.sharpen_amount));
    igual("metadata", json(&o.metadata));
    igual("removeLocation", o.remove_location.into());
    igual("rights", json(&o.rights));
    // Nombre, número de inicio, destino y subcarpeta (X8, DT042).
    let n = &s.naming;
    igual("naming", n.naming.clone().into());
    igual("startNumber", n.start_number.into());
    igual("destinationMode", json(&n.destination_mode));
    igual("subfolder", n.subfolder.clone().into());
    d
}

#[test]
fn una_receta_se_lee_como_en_lightcraft() {
    let t = tabla();
    let casos = t["casos"].as_array().unwrap();
    let mut fallos = Vec::new();
    let mut por_clase: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut comparadas, mut rechazadas, mut sin_espacio) = (0, 0, 0);
    for c in casos {
        let p = &c["params"];
        let valida = c["valida"].as_bool().unwrap();
        match (valida, ExportSettings::from_params(p)) {
            (true, Ok(s)) => {
                comparadas += 1;
                if p.get("colorSpace").is_none_or(Value::is_null) {
                    sin_espacio += 1;
                }
                let d = diferencias(&c["opciones"], &s, p);
                if !d.is_empty() {
                    fallos.push(format!("{p}: {d:?}"));
                }
            }
            (false, Err(_)) => rechazadas += 1,
            (true, Err(e)) => match aprobada(p) {
                Some(cl) if !cl.starts_with('4') => *por_clase.entry(cl).or_default() += 1,
                _ => fallos.push(format!("{p}: Lightcraft la acepta y CedarLabs no ({e})")),
            },
            (false, Ok(_)) => match aprobada(p) {
                Some(cl) if cl.starts_with('4') => *por_clase.entry(cl).or_default() += 1,
                _ => fallos.push(format!("{p}: Lightcraft la rechaza y CedarLabs no")),
            },
        }
    }
    println!(
        "{} casos: {comparadas} leídos igual, {rechazadas} rechazados por los dos, {sin_espacio} sin colorSpace; aprobadas: {por_clase:?}",
        casos.len()
    );
    assert!(fallos.is_empty(), "{} diferencias no aprobadas:\n{}", fallos.len(), fallos.join("\n"));
    // Que la tabla ejercite lo que dice: cada clase aprobada y bastantes casos en cada lado.
    assert_eq!(por_clase.len(), 5, "alguna diferencia aprobada no sale en la tabla: {por_clase:?}");
    assert!(comparadas >= 200 && rechazadas >= 60 && sin_espacio >= 1, "{comparadas} / {rechazadas} / {sin_espacio}");
}

#[test]
fn las_de_fabrica_son_las_de_lightcraft_que_caben() {
    let t = tabla();
    let suyas: BTreeMap<String, Value> = t["fabrica"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["name"].as_str().unwrap().to_string(), f["params"].clone()))
        .collect();
    let nuestras = builtin_export_recipes();
    for r in &nuestras {
        assert_eq!(
            suyas.get(r.lightcraft),
            Some(&r.params),
            "«{}» ({}) no tiene los parámetros de Lightcraft",
            r.name,
            r.lightcraft
        );
        let s = ExportSettings::from_params(&r.params).unwrap_or_else(|e| panic!("{}: {e}", r.name));
        assert!(s.space.is_some(), "{}: las de fábrica dicen su espacio", r.name);
    }
    let fuera: Vec<&String> = suyas.keys().filter(|k| !nuestras.iter().any(|r| r.lightcraft == k.as_str())).collect();
    assert_eq!(fuera, ["DNG", "Original + Settings"], "quedan fuera sólo las que no caben en §27.2");
    let mut nombres: Vec<&str> = nuestras.iter().map(|r| r.name).collect();
    nombres.sort_unstable();
    nombres.dedup();
    assert_eq!(nombres.len(), 6, "nombres repetidos");
}

/// Los parámetros que escribe `to_params` se leen como lo que eran, en todos los casos que la tabla acepta: `to_params` y
/// `from_params` no pierden nada (ni la lectura de Lightcraft se mueve al reescribirla).
#[test]
fn reescribir_una_receta_no_la_cambia() {
    for c in tabla()["casos"].as_array().unwrap() {
        if let Ok(s) = ExportSettings::from_params(&c["params"]) {
            let p2 = s.to_params();
            assert_eq!(ExportSettings::from_params(&p2).as_ref(), Ok(&s), "{} → {p2}", c["params"]);
            assert_eq!(ExportSettings::from_params(&p2).unwrap().to_params(), p2, "to_params no es un punto fijo");
        }
    }
}

fn espacio() -> impl Strategy<Value = Option<StandardSpace>> {
    prop_oneof![Just(None), proptest::sample::select(StandardSpace::ALL.to_vec()).prop_map(Some)]
}

fn tamaño() -> impl Strategy<Value = Option<Resize>> {
    let modos = vec![
        ResizeMode::LongEdge,
        ResizeMode::ShortEdge,
        ResizeMode::Width,
        ResizeMode::Height,
        ResizeMode::WidthHeight,
        ResizeMode::Dimensions,
        ResizeMode::Megapixels,
        ResizeMode::Percent,
    ];
    prop_oneof![
        Just(None),
        (proptest::sample::select(modos), 0.01f32..70_000.0, 0u32..70_000, any::<bool>())
            .prop_map(|(mode, value, height, dont_enlarge)| Some(Resize { mode, value, height, dont_enlarge })),
    ]
}

fn texto() -> impl Strategy<Value = Option<String>> {
    proptest::option::of("[ a-zA-Z©áñ0-9./:]{0,12}")
}

fn derechos() -> impl Strategy<Value = Option<Rights>> {
    let estado = proptest::option::of(proptest::sample::select(vec![
        CopyrightStatus::Unknown,
        CopyrightStatus::Copyrighted,
        CopyrightStatus::PublicDomain,
    ]));
    (texto(), texto(), estado, texto(), texto())
        .prop_map(|(creator, copyright, copyright_status, usage_terms, copyright_url)| Rights {
            creator,
            copyright,
            copyright_status,
            usage_terms,
            copyright_url,
        })
        .prop_map(|r| (!r.is_empty()).then_some(r))
}

/// El nombre, el inicio, el destino y la subcarpeta de una receta (X8): plantillas que CedarLabs llena, y subcarpetas sin
/// fichas ya limpias (así las guarda `from_params`).
fn nombres() -> impl Strategy<Value = Naming> {
    let plantilla = proptest::sample::select(vec![
        "{name}",
        "",
        "{seq:4}_{name}",
        "{date:%Y-%m-%d}_{carrete}_{fotograma:2}",
        "a{b",
        "{title}.{ext}",
        "{emulsion} {iso}",
    ]);
    let subcarpeta =
        proptest::sample::select(vec!["", "web", "a/b", "{date}/{hour}", "{date:%Y/%m}", "{camera}/{title}"]);
    let modo = proptest::sample::select(vec![DestinationMode::SpecificFolder, DestinationMode::SameAsOriginal]);
    (plantilla, 0u32..=999_999, modo, subcarpeta).prop_map(|(n, start_number, destination_mode, s)| Naming {
        naming: n.into(),
        start_number,
        destination_mode,
        subfolder: s.into(),
    })
}

fn ajustes() -> impl Strategy<Value = ExportSettings> {
    let formato = prop_oneof![
        (1u8..=100).prop_map(|quality| ExportFormat::Jpeg { quality }),
        Just(ExportFormat::Tiff8),
        Just(ExportFormat::Tiff16),
    ];
    let enfoque =
        proptest::sample::select(vec![SharpenFor::None, SharpenFor::Screen, SharpenFor::Matte, SharpenFor::Glossy]);
    let cantidad = proptest::sample::select(vec![SharpenAmount::Low, SharpenAmount::Standard, SharpenAmount::High]);
    let politica = proptest::sample::select(vec![
        MetadataPolicy::All,
        MetadataPolicy::AllExceptCamera,
        MetadataPolicy::Copyright,
        MetadataPolicy::None,
    ]);
    (formato, espacio(), tamaño(), enfoque, cantidad, politica, any::<[bool; 2]>(), derechos(), nombres()).prop_map(
        |(
            format,
            space,
            resize,
            sharpen,
            sharpen_amount,
            metadata,
            [remove_location, gray_if_neutral],
            rights,
            naming,
        )| {
            // Con «nada» los derechos no se admiten (Lightcraft tampoco): esa combinación no es una receta.
            let rights = if metadata == MetadataPolicy::None { None } else { rights };
            ExportSettings {
                format,
                space,
                options: ExportOptions {
                    resize,
                    sharpen,
                    sharpen_amount,
                    metadata,
                    remove_location,
                    gray_if_neutral,
                    rights,
                },
                naming,
            }
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2_000, failure_persistence: None, ..ProptestConfig::default() })]
    /// Ida y vuelta: cualquier receta, escrita con `to_params` y leída con `from_params`, es la misma.
    #[test]
    fn ida_y_vuelta(s in ajustes()) {
        prop_assert_eq!(ExportSettings::from_params(&s.to_params()), Ok(s));
    }
}

#[test]
fn los_errores_dicen_que_falla() {
    let casos = [
        (serde_json::json!({"format": "png"}), "§27.2"),
        (serde_json::json!({"conflict": "skip"}), "aún no de una receta"),
        (serde_json::json!({"naming": "{rating}"}), "valoraciones"),
        (serde_json::json!({"subfolder": "{album}/x"}), "álbumes"),
        (serde_json::json!({"naming": "{raiting}"}), "«{raiting}» no es una ficha"),
        (serde_json::json!({"startNumber": -1}), "startNumber"),
        (serde_json::json!({"destinationMode": "junto"}), "destinationMode"),
        (serde_json::json!({"qualty": 90}), "desconocido «qualty»"),
        (serde_json::json!({"format": "tiff", "bitDepth": 32}), "8 o 16"),
        (serde_json::json!({"rights": {"creator": "Ana"}, "metadata": "none"}), "«none»"),
        (serde_json::json!({"colorSpace": "lab"}), "espacio «lab»"),
        (serde_json::json!([]), "objeto"),
    ];
    for (p, texto) in casos {
        let e = ExportSettings::from_params(&p).expect_err(&p.to_string());
        assert!(e.contains(texto), "{p}: «{e}» no dice «{texto}»");
    }
}
