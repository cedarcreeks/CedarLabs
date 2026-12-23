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
