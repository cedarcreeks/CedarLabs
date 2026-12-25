//! Los ajustes preestablecidos de fábrica de Lightcraft (I13.2, D4, DT032), portados como datos: viven en su crate
//! `engine` (`crates/engine/src/presets.rs`, `builtin()`, rev `8bafed2`), que CedarLabs no enlaza (§33). Copyright (c) 2026
//! ArtCraft Team and the LightCraft contributors, MIT o Apache-2.0 (`THIRD_PARTY.md`). Los ajustes van tal cual, en el
//! orden de Lightcraft, y `tests/presets.rs` los compara con su código; lo de CedarLabs es el nombre en español.
//!
//! Se aplican con `lightcraft_develop::Preset::apply_on`, que sí se enlaza: con estos presets es lo mismo que hace
//! `apply_preset_to_photo` de Lightcraft (ninguno nombra un solo número del balance, la conversión del negativo ni
//! máscaras; un test lo comprueba en su código).
//!
//! Detrás van los de CedarLabs (`PROPIOS`, ids `cl.…`), con las mismas reglas: «Noritsu» (T042, DT072) y los de blanco y negro, «Estilo Tri-X» y
//! «Estilo Double-X» (T045, DT074).

use cedar_engine::{Error, Result};
use lightcraft_develop::{Preset, ProcessVersion};

use crate::Develop;

/// Un preset de fábrica: su id y su nombre en Lightcraft, su grupo (el de Lightcraft), su nombre en español y sus
/// ajustes parciales en JSON, tal cual.
#[derive(Debug, Clone, Copy)]
pub struct PresetFabrica {
    pub id: &'static str,
    pub original: &'static str,
    pub grupo: &'static str,
    pub nombre: &'static str,
    pub ajustes: &'static str,
}

/// Los grupos, en el orden en que aparecen por primera vez en la lista de Lightcraft, con su nombre en español.
pub const GRUPOS_PRESETS: [(&str, &str); 10] = [
    ("Color", "Color"),
    ("Film", "Película"),
    ("B&W", "Blanco y negro"),
    ("Landscape", "Paisaje"),
    ("Portrait", "Retrato"),
    ("Style", "Estilo"),
    ("Urban", "Urbano"),
    ("Food", "Comida"),
    ("Seasons", "Estaciones"),
    ("Vintage", "Antiguo"),
];

/// Los presets, en el orden de Lightcraft.
pub const PRESETS: [PresetFabrica; 41] = [
    PresetFabrica {
        id: "lc.warm-glow",
        original: "Warm Glow",
        grupo: "Color",
        nombre: "Brillo cálido",
        ajustes: r#"{"treatment": "color", "wb": {"mode": "custom", "temp": 7200.0, "tint": 8.0}, "light": {"contrast": 8.0, "shadows": 12.0}, "color": {"vibrance": 18.0}}"#,
    },
    PresetFabrica {
        id: "lc.cool-morning",
        original: "Cool Morning",
        grupo: "Color",
        nombre: "Mañana fría",
        ajustes: r#"{"treatment": "color", "wb": {"mode": "custom", "temp": 5600.0, "tint": -4.0}, "light": {"highlights": -20.0}, "color": {"vibrance": 10.0}, "grading": {"shadows": {"hue": 215.0, "sat": 12.0, "lum": 0.0}}}"#,
    },
    PresetFabrica {
        id: "lc.teal-orange",
        original: "Teal & Orange",
        grupo: "Color",
        nombre: "Turquesa y naranja",
        ajustes: r#"{"treatment": "color", "grading": {"shadows": {"hue": 195.0, "sat": 28.0, "lum": 0.0}, "highlights": {"hue": 35.0, "sat": 22.0, "lum": 0.0}, "balance": 10.0}, "color": {"vibrance": 12.0}, "light": {"contrast": 14.0}}"#,
    },
    PresetFabrica {
        id: "lc.vivid-pop",
        original: "Vivid Pop",
        grupo: "Color",
        nombre: "Color vivo",
        ajustes: r#"{"treatment": "color", "color": {"vibrance": 40.0, "saturation": 8.0}, "light": {"contrast": 18.0, "whites": 10.0, "blacks": -10.0}, "effects": {"clarity": 12.0}}"#,
    },
    PresetFabrica {
        id: "lc.soft-pastel",
        original: "Soft Pastel",
        grupo: "Color",
        nombre: "Pastel suave",
        ajustes: r#"{"treatment": "color", "light": {"contrast": -25.0, "highlights": -30.0, "shadows": 35.0, "blacks": 20.0}, "color": {"saturation": -18.0, "vibrance": 10.0}, "curve": {"shadows": 25.0}}"#,
    },
    PresetFabrica {
        id: "lc.faded-matte",
        original: "Faded Matte",
        grupo: "Film",
        nombre: "Mate desvaído",
        ajustes: r#"{"treatment": "color", "curve": {"shadows": 40.0, "highlights": -15.0}, "light": {"contrast": -10.0}, "color": {"saturation": -12.0}, "grain": {"amount": 18.0, "size": 25.0, "roughness": 50.0}}"#,
    },
    PresetFabrica {
        id: "lc.warm-film",
        original: "Warm Film",
        grupo: "Film",
        nombre: "Película cálida",
        ajustes: r#"{"treatment": "color", "wb": {"mode": "custom", "temp": 6900.0, "tint": 5.0}, "curve": {"shadows": 22.0}, "grading": {"highlights": {"hue": 45.0, "sat": 15.0, "lum": 0.0}}, "grain": {"amount": 22.0, "size": 30.0, "roughness": 55.0}, "vignette": {"amount": -12.0}}"#,
    },
    PresetFabrica {
        id: "lc.muted-film",
        original: "Muted Film",
        grupo: "Film",
        nombre: "Película apagada",
        ajustes: r#"{"treatment": "color", "color": {"saturation": -25.0, "vibrance": 5.0}, "light": {"contrast": 10.0}, "curve": {"shadows": 18.0}, "grain": {"amount": 15.0}}"#,
    },
    PresetFabrica {
        id: "lc.bw-high-contrast",
        original: "High Contrast B&W",
        grupo: "B&W",
        nombre: "B/N de alto contraste",
        ajustes: r#"{"treatment": "bw", "light": {"contrast": 45.0, "whites": 20.0, "blacks": -25.0}, "effects": {"clarity": 20.0}, "bw_mix": {"blue": -30.0, "red": 15.0}}"#,
    },
    PresetFabrica {
        id: "lc.bw-soft",
        original: "Soft B&W",
        grupo: "B&W",
        nombre: "B/N suave",
        ajustes: r#"{"treatment": "bw", "light": {"contrast": -15.0, "shadows": 25.0}, "curve": {"shadows": 15.0}}"#,
    },
    PresetFabrica {
        id: "lc.bw-selenium",
        original: "Selenium Tone",
        grupo: "B&W",
        nombre: "Virado al selenio",
        ajustes: r#"{"treatment": "bw", "light": {"contrast": 20.0}, "grading": {"shadows": {"hue": 285.0, "sat": 18.0, "lum": 0.0}, "highlights": {"hue": 40.0, "sat": 10.0, "lum": 0.0}}}"#,
    },
    PresetFabrica {
        id: "lc.crisp-landscape",
        original: "Crisp Landscape",
        grupo: "Landscape",
        nombre: "Paisaje nítido",
        ajustes: r#"{"treatment": "color", "light": {"highlights": -45.0, "shadows": 30.0, "contrast": 12.0}, "effects": {"clarity": 22.0, "dehaze": 12.0, "texture": 15.0}, "color": {"vibrance": 25.0}}"#,
    },
    PresetFabrica {
        id: "lc.golden-hour",
        original: "Golden Hour",
        grupo: "Landscape",
        nombre: "Hora dorada",
        ajustes: r#"{"treatment": "color", "wb": {"mode": "custom", "temp": 7600.0, "tint": 12.0}, "light": {"highlights": -35.0, "shadows": 20.0}, "grading": {"highlights": {"hue": 38.0, "sat": 25.0, "lum": 5.0}}, "vignette": {"amount": -15.0}}"#,
    },
    PresetFabrica {
        id: "lc.blue-hour",
        original: "Blue Hour Boost",
        grupo: "Landscape",
        nombre: "Hora azul intensa",
        ajustes: r#"{"treatment": "color", "wb": {"mode": "custom", "temp": 5200.0, "tint": 6.0}, "light": {"shadows": 25.0, "exposure": 0.2}, "mixer": {"blue": {"hue": 0.0, "sat": 25.0, "lum": 0.0}, "purple": {"hue": 0.0, "sat": 15.0, "lum": 0.0}}}"#,
    },
    PresetFabrica {
        id: "lc.soft-skin",
        original: "Soft Skin",
        grupo: "Portrait",
        nombre: "Piel suave",
        ajustes: r#"{"treatment": "color", "effects": {"texture": -25.0, "clarity": -10.0}, "light": {"contrast": -5.0, "shadows": 15.0}, "mixer": {"orange": {"hue": 0.0, "sat": -8.0, "lum": 10.0}}}"#,
    },
    PresetFabrica {
        id: "lc.bright-airy",
        original: "Bright & Airy",
        grupo: "Portrait",
        nombre: "Luminoso y aireado",
        ajustes: r#"{"treatment": "color", "light": {"exposure": 0.45, "contrast": -15.0, "highlights": -40.0, "shadows": 40.0, "whites": 15.0}, "color": {"vibrance": 8.0, "saturation": -8.0}}"#,
    },
    PresetFabrica {
        id: "lc.moody",
        original: "Moody",
        grupo: "Style",
        nombre: "Sombrío",
        ajustes: r#"{"treatment": "color", "light": {"exposure": -0.3, "contrast": 20.0, "highlights": -30.0, "blacks": -15.0}, "color": {"saturation": -20.0}, "grading": {"shadows": {"hue": 200.0, "sat": 15.0, "lum": -5.0}}, "vignette": {"amount": -30.0}}"#,
    },
    PresetFabrica {
        id: "lc.cinematic",
        original: "Cinematic",
        grupo: "Style",
        nombre: "Cinematográfico",
        ajustes: r#"{"treatment": "color", "curve": {"shadows": 20.0, "highlights": -10.0}, "grading": {"shadows": {"hue": 190.0, "sat": 25.0, "lum": 0.0}, "highlights": {"hue": 30.0, "sat": 18.0, "lum": 0.0}}, "light": {"contrast": 15.0}, "vignette": {"amount": -20.0}}"#,
    },
    PresetFabrica {
        id: "lc.moody-portrait",
        original: "Moody Portrait",
        grupo: "Portrait",
        nombre: "Retrato sombrío",
        ajustes: r#"{"treatment": "color", "light": {"exposure": -0.25, "contrast": 20.0, "highlights": -30.0, "blacks": -12.0}, "color": {"saturation": -15.0}, "vignette": {"amount": -25.0, "midpoint": 40.0}, "mixer": {"orange": {"sat": 6.0}}}"#,
    },
    PresetFabrica {
        id: "lc.golden-glow",
        original: "Golden Glow",
        grupo: "Portrait",
        nombre: "Resplandor dorado",
        ajustes: r#"{"treatment": "color", "grading": {"highlights": {"hue": 40.0, "sat": 18.0, "lum": 0.0}, "midtones": {"hue": 35.0, "sat": 8.0, "lum": 0.0}}, "light": {"shadows": 15.0}, "effects": {"clarity": -8.0}}"#,
    },
    PresetFabrica {
        id: "lc.clean-studio",
        original: "Clean Studio",
        grupo: "Portrait",
        nombre: "Estudio limpio",
        ajustes: r#"{"treatment": "color", "light": {"contrast": 10.0, "whites": 15.0, "blacks": -8.0}, "effects": {"texture": -10.0}, "color": {"vibrance": 5.0}}"#,
    },
    PresetFabrica {
        id: "lc.crisp-vista",
        original: "Crisp Vista",
        grupo: "Landscape",
        nombre: "Vista nítida",
        ajustes: r#"{"treatment": "color", "effects": {"dehaze": 15.0, "clarity": 18.0, "texture": 12.0}, "light": {"contrast": 12.0, "highlights": -25.0, "shadows": 18.0}, "color": {"vibrance": 20.0}}"#,
    },
    PresetFabrica {
        id: "lc.deep-sky",
        original: "Deep Sky",
        grupo: "Landscape",
        nombre: "Cielo profundo",
        ajustes: r#"{"treatment": "color", "mixer": {"blue": {"lum": -25.0, "sat": 15.0}, "aqua": {"lum": -10.0}}, "light": {"highlights": -30.0}, "effects": {"dehaze": 10.0}}"#,
    },
    PresetFabrica {
        id: "lc.lush-greens",
        original: "Lush Greens",
        grupo: "Landscape",
        nombre: "Verdes frondosos",
        ajustes: r#"{"treatment": "color", "mixer": {"green": {"hue": 12.0, "sat": 18.0, "lum": 8.0}, "yellow": {"hue": 10.0, "sat": 10.0}}, "color": {"vibrance": 12.0}, "effects": {"clarity": 8.0}}"#,
    },
    PresetFabrica {
        id: "lc.desert-warmth",
        original: "Desert Warmth",
        grupo: "Landscape",
        nombre: "Calidez del desierto",
        ajustes: r#"{"treatment": "color", "mixer": {"orange": {"sat": 15.0, "lum": 5.0}, "yellow": {"hue": -8.0, "sat": 10.0}, "blue": {"sat": -10.0}}, "grading": {"highlights": {"hue": 38.0, "sat": 12.0, "lum": 0.0}}, "light": {"contrast": 10.0}}"#,
    },
    PresetFabrica {
        id: "lc.misty-morning",
        original: "Misty Morning",
        grupo: "Landscape",
        nombre: "Mañana brumosa",
        ajustes: r#"{"treatment": "color", "effects": {"dehaze": -18.0, "clarity": -12.0}, "light": {"contrast": -18.0, "highlights": -10.0}, "grading": {"shadows": {"hue": 210.0, "sat": 10.0, "lum": 0.0}}, "color": {"saturation": -10.0}}"#,
    },
    PresetFabrica {
        id: "lc.gritty-street",
        original: "Gritty Street",
        grupo: "Urban",
        nombre: "Calle áspera",
        ajustes: r#"{"treatment": "color", "effects": {"clarity": 35.0, "texture": 20.0}, "light": {"contrast": 25.0, "blacks": -15.0}, "color": {"saturation": -30.0}, "vignette": {"amount": -18.0}}"#,
    },
    PresetFabrica {
        id: "lc.neon-night",
        original: "Neon Night",
        grupo: "Urban",
        nombre: "Noche de neón",
        ajustes: r#"{"treatment": "color", "mixer": {"magenta": {"sat": 20.0}, "purple": {"sat": 18.0}, "blue": {"sat": 12.0}, "aqua": {"sat": 15.0}}, "light": {"contrast": 18.0, "blacks": -12.0}, "color": {"vibrance": 15.0}, "grading": {"shadows": {"hue": 250.0, "sat": 15.0, "lum": 0.0}}}"#,
    },
    PresetFabrica {
        id: "lc.concrete-cool",
        original: "Concrete Cool",
        grupo: "Urban",
        nombre: "Hormigón frío",
        ajustes: r#"{"treatment": "color", "grading": {"shadows": {"hue": 205.0, "sat": 14.0, "lum": 0.0}, "highlights": {"hue": 200.0, "sat": 6.0, "lum": 0.0}}, "color": {"saturation": -20.0}, "light": {"contrast": 12.0}, "effects": {"clarity": 15.0}}"#,
    },
    PresetFabrica {
        id: "lc.faded-urban",
        original: "Faded Urban",
        grupo: "Urban",
        nombre: "Ciudad desvaída",
        ajustes: r#"{"treatment": "color", "curve": {"shadows": 30.0}, "color": {"saturation": -22.0}, "light": {"contrast": -8.0}, "grain": {"amount": 12.0, "size": 25.0, "roughness": 45.0}}"#,
    },
    PresetFabrica {
        id: "lc.fresh-bright",
        original: "Fresh & Bright",
        grupo: "Food",
        nombre: "Fresco y luminoso",
        ajustes: r#"{"treatment": "color", "light": {"exposure": 0.25, "shadows": 20.0, "whites": 10.0}, "color": {"vibrance": 22.0}, "effects": {"texture": 15.0}}"#,
    },
    PresetFabrica {
        id: "lc.warm-table",
        original: "Warm Table",
        grupo: "Food",
        nombre: "Mesa cálida",
        ajustes: r#"{"treatment": "color", "grading": {"midtones": {"hue": 32.0, "sat": 10.0, "lum": 0.0}}, "mixer": {"orange": {"sat": 10.0}, "red": {"sat": 8.0}}, "light": {"contrast": 8.0}}"#,
    },
    PresetFabrica {
        id: "lc.dark-moody-food",
        original: "Dark & Moody",
        grupo: "Food",
        nombre: "Oscuro y sombrío",
        ajustes: r#"{"treatment": "color", "light": {"exposure": -0.3, "contrast": 22.0, "highlights": -20.0, "blacks": -15.0}, "effects": {"texture": 18.0}, "vignette": {"amount": -22.0}}"#,
    },
    PresetFabrica {
        id: "lc.autumn-gold",
        original: "Autumn Gold",
        grupo: "Seasons",
        nombre: "Oro de otoño",
        ajustes: r#"{"treatment": "color", "mixer": {"green": {"hue": -30.0, "sat": -10.0}, "yellow": {"hue": -15.0, "sat": 15.0}, "orange": {"sat": 18.0}}, "grading": {"highlights": {"hue": 40.0, "sat": 10.0, "lum": 0.0}}}"#,
    },
    PresetFabrica {
        id: "lc.winter-blue",
        original: "Winter Blue",
        grupo: "Seasons",
        nombre: "Azul de invierno",
        ajustes: r#"{"treatment": "color", "grading": {"shadows": {"hue": 215.0, "sat": 18.0, "lum": 0.0}, "highlights": {"hue": 205.0, "sat": 8.0, "lum": 0.0}}, "color": {"saturation": -12.0}, "light": {"whites": 12.0}}"#,
    },
    PresetFabrica {
        id: "lc.spring-fresh",
        original: "Spring Fresh",
        grupo: "Seasons",
        nombre: "Primavera fresca",
        ajustes: r#"{"treatment": "color", "mixer": {"green": {"hue": 10.0, "sat": 12.0, "lum": 10.0}, "magenta": {"sat": 10.0}}, "light": {"shadows": 15.0}, "color": {"vibrance": 15.0}}"#,
    },
    PresetFabrica {
        id: "lc.summer-haze",
        original: "Summer Haze",
        grupo: "Seasons",
        nombre: "Bruma de verano",
        ajustes: r#"{"treatment": "color", "effects": {"dehaze": -12.0}, "curve": {"shadows": 18.0}, "grading": {"highlights": {"hue": 45.0, "sat": 14.0, "lum": 0.0}}, "light": {"contrast": -10.0}}"#,
    },
    PresetFabrica {
        id: "lc.instant-70s",
        original: "Instant ’70s",
        grupo: "Vintage",
        nombre: "Instantánea de los 70",
        ajustes: r#"{"treatment": "color", "curve": {"shadows": 28.0, "highlights": -18.0}, "grading": {"shadows": {"hue": 170.0, "sat": 14.0, "lum": 0.0}, "highlights": {"hue": 45.0, "sat": 18.0, "lum": 0.0}}, "color": {"saturation": -10.0}, "vignette": {"amount": -15.0}, "grain": {"amount": 20.0, "size": 30.0, "roughness": 55.0}}"#,
    },
    PresetFabrica {
        id: "lc.cross-process",
        original: "Cross Process",
        grupo: "Vintage",
        nombre: "Proceso cruzado",
        ajustes: r#"{"treatment": "color", "grading": {"shadows": {"hue": 230.0, "sat": 25.0, "lum": 0.0}, "highlights": {"hue": 60.0, "sat": 25.0, "lum": 0.0}}, "light": {"contrast": 22.0}, "color": {"saturation": 10.0}}"#,
    },
    PresetFabrica {
        id: "lc.bleach-bypass",
        original: "Bleach Bypass",
        grupo: "Vintage",
        nombre: "Sin blanqueo",
        ajustes: r#"{"treatment": "color", "color": {"saturation": -40.0}, "light": {"contrast": 35.0, "highlights": -15.0}, "effects": {"clarity": 15.0}}"#,
    },
    PresetFabrica {
        id: "lc.bw-sepia",
        original: "Sepia Tone",
        grupo: "B&W",
        nombre: "Virado sepia",
        ajustes: r#"{"treatment": "bw", "grading": {"shadows": {"hue": 32.0, "sat": 22.0, "lum": 0.0}, "highlights": {"hue": 42.0, "sat": 18.0, "lum": 0.0}}, "curve": {"shadows": 10.0}}"#,
    },
];

/// Los grupos de los presets de CedarLabs.
pub const GRUPOS_PROPIOS: [(&str, &str); 1] = [("Lab", "Laboratorio")];

/// Los presets de CedarLabs.
///
/// «Noritsu» (T042, DT072): el aspecto de los escaneos de un minilab Noritsu, ajustado con el motor contra cinco fotos de
/// una tira de C-41 escaneadas en un laboratorio y juzgado siempre en la que quedaba fuera (`docs/RESEARCH.md`).
/// Va encima de la medida de cada foto. Las filas del mezclador suman 100 y la curva es la misma para los tres canales: un
/// gris sigue siendo gris. Los puntos de la curva, como `{x, y}`: es la forma que Lightcraft sabe graduar con la cantidad.
///
/// «Estilo Tri-X» y «Estilo Double-X» (T045, DT074): el tono de cada película copiada en un papel normal, calculado de las
/// curvas que publican Kodak e Ilford, y el grano que le falta al escaneo para llegar al de la ficha. Los valores salen de
/// `datos/tira_bn_2026-12-22/` (`curva_preset.py`, `ajusta_bn.py`; `docs/RESEARCH.md`). No imitan su respuesta a los colores.
///
/// «Eggers» (T048, DT075): el estilo de Robert Eggers en blanco y negro, el de *El faro* (2019), de cómo se rodó según *American Cinematographer* y Kodak:
/// Double-X revelada algo corta y copiada más dura y más oscura, un filtro que no deja pasar el rojo (`bw_mix`; en un
/// negativo de blanco y negro no hace nada) y el grano de un fotograma de cine (`curva_faro.py`, `juzga_faro.py`, `mezcla_faro.py`).
///
/// «Wes Anderson» (T051, DT078): una curva suave con el negro levantado, luces crema, la saturación subida al final (como en
/// la copia de *Asteroid City*) y el mezclador ajustado para llevar cada color hacia la paleta publicada de sus películas sin
/// mover la piel (`datos/wes_2026-12-22/`: `paleta.py`, `ajusta.py`, `juzga.py`). El color de verdad está en sus decorados.
///
/// «Eggers en color» (T062, DT088): el estilo de sus películas en color (*La bruja*, *El hombre del norte*, *Nosferatu*), de cómo
/// se rodaron según *American Cinematographer* y The Film Stage: todo apagado menos la llama, aparte el cielo y el follaje, y
/// las luces con tope. La curva y el tinte frío son gusto; el mezclador, ajustado para cumplir su criterio en una carta
/// (`datos/eggers_color_2026-12-23/`: `ajusta.py`, `busca.py`, `juzga.py`). La niebla la pone el día.
pub const PROPIOS: [PresetFabrica; 6] = [
    PresetFabrica {
        id: "cl.noritsu",
        original: "Noritsu",
        grupo: "Lab",
        nombre: "Noritsu",
        ajustes: r#"{"treatment": "color", "channel_mixer": {"red": {"red": 119.0, "green": -23.0, "blue": 4.0}, "green": {"red": 0.0, "green": 93.0, "blue": 7.0}, "blue": {"red": -6.0, "green": 37.0, "blue": 69.0}}, "curve": {"master": [{"x": 0.0, "y": 0.0}, {"x": 0.06, "y": 0.03}, {"x": 0.14, "y": 0.066}, {"x": 0.28, "y": 0.183}, {"x": 0.45, "y": 0.417}, {"x": 0.65, "y": 0.751}, {"x": 0.85, "y": 0.925}, {"x": 1.0, "y": 1.0}]}, "color": {"saturation": 7.0}, "mixer": {"orange": {"hue": 7.0, "lum": -2.0}, "yellow": {"hue": 14.0, "sat": 18.0, "lum": -2.0}, "green": {"hue": -14.0, "sat": 1.0, "lum": -2.0}, "aqua": {"hue": -4.0, "sat": 1.0, "lum": -1.0}}}"#,
    },
    PresetFabrica {
        id: "cl.tri-x",
        original: "Tri-X look",
        grupo: "B&W",
        nombre: "Estilo Tri-X",
        ajustes: r#"{"treatment": "bw", "curve": {"master": [{"x": 0.0, "y": 0.0}, {"x": 0.03, "y": 0.015}, {"x": 0.08, "y": 0.028}, {"x": 0.13, "y": 0.04}, {"x": 0.18, "y": 0.082}, {"x": 0.25, "y": 0.179}, {"x": 0.34, "y": 0.297}, {"x": 0.46, "y": 0.46}, {"x": 0.6, "y": 0.617}, {"x": 0.75, "y": 0.805}, {"x": 0.88, "y": 0.939}, {"x": 1.0, "y": 1.0}]}, "grain": {"amount": 51.0, "size": 40.0, "roughness": 50.0}}"#,
    },
    PresetFabrica {
        id: "cl.double-x",
        original: "Double-X look",
        grupo: "B&W",
        nombre: "Estilo Double-X",
        ajustes: r#"{"treatment": "bw", "curve": {"master": [{"x": 0.0, "y": 0.0}, {"x": 0.03, "y": 0.015}, {"x": 0.08, "y": 0.028}, {"x": 0.13, "y": 0.04}, {"x": 0.18, "y": 0.052}, {"x": 0.25, "y": 0.138}, {"x": 0.34, "y": 0.252}, {"x": 0.46, "y": 0.433}, {"x": 0.6, "y": 0.605}, {"x": 0.75, "y": 0.802}, {"x": 0.88, "y": 0.94}, {"x": 1.0, "y": 1.0}]}, "grain": {"amount": 42.0, "size": 40.0, "roughness": 50.0}}"#,
    },
    PresetFabrica {
        id: "cl.eggers",
        original: "Eggers",
        grupo: "B&W",
        nombre: "Eggers",
        ajustes: r#"{"treatment": "bw", "bw_mix": {"red": -69.0, "orange": -62.0, "yellow": -55.0, "green": -13.0, "aqua": 44.0, "blue": 71.0, "purple": 58.0, "magenta": -9.0}, "curve": {"master": [{"x": 0.0, "y": 0.0}, {"x": 0.03, "y": 0.01}, {"x": 0.08, "y": 0.019}, {"x": 0.13, "y": 0.028}, {"x": 0.18, "y": 0.036}, {"x": 0.25, "y": 0.101}, {"x": 0.34, "y": 0.198}, {"x": 0.46, "y": 0.361}, {"x": 0.6, "y": 0.514}, {"x": 0.75, "y": 0.686}, {"x": 0.88, "y": 0.813}, {"x": 1.0, "y": 0.911}]}, "effects": {"clarity": 18.0, "texture": 12.0}, "grain": {"amount": 79.0, "size": 66.0, "roughness": 50.0}}"#,
    },
    PresetFabrica {
        id: "cl.wes-anderson",
        original: "Wes Anderson look",
        grupo: "Style",
        nombre: "Wes Anderson",
        ajustes: r#"{"treatment": "color", "curve": {"master": [{"x": 0, "y": 0.08}, {"x": 0.08, "y": 0.125}, {"x": 0.2, "y": 0.238}, {"x": 0.4, "y": 0.455}, {"x": 0.6, "y": 0.66}, {"x": 0.8, "y": 0.85}, {"x": 0.92, "y": 0.945}, {"x": 1, "y": 0.985}]}, "color": {"saturation": 9.0}, "grading": {"midtones": {"hue": 45.0, "sat": 5.0, "lum": 1.0}, "highlights": {"hue": 55.0, "sat": 34.0, "lum": 1.0}, "blending": 44.0, "balance": -76.0}, "grain": {"amount": 14, "size": 22, "roughness": 45}, "mixer": {"red": {"hue": 16.0, "sat": 25.0, "lum": 1.0}, "orange": {"hue": 1.0, "sat": -15.0, "lum": -1.0}, "yellow": {"hue": -1.0, "sat": 38.0, "lum": -17.0}, "green": {"hue": -17.0, "sat": -33.0, "lum": 4.0}, "aqua": {"hue": 2.0, "sat": 4.0, "lum": 4.0}, "blue": {"hue": -16.0, "sat": -22.0, "lum": -3.0}, "purple": {"hue": 20.0, "sat": -39.0, "lum": -8.0}, "magenta": {"hue": 74.0, "sat": -1.0, "lum": 29.0}}}"#,
    },
    PresetFabrica {
        id: "cl.eggers-color",
        original: "Eggers colour",
        grupo: "Style",
        nombre: "Eggers en color",
        ajustes: r#"{"treatment": "color", "curve": {"master": [{"x": 0, "y": 0.03}, {"x": 0.08, "y": 0.092}, {"x": 0.2, "y": 0.205}, {"x": 0.4, "y": 0.392}, {"x": 0.6, "y": 0.586}, {"x": 0.8, "y": 0.765}, {"x": 0.92, "y": 0.86}, {"x": 1, "y": 0.915}]}, "color": {"saturation": -21.0, "vibrance": 3.0}, "grading": {"shadows": {"hue": 233.0, "sat": 7.0, "lum": 0.0}, "midtones": {"hue": 229.0, "sat": 2.0, "lum": 1.0}, "blending": 5.0, "balance": 17.0}, "grain": {"amount": 10, "size": 25, "roughness": 50}, "mixer": {"red": {"hue": 17.0, "sat": 24.0, "lum": 8.0}, "orange": {"hue": 0.0, "sat": 44.0, "lum": -2.0}, "yellow": {"hue": 15.0, "sat": 3.0, "lum": -44.0}, "green": {"hue": -4.0, "sat": -61.0, "lum": -7.0}, "aqua": {"hue": 4.0, "sat": -59.0, "lum": -3.0}, "blue": {"hue": -1.0, "sat": -50.0, "lum": -20.0}, "purple": {"hue": -3.0, "sat": -54.0, "lum": -24.0}, "magenta": {"hue": -8.0, "sat": -49.0, "lum": -14.0}}}"#,
    },
];

/// Los de CedarLabs que mueven el mezclador o la gradación, como eran con el proceso 19: es lo que se pone en una foto guardada con un
/// proceso anterior al 22, donde esos controles son otros. Los de [`PROPIOS`] están ajustados para dar ese mismo aspecto con el proceso
/// de las fotos nuevas (T094, DT129).
const PROPIOS_DE_ANTES: [(&str, &str); 3] = [
    (
        "cl.noritsu",
        r#"{"treatment": "color", "channel_mixer": {"red": {"red": 119.0, "green": -23.0, "blue": 4.0}, "green": {"red": 0.0, "green": 93.0, "blue": 7.0}, "blue": {"red": -6.0, "green": 37.0, "blue": 69.0}}, "curve": {"master": [{"x": 0.0, "y": 0.0}, {"x": 0.06, "y": 0.03}, {"x": 0.14, "y": 0.066}, {"x": 0.28, "y": 0.183}, {"x": 0.45, "y": 0.417}, {"x": 0.65, "y": 0.751}, {"x": 0.85, "y": 0.925}, {"x": 1.0, "y": 1.0}]}, "color": {"saturation": 6.0}, "mixer": {"yellow": {"hue": 32.0, "sat": 13.0}, "orange": {"hue": 26.0}, "aqua": {"hue": 2.0, "sat": 3.0}, "green": {"hue": -24.0}}}"#,
    ),
    (
        "cl.wes-anderson",
        r#"{"treatment": "color", "curve": {"master": [{"x": 0, "y": 0.08}, {"x": 0.08, "y": 0.125}, {"x": 0.2, "y": 0.238}, {"x": 0.4, "y": 0.455}, {"x": 0.6, "y": 0.66}, {"x": 0.8, "y": 0.85}, {"x": 0.92, "y": 0.945}, {"x": 1, "y": 0.985}]}, "color": {"saturation": 19.0}, "grading": {"highlights": {"hue": 46, "sat": 8}, "midtones": {"hue": 46, "sat": 5}}, "grain": {"amount": 14, "size": 22, "roughness": 45}, "mixer": {"red": {"hue": 5.0, "sat": -8.0, "lum": -4.0}, "orange": {"hue": -9.0, "sat": -23.0, "lum": -4.0}, "yellow": {"hue": -15.0, "sat": 0.0, "lum": -15.0}, "green": {"hue": -24.0, "sat": -43.0, "lum": 11.0}, "aqua": {"hue": 7.0, "sat": 1.0, "lum": 3.0}, "blue": {"hue": -69.0, "sat": -24.0, "lum": 29.0}, "purple": {"hue": 7.0, "sat": -40.0, "lum": 25.0}, "magenta": {"hue": 51.0, "sat": -22.0, "lum": 31.0}}}"#,
    ),
    (
        "cl.eggers-color",
        r#"{"treatment": "color", "curve": {"master": [{"x": 0, "y": 0.03}, {"x": 0.08, "y": 0.092}, {"x": 0.2, "y": 0.205}, {"x": 0.4, "y": 0.392}, {"x": 0.6, "y": 0.586}, {"x": 0.8, "y": 0.765}, {"x": 0.92, "y": 0.86}, {"x": 1, "y": 0.915}]}, "color": {"saturation": -16.0, "vibrance": -13.0}, "grading": {"shadows": {"hue": 215, "sat": 6}, "midtones": {"hue": 210, "sat": 3}}, "grain": {"amount": 10, "size": 25, "roughness": 50}, "mixer": {"red": {"hue": 21.0, "sat": 10.0, "lum": 11.0}, "orange": {"hue": 1.0, "sat": 17.0, "lum": -16.0}, "yellow": {"hue": 37.0, "sat": 8.0, "lum": -68.0}, "green": {"hue": -5.0, "sat": -59.0, "lum": -6.0}, "aqua": {"hue": 0.0, "sat": -40.0, "lum": -4.0}, "blue": {"hue": -4.0, "sat": -50.0, "lum": -4.0}, "purple": {"hue": 0.0, "sat": -45.0, "lum": -4.0}, "magenta": {"hue": -7.0, "sat": -40.0, "lum": -4.0}}}"#,
    ),
];

/// Todos los presets de fábrica, en el orden de la app: los de Lightcraft y, detrás, los de CedarLabs.
pub fn todos() -> impl Iterator<Item = &'static PresetFabrica> {
    PRESETS.iter().chain(PROPIOS.iter())
}

/// Un preset de fábrica por su id (con el «lc.» de Lightcraft o el «cl.» de CedarLabs).
pub fn preset(id: &str) -> Option<&'static PresetFabrica> {
    todos().find(|p| p.id == id)
}

/// Los ajustes parciales de un preset de fábrica, para una foto nueva.
pub fn ajustes_de(p: &PresetFabrica) -> Result<serde_json::Value> {
    leer_ajustes(p, p.ajustes)
}

/// Los ajustes parciales de un preset de fábrica para una foto guardada con el proceso `de`.
pub fn ajustes_para(p: &PresetFabrica, de: ProcessVersion) -> Result<serde_json::Value> {
    let antes = PROPIOS_DE_ANTES.iter().find(|(id, _)| *id == p.id && de.process() < lightcraft_pipeline::REVISED_V18);
    leer_ajustes(p, antes.map_or(p.ajustes, |(_, a)| a))
}

fn leer_ajustes(p: &PresetFabrica, ajustes: &str) -> Result<serde_json::Value> {
    serde_json::from_str(ajustes).map_err(|e| Error::Internal(format!("los ajustes del preset «{}»: {e}", p.id)))
}

/// Los grupos del revelado que un preset puede tocar.
const GRUPOS_DE_UN_PRESET: [&str; 15] = [
    "treatment",
    "wb",
    "light",
    "color",
    "curve",
    "mixer",
    "bw_mix",
    "grading",
    "effects",
    "detail",
    "vignette",
    "grain",
    "optics",
    "calibration",
    "geometry",
];

/// La lista para la app: `{grupos: [{id, nombre}], presets: [{id, nombre, grupo}]}`, en el orden de `todos`.
pub fn presets_json() -> String {
    let grupos: Vec<_> = GRUPOS_PRESETS
        .iter()
        .chain(&GRUPOS_PROPIOS)
        .map(|(id, nombre)| serde_json::json!({"id": id, "nombre": nombre}))
        .collect();
    let presets: Vec<_> =
        todos().map(|p| serde_json::json!({"id": p.id, "nombre": p.nombre, "grupo": p.grupo})).collect();
    serde_json::json!({"grupos": grupos, "presets": presets}).to_string()
}

impl Develop {
    /// El documento con un preset de fábrica aplicado al `cantidad` por ciento (0–200, como la «Cantidad» de Lightcraft
    /// y de Lightroom), compuesto sobre este mismo revelado: lo que el preset nombra va del valor de la foto al del
    /// preset (más allá, por encima de 100), y lo demás se queda. Lightcraft recorta cada deslizador a su rango al
    /// componer. La interpretación no cambia. Un id desconocido o una cantidad fuera de 0–200 es un error.
    pub fn with_preset(&self, id: &str, cantidad: f64) -> Result<Develop> {
        let p = preset(id).ok_or_else(|| Error::InvalidEdit(format!("preset desconocido «{id}»")))?;
        self.con_parciales(p.id, ajustes_para(p, self.develop.process)?, cantidad)
    }

    /// Como [`Self::with_preset`], con unos ajustes parciales de fuera (un preset de Lightroom, T047). Sólo se aceptan los
    /// grupos que un preset puede tocar: la conversión del negativo, el recorte, las máscaras y los retoques son de la foto.
    pub fn with_settings(&self, ajustes: &serde_json::Value, cantidad: f64) -> Result<Develop> {
        let o =
            ajustes.as_object().ok_or_else(|| Error::InvalidEdit("los ajustes de un preset son un objeto".into()))?;
        if let Some(k) = o.keys().find(|k| !GRUPOS_DE_UN_PRESET.contains(&k.as_str())) {
            return Err(Error::InvalidEdit(format!("un preset no toca «{k}»")));
        }
        self.con_parciales("importado", ajustes.clone(), cantidad)
    }

    fn con_parciales(&self, id: &str, settings: serde_json::Value, cantidad: f64) -> Result<Develop> {
        if !(0.0..=200.0).contains(&cantidad) {
            return Err(Error::InvalidEdit(format!("la cantidad de un preset va de 0 a 200 (es {cantidad})")));
        }
        // Lightcraft no mira el nombre, el grupo ni la marca para componer: sólo los ajustes y la cantidad.
        let lc =
            Preset { id: id.into(), name: id.into(), group: String::new(), settings, favorite: false, builtin: true };
        // Al 0 % no cambia nada. Lightcraft 0.24 escribe ya el tono del preset en las ruedas sin saturación: no se ve, pero la foto
        // saldría «tocada» (T073).
        if cantidad == 0.0 {
            return Ok(self.clone());
        }
        let poner = |d: &Develop| {
            let d = Develop { develop: lc.apply_on(&d.develop, &d.develop, cantidad / 100.0), ..d.clone() };
            d.validate()?;
            Ok(d)
        };
        self.sobre_lo_visible(&[], poner, |d| d)
    }
}
