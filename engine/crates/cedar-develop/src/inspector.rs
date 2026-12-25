//! El inspector del revelado (I13.1): qué controles del motor enseña la app, en qué sección y orden, con qué nombre, de qué
//! dependen y por qué no se enseña el resto. La app lo pide por la frontera (`cedar_develop_inspector_json`) y no decide
//! nada: así lo comprueban los tests de aquí (C1–C3 de `docs/ROADMAP.md`) sobre el mismo motor que revela.
//!
//! Las secciones van en el orden de la tubería de Lightcraft (`lightcraft_pipeline`, «Stage order»): la conversión del
//! negativo (la interpretación, §8.1), la óptica (geometría), el balance y la luz en lineal de escena, la presencia, la
//! curva de tonos, el color (mezcla, mezcla B/N, calibración, mezclador de canales, gradación) y, al final, el detalle, la
//! viñeta y el grano. La excepción es el perfil y el tratamiento (I13.2), que van primero, como en el panel básico de
//! Lightroom: un perfil es un aspecto **debajo** de los deslizadores (`craft_develop::profiles`), y el tratamiento decide
//! qué controles actúan.

use lightcraft_develop::controls::{self, ControlSpec};
use serde_json::{Value, json};

use crate::Material;

/// De qué depende que un control mueva algo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Depende {
    /// Sólo actúa con otro control fuera de su valor por defecto (en la comprobación, a ese valor).
    Control(&'static str, f64),
    /// Sólo actúa con la conversión del negativo en «Avanzado».
    Avanzado,
    /// Sólo actúa en «Avanzado» y con otro control fuera de su valor por defecto (T095).
    AvanzadoY(&'static str, f64),
    /// Sólo actúa con un perfil que no sea el de por defecto («Color»).
    Perfil,
    /// Sólo actúa en blanco y negro (el tratamiento o un perfil B/N).
    BlancoYNegro,
}

/// Un perfil de Lightcraft (`PROFILES` de su crate `engine`, que no se enlaza): lo pinta `craft_develop::profiles`, que
/// sí, como deltas sobre los deslizadores escalados por `profile.amount`. Todos son de Lightcraft («All looks are our
/// own»); las LUT de terceros quedan fuera (I13.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Perfil {
    pub id: &'static str,
    pub nombre: &'static str,
    pub grupo: &'static str,
}

const fn p(id: &'static str, nombre: &'static str, grupo: &'static str) -> Perfil {
    Perfil { id, nombre, grupo }
}

/// Los perfiles, en el orden de Lightcraft; el primero es el de por defecto. Un test los compara con su código fijado.
pub const PERFILES: &[Perfil] = &[
    p("lc.color", "Color", "Básicos"),
    p("lc.neutral", "Neutro", "Básicos"),
    p("lc.vivid", "Vívido", "Básicos"),
    p("lc.landscape", "Paisaje", "Básicos"),
    p("lc.portrait", "Retrato", "Básicos"),
    p("lc.mono", "Monocromo", "Básicos"),
    p("lc.film.warm-print", "Copia cálida", "Película"),
    p("lc.film.cool-fade", "Desvaído frío", "Película"),
    p("lc.film.golden-hour", "Hora dorada", "Película"),
    p("lc.film.faded-slide", "Diapositiva desvaída", "Película"),
    p("lc.cine.teal-amber", "Verde azulado y ámbar", "Cine"),
    p("lc.cine.night-blue", "Azul noche", "Cine"),
    p("lc.cine.desert-heat", "Calor del desierto", "Cine"),
    p("lc.cine.neon-dusk", "Neón al anochecer", "Cine"),
    p("lc.muted.matte-soft", "Mate suave", "Apagados"),
    p("lc.muted.bleached", "Blanqueado", "Apagados"),
    p("lc.muted.pastel-haze", "Bruma pastel", "Apagados"),
    p("lc.muted.quiet-green", "Verde tranquilo", "Apagados"),
    p("lc.bw.mono-rich", "Monocromo intenso", "Blanco y negro"),
    p("lc.bw.red-filter", "Filtro rojo", "Blanco y negro"),
    p("lc.bw.soft", "Monocromo suave", "Blanco y negro"),
    p("lc.bw.sepia", "Virado sepia", "Blanco y negro"),
];

/// El perfil por defecto de Lightcraft.
pub const PERFIL_POR_DEFECTO: &str = "lc.color";

/// Un perfil por su id.
pub fn perfil(id: &str) -> Option<&'static Perfil> {
    PERFILES.iter().find(|p| p.id == id)
}

/// Cómo se enseña el valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Escala {
    /// El del documento, con su rango.
    Directa,
    /// La temperatura de una imagen no raw, como la enseñan Lightcraft y Lightroom: de −100 a 100 sobre el «tal cual»
    /// (6500 K), en mireds: `K = 10⁶ / (10⁶/6500 − 0,8·r)`.
    TemperaturaRelativa,
    /// El matiz de una imagen no raw: de −100 a 100 (el documento admite ±150; Lightcraft lo recorta igual).
    MatizRelativo,
}

/// Un control que el inspector enseña.
#[derive(Debug, Clone, Copy)]
pub struct Ficha {
    pub id: &'static str,
    pub nombre: &'static str,
    /// Se ve con la sección abierta; el resto, en «Más».
    pub esencial: bool,
    pub depende: Option<(Depende, &'static str)>,
    pub escala: Escala,
}

/// Una sección del inspector.
#[derive(Debug, Clone, Copy)]
pub struct Seccion {
    pub id: &'static str,
    pub titulo: &'static str,
    /// Va con «Material e interpretación», arriba, y no con el revelado.
    pub interpretacion: bool,
    pub fichas: &'static [Ficha],
}

/// Lo que el motor tiene y el inspector no enseña en ningún material, con su destino en `docs/LIGHTCRAFT.md`.
#[derive(Debug, Clone, Copy)]
pub struct Oculto {
    /// Un id exacto, o un prefijo terminado en `*` (`hdr.*`).
    pub patron: &'static str,
    pub destino: &'static str,
    pub motivo: &'static str,
}

const fn f(id: &'static str, nombre: &'static str, esencial: bool) -> Ficha {
    Ficha { id, nombre, esencial, depende: None, escala: Escala::Directa }
}

const fn d(id: &'static str, nombre: &'static str, esencial: bool, de: Depende, por: &'static str) -> Ficha {
    Ficha { id, nombre, esencial, depende: Some((de, por)), escala: Escala::Directa }
}

const AVANZADO: &str = "sólo actúa con la conversión en «Avanzada», como en Lightcraft";
const TONO_VIRADO: &str = "un virado sólo se ve con su cantidad, y con la conversión en «Avanzada»";
const CORTE: &str = "un corte mueve la frontera entre dos regiones de la curva: con la curva plana no cambia nada";
const TONO_RUEDA: &str = "el tono de una rueda sólo se ve con su saturación";
const GRADACION: &str = "reparte un virado que tiene que existir";
const VINETA: &str = "da forma a la viñeta que haya";
const GRANO: &str = "da forma al grano que haya";
const ENFOQUE: &str = "afina el enfoque que haya";
const RUIDO: &str = "afina la reducción de ruido que haya";
const RUIDO_COLOR: &str = "afina la reducción del ruido de color que haya";
const FRANJAS: &str = "acota qué tonos corrige la eliminación de franjas, que tiene que estar activa";
const INTENSIDAD: &str = "escala el perfil elegido: con «Color», el de por defecto, no hay nada que escalar";
const BANDA_BN: &str = "aclara u oscurece los grises que salen de ese color: sólo actúa en blanco y negro";

const LUCES: Depende = Depende::AvanzadoY("negative.highlightAmount", 60.0);
const SOMBRAS: Depende = Depende::AvanzadoY("negative.shadowAmount", 60.0);

/// Las secciones, en el orden de la tubería.
pub const SECCIONES: &[Seccion] = &[
    Seccion {
        id: "negativo",
        titulo: "Conversión del negativo",
        interpretacion: true,
        fichas: &[
            f("negative.exposure", "Exposición de la copia", true),
            f("negative.brightness", "Brillo", true),
            f("negative.contrast", "Contraste", true),
            f("negative.temp", "Temperatura", true),
            f("negative.tint", "Tinte", true),
            f("negative.saturation", "Saturación", true),
            d("negative.range", "Rango", false, Depende::Avanzado, AVANZADO),
            d("negative.highlights", "Luces", false, Depende::Avanzado, AVANZADO),
            d("negative.shadows", "Sombras", false, Depende::Avanzado, AVANZADO),
            d("negative.whites", "Blancos", false, Depende::Avanzado, AVANZADO),
            d("negative.blacks", "Negros", false, Depende::Avanzado, AVANZADO),
            d("negative.fade", "Desvanecido", false, Depende::Avanzado, AVANZADO),
            d("negative.glow", "Brillo suave", false, Depende::Avanzado, AVANZADO),
            d("negative.highlightRolloff", "Caída de las luces", false, Depende::Avanzado, AVANZADO),
            d("negative.shadowRolloff", "Caída de las sombras", false, Depende::Avanzado, AVANZADO),
        ],
    },
    // Lo que mueve el color de la copia (T095): con un negativo B/N la sección no sale, porque su positivo es gris.
    Seccion {
        id: "copia",
        titulo: "Virado de la copia",
        interpretacion: true,
        fichas: &[
            d("negative.separation", "Separación de color", true, Depende::Avanzado, AVANZADO),
            d("negative.highlightAmount", "Luces: cantidad", true, Depende::Avanzado, AVANZADO),
            d("negative.highlightHue", "Luces: tono", true, LUCES, TONO_VIRADO),
            d("negative.highlightReach", "Luces: alcance", false, LUCES, TONO_VIRADO),
            d("negative.midAmount", "Medios: cantidad", true, Depende::Avanzado, AVANZADO),
            d("negative.midHue", "Medios: tono", true, Depende::AvanzadoY("negative.midAmount", 60.0), TONO_VIRADO),
            d("negative.shadowAmount", "Sombras: cantidad", true, Depende::Avanzado, AVANZADO),
            d("negative.shadowHue", "Sombras: tono", true, SOMBRAS, TONO_VIRADO),
            d("negative.shadowReach", "Sombras: alcance", false, SOMBRAS, TONO_VIRADO),
        ],
    },
    Seccion {
        id: "perfil",
        titulo: "Perfil y tratamiento",
        interpretacion: false,
        fichas: &[d("profile.amount", "Cantidad", true, Depende::Perfil, INTENSIDAD)],
    },
    Seccion {
        id: "optica",
        titulo: "Óptica",
        interpretacion: false,
        fichas: &[
            f("optics.distortion", "Distorsión", true),
            f("optics.vignetting", "Viñeteo del objetivo", true),
            f("optics.caRed", "Franja rojo/cian", true),
            f("optics.caBlue", "Franja azul/amarillo", true),
            d(
                "optics.vignettingMidpoint",
                "Punto medio del viñeteo",
                false,
                Depende::Control("optics.vignetting", 60.0),
                "mueve el centro del viñeteo que se corrige",
            ),
            f("optics.defringePurple", "Franjas púrpura", false),
            d(
                "optics.defringePurpleHueLo",
                "Púrpura: tono desde",
                false,
                Depende::Control("optics.defringePurple", 15.0),
                FRANJAS,
            ),
            d(
                "optics.defringePurpleHueHi",
                "Púrpura: tono hasta",
                false,
                Depende::Control("optics.defringePurple", 15.0),
                FRANJAS,
            ),
            f("optics.defringeGreen", "Franjas verdes", false),
            d(
                "optics.defringeGreenHueLo",
                "Verde: tono desde",
                false,
                Depende::Control("optics.defringeGreen", 15.0),
                FRANJAS,
            ),
            d(
                "optics.defringeGreenHueHi",
                "Verde: tono hasta",
                false,
                Depende::Control("optics.defringeGreen", 15.0),
                FRANJAS,
            ),
        ],
    },
    // I13.5, G4 (DT048): los deslizadores de `geometry.*` de Lightcraft, en el orden de su panel. La app los aplica por la
    // frontera del recorte (`develop.set`, con el tamaño de la foto: con «Restringir al recorte» reencajan el recorte,
    // como su `set_develop`), y la sección lleva además la perspectiva automática y «Restringir al recorte».
    Seccion {
        id: "geometria",
        titulo: "Geometría",
        interpretacion: false,
        fichas: &[
            f("geometry.vertical", "Perspectiva vertical", true),
            f("geometry.horizontal", "Perspectiva horizontal", true),
            f("geometry.rotate", "Girar", true),
            f("geometry.aspect", "Aspecto", false),
            f("geometry.scale", "Escala", false),
            f("geometry.offsetX", "Desplazar en horizontal", false),
            f("geometry.offsetY", "Desplazar en vertical", false),
        ],
    },
    Seccion {
        id: "color",
        titulo: "Balance de blancos y color",
        interpretacion: false,
        fichas: &[
            Ficha {
                id: "wb.temp",
                nombre: "Temperatura",
                esencial: true,
                depende: None,
                escala: Escala::TemperaturaRelativa,
            },
            Ficha { id: "wb.tint", nombre: "Matiz", esencial: true, depende: None, escala: Escala::MatizRelativo },
            f("color.vibrance", "Intensidad", true),
            f("color.saturation", "Saturación", true),
        ],
    },
    Seccion {
        id: "luz",
        titulo: "Luz",
        interpretacion: false,
        fichas: &[
            f("light.exposure", "Exposición", true),
            f("light.contrast", "Contraste", true),
            f("light.highlights", "Altas luces", true),
            f("light.shadows", "Sombras", true),
            f("light.whites", "Blancos", true),
            f("light.blacks", "Negros", true),
        ],
    },
    Seccion {
        id: "presencia",
        titulo: "Presencia",
        interpretacion: false,
        fichas: &[
            f("effects.texture", "Textura", true),
            f("effects.clarity", "Claridad", true),
            f("effects.dehaze", "Neblina", true),
        ],
    },
    Seccion {
        id: "curva",
        titulo: "Curva de tonos",
        interpretacion: false,
        fichas: &[
            f("curve.highlights", "Altas luces", true),
            f("curve.lights", "Claros", true),
            f("curve.darks", "Oscuros", true),
            f("curve.shadows", "Sombras", true),
            d("curve.splitShadows", "Corte sombras/oscuros", false, Depende::Control("curve.darks", 60.0), CORTE),
            d("curve.splitMid", "Corte oscuros/claros", false, Depende::Control("curve.lights", 60.0), CORTE),
            d(
                "curve.splitHighlights",
                "Corte claros/altas luces",
                false,
                Depende::Control("curve.lights", 60.0),
                CORTE,
            ),
            d(
                "curve.refineSaturation",
                "Corregir saturación",
                false,
                Depende::Control("curve.lights", 60.0),
                "compensa la saturación que cambia la curva: con la curva plana no hay nada que compensar",
            ),
        ],
    },
    Seccion {
        id: "mezcla",
        titulo: "Mezcla de color",
        interpretacion: false,
        fichas: &[
            f("mixer.red.sat", "Rojo: saturación", true),
            f("mixer.orange.sat", "Naranja: saturación", true),
            f("mixer.yellow.sat", "Amarillo: saturación", true),
            f("mixer.green.sat", "Verde: saturación", true),
            f("mixer.aqua.sat", "Aguamarina: saturación", true),
            f("mixer.blue.sat", "Azul: saturación", true),
            f("mixer.purple.sat", "Púrpura: saturación", true),
            f("mixer.magenta.sat", "Magenta: saturación", true),
            f("mixer.red.hue", "Rojo: tono", false),
            f("mixer.orange.hue", "Naranja: tono", false),
            f("mixer.yellow.hue", "Amarillo: tono", false),
            f("mixer.green.hue", "Verde: tono", false),
            f("mixer.aqua.hue", "Aguamarina: tono", false),
            f("mixer.blue.hue", "Azul: tono", false),
            f("mixer.purple.hue", "Púrpura: tono", false),
            f("mixer.magenta.hue", "Magenta: tono", false),
            f("mixer.red.lum", "Rojo: luminancia", false),
            f("mixer.orange.lum", "Naranja: luminancia", false),
            f("mixer.yellow.lum", "Amarillo: luminancia", false),
            f("mixer.green.lum", "Verde: luminancia", false),
            f("mixer.aqua.lum", "Aguamarina: luminancia", false),
            f("mixer.blue.lum", "Azul: luminancia", false),
            f("mixer.purple.lum", "Púrpura: luminancia", false),
            f("mixer.magenta.lum", "Magenta: luminancia", false),
        ],
    },
    // sus controles van por cada color cogido (`color_punto::vista_json`)
    Seccion { id: COLOR_PUNTO, titulo: "Color por punto", interpretacion: false, fichas: &[] },
    Seccion {
        id: "bn",
        titulo: "Mezcla de blanco y negro",
        interpretacion: false,
        fichas: &[
            d("bw.red", "Rojos", true, Depende::BlancoYNegro, BANDA_BN),
            d("bw.orange", "Naranjas", true, Depende::BlancoYNegro, BANDA_BN),
            d("bw.yellow", "Amarillos", true, Depende::BlancoYNegro, BANDA_BN),
            d("bw.green", "Verdes", true, Depende::BlancoYNegro, BANDA_BN),
            d("bw.aqua", "Aguamarinas", true, Depende::BlancoYNegro, BANDA_BN),
            d("bw.blue", "Azules", true, Depende::BlancoYNegro, BANDA_BN),
            d("bw.purple", "Púrpuras", true, Depende::BlancoYNegro, BANDA_BN),
            d("bw.magenta", "Magentas", true, Depende::BlancoYNegro, BANDA_BN),
        ],
    },
    Seccion {
        id: "calibracion",
        titulo: "Calibración",
        interpretacion: false,
        fichas: &[
            f("calibration.redSat", "Primario rojo: saturación", true),
            f("calibration.greenSat", "Primario verde: saturación", true),
            f("calibration.blueSat", "Primario azul: saturación", true),
            f("calibration.shadowsTint", "Matiz de las sombras", false),
            f("calibration.redHue", "Primario rojo: tono", false),
            f("calibration.greenHue", "Primario verde: tono", false),
            f("calibration.blueHue", "Primario azul: tono", false),
        ],
    },
    Seccion {
        id: "canales",
        titulo: "Mezclador de canales",
        interpretacion: false,
        fichas: &[
            f("channelMixer.red.red", "Rojo desde rojo", true),
            f("channelMixer.green.green", "Verde desde verde", true),
            f("channelMixer.blue.blue", "Azul desde azul", true),
            f("channelMixer.red.green", "Rojo desde verde", false),
            f("channelMixer.red.blue", "Rojo desde azul", false),
            f("channelMixer.green.red", "Verde desde rojo", false),
            f("channelMixer.green.blue", "Verde desde azul", false),
            f("channelMixer.blue.red", "Azul desde rojo", false),
            f("channelMixer.blue.green", "Azul desde verde", false),
        ],
    },
    Seccion {
        id: "gradacion",
        titulo: "Gradación de color",
        interpretacion: false,
        fichas: &[
            d("grading.shadows.hue", "Sombras: tono", true, Depende::Control("grading.shadows.sat", 60.0), TONO_RUEDA),
            f("grading.shadows.sat", "Sombras: saturación", true),
            d("grading.midtones.hue", "Medios: tono", true, Depende::Control("grading.midtones.sat", 60.0), TONO_RUEDA),
            f("grading.midtones.sat", "Medios: saturación", true),
            d(
                "grading.highlights.hue",
                "Altas luces: tono",
                true,
                Depende::Control("grading.highlights.sat", 60.0),
                TONO_RUEDA,
            ),
            f("grading.highlights.sat", "Altas luces: saturación", true),
            f("grading.shadows.lum", "Sombras: luminancia", false),
            f("grading.midtones.lum", "Medios: luminancia", false),
            f("grading.highlights.lum", "Altas luces: luminancia", false),
            d("grading.global.hue", "Global: tono", false, Depende::Control("grading.global.sat", 60.0), TONO_RUEDA),
            f("grading.global.sat", "Global: saturación", false),
            f("grading.global.lum", "Global: luminancia", false),
            d("grading.blending", "Fusión", false, Depende::Control("grading.shadows.sat", 60.0), GRADACION),
            d("grading.balance", "Equilibrio", false, Depende::Control("grading.shadows.sat", 60.0), GRADACION),
        ],
    },
    Seccion {
        id: "detalle",
        titulo: "Detalle",
        interpretacion: false,
        fichas: &[
            f("detail.sharpenAmount", "Enfoque", true),
            f("detail.nrLuminance", "Reducción de ruido", true),
            f("detail.nrColor", "Ruido de color", true),
            d(
                "detail.sharpenRadius",
                "Enfoque: radio",
                false,
                Depende::Control("detail.sharpenAmount", 100.0),
                ENFOQUE,
            ),
            d(
                "detail.sharpenDetail",
                "Enfoque: detalle",
                false,
                Depende::Control("detail.sharpenAmount", 100.0),
                ENFOQUE,
            ),
            d(
                "detail.sharpenMasking",
                "Enfoque: máscara",
                false,
                Depende::Control("detail.sharpenAmount", 100.0),
                ENFOQUE,
            ),
            d("detail.nrDetail", "Ruido: detalle", false, Depende::Control("detail.nrLuminance", 60.0), RUIDO),
            d("detail.nrContrast", "Ruido: contraste", false, Depende::Control("detail.nrLuminance", 60.0), RUIDO),
            d(
                "detail.nrColorDetail",
                "Ruido de color: detalle",
                false,
                Depende::Control("detail.nrColor", 60.0),
                RUIDO_COLOR,
            ),
            // Se comprueba con poca reducción: cuanta más, menos queda que suavizar. Medido el 17-dic en la escena digital,
            // la suavidad mueve 294/65535 con 25 y 205 (menos de un nivel de 8 bits) con 60; en la diapositiva, 819 y 311.
            d(
                "detail.nrColorSmoothness",
                "Ruido de color: suavidad",
                false,
                Depende::Control("detail.nrColor", 25.0),
                RUIDO_COLOR,
            ),
        ],
    },
    Seccion {
        id: "vineta",
        titulo: "Viñeta",
        interpretacion: false,
        fichas: &[
            f("vignette.amount", "Cantidad", true),
            d("vignette.midpoint", "Punto medio", true, Depende::Control("vignette.amount", -60.0), VINETA),
            d("vignette.roundness", "Redondez", false, Depende::Control("vignette.amount", -60.0), VINETA),
            d("vignette.feather", "Difuminado", false, Depende::Control("vignette.amount", -60.0), VINETA),
            d("vignette.highlights", "Altas luces", false, Depende::Control("vignette.amount", -60.0), VINETA),
        ],
    },
    Seccion {
        id: "grano",
        titulo: "Grano",
        interpretacion: false,
        fichas: &[
            f("grain.amount", "Cantidad", true),
            d("grain.size", "Tamaño", true, Depende::Control("grain.amount", 60.0), GRANO),
            d("grain.roughness", "Aspereza", false, Depende::Control("grain.amount", 60.0), GRANO),
        ],
    },
];

/// Los modos de la perspectiva automática (`geometry.upright`) que enseña «Geometría», en el orden del menú de Lightcraft.
pub const PERSPECTIVA: &[(&str, &str)] = &[
    ("off", "Sin corrección"),
    ("auto", "Automática"),
    ("level", "Nivelar"),
    ("vertical", "Vertical"),
    ("full", "Completa"),
    ("guided", "Guiada"),
];

/// Lo que el motor tiene y no se enseña en ningún material: cada uno, con su destino en `docs/LIGHTCRAFT.md`.
pub const OCULTOS: &[Oculto] = &[
    Oculto { patron: "hdr.*", destino: "sin plan", motivo: "son de la salida HDR, y §27.2 pide JPEG y TIFF" },
    Oculto { patron: "enhance.denoise", destino: "0.5", motivo: "es el modelo de `denoise`" },
    Oculto {
        patron: "optics.profile*",
        destino: "0.3",
        motivo: "necesitan elegir el perfil del objetivo (`lensdb`); el que trae un RAW se aplica al abrirlo",
    },
    Oculto { patron: "optics.aiDefringe", destino: "0.4", motivo: "es un modelo" },
    Oculto { patron: "lensBlur.*", destino: "0.4", motivo: "el desenfoque por profundidad va con las máscaras" },
    Oculto {
        patron: "crop.angle",
        destino: "I13.5",
        motivo: "enderezar reajusta el recorte: va en la herramienta de recorte (su deslizador y la de enderezar)",
    },
];

/// En un negativo B/N, el positivo es gris: lo que sólo mueve color no se enseña.
const SOLO_COLOR: &[&str] = &[
    "wb.*",
    "color.*",
    "mixer.*",
    "calibration.*",
    "channelMixer.*",
    "curve.refineSaturation",
    "detail.nrColor*",
    "optics.defringe*",
    "bw.*",
];

/// Lo que en blanco y negro sólo actúa a través de la mezcla B/N: lo que cambia el croma y el tono sin tocar la
/// luminancia. Lightcraft pasa a grises con el croma y el tono que dejan la saturación, la intensidad y la mezcla de color
/// (`craft_develop::colorops`: `l += mezcla·min(c/0,2; 1)·0,25`, y después `c = 0`), y la corrección de franjas baja el
/// croma conservando la L de OkLab (`lightcraft_pipeline::optics::defringe`; en B/N mueve 1/65535, redondeo). Otros tres
/// tocan la luminancia menos de un nivel de 8 bits (medido el 17-dic, en 16 bits, en B/N con la mezcla a cero y con una):
/// el matiz de las sombras de la calibración (158 y 2.933), y el detalle y la suavidad del ruido de color (61 y 896; 28 y
/// 482), aunque la reducción del ruido de color misma sí se ve (1.085). Con la mezcla B/N efectiva a cero (la del documento
/// y la que añade el perfil) no se ven, y con una, sí. La luminancia de la mezcla de color, el balance o el resto de la
/// calibración cambian la luminancia y actúan siempre. Medido en los dos sentidos en
/// `d6_en_blanco_y_negro_cada_control_esta_bien_marcado`.
const SOLO_EN_COLOR: &[&str] = &[
    "optics.defringe*",
    "color.*",
    "mixer.*.sat",
    "mixer.*.hue",
    "calibration.shadowsTint",
    "detail.nrColorDetail",
    "detail.nrColorSmoothness",
];

pub const MOTIVO_SOLO_COLOR: &str = "en blanco y negro sólo se ve a través de la mezcla B/N, y la mezcla está a cero (la del documento y la del perfil)";

pub const MOTIVO_GRIS: &str =
    "el positivo de un negativo B/N es gris: no hay color que mover (para virar, la gradación de color)";
pub const MOTIVO_NEGATIVO: &str = "es de la conversión de un negativo";

/// Un id exacto o con un `*` (`hdr.*`, `mixer.*.sat`), que casa cualquier tramo.
fn casa(patron: &str, id: &str) -> bool {
    match patron.split_once('*') {
        Some((a, b)) => id.len() >= a.len() + b.len() && id.starts_with(a) && id.ends_with(b),
        None => patron == id,
    }
}

/// Por qué un control no actúa en blanco y negro con la mezcla B/N a cero, o `None` si actúa.
pub fn solo_color(id: &str) -> Option<&'static str> {
    SOLO_EN_COLOR.iter().any(|p| casa(p, id)).then_some(MOTIVO_SOLO_COLOR)
}

pub const MOTIVO_MEZCLADOR: &str = "en blanco y negro el mezclador de color no actúa: para eso está la mezcla B/N";

/// Por qué un control no actúa nunca en blanco y negro con el proceso de las fotos nuevas, o `None` si actúa. Hasta el proceso 19 el
/// mezclador movía el color antes de pasarlo a gris; desde el 22, no (T094).
pub fn nunca_en_bn(id: &str) -> Option<&'static str> {
    casa("mixer.*", id).then_some(MOTIVO_MEZCLADOR)
}

/// Por qué un control del motor no se enseña con un material, o `None` si se enseña.
pub fn oculto(id: &str, m: Material) -> Option<&'static str> {
    if let Some(o) = OCULTOS.iter().find(|o| casa(o.patron, id)) {
        return Some(o.motivo);
    }
    if id.starts_with("negative.") && !m.is_negative() {
        return Some(MOTIVO_NEGATIVO);
    }
    if m == Material::NegativeBw
        && (SOLO_COLOR.iter().any(|p| casa(p, id)) || crate::documento::COLOUR_ONLY.contains(&id))
    {
        return Some(MOTIVO_GRIS);
    }
    None
}

/// La sección de los colores cogidos de la foto (T081): no tiene controles fijos.
pub const COLOR_PUNTO: &str = "puntos";

/// Un control de un color cogido, como los del inspector.
pub(crate) fn control_de_punto(i: usize, campo: &str, nombre: &str, esencial: bool) -> Value {
    let c = controls::INDEXED
        .iter()
        .find(|c| c.id.strip_prefix("pointColor.") == Some(campo))
        .expect("cada campo es un control del motor (lo comprueba un test)");
    json!({
        "id": format!("pointColor.{i}.{campo}"), "nombre": nombre, "esencial": esencial, "min": c.min, "max": c.max,
        "defecto": c.default, "paso": c.step, "decimales": c.decimals as u32, "depende": null, "soloColor": null,
        "escala": "directa",
    })
}

/// Las secciones con lo que se enseña con un material (las que se quedan sin nada, fuera).
pub fn secciones(m: Material) -> Vec<(Seccion, Vec<Ficha>)> {
    SECCIONES
        .iter()
        .filter_map(|s| {
            let v: Vec<Ficha> = s.fichas.iter().filter(|f| oculto(f.id, m).is_none()).copied().collect();
            let queda = !v.is_empty() || (s.id == COLOR_PUNTO && m != Material::NegativeBw);
            queda.then_some((*s, v))
        })
        .collect()
}

/// Si el motor tiene un control con ese id.
pub fn es_control(id: &str) -> bool {
    controls::find(id).is_some()
}

/// La ficha de un control, si está en alguna sección.
pub fn ficha(id: &str) -> Option<&'static Ficha> {
    SECCIONES.iter().flat_map(|s| s.fichas.iter()).find(|f| f.id == id)
}

const KELVIN_TAL_CUAL: f64 = 6500.0;

/// El valor que se enseña, desde el del documento.
pub fn presentado(id: &str, v: f64) -> f64 {
    match ficha(id).map(|f| f.escala) {
        Some(Escala::TemperaturaRelativa) => ((1e6 / KELVIN_TAL_CUAL - 1e6 / v) / 0.8).clamp(-100.0, 100.0),
        Some(Escala::MatizRelativo) => v.clamp(-100.0, 100.0),
        _ => v,
    }
}

/// El valor del documento, desde el que se enseña.
pub fn del_documento(id: &str, v: f64) -> f64 {
    match ficha(id).map(|f| f.escala) {
        Some(Escala::TemperaturaRelativa) => 1e6 / (1e6 / KELVIN_TAL_CUAL - v.clamp(-100.0, 100.0) * 0.8),
        Some(Escala::MatizRelativo) => v.clamp(-100.0, 100.0),
        _ => v,
    }
}

/// Rango, valor por defecto, paso y decimales tal como se enseñan.
fn rango(c: &ControlSpec, e: Escala) -> (f64, f64, f64, f64, u32) {
    match e {
        Escala::Directa => (c.min, c.max, c.default, c.step, c.decimals as u32),
        Escala::TemperaturaRelativa | Escala::MatizRelativo => (-100.0, 100.0, 0.0, 1.0, 0),
    }
}

/// El inspector de un material, para la app.
pub fn inspector_json(m: Material) -> String {
    let secciones: Vec<Value> = secciones(m)
        .into_iter()
        .map(|(s, fichas)| {
            let controles: Vec<Value> = fichas
                .iter()
                .map(|f| {
                    let c = controls::find(f.id).expect("cada ficha es un control del motor (lo comprueba un test)");
                    let (min, max, defecto, paso, decimales) = rango(c, f.escala);
                    let depende = match f.depende {
                        None => Value::Null,
                        Some((Depende::Control(id, v), por)) => json!({"control": id, "valor": v, "motivo": por}),
                        Some((Depende::Avanzado, por)) => json!({"avanzado": true, "motivo": por}),
                        Some((Depende::AvanzadoY(id, v), por)) => {
                            json!({"avanzado": true, "control": id, "valor": v, "motivo": por})
                        }
                        Some((Depende::Perfil, por)) => json!({"perfil": true, "motivo": por}),
                        Some((Depende::BlancoYNegro, por)) => json!({"bn": true, "motivo": por}),
                    };
                    json!({
                        "id": f.id, "nombre": f.nombre, "esencial": f.esencial, "min": min, "max": max,
                        "defecto": defecto, "paso": paso, "decimales": decimales, "depende": depende,
                        "soloColor": solo_color(f.id),
                        "nuncaEnBn": nunca_en_bn(f.id),
                        // Si al arrastrarlo con ⌥ se ve lo que mira (T088).
                        "vista": crate::Session::vista_de_control(f.id).is_some(),
                        "escala": match f.escala {
                            Escala::Directa => "directa",
                            Escala::TemperaturaRelativa => "temperatura_relativa",
                            Escala::MatizRelativo => "matiz_relativo",
                        },
                    })
                })
                .collect();
            let mut v =
                json!({"id": s.id, "titulo": s.titulo, "interpretacion": s.interpretacion, "controles": controles});
            // por la frontera del recorte, no por `edit_set`: los de las secciones que deforman la foto (T034)
            if !s.fichas.is_empty()
                && s.fichas.iter().all(|f| crate::recorte::POR_EL_RECORTE.iter().any(|p| f.id.starts_with(p)))
            {
                v["porElRecorte"] = true.into();
            }
            if s.id == "geometria" {
                // lo que la sección añade a sus deslizadores
                v["perspectiva"] = PERSPECTIVA.iter().map(|(id, nombre)| json!({"id": id, "nombre": nombre})).collect();
            }
            if s.id == "perfil" {
                let perfiles: Vec<Value> =
                    PERFILES.iter().map(|p| json!({"id": p.id, "nombre": p.nombre, "grupo": p.grupo})).collect();
                v["perfiles"] = perfiles.into();
                // En un negativo B/N el positivo ya es gris: el tratamiento no mueve nada (medido en `d6_que_es_…`).
                v["tratamiento"] = (m != Material::NegativeBw).into();
            }
            v
        })
        .collect();
    serde_json::to_string(&secciones).expect("el inspector se serializa")
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn el_tal_cual_se_enseña_en_cero() {
        assert_eq!(presentado("wb.temp", 6500.0), 0.0);
        assert!((del_documento("wb.temp", 0.0) - 6500.0).abs() < 1e-9);
        // Los extremos de Lightcraft (`rel_to_k`): +100 calienta hasta ~13.500 K y −100 enfría hasta ~4.280 K.
        assert!((del_documento("wb.temp", 100.0) - 1e6 / (1e6 / 6500.0 - 80.0)).abs() < 1e-9);
        assert!(del_documento("wb.temp", -100.0) < 4300.0 && del_documento("wb.temp", 100.0) > 13000.0);
        assert_eq!(presentado("wb.tint", 140.0), 100.0);
        assert_eq!(presentado("light.exposure", 1.25), 1.25);
    }

    proptest! {
        /// Ida y vuelta: lo que se enseña, pasado al documento y vuelto a enseñar, es lo mismo.
        #[test]
        fn la_temperatura_relativa_va_y_vuelve(r in -100.0f64..=100.0) {
            prop_assert!((presentado("wb.temp", del_documento("wb.temp", r)) - r).abs() < 1e-9);
        }

        /// Y siempre cae dentro del rango del control del motor (2000–50000 K).
        #[test]
        fn la_temperatura_relativa_cabe_en_el_control(r in -100.0f64..=100.0) {
            let k = del_documento("wb.temp", r);
            prop_assert!((2000.0..=50000.0).contains(&k), "{r} → {k}");
        }
    }
}
