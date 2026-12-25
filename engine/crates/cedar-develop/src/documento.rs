//! El documento de edición de cualquier versión (DT021).
//!
//! - **Esquema 1** (0.1): exposición y contraste punto a punto con el motor propio. Se sigue leyendo y se sigue viendo
//!   igual (§3.7): lo editado en 0.1 no cambia al abrirlo en 0.2.
//! - **Esquema 2** (0.2): la interpretación del material (una etapa aparte, §8.1) y los ajustes del revelado de
//!   Lightcraft tal cual (`DevelopSettings`, con su versión de proceso dentro). La conversión de un negativo es de la
//!   interpretación (`interpretation.negative`, los ajustes `Negative` de Lightcraft), y el revelado la deja por defecto:
//!   así cambiar la interpretación no toca el revelado (A2) y un carrete comparte sólo la interpretación (A4, DT022).
//!
//! Lo que no se entiende se rechaza, nunca se ignora en silencio: un campo que Lightcraft no usa es un error, y un valor
//! fuera del rango de su control también (Lightcraft lo recortaría sin decir nada).

use std::collections::BTreeSet;

use cedar_engine::edit::EditDocument;
use cedar_engine::{Error, Result};
use lightcraft_develop::{DevelopSettings, Negative, Treatment, WbMode, controls};
use lightcraft_pipeline::negative::film::Tone;
use lightcraft_pipeline::{OutputSpace, SourceInfo};
use serde::{Deserialize, Serialize};

/// Esquema del documento del revelado de 0.2.
pub const SCHEMA_V2: u32 = 2;

/// El preset de Lightcraft del negativo B/N: el positivo es la luminancia, sin equilibrio por canal (no tiñe).
pub const BW_PRESET: &str = "Monochrome";

/// El preset con que empieza un negativo color: el primero del menú de Lightcraft, un escaneo de laboratorio neutro (B1).
pub const COLOUR_PRESET: &str = "Standard";

/// Lo que la medida deja fuera de cada lado (el portanegativos y las perforaciones): el valor de Lightcraft y Film Lab.
pub const DEFAULT_BORDER: f64 = 0.08;

/// Los controles de la conversión que no tienen sentido en un negativo B/N (el positivo es gris).
pub(crate) const COLOUR_ONLY: [&str; 12] = [
    "negative.temp",
    "negative.tint",
    "negative.saturation",
    "negative.separation",
    "negative.highlightHue",
    "negative.highlightAmount",
    "negative.highlightReach",
    "negative.midHue",
    "negative.midAmount",
    "negative.shadowHue",
    "negative.shadowAmount",
    "negative.shadowReach",
];

/// Un documento de edición.
#[derive(Debug, Clone, PartialEq)]
pub enum Document {
    V1(EditDocument),
    /// En caja: el revelado de Lightcraft pesa ~2 KB y el documento de 0.1, unos pocos bytes.
    V2(Box<Develop>),
}

impl From<Develop> for Document {
    fn from(d: Develop) -> Self {
        Document::V2(Box::new(d))
    }
}

/// El documento de 0.2: la interpretación del material y el revelado.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Develop {
    pub schema: u32,
    pub interpretation: Interpretation,
    pub develop: DevelopSettings,
    /// Las secciones del inspector apagadas (T083): `develop` guarda sus valores, pero no cuentan ([`crate::apagadas`]).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub sections_off: BTreeSet<String>,
}

/// Cómo se lee el escaneo antes de revelarlo (§8.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interpretation {
    pub material: Material,
    /// La conversión del negativo: en un negativo, siempre; en lo demás, nunca.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub negative: Option<Negative>,
    /// El velo del escáner medido en una diapositiva (sólo en `positive_colour`): se resta antes de revelar (I11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slide: Option<SlideMeasure>,
    /// El perfil **asignado** al original (I12, DT025): sus números se leen como si fueran de este espacio, sin
    /// cambiarlos. Sin asignar, se leen con el perfil del fichero (o el que se le supone, DT004). En una imagen gris,
    /// el canal con la curva del espacio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assign: Option<StandardSpace>,
}

/// Uno de los cinco espacios estándar (los de salida de Lightcraft), por su id en el documento y en la frontera (I12).
/// Sirve para asignar un perfil al original y para elegir a cuál se convierte la exportación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StandardSpace {
    #[serde(rename = "srgb")]
    Srgb,
    #[serde(rename = "display_p3")]
    DisplayP3,
    #[serde(rename = "adobe_rgb")]
    AdobeRgb,
    #[serde(rename = "prophoto")]
    ProPhoto,
    #[serde(rename = "rec2020")]
    Rec2020,
}

impl StandardSpace {
    pub const ALL: [StandardSpace; 5] = [
        StandardSpace::Srgb,
        StandardSpace::DisplayP3,
        StandardSpace::AdobeRgb,
        StandardSpace::ProPhoto,
        StandardSpace::Rec2020,
    ];

    /// El id del documento y de la frontera.
    pub fn id(self) -> &'static str {
        match self {
            StandardSpace::Srgb => "srgb",
            StandardSpace::DisplayP3 => "display_p3",
            StandardSpace::AdobeRgb => "adobe_rgb",
            StandardSpace::ProPhoto => "prophoto",
            StandardSpace::Rec2020 => "rec2020",
        }
    }

    /// El espacio por su id; uno desconocido es un error que da los válidos.
    pub fn parse(id: &str) -> Result<StandardSpace> {
        Self::ALL.into_iter().find(|s| s.id() == id).ok_or_else(|| {
            let ids: Vec<&str> = Self::ALL.iter().map(|s| s.id()).collect();
            Error::InvalidEdit(format!("espacio de color desconocido «{id}» ({})", ids.join(", ")))
        })
    }

    /// El espacio de Lightcraft con sus primarios y su curva.
    pub fn output(self) -> OutputSpace {
        match self {
            StandardSpace::Srgb => OutputSpace::Srgb,
            StandardSpace::DisplayP3 => OutputSpace::DisplayP3,
            StandardSpace::AdobeRgb => OutputSpace::AdobeRgb,
            StandardSpace::ProPhoto => OutputSpace::ProPhoto,
            StandardSpace::Rec2020 => OutputSpace::Rec2020,
        }
    }

    pub fn label(self) -> &'static str {
        self.output().label()
    }
}

/// El velo de un escaneo de diapositiva, medido en una zona sin imagen (la montura), en Rec.2020 lineal: el negro de cada
/// canal (el del escáner más la luz parásita que llega allí). Restarlo en lineal antes de Lightcraft lo decidió el
/// experimento de la ficha de I11 (v2: el error de las sombras de una diapositiva densa, en el 25 % del que deja
/// `light.blacks`). El suelo de ruido no se guarda: marcarlo desde la montura no pasó R2 (ficha de I11).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlideMeasure {
    pub black: [f64; 3],
}

/// El mayor negro que se acepta como velo: por encima, la zona no es una montura (la de la ficha mide ~0,003–0,005).
pub const SLIDE_MAX_BLACK: f64 = 0.05;

/// El material del fotograma. En 0.2 sólo existe lo que ya se revela de verdad: un material que no está implementado no
/// se puede declarar (§33: no declarar implementado lo que no funciona).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Material {
    /// Una imagen ya positiva: el revelado empieza en ella (una foto digital, o un escaneo ya invertido).
    Digital,
    /// Un escaneo de un negativo blanco y negro: se invierte en densidad con el modelo de `lightcraft-film` (I10, ficha
    /// en `docs/RESEARCH.md`).
    NegativeBw,
    /// Un escaneo de un negativo color (C-41): se invierte en densidad canal a canal con el mismo modelo, que quita la
    /// máscara naranja al medir (B1 de la beta, ficha en `docs/RESEARCH.md`).
    NegativeColour,
    /// Un escaneo de una diapositiva (positivo color, E-6): ya es el positivo, y se revela como tal, con el velo del
    /// escáner restado si se midió (I11, ficha en `docs/RESEARCH.md`).
    PositiveColour,
}

impl Material {
    /// Su nombre en el documento y en la frontera.
    pub fn as_str(self) -> &'static str {
        match self {
            Material::Digital => "digital",
            Material::NegativeBw => "negative_bw",
            Material::NegativeColour => "negative_colour",
            Material::PositiveColour => "positive_colour",
        }
    }

    /// Si es un negativo (B/N o color): lleva la conversión de Lightcraft.
    pub fn is_negative(self) -> bool {
        matches!(self, Material::NegativeBw | Material::NegativeColour)
    }

    /// El material por su nombre en el documento (`digital`, `negative_bw`, `negative_colour`, `positive_colour`).
    pub fn parse(nombre: &str) -> Result<Material> {
        serde_json::from_value(serde_json::Value::String(nombre.into())).map_err(|_| {
            Error::InvalidEdit(format!(
                "material desconocido «{nombre}» (digital, negative_bw, negative_colour o positive_colour)"
            ))
        })
    }
}

/// El material en que vale un control: `None`, en todos; `negative`, en los dos negativos (la conversión);
/// `negative_colour`, sólo en un negativo color (temperatura, tinte, saturación y virados de la conversión: el positivo de un B/N
/// es gris).
pub fn control_material(id: &str) -> Option<&'static str> {
    if COLOUR_ONLY.contains(&id) {
        Some("negative_colour")
    } else if id.starts_with("negative.") {
        Some("negative")
    } else {
        None
    }
}

impl Interpretation {
    pub fn digital() -> Self {
        Interpretation { material: Material::Digital, negative: None, slide: None, assign: None }
    }

    /// Un negativo B/N aún sin medir: el preset Monochrome. Sin medida, Lightcraft toma la base típica del preset; la
    /// app mide al elegir el material.
    pub fn negative_bw() -> Self {
        Interpretation {
            material: Material::NegativeBw,
            negative: Some(Negative { enabled: true, preset: BW_PRESET.into(), ..Negative::default() }),
            slide: None,
            assign: None,
        }
    }

    /// Un negativo color aún sin medir: el preset Standard, con el equilibrio «Neutral» de la medida (el de los autores).
    /// Sin medida, Lightcraft toma la máscara típica del preset; la app mide al elegir el material.
    pub fn negative_colour() -> Self {
        Interpretation {
            material: Material::NegativeColour,
            negative: Some(Negative { enabled: true, preset: COLOUR_PRESET.into(), ..Negative::default() }),
            slide: None,
            assign: None,
        }
    }

    /// Una diapositiva aún sin medir: se revela como un positivo digital hasta que se mide su velo.
    pub fn positive_colour() -> Self {
        Interpretation { material: Material::PositiveColour, negative: None, slide: None, assign: None }
    }

    /// La interpretación por defecto de un material.
    pub fn of(material: Material) -> Self {
        match material {
            Material::Digital => Self::digital(),
            Material::NegativeBw => Self::negative_bw(),
            Material::NegativeColour => Self::negative_colour(),
            Material::PositiveColour => Self::positive_colour(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if let Some(m) = &self.slide {
            if self.material != Material::PositiveColour {
                return Err(Error::InvalidEdit("la medida del velo («slide») sólo va en una diapositiva".into()));
            }
            check_slide(m)?;
        }
        match (self.material, &self.negative) {
            (Material::Digital | Material::PositiveColour, None) => Ok(()),
            (Material::Digital, Some(_)) => {
                Err(Error::InvalidEdit("un material digital no lleva conversión de negativo («negative»)".into()))
            }
            (Material::PositiveColour, Some(_)) => {
                Err(Error::InvalidEdit("una diapositiva no lleva conversión de negativo («negative»)".into()))
            }
            (Material::NegativeBw, None) => {
                Err(Error::InvalidEdit("un negativo B/N necesita su conversión («negative»)".into()))
            }
            (Material::NegativeColour, None) => {
                Err(Error::InvalidEdit("un negativo color necesita su conversión («negative»)".into()))
            }
            (Material::NegativeBw, Some(n)) => check_negative(n, false),
            (Material::NegativeColour, Some(n)) => check_negative(n, true),
        }
    }
}

/// La medida del velo: finita y con el negro de cada canal entre 0 y `SLIDE_MAX_BLACK`.
fn check_slide(m: &SlideMeasure) -> Result<()> {
    if !m.black.iter().all(|v| v.is_finite() && (0.0..=SLIDE_MAX_BLACK).contains(v)) {
        return Err(Error::InvalidEdit(format!(
            "la medida del velo tiene valores fuera de 0..{SLIDE_MAX_BLACK} (negro {:?})",
            m.black
        )));
    }
    Ok(())
}

/// Los presets de película de un negativo color: los de Lightcraft menos Monochrome, en el orden de su menú (B1).
pub fn colour_presets() -> impl Iterator<Item = &'static str> {
    lightcraft_pipeline::negative::film::PRESETS.iter().filter(|p| !p.monochrome).map(|p| p.name)
}

/// Lo que Lightcraft aceptaría y recortaría o ignoraría en silencio, aquí es un error (§33). `color`: un negativo color
/// (cualquier preset de color, y su aspecto, balance y punto gris); si no, uno B/N (sólo Monochrome, nada de color).
fn check_negative(n: &Negative, color: bool) -> Result<()> {
    use lightcraft_pipeline::negative::film::{Look, WbPreset};
    let err = |m: String| Err(Error::InvalidEdit(m));
    if !n.enabled {
        return err(
            "interpretation.negative.enabled es false en un negativo: el material ya dice que se convierte".into()
        );
    }
    if color {
        if !colour_presets().any(|p| p == n.preset) {
            return err(format!("«{}» no es un preset de película de color de Lightcraft", n.preset));
        }
    } else if n.preset != BW_PRESET {
        return err(format!("un negativo B/N se convierte con el preset «{BW_PRESET}», no con «{}»", n.preset));
    }
    let ajustes = DevelopSettings { negative: n.clone(), ..por_defecto() };
    for c in controls::CONTROLS.iter().filter(|c| c.id.starts_with("negative.")) {
        let v = controls::get(&ajustes, c.id).expect("cada control tiene su campo");
        check(c.id, v, c)?;
        if !color && COLOUR_ONLY.contains(&c.id) && v != c.default {
            return err(format!("{} = {v}: no aplica a un negativo B/N (el positivo es gris)", c.id));
        }
    }
    if !color && (!n.look.is_empty() || !n.wb.is_empty() || n.gray.is_some()) {
        return err("el aspecto de color, el balance de blancos y el punto gris no aplican a un negativo B/N".into());
    }
    if !n.look.is_empty() && Look::parse(&n.look).is_none() {
        return err(format!("aspecto de color «{}» desconocido", n.look));
    }
    if !n.wb.is_empty() && WbPreset::parse(&n.wb).is_none() {
        return err(format!("balance «{}» desconocido", n.wb));
    }
    if !n.tone.is_empty() && Tone::parse(&n.tone).is_none() {
        return err(format!("tono «{}» desconocido", n.tone));
    }
    let unidad = |c: [f64; 3]| c.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v));
    if n.base.is_some_and(|b| !unidad(b)) {
        return err("la base elegida tiene valores fuera de 0..1".into());
    }
    if n.gray.is_some_and(|g| !unidad(g)) {
        return err("el punto gris elegido tiene valores fuera de 0..1".into());
    }
    if let Some(m) = &n.measured {
        if !(unidad(m.base) && unidad(m.black) && unidad(m.white)) {
            return err("la medida del negativo tiene valores fuera de 0..1".into());
        }
        // Sin rango entre blanco y negro, Lightcraft descarta la medida y convierte con la base típica sin decir nada.
        if (0..3).any(|c| !(m.white[c] < m.black[c] && m.black[c] <= m.base[c])) {
            return err("la medida del negativo no tiene rango (el blanco ha de ser más denso que el negro, y el negro no más claro que la base)".into());
        }
    }
    Ok(())
}

/// Por debajo de esta transmisión en su canal más claro, lo medido no es película (T041). En una tira de color del V100 lo
/// más denso de sus seis fotos queda entre 0,011 y 0,031 (percentil 0,01) y el portanegativos, por debajo de 0,0002 en su
/// percentil 0,3, que es el del punto blanco; 0,001 es una densidad 3,0, el límite de lo que ve ese escáner.
const OPACO: f64 = 0.001;

/// Los tonos de la conversión del negativo (`lightcraft_film::Tone`, en el orden de su menú), con su nombre en español
/// (I13.2, D7, DT033). Tres familias, como las da Lightcraft: lineal (sin curva), de cine (medios suaves y luces
/// separadas) y de laboratorio (el contraste de un escáner de minilab).
pub const TONOS: [(&str, &str); 13] = [
    ("linear", "Lineal"),
    ("linear_deep", "Lineal, medios densos"),
    ("linear_flat", "Lineal, plano"),
    ("cinematic", "Cine"),
    ("cinematic_flat", "Cine, plano"),
    ("cinematic_rich", "Cine, con contraste"),
    ("lab_soft", "Laboratorio, suave"),
    ("lab_standard", "Laboratorio"),
    ("lab_hard", "Laboratorio, duro"),
    ("lab_highlight_soft", "Laboratorio, luces suaves"),
    ("lab_highlight_hard", "Laboratorio, luces duras"),
    ("lab_shadow_soft", "Laboratorio, sombras suaves"),
    ("lab_shadow_hard", "Laboratorio, sombras duras"),
];

/// Los aspectos de color de la conversión del negativo color (`Look` de `lightcraft_film`), en el orden de su menú y con
/// nombre en español (B1).
pub const ASPECTOS: [(&str, &str); 5] = [
    ("neutral", "Neutro"),
    ("lab_warm", "Laboratorio, cálido"),
    ("lab_cool", "Laboratorio, frío"),
    ("print", "Copia"),
    ("clean", "Limpio"),
];

/// Los balances de la conversión del negativo color (`WbPreset` de `lightcraft_film`), en el orden de su menú y con
/// nombre en español (B1). El primero, «como se escaneó», no toca la temperatura ni el tinte.
pub const BALANCES: [(&str, &str); 4] =
    [("as_is", "Como se escaneó"), ("warm", "Cálido"), ("cool", "Frío"), ("tungsten_film", "Película de tungsteno")];

/// El nombre en español de un preset de película: el suyo, que es el de la película, salvo Standard.
pub fn colour_preset_name(id: &str) -> &str {
    if id == COLOUR_PRESET { "Estándar" } else { id }
}

/// El proceso de revelado con que nace una foto: el 28 de Lightcraft (T094, DT129). Subir de versión Lightcraft no lo cambia; pasar a
/// uno nuevo se decide aparte. Una foto guardada con otro sigue en el suyo hasta que se restablece o se actualiza
/// ([`Develop::with_current_process`]); ni pegar ni un preset lo cambian, como en Lightcraft.
pub const PROCESO: lightcraft_develop::ProcessVersion = lightcraft_develop::Process::V28.version();

/// Los ajustes por defecto de Lightcraft, con nuestro proceso ([`PROCESO`]) y no con el último suyo.
pub fn por_defecto() -> DevelopSettings {
    DevelopSettings { process: PROCESO, ..DevelopSettings::default() }
}

impl Develop {
    /// El documento neutro: material digital y los ajustes por defecto de Lightcraft (que devuelven la imagen tal cual).
    pub fn neutral() -> Self {
        Develop {
            schema: SCHEMA_V2,
            interpretation: Interpretation::digital(),
            develop: por_defecto(),
            sections_off: BTreeSet::new(),
        }
    }

    /// Lee y valida un documento de esquema 2.
    pub fn from_json(s: &str) -> Result<Self> {
        let mut unknown = Vec::new();
        let de = &mut serde_json::Deserializer::from_str(s);
        let d: Develop = serde_ignored::deserialize(de, |path| unknown.push(path.to_string()))
            .map_err(|e| Error::InvalidEdit(e.to_string()))?;
        if let Some(p) = unknown.first() {
            return Err(Error::InvalidEdit(format!("campo desconocido «{p}» (este motor no lo usa)")));
        }
        d.validate()?;
        Ok(d)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("un documento válido se serializa")
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema != SCHEMA_V2 {
            return Err(Error::InvalidEdit(format!(
                "esquema {} en un documento de revelado (es el {SCHEMA_V2})",
                self.schema
            )));
        }
        self.interpretation.validate()?;
        // Un perfil que no está en la lista se revelaría como «Color» sin decirlo (`craft_develop::profiles::effective`
        // no conoce más), y las LUT de terceros no entran (I13.2).
        if crate::inspector::perfil(&self.develop.profile.id).is_none() {
            return Err(Error::InvalidEdit(format!("perfil desconocido «{}»", self.develop.profile.id)));
        }
        if !self.develop.negative.is_default() {
            return Err(Error::InvalidEdit(
                "la conversión del negativo va en «interpretation.negative», no en el revelado (DT022)".into(),
            ));
        }
        for c in controls::CONTROLS.iter().filter(|c| !c.id.starts_with("negative.")) {
            let v = controls::get(&self.develop, c.id).expect("cada control tiene su campo");
            check(c.id, v, c)?;
        }
        for (id, c) in controls::indexed_instances(&self.develop) {
            let v = controls::get(&self.develop, &id).expect("cada instancia tiene su campo");
            check(&id, v, c)?;
        }
        crate::apagadas::comprobar(&self.sections_off)?;
        crate::color_punto::comprobar(&self.develop)
    }

    /// Los ajustes que recibe Lightcraft: el revelado que se ve, con la conversión de la interpretación dentro.
    pub fn effective(&self) -> DevelopSettings {
        let mut s = self.visible().into_owned().develop;
        if let Some(n) = &self.interpretation.negative {
            s.negative = n.clone();
        }
        s
    }

    /// El mismo revelado con otra interpretación (A2: el revelado no cambia).
    pub fn with_interpretation(&self, i: Interpretation) -> Result<Develop> {
        let d = Develop { interpretation: i, ..self.clone() };
        d.validate()?;
        Ok(d)
    }

    /// El documento con otro material: la interpretación por defecto del material, sin medidas, y **con el mismo perfil
    /// asignado** (el perfil es del escaneo, no del material). El revelado no cambia.
    pub fn with_material(&self, m: Material) -> Result<Develop> {
        let mut i = Interpretation::of(m);
        i.assign = self.interpretation.assign;
        self.with_interpretation(i)
    }

    /// La conversión del negativo en modo «Avanzado» o «Simple», como el interruptor de Lightcraft: en Avanzado actúan
    /// el rango, las luces y sombras, los blancos y negros, el desvanecido y el brillo suave (`negative.highlights`…); con
    /// sus valores por defecto convierte igual que en Simple. Sin conversión (un digital, una diapositiva), error.
    pub fn with_negative_advanced(&self, on: bool) -> Result<Develop> {
        let mut i = self.interpretation.clone();
        let n = i
            .negative
            .as_mut()
            .ok_or_else(|| Error::InvalidEdit("el modo avanzado es de la conversión de un negativo".into()))?;
        n.advanced = on;
        self.with_interpretation(i)
    }

    /// El tono de la conversión del negativo (`negative.tone`; actúa en «Avanzada», como en Lightcraft): uno de `TONOS`.
    /// El del preset se guarda vacío, que es como Lightcraft llama al del preset: así cada tono es un solo documento.
    /// Sin conversión (un digital, una diapositiva) o con un tono que no está en la lista, error (I13.2, D7).
    pub fn with_negative_tone(&self, tono: &str) -> Result<Develop> {
        let t = Tone::parse(tono).ok_or_else(|| Error::InvalidEdit(format!("tono «{tono}» desconocido")))?;
        let mut i = self.interpretation.clone();
        let n = i
            .negative
            .as_mut()
            .ok_or_else(|| Error::InvalidEdit("el tono es de la conversión de un negativo".into()))?;
        n.tone = if t == lightcraft_pipeline::negative::preset_of(n).tone { String::new() } else { tono.into() };
        self.with_interpretation(i)
    }

    /// El tono con que convierte el negativo: el elegido o, sin elegir, el de su preset. Sin conversión, `None`.
    pub fn negative_tone(&self) -> Option<&'static str> {
        let n = self.interpretation.negative.as_ref()?;
        Some(Tone::parse(&n.tone).unwrap_or(lightcraft_pipeline::negative::preset_of(n).tone).name())
    }

    /// Una elección de la conversión de un negativo color, como `develop.negative` de Lightcraft (B1): `preset` (uno de
    /// `colour_presets`), `look` (un id de `ASPECTOS`) o `wb` (uno de `BALANCES`). Cambiar de preset deja los
    /// deslizadores como estaban, como en Lightcraft. El aspecto del preset y el balance «como se escaneó» se guardan
    /// vacíos, que es como Lightcraft llama a los del preset: así cada elección es un solo documento. Sin conversión, en
    /// un negativo B/N o con un nombre que no está, error.
    pub fn with_negative_choice(&self, clave: &str, valor: &str) -> Result<Develop> {
        use lightcraft_pipeline::negative::film::{Look, Preset, WbPreset};
        let mut i = self.interpretation.clone();
        let n = i
            .negative
            .as_mut()
            .ok_or_else(|| Error::InvalidEdit(format!("«{clave}» es de la conversión de un negativo")))?;
        let desconocido = || Error::InvalidEdit(format!("{clave} «{valor}» desconocido"));
        match clave {
            "preset" => n.preset = Preset::parse(valor).ok_or_else(desconocido)?.name.to_string(),
            "look" => {
                let l = Look::parse(valor).ok_or_else(desconocido)?;
                n.look =
                    if l == lightcraft_pipeline::negative::preset_of(n).look { String::new() } else { valor.into() };
            }
            "wb" => {
                let w = WbPreset::parse(valor).ok_or_else(desconocido)?;
                n.wb = if w == WbPreset::AsIs { String::new() } else { valor.into() };
            }
            _ => return Err(Error::InvalidEdit(format!("elección «{clave}» desconocida (preset, look o wb)"))),
        }
        self.with_interpretation(i)
    }

    /// El preset, el aspecto y el balance con que convierte el negativo: los elegidos o, sin elegir, los del preset (el
    /// balance, «como se escaneó»). Sin conversión, `None`.
    pub fn negative_choices(&self) -> Option<(&'static str, &'static str, &'static str)> {
        use lightcraft_pipeline::negative::film::{Look, WbPreset};
        let n = self.interpretation.negative.as_ref()?;
        let p = lightcraft_pipeline::negative::preset_of(n);
        let look = Look::parse(&n.look).unwrap_or(p.look).name();
        let wb = WbPreset::parse(&n.wb).unwrap_or_default();
        let wb = WbPreset::ALL.iter().find(|(w, _)| *w == wb).map_or("as_is", |(_, nombre)| nombre);
        Some((p.name, look, wb))
    }

    /// Si la medida del negativo cogió algo opaco (el portanegativos, T041): su punto blanco, lo más denso que vio, no deja
    /// pasar luz en ningún canal. La conversión sale entonces oscura y plana; se arregla recortando a la película y
    /// volviendo a medir. Sin medida, no.
    pub fn measured_opaque(&self) -> bool {
        let medida = self.interpretation.negative.as_ref().and_then(|n| n.measured.as_ref());
        medida.is_some_and(|m| m.white.iter().copied().fold(0.0, f64::max) < OPACO)
    }

    /// El documento sin el punto gris elegido con el cuentagotas: vuelve al equilibrio de la medida. Sin conversión,
    /// error (B1).
    pub fn without_negative_gray(&self) -> Result<Develop> {
        let mut i = self.interpretation.clone();
        let n = i
            .negative
            .as_mut()
            .ok_or_else(|| Error::InvalidEdit("el punto gris es de la conversión de un negativo".into()))?;
        n.gray = None;
        self.with_interpretation(i)
    }

    /// El documento sin la base elegida con el cuentagotas: vuelve a la medida. Sin conversión, error.
    pub fn without_negative_base(&self) -> Result<Develop> {
        let mut i = self.interpretation.clone();
        let n = i
            .negative
            .as_mut()
            .ok_or_else(|| Error::InvalidEdit("la base elegida es de la conversión de un negativo".into()))?;
        n.base = None;
        self.with_interpretation(i)
    }

    /// El mismo documento con el revelado de Lightcraft por defecto: «Restablecer» deja la interpretación (material,
    /// medidas, modo de la conversión, perfil asignado), que es del escaneo y no del revelado (A2). Pasa al proceso actual, como en
    /// Lightcraft: una foto sin tocar sale igual con uno y con otro (`tests/proceso.rs`).
    pub fn with_neutral_develop(&self) -> Develop {
        Develop { develop: por_defecto(), sections_off: BTreeSet::new(), ..self.clone() }
    }

    /// Si la foto no tiene aún un aspecto: de su revelado sólo se han tocado cosas de la foto (el encuadre, la óptica, los
    /// retoques o el ruido) y ningún color ni tono (T060).
    pub fn sin_aspecto(&self) -> bool {
        let d = &self.visible().develop;
        let de_la_foto = DevelopSettings {
            version: d.version,
            process: d.process,
            optics: d.optics,
            geometry: d.geometry.clone(),
            crop: d.crop,
            orientation: d.orientation,
            spots: d.spots.clone(),
            red_eye: d.red_eye.clone(),
            enhance: d.enhance.clone(),
            detail: d.detail,
            ..por_defecto()
        };
        *d == de_la_foto
    }

    /// Si el revelado está por defecto, con el proceso que sea (la interpretación puede ser cualquiera).
    pub fn is_neutral_develop(&self) -> bool {
        self.develop == DevelopSettings { process: self.develop.process, ..por_defecto() }
    }

    /// Si la foto se reveló con un proceso anterior al de las fotos nuevas (T094).
    pub fn has_old_process(&self) -> bool {
        self.develop.process.process() < PROCESO.process()
    }

    /// El mismo documento con el proceso de las fotos nuevas (`develop.updateProcess` de Lightcraft): los controles se quedan donde
    /// están y la foto puede cambiar.
    pub fn with_current_process(&self) -> Develop {
        if !self.has_old_process() {
            return self.clone();
        }
        Develop { develop: DevelopSettings { process: PROCESO, ..self.develop.clone() }, ..self.clone() }
    }

    /// El documento con otro perfil (`lc.vivid`…, de `inspector::PERFILES`), con la misma intensidad, como
    /// `develop.profile` de Lightcraft. Uno que no está en la lista es un error.
    pub fn with_profile(&self, id: &str) -> Result<Develop> {
        if crate::inspector::perfil(id).is_none() {
            return Err(Error::InvalidEdit(format!("perfil desconocido «{id}»")));
        }
        let mut d = self.clone();
        d.develop.profile.id = id.to_string();
        Ok(d)
    }

    /// El perfil del revelado.
    pub fn profile_id(&self) -> &str {
        &self.develop.profile.id
    }

    /// El tratamiento en blanco y negro o en color, como `develop.treatment` de Lightcraft. En un negativo B/N, error: su
    /// positivo ya es gris y el tratamiento no mueve nada.
    pub fn with_bw(&self, bw: bool) -> Result<Develop> {
        if self.interpretation.material == Material::NegativeBw {
            return Err(Error::InvalidEdit("el positivo de un negativo B/N ya es gris: no tiene tratamiento".into()));
        }
        let mut d = self.clone();
        d.develop.treatment = if bw { Treatment::Bw } else { Treatment::Color };
        Ok(d)
    }

    /// Si se revela en blanco y negro: el tratamiento, o un perfil B/N. Es la regla de Lightcraft
    /// (`craft_develop::colorops::is_bw`, que no exporta); un test la mide en lo que la hace verdad: que actúe la mezcla B/N.
    pub fn renders_bw(&self) -> bool {
        let id = self.develop.profile.id.as_str();
        self.develop.treatment == Treatment::Bw || id == "lc.mono" || id.starts_with("lc.bw.")
    }

    /// Si la mezcla B/N que se revela está a cero: la del documento más la que añade el perfil
    /// (`lightcraft_pipeline::profiles::effective`, lo mismo que revela la tubería). Con ella a cero, en blanco y negro no
    /// actúan la saturación, la intensidad ni el tono y la saturación de la mezcla de color (`inspector::solo_color`).
    pub fn bw_mix_neutral(&self) -> bool {
        let s = self.effective();
        lightcraft_pipeline::profiles::effective(&s, &Default::default()).bw_mix.bands().iter().all(|v| *v == 0.0)
    }

    /// El perfil y el tratamiento, para la app: el perfil, su intensidad, el tratamiento elegido, si se revela en blanco y
    /// negro, si es por el perfil (el interruptor no lo quita) y si la mezcla B/N está a cero. Y del proceso: si es de antes del de las
    /// fotos nuevas, y si con él el mezclador de color llega al blanco y negro (T094).
    pub fn look_json(&self) -> String {
        let por_perfil = Develop {
            develop: DevelopSettings { treatment: Treatment::Color, ..self.develop.clone() },
            ..self.clone()
        };
        serde_json::json!({
            "perfil": self.develop.profile.id,
            "intensidad": self.develop.profile.amount,
            "tratamientoBn": self.develop.treatment == Treatment::Bw,
            "bn": self.renders_bw(),
            "bnPorPerfil": por_perfil.renders_bw(),
            "mezclaBnNeutra": self.bw_mix_neutral(),
            "mezcladorEnBn": self.develop.process.process() < lightcraft_pipeline::REVISED_V18,
            "procesoDeAntes": self.has_old_process(),
        })
        .to_string()
    }

    /// Si la conversión del negativo está en modo «Avanzado».
    pub fn negative_advanced(&self) -> bool {
        self.interpretation.negative.as_ref().is_some_and(|n| n.advanced)
    }

    /// El documento con otro perfil asignado al original (`None`: el del fichero). Las medidas del negativo y del velo
    /// se hicieron leyendo el original con el perfil anterior, así que se quitan: el documento queda sin medir y se ve
    /// así, en vez de revelarse con una medida que ya no es de esta lectura (I12, DT025).
    pub fn with_assign(&self, space: Option<StandardSpace>) -> Result<Develop> {
        let mut i = self.interpretation.clone();
        if i.assign == space {
            return Ok(self.clone());
        }
        i.assign = space;
        i.slide = None;
        if let Some(n) = i.negative.as_mut() {
            n.measured = None;
        }
        self.with_interpretation(i)
    }

    /// El valor de un control por su identificador (`light.exposure`, `mixer.red.hue`…). Los `negative.*` son de la
    /// interpretación.
    pub fn get(&self, id: &str) -> Result<f64> {
        if id.starts_with("negative.") {
            let n = self.negative_of(id)?;
            let ajustes = DevelopSettings { negative: n.clone(), ..por_defecto() };
            return controls::get(&ajustes, id)
                .ok_or_else(|| Error::InvalidEdit(format!("control desconocido «{id}»")));
        }
        controls::get(&self.develop, id).ok_or_else(|| Error::InvalidEdit(format!("control desconocido «{id}»")))
    }

    /// Fija un control. Fuera de su rango es un error (no se recorta en silencio), y un control de la conversión que no
    /// aplica al material, también. Si su sección estaba apagada, se enciende.
    pub fn set(&mut self, id: &str, v: f64) -> Result<()> {
        let c = controls::find(id)
            .or_else(|| controls::indexed_instances(&self.develop).into_iter().find(|(i, _)| i == id).map(|(_, c)| c))
            .ok_or_else(|| Error::InvalidEdit(format!("control desconocido «{id}»")))?;
        check(id, v, c)?;
        if id.starts_with("negative.") {
            let n = self.negative_of(id)?;
            if self.interpretation.material == Material::NegativeBw && COLOUR_ONLY.contains(&id) {
                return Err(Error::InvalidEdit(format!("«{id}» no aplica a un negativo B/N (el positivo es gris)")));
            }
            let mut ajustes = DevelopSettings { negative: n.clone(), ..por_defecto() };
            if !controls::set(&mut ajustes, id, v) {
                return Err(Error::InvalidEdit(format!("control desconocido «{id}»")));
            }
            self.interpretation.negative = Some(ajustes.negative);
            return Ok(());
        }
        // El balance, como el `develop.set` de Lightcraft: con el modo «Tal cual» el motor no lee la temperatura ni el
        // matiz, así que fijar uno pasa a «Personalizado» partiendo del balance que se ve (en una imagen no raw, todas las
        // de CedarLabs, el «tal cual» de `SourceInfo::default()`: 6500 K y 0). Sin esto, los dos controles no hacían nada.
        let balance = id == "wb.temp" || id == "wb.tint";
        if balance && self.develop.wb.mode == WbMode::AsShot {
            let fuente = SourceInfo::default();
            (self.develop.wb.temp, self.develop.wb.tint) = (fuente.as_shot_temp, fuente.as_shot_tint);
        }
        if !controls::set(&mut self.develop, id, v) {
            return Err(Error::InvalidEdit(format!("control desconocido «{id}»")));
        }
        if balance {
            self.develop.wb.mode = WbMode::Custom;
        }
        if let Some(s) = crate::apagadas::seccion_de(id) {
            self.sections_off.remove(s);
        }
        Ok(())
    }

    fn negative_of(&self, id: &str) -> Result<&Negative> {
        self.interpretation.negative.as_ref().ok_or_else(|| {
            Error::InvalidEdit(format!(
                "«{id}» es de la conversión de un negativo, y el material de este documento es un positivo"
            ))
        })
    }
}

fn check(id: &str, v: f64, c: &controls::ControlSpec) -> Result<()> {
    if !v.is_finite() || v < c.min || v > c.max {
        return Err(Error::InvalidEdit(format!("{id} = {v} fuera de [{}, {}]", c.min, c.max)));
    }
    Ok(())
}

impl Document {
    /// Lee un documento de cualquier esquema.
    pub fn from_json(s: &str) -> Result<Self> {
        #[derive(Deserialize)]
        struct Schema {
            schema: Option<u64>,
        }
        let probe: Schema = serde_json::from_str(s).map_err(|e| Error::InvalidEdit(e.to_string()))?;
        match probe.schema {
            Some(1) => Ok(Document::V1(EditDocument::from_json(s)?)),
            Some(2) => Ok(Develop::from_json(s)?.into()),
            Some(n) => Err(Error::InvalidEdit(format!("esquema {n} (este motor lee el 1 y el 2)"))),
            None => Err(Error::InvalidEdit("falta «schema»".into())),
        }
    }

    pub fn to_json(&self) -> String {
        match self {
            Document::V1(d) => d.to_json(),
            Document::V2(d) => d.to_json(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        match self {
            Document::V1(d) => d.validate(),
            Document::V2(d) => d.validate(),
        }
    }

    pub fn schema(&self) -> u32 {
        match self {
            Document::V1(_) => cedar_engine::edit::SCHEMA,
            Document::V2(_) => SCHEMA_V2,
        }
    }
}

impl Serialize for Document {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Document::V1(d) => d.serialize(s),
            Document::V2(d) => d.serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for Document {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        Document::from_json(&v.to_string()).map_err(serde::de::Error::custom)
    }
}

impl From<EditDocument> for Document {
    fn from(d: EditDocument) -> Self {
        Document::V1(d)
    }
}

/// La tabla de controles del revelado en JSON, para construir la interfaz desde el motor (un control que no esté aquí no
/// existe, §36.14).
pub fn controls_json() -> String {
    let lista: Vec<serde_json::Value> = controls::CONTROLS
        .iter()
        .map(|c| {
            let mut v = serde_json::to_value(c).expect("un control se serializa");
            v["material"] = control_material(c.id).map_or(serde_json::Value::Null, |m| m.into());
            v
        })
        .collect();
    serde_json::to_string(&lista).expect("la tabla se serializa")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_control_dice_su_material_y_vale_justo_en_el() {
        let lista: Vec<serde_json::Value> = serde_json::from_str(&controls_json()).unwrap();
        assert_eq!(lista.len(), controls::CONTROLS.len());
        let bn = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
        let color = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
        let (mut cuantos, digital) = (std::collections::BTreeMap::new(), Develop::neutral());
        for c in &lista {
            let (id, max) = (c["id"].as_str().unwrap(), c["max"].as_f64().unwrap());
            let material = c["material"].as_str();
            *cuantos.entry(material.unwrap_or("todos")).or_insert(0) += 1;
            let vale = |d: &Develop| d.clone().set(id, max).is_ok();
            let (en_digital, en_bn, en_color) = (vale(&digital), vale(&bn), vale(&color));
            match material {
                None => assert!(en_digital && en_bn && en_color, "{id}: vale en todos"),
                Some("negative") => assert!(!en_digital && en_bn && en_color, "{id}: en los dos negativos"),
                Some("negative_colour") => {
                    assert!(!en_digital && !en_bn && en_color, "{id}: sólo en el negativo color")
                }
                Some(m) => panic!("{id}: material «{m}»"),
            }
        }
        // Con la tabla de Lightcraft fijada: si cambia, se mira qué controles nuevos hay y en qué material. La 0.24 trajo 11 de la
        // conversión del negativo: las dos caídas de la copia y nueve de su color (T095).
        let esperado = [("negative", 12), ("negative_colour", 12), ("todos", 135)];
        assert_eq!(cuantos, esperado.into_iter().collect(), "{cuantos:?}");
        assert_eq!(Material::parse("negative_bw").unwrap(), Material::NegativeBw);
        assert_eq!(Material::parse("negative_colour").unwrap(), Material::NegativeColour);
        assert_eq!(Material::parse("digital").unwrap(), Material::Digital);
        assert_eq!(Material::parse("positive_colour").unwrap(), Material::PositiveColour);
        assert!(Material::parse("negative_color").is_err(), "un nombre que no es el suyo es un error");
    }

    /// B1: un negativo color se convierte con un preset de color de Lightcraft y su aspecto, balance y punto gris; lo que
    /// Lightcraft ignoraría o recortaría en silencio es un error, y un B/N sigue sin nada de color.
    #[test]
    fn el_negativo_color_valida_su_conversion() {
        let con = |cambio: &dyn Fn(&mut Negative), i: Interpretation| {
            let mut i = i;
            cambio(i.negative.as_mut().unwrap());
            Develop::neutral().with_interpretation(i)
        };
        let color = Interpretation::negative_colour;
        let presets: Vec<&str> = colour_presets().collect();
        assert_eq!(presets.len(), 11, "{presets:?}");
        assert_eq!(presets[0], COLOUR_PRESET);
        for p in &presets {
            assert!(con(&|n| n.preset = (*p).into(), color()).is_ok(), "{p}");
        }
        for (cambio, que) in [
            (&(|n: &mut Negative| n.preset = BW_PRESET.into()) as &dyn Fn(&mut Negative), "Monochrome en color"),
            (&|n: &mut Negative| n.preset = "Portra 999".into(), "un preset inventado"),
            (&|n: &mut Negative| n.look = "sepia".into(), "un aspecto inventado"),
            (&|n: &mut Negative| n.wb = "daylight".into(), "un balance inventado"),
            (&|n: &mut Negative| n.tone = "s-curve".into(), "un tono inventado"),
            (&|n: &mut Negative| n.gray = Some([0.5, 1.2, 0.5]), "un punto gris fuera de 0..1"),
            (&|n: &mut Negative| n.enabled = false, "la conversión apagada"),
            (&|n: &mut Negative| n.temp = 1e6, "una temperatura fuera de rango"),
        ] {
            assert!(con(cambio, color()).is_err(), "{que} se acepta");
        }
        for (cambio, que) in [
            (&(|n: &mut Negative| n.look = "lab_warm".into()) as &dyn Fn(&mut Negative), "un aspecto"),
            (&|n: &mut Negative| n.wb = "warm".into(), "un balance"),
            (&|n: &mut Negative| n.gray = Some([0.3, 0.2, 0.1]), "un punto gris"),
            (&|n: &mut Negative| n.temp = 20.0, "una temperatura"),
        ] {
            assert!(con(cambio, color()).is_ok(), "{que} en color no se acepta");
            assert!(con(cambio, Interpretation::negative_bw()).is_err(), "{que} en B/N se acepta");
        }
        assert!(con(&|n| n.preset = COLOUR_PRESET.into(), Interpretation::negative_bw()).is_err(), "Standard en B/N");
    }

    #[test]
    fn el_neutro_va_y_vuelve_igual() {
        let d = Develop::neutral();
        let j = d.to_json();
        assert_eq!(Develop::from_json(&j).unwrap(), d);
        assert_eq!(Document::from_json(&j).unwrap(), Document::from(d));
    }

    #[test]
    fn un_documento_de_0_1_se_sigue_leyendo_como_esquema_1() {
        let j = EditDocument::default().to_json();
        assert_eq!(Document::from_json(&j).unwrap(), Document::V1(EditDocument::default()));
        assert_eq!(Document::from_json(&j).unwrap().to_json(), j);
    }

    #[test]
    fn un_control_se_fija_y_se_lee_por_su_identificador() {
        let mut d = Develop::neutral();
        d.set("light.exposure", 1.5).unwrap();
        assert_eq!(d.get("light.exposure").unwrap(), 1.5);
        assert_eq!(d.develop.light.exposure, 1.5);
        let vuelta = Develop::from_json(&d.to_json()).unwrap();
        assert_eq!(vuelta.get("light.exposure").unwrap(), 1.5);
    }

    #[test]
    fn lo_que_no_se_entiende_es_un_error_que_dice_que() {
        let mut v: serde_json::Value = serde_json::from_str(&Develop::neutral().to_json()).unwrap();
        v["develop"]["light"]["exposre"] = serde_json::json!(1.0);
        match Document::from_json(&v.to_string()) {
            Err(Error::InvalidEdit(m)) => assert!(m.contains("develop.light.exposre"), "{m}"),
            otro => panic!("{otro:?}"),
        }
        let mut v: serde_json::Value = serde_json::from_str(&Develop::neutral().to_json()).unwrap();
        v["develop"]["light"]["exposure"] = serde_json::json!(99.0);
        match Document::from_json(&v.to_string()) {
            Err(Error::InvalidEdit(m)) => assert!(m.contains("light.exposure = 99"), "{m}"),
            otro => panic!("{otro:?}"),
        }
        let mut v: serde_json::Value = serde_json::from_str(&Develop::neutral().to_json()).unwrap();
        v["interpretation"]["material"] = serde_json::json!("negative_bw");
        match Document::from_json(&v.to_string()) {
            Err(Error::InvalidEdit(m)) => assert!(m.contains("necesita su conversión"), "{m}"),
            otro => panic!("un negativo sin su conversión: {otro:?}"),
        }
        v["interpretation"]["material"] = serde_json::json!("negative_colour");
        match Document::from_json(&v.to_string()) {
            Err(Error::InvalidEdit(m)) => assert!(m.contains("necesita su conversión"), "{m}"),
            otro => panic!("un negativo color sin su conversión: {otro:?}"),
        }
        for (j, trozo) in [(r#"{"schema":3}"#, "esquema 3"), (r#"{"ops":[]}"#, "schema"), ("no es json", "expected")] {
            match Document::from_json(j) {
                Err(Error::InvalidEdit(m)) => assert!(m.contains(trozo), "{j}: {m}"),
                otro => panic!("{j}: {otro:?}"),
            }
        }
        let mut d = Develop::neutral();
        assert!(d.set("light.exposure", f64::NAN).is_err());
        assert!(d.set("light.exposure", 99.0).is_err());
        assert!(d.set("no.existe", 0.0).is_err());
        assert_eq!(d, Develop::neutral(), "un set rechazado no cambia nada");
    }

    #[test]
    fn cada_control_de_la_tabla_se_puede_fijar_en_sus_extremos_y_volver() {
        for c in controls::CONTROLS {
            let negativo = c.id.starts_with("negative.");
            if negativo {
                let mut digital = Develop::neutral();
                assert!(digital.set(c.id, c.default).is_err(), "{}: un documento digital no tiene conversión", c.id);
            }
            if COLOUR_ONLY.contains(&c.id) {
                let mut bn = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
                assert!(bn.set(c.id, c.max).is_err(), "{}: no aplica a un negativo B/N", c.id);
                continue;
            }
            for v in [c.min, c.max, c.default] {
                let mut d = if negativo {
                    Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap()
                } else {
                    Develop::neutral()
                };
                d.set(c.id, v).unwrap_or_else(|e| panic!("{} = {v}: {e}", c.id));
                let vuelta = Develop::from_json(&d.to_json()).unwrap_or_else(|e| panic!("{} = {v}: {e}", c.id));
                let leido = vuelta.get(c.id).unwrap();
                // Algunos campos son f32: la ida y vuelta conserva el valor en esa precisión.
                assert!((leido - v).abs() <= 1e-6 * v.abs().max(1.0), "{}: {v} → {leido}", c.id);
            }
        }
    }

    fn bn() -> Develop {
        Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap()
    }

    fn error_de(d: &Develop) -> String {
        match Develop::from_json(&d.to_json()) {
            Err(Error::InvalidEdit(m)) => m,
            otro => panic!("tenía que ser un error: {otro:?}"),
        }
    }

    #[test]
    fn un_negativo_bn_va_y_vuelve_y_su_conversion_es_de_la_interpretacion() {
        let mut d = bn();
        d.set("light.contrast", 20.0).unwrap();
        d.set("negative.exposure", 0.5).unwrap();
        assert_eq!(d.develop.light.contrast, 20.0);
        assert!(d.develop.negative.is_default(), "la conversión no se escribe en el revelado");
        assert_eq!(d.interpretation.negative.as_ref().unwrap().exposure, 0.5);
        assert_eq!(Develop::from_json(&d.to_json()).unwrap(), d);
        let ef = d.effective();
        assert!(ef.negative.enabled && ef.negative.preset == BW_PRESET && ef.negative.exposure == 0.5);
        // A2: cambiar la interpretación no toca el revelado.
        let digital = d.with_interpretation(Interpretation::digital()).unwrap();
        assert_eq!(digital.develop, d.develop);
        assert!(digital.effective().negative.is_default());
        assert!(digital.get("negative.exposure").is_err());
    }

    #[test]
    fn lo_que_lightcraft_ignoraria_en_un_negativo_bn_es_un_error() {
        let mut d = Develop::neutral();
        d.develop.negative.enabled = true;
        assert!(error_de(&d).contains("interpretation.negative"), "la conversión en el revelado");
        let mut d = Develop::neutral();
        d.interpretation.negative = Interpretation::negative_bw().negative;
        assert!(error_de(&d).contains("digital no lleva"));
        let cambia = |f: &dyn Fn(&mut Negative)| {
            let mut d = bn();
            f(d.interpretation.negative.as_mut().unwrap());
            error_de(&d)
        };
        assert!(cambia(&|n| n.enabled = false).contains("enabled"));
        assert!(cambia(&|n| n.preset = "Portra 400".into()).contains("Monochrome"));
        assert!(cambia(&|n| n.temp = 10.0).contains("negative.temp"));
        assert!(cambia(&|n| n.look = "lab_warm".into()).contains("no aplican"));
        assert!(cambia(&|n| n.gray = Some([0.5; 3])).contains("no aplican"));
        assert!(cambia(&|n| n.tone = "inventado".into()).contains("desconocido"));
        assert!(cambia(&|n| n.exposure = 9.0).contains("negative.exposure = 9"));
        assert!(cambia(&|n| n.base = Some([1.5, 0.5, 0.5])).contains("0..1"));
        let medida = |base: f64, black: f64, white: f64| {
            move |n: &mut Negative| {
                n.measured = Some(lightcraft_develop::NegativeMeasurement {
                    base: [base; 3],
                    black: [black; 3],
                    white: [white; 3],
                    balance: [1.0; 3],
                })
            }
        };
        assert!(cambia(&medida(0.9, 0.8, 0.85)).contains("no tiene rango"), "blanco menos denso que el negro");
        assert!(cambia(&medida(0.7, 0.8, 0.1)).contains("no tiene rango"), "negro más claro que la base");
        let mut bien = bn();
        medida(0.9, 0.85, 0.02)(bien.interpretation.negative.as_mut().unwrap());
        assert_eq!(Develop::from_json(&bien.to_json()).unwrap(), bien);
    }

    #[test]
    fn la_tabla_de_controles_sale_en_json_con_sus_rangos() {
        let t: Vec<serde_json::Value> = serde_json::from_str(&controls_json()).unwrap();
        assert_eq!(t.len(), controls::CONTROLS.len());
        let e = t.iter().find(|c| c["id"] == "light.exposure").expect("exposición");
        assert!(e["min"].as_f64().unwrap() < 0.0 && e["max"].as_f64().unwrap() > 0.0);
        assert_eq!(e["section"], "light");
    }

    #[test]
    fn una_diapositiva_va_y_vuelve_y_su_velo_se_valida() {
        let mut d = Develop::neutral().with_interpretation(Interpretation::positive_colour()).unwrap();
        assert_eq!(Develop::from_json(&d.to_json()).unwrap(), d, "sin medir");
        d.interpretation.slide = Some(SlideMeasure { black: [0.002, 0.0025, 0.004] });
        assert_eq!(Develop::from_json(&d.to_json()).unwrap(), d, "con el velo medido");
        for mal in [-0.001, SLIDE_MAX_BLACK + 0.001, f64::NAN, f64::INFINITY] {
            let mut i = d.interpretation.clone();
            i.slide = Some(SlideMeasure { black: [0.002, mal, 0.004] });
            match i.validate() {
                Err(Error::InvalidEdit(m)) => assert!(m.contains("velo"), "negro {mal}: {m}"),
                otro => panic!("negro {mal}: {otro:?}"),
            }
        }
        // El velo sólo en una diapositiva, y una diapositiva no lleva conversión de negativo.
        let mut digital = Develop::neutral();
        digital.interpretation.slide = d.interpretation.slide;
        assert!(error_de(&digital).contains("sólo va en una diapositiva"));
        let mut con_negativo = d.clone();
        con_negativo.interpretation.negative = Interpretation::negative_bw().negative;
        assert!(error_de(&con_negativo).contains("no lleva conversión"));
        // Un control de la conversión no aplica, y el error dice que el material es un positivo.
        match d.set("negative.contrast", 10.0) {
            Err(Error::InvalidEdit(m)) => assert!(m.contains("es un positivo"), "{m}"),
            otro => panic!("{otro:?}"),
        }
        // Los de Lightcraft, como en el digital.
        d.set("wb.tint", 12.0).unwrap();
        assert_eq!(d.get("wb.tint").unwrap(), 12.0);
        assert_eq!(Interpretation::of(Material::PositiveColour), Interpretation::positive_colour());
    }
}
