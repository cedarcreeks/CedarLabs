//! Las recetas de Fujifilm (T050): qué poner en la cámara para que el JPEG salga con el aspecto de un preset de fábrica.
//!
//! Una receta no lleva ajustes de revelado: señala su preset ([`crate::presets`]), que es lo que se aplica a la foto. La
//! ficha es para la X-T30 II, con las opciones y los nombres de su manual (fujifilm-dsc.com, «Image quality setting»).
//! **Los valores son una traducción a ojo del preset**: ninguna se ha comparado con un JPEG de la cámara, y la ficha lo dice
//! (`probada`). En color están «Wes Anderson» (T051) y «Eggers en color» (T062): sin pares, dicen hacia dónde ir
//! y no cuánto se parecen. No se copia ninguna tabla de color de Fujifilm ni recetas de otros.

/// Un ajuste de la ficha: el menú de la cámara tal como sale en inglés, su nombre en español y el valor que se pone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AjusteCamara {
    pub menu: &'static str,
    pub nombre: &'static str,
    pub valor: &'static str,
}

/// Una receta: el preset que la imita en CedarLabs y su ficha para la cámara.
#[derive(Debug, Clone, Copy)]
pub struct RecetaCamara {
    pub id: &'static str,
    pub nombre: &'static str,
    /// El id del preset de fábrica que se aplica a la foto.
    pub preset: &'static str,
    pub camara: &'static str,
    pub resumen: &'static str,
    pub ajustes: &'static [AjusteCamara],
    pub notas: &'static [&'static str],
    /// Si se ha comparado con un JPEG de la cámara de la misma toma.
    pub probada: bool,
}

const fn a(menu: &'static str, nombre: &'static str, valor: &'static str) -> AjusteCamara {
    AjusteCamara { menu, nombre, valor }
}

const NOTA_CLARIDAD: &str = "Con la claridad distinta de 0, la cámara tarda más en guardar cada foto.";
const NOTA_RAW: &str = "Con FINE + RAW te quedas también con la foto sin la receta.";

/// Las recetas, en el orden de la app.
pub const RECETAS: [RecetaCamara; 5] = [
    RecetaCamara {
        id: "fuji.eggers",
        nombre: "Eggers",
        preset: "cl.eggers",
        camara: "X-T30 II",
        resumen: "Blanco y negro duro y oscuro, como «El faro»: piel y rojos oscuros, cielo claro.",
        ajustes: &[
            a("FILM SIMULATION", "Simulación", "ACROS+G FILTER"),
            a("GRAIN EFFECT", "Grano", "STRONG, LARGE"),
            a("COLOR CHROME EFFECT", "Efecto Color Chrome", "OFF"),
            a("COLOR CHROME FX BLUE", "Color Chrome en azules", "OFF"),
            a("WHITE BALANCE", "Balance de blancos", "3200 K"),
            a("WB SHIFT", "Ajuste del balance", "R -5, B +5"),
            a("DYNAMIC RANGE", "Rango dinámico", "100%"),
            a("TONE CURVE: HIGHLIGHTS", "Tono de las altas luces", "+1"),
            a("TONE CURVE: SHADOWS", "Tono de las sombras", "+3"),
            a("SHARPNESS", "Nitidez", "-1"),
            a("HIGH ISO NR", "Reducción de ruido", "-4"),
            a("CLARITY", "Claridad", "+3"),
            a("EXPOSURE COMPENSATION", "Compensación de exposición", "-2/3"),
            a("IMAGE SIZE", "Formato", "3:2"),
            a("IMAGE QUALITY", "Calidad", "FINE + RAW"),
        ],
        notas: &[
            "El balance frío y su desplazamiento hacen de filtro. El manual no dice en texto hasta dónde llega el desplazamiento: si no llega a 5, pon el máximo.",
            NOTA_CLARIDAD,
            "La cámara no tiene el 1,19 : 1 de la película: se recorta aquí, en Recorte ▸ Proporción.",
            NOTA_RAW,
        ],
        probada: false,
    },
    RecetaCamara {
        id: "fuji.eggers-color",
        nombre: "Eggers en color",
        preset: "cl.eggers-color",
        camara: "X-T30 II",
        resumen: "Gris y apagado, como «La bruja»: cielo sin azul, verde muerto y la llama con su color.",
        ajustes: &[
            a("FILM SIMULATION", "Simulación", "ETERNA/CINEMA"),
            a("GRAIN EFFECT", "Grano", "WEAK, SMALL"),
            a("COLOR CHROME EFFECT", "Efecto Color Chrome", "OFF"),
            a("COLOR CHROME FX BLUE", "Color Chrome en azules", "OFF"),
            a("WHITE BALANCE", "Balance de blancos", "DAYLIGHT"),
            a("WB SHIFT", "Ajuste del balance", "R -1, B +1"),
            a("DYNAMIC RANGE", "Rango dinámico", "200%"),
            a("TONE CURVE: HIGHLIGHTS", "Tono de las altas luces", "-1"),
            a("TONE CURVE: SHADOWS", "Tono de las sombras", "0"),
            a("COLOR", "Color", "-3"),
            a("SHARPNESS", "Nitidez", "-1"),
            a("HIGH ISO NR", "Reducción de ruido", "-4"),
            a("CLARITY", "Claridad", "0"),
            a("EXPOSURE COMPENSATION", "Compensación de exposición", "-1/3"),
            a("IMAGE SIZE", "Formato", "3:2"),
            a("IMAGE QUALITY", "Calidad", "FINE + RAW"),
        ],
        notas: &[
            "La cámara apaga todos los colores a la vez: dejar la llama y quitar el azul y el verde sólo lo hace el preset.",
            "El desplazamiento del balance es muy poco: con el cielo cubierto ya sale frío. Con velas, déjalo en DAYLIGHT.",
            "El rango dinámico al 200% pide ISO 320 o más.",
            "Sus días son de cielo cubierto, al amanecer o al anochecer: a pleno sol no se parece.",
            NOTA_RAW,
        ],
        probada: false,
    },
    RecetaCamara {
        id: "fuji.wes-anderson",
        nombre: "Wes Anderson",
        preset: "cl.wes-anderson",
        camara: "X-T30 II",
        resumen: "Color suave y vivo a la vez: luces crema, sombras abiertas y tonos pastel.",
        ajustes: &[
            a("FILM SIMULATION", "Simulación", "PRO Neg. Std"),
            a("GRAIN EFFECT", "Grano", "WEAK, SMALL"),
            a("COLOR CHROME EFFECT", "Efecto Color Chrome", "OFF"),
            a("COLOR CHROME FX BLUE", "Color Chrome en azules", "OFF"),
            a("WHITE BALANCE", "Balance de blancos", "DAYLIGHT"),
            a("WB SHIFT", "Ajuste del balance", "R +2, B -4"),
            a("DYNAMIC RANGE", "Rango dinámico", "200%"),
            a("TONE CURVE: HIGHLIGHTS", "Tono de las altas luces", "-1"),
            a("TONE CURVE: SHADOWS", "Tono de las sombras", "-2"),
            a("COLOR", "Color", "+4"),
            a("SHARPNESS", "Nitidez", "-1"),
            a("HIGH ISO NR", "Reducción de ruido", "-4"),
            a("CLARITY", "Claridad", "0"),
            a("EXPOSURE COMPENSATION", "Compensación de exposición", "+1/3"),
            a("IMAGE SIZE", "Formato", "3:2"),
            a("IMAGE QUALITY", "Calidad", "FINE + RAW"),
        ],
        notas: &[
            "La cámara no cambia los tonos uno a uno: el cielo hacia el turquesa y los verdes apagados sólo los da el preset.",
            "El rango dinámico al 200% pide ISO 320 o más.",
            "El desplazamiento del balance da el tono crema. Con luz de bombillas sobra: déjalo en 0.",
            "En sus películas el color lo ponen los decorados y la ropa: busca paredes lisas, luz suave y la cámara de frente.",
            NOTA_RAW,
        ],
        probada: false,
    },
    RecetaCamara {
        id: "fuji.tri-x",
        nombre: "Estilo Tri-X",
        preset: "cl.tri-x",
        camara: "X-T30 II",
        resumen: "Blanco y negro de reportaje: contraste medio y grano marcado y fino.",
        ajustes: &[
            a("FILM SIMULATION", "Simulación", "ACROS"),
            a("GRAIN EFFECT", "Grano", "STRONG, SMALL"),
            a("COLOR CHROME EFFECT", "Efecto Color Chrome", "OFF"),
            a("COLOR CHROME FX BLUE", "Color Chrome en azules", "OFF"),
            a("WHITE BALANCE", "Balance de blancos", "AUTO"),
            a("WB SHIFT", "Ajuste del balance", "R 0, B 0"),
            a("DYNAMIC RANGE", "Rango dinámico", "100%"),
            a("TONE CURVE: HIGHLIGHTS", "Tono de las altas luces", "+1"),
            a("TONE CURVE: SHADOWS", "Tono de las sombras", "+2"),
            a("SHARPNESS", "Nitidez", "0"),
            a("HIGH ISO NR", "Reducción de ruido", "-4"),
            a("CLARITY", "Claridad", "0"),
            a("EXPOSURE COMPENSATION", "Compensación de exposición", "0"),
            a("IMAGE SIZE", "Formato", "3:2"),
            a("IMAGE QUALITY", "Calidad", "FINE + RAW"),
        ],
        notas: &[NOTA_RAW],
        probada: false,
    },
    RecetaCamara {
        id: "fuji.double-x",
        nombre: "Estilo Double-X",
        preset: "cl.double-x",
        camara: "X-T30 II",
        resumen: "El blanco y negro de cine: sombras más profundas que Tri-X y algo menos de grano.",
        ajustes: &[
            a("FILM SIMULATION", "Simulación", "ACROS"),
            a("GRAIN EFFECT", "Grano", "WEAK, SMALL"),
            a("COLOR CHROME EFFECT", "Efecto Color Chrome", "OFF"),
            a("COLOR CHROME FX BLUE", "Color Chrome en azules", "OFF"),
            a("WHITE BALANCE", "Balance de blancos", "AUTO"),
            a("WB SHIFT", "Ajuste del balance", "R 0, B 0"),
            a("DYNAMIC RANGE", "Rango dinámico", "100%"),
            a("TONE CURVE: HIGHLIGHTS", "Tono de las altas luces", "+1"),
            a("TONE CURVE: SHADOWS", "Tono de las sombras", "+3"),
            a("SHARPNESS", "Nitidez", "0"),
            a("HIGH ISO NR", "Reducción de ruido", "-4"),
            a("CLARITY", "Claridad", "0"),
            a("EXPOSURE COMPENSATION", "Compensación de exposición", "0"),
            a("IMAGE SIZE", "Formato", "3:2"),
            a("IMAGE QUALITY", "Calidad", "FINE + RAW"),
        ],
        notas: &[NOTA_RAW],
        probada: false,
    },
];

/// Los ajustes que guarda el fichero, en el orden de las fichas y con sus nombres.
const EN_EL_FICHERO: [(&str, &str); 14] = [
    ("FILM SIMULATION", "Simulación"),
    ("GRAIN EFFECT", "Grano"),
    ("COLOR CHROME EFFECT", "Efecto Color Chrome"),
    ("COLOR CHROME FX BLUE", "Color Chrome en azules"),
    ("WHITE BALANCE", "Balance de blancos"),
    ("WB SHIFT", "Ajuste del balance"),
    ("D RANGE PRIORITY", "Prioridad del rango dinámico"),
    ("DYNAMIC RANGE", "Rango dinámico"),
    ("TONE CURVE: HIGHLIGHTS", "Tono de las altas luces"),
    ("TONE CURVE: SHADOWS", "Tono de las sombras"),
    ("COLOR", "Color"),
    ("SHARPNESS", "Nitidez"),
    ("HIGH ISO NR", "Reducción de ruido"),
    ("CLARITY", "Claridad"),
];

/// Un ajuste con que se hizo una foto (T098): como [`AjusteCamara`], leído del fichero.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AjusteFoto {
    pub menu: &'static str,
    pub nombre: &'static str,
    pub valor: String,
}

/// En qué se aparta una foto de la ficha de su receta.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Cambio {
    pub nombre: &'static str,
    pub valor: String,
    pub ficha: &'static str,
}

/// La receta de las de aquí con que se hizo una foto, y lo que cambia.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RecetaFoto {
    pub id: &'static str,
    pub nombre: &'static str,
    pub cambia: Vec<Cambio>,
}

/// Como lo dice el menú de la cámara, desde como lo dice el lector de Lightcraft (los nombres de ExifTool).
fn como_en_la_camara(v: &str) -> String {
    if let Some(n) = v.strip_prefix("Unknown ") {
        return format!("desconocido {n}");
    }
    let suyo = match v {
        "F0/Standard (Provia)" => "PROVIA/STANDARD",
        "F1b/Studio Portrait Smooth Skin Tone (Astia)" => "ASTIA/SOFT",
        "Velvia/Vivid" | "F4/Velvia" => "Velvia/VIVID",
        "Pro Neg. Std" => "PRO Neg. Std",
        "Pro Neg. Hi" => "PRO Neg. Hi",
        "Eterna" => "ETERNA/CINEMA",
        "Classic Negative" => "CLASSIC Neg.",
        "Bleach Bypass" => "ETERNA BLEACH BYPASS",
        "Nostalgic Neg" => "NOSTALGIC Neg.",
        "B&W" => "MONOCHROME",
        "B&W Red Filter" => "MONOCHROME+R FILTER",
        "B&W Yellow Filter" => "MONOCHROME+Ye FILTER",
        "B&W Green Filter" => "MONOCHROME+G FILTER",
        "B&W Sepia" => "SEPIA",
        "Acros Red Filter" => "ACROS+R FILTER",
        "Acros Yellow Filter" => "ACROS+Ye FILTER",
        "Acros Green Filter" => "ACROS+G FILTER",
        "DR100" => "100%",
        "DR200" => "200%",
        "DR400" => "400%",
        "Off / Off" => "OFF",
        _ => "",
    };
    if !suyo.is_empty() {
        return suyo.into();
    }
    if let Some(k) = v.strip_prefix("Kelvin (").and_then(|k| k.strip_suffix(')')) {
        return k.into();
    }
    v.replace(" / ", ", ").replace('−', "-").to_uppercase()
}

/// Los ajustes de cámara que lleva el fichero (T098), con los menús y los valores de las fichas.
pub fn ajustes_de(r: &lightcraft_meta::FujiRecipe) -> Vec<AjusteFoto> {
    let mut v: Vec<(&str, String)> = vec![];
    for x in &r.rows {
        let menu = match x.label.as_str() {
            "Film simulation" => "FILM SIMULATION",
            "D-Range priority" => "D RANGE PRIORITY",
            "Dynamic range" => "DYNAMIC RANGE",
            "White balance" => "WHITE BALANCE",
            "White balance shift" => "WB SHIFT",
            "Grain" => "GRAIN EFFECT",
            "Highlight" => "TONE CURVE: HIGHLIGHTS",
            "Shadow" => "TONE CURVE: SHADOWS",
            "Color Chrome" => "COLOR CHROME EFFECT",
            "Color Chrome FX Blue" => "COLOR CHROME FX BLUE",
            "Sharpness" => "SHARPNESS",
            "Color" => "COLOR",
            "Noise reduction" => "HIGH ISO NR",
            "Clarity" => "CLARITY",
            "Highlight / Shadow" => {
                if let Some((luces, sombras)) = x.value.split_once(" / ") {
                    v.push(("TONE CURVE: HIGHLIGHTS", como_en_la_camara(luces)));
                    v.push(("TONE CURVE: SHADOWS", como_en_la_camara(sombras)));
                }
                continue;
            }
            _ => continue,
        };
        // En blanco y negro algunas guardan la simulación y su filtro: manda el filtro, que la nombra entera.
        let valor =
            x.value.rsplit_once(", ").filter(|_| menu == "FILM SIMULATION").map_or(x.value.as_str(), |(_, f)| f);
        v.push((menu, como_en_la_camara(valor)));
    }
    EN_EL_FICHERO
        .iter()
        .filter_map(|(menu, nombre)| {
            let valor = v.iter().find(|x| x.0 == *menu)?.1.clone();
            Some(AjusteFoto { menu, nombre, valor })
        })
        .collect()
}

/// Lo más que puede apartarse una foto de una ficha para seguir siendo esa receta, y lo menos que ha de poderse comparar.
const CAMBIOS: usize = 2;
const COMPARABLES: usize = 8;

/// De qué receta de las de aquí son esos ajustes: la misma simulación y dos cambios como mucho. Entre dos fichas igual de cerca,
/// ninguna. Lo que la cámara no guarda, o no tiene, no cuenta.
pub fn receta_de(ajustes: &[AjusteFoto]) -> Option<RecetaFoto> {
    let de = |menu: &str| ajustes.iter().find(|a| a.menu == menu).map(|a| a.valor.as_str());
    let mut cerca: Vec<RecetaFoto> = RECETAS
        .iter()
        .filter(|r| r.ajustes.iter().any(|a| a.menu == "FILM SIMULATION" && de(a.menu) == Some(a.valor)))
        .filter(|r| r.ajustes.iter().filter(|a| de(a.menu).is_some()).count() >= COMPARABLES)
        .map(|r| {
            let otro = |a: &AjusteCamara| {
                let valor = de(a.menu).filter(|v| *v != a.valor)?;
                Some(Cambio { nombre: a.nombre, valor: valor.into(), ficha: a.valor })
            };
            RecetaFoto { id: r.id, nombre: r.nombre, cambia: r.ajustes.iter().filter_map(otro).collect() }
        })
        .filter(|r| r.cambia.len() <= CAMBIOS)
        .collect();
    cerca.sort_by_key(|r| r.cambia.len());
    if cerca.len() > 1 && cerca[0].cambia.len() == cerca[1].cambia.len() {
        return None;
    }
    cerca.into_iter().next()
}

/// Las recetas para la app, con toda su ficha:
/// `[{id, nombre, preset, camara, resumen, probada, ajustes: [{menu, nombre, valor}], notas}]`, en el orden de [`RECETAS`].
pub fn recetas_json() -> String {
    let l: Vec<_> = RECETAS
        .iter()
        .map(|r| {
            let ajustes: Vec<_> = r
                .ajustes
                .iter()
                .map(|x| serde_json::json!({"menu": x.menu, "nombre": x.nombre, "valor": x.valor}))
                .collect();
            serde_json::json!({
                "id": r.id, "nombre": r.nombre, "preset": r.preset, "camara": r.camara, "resumen": r.resumen,
                "probada": r.probada, "ajustes": ajustes, "notas": r.notas,
            })
        })
        .collect();
    serde_json::Value::Array(l).to_string()
}
