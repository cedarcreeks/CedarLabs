//! El color por punto (T081, §12.3): coger un color de la foto y mover sólo ése; y ajustar arrastrando sobre la foto las bandas de color
//! que hay debajo. Las cuentas son las de Lightcraft (`pointColor.pick`, `pointColor.delete`, `develop.targeted` y
//! `lightcraft_pipeline::colorops`); lo de aquí es ponerlas en el documento, medir el color y enseñar a qué llega cada punto.

use cedar_engine::{Error, Result};
use lightcraft_color::{REC2020, SRGB};
use lightcraft_develop::{DevelopSettings, MAX_POINT_COLORS, MIXER_BANDS, PointColor, controls};
use lightcraft_geom::Point;
use lightcraft_pipeline::SourceInfo;
use lightcraft_pipeline::colorops::{self, ColorInput};
use lightcraft_raster::Rgb32f;
use serde_json::{Value, json};
use std::borrow::Cow;
use std::sync::Arc;

use crate::documento::{Develop, Material};
use crate::inspector;

/// Los que caben en un documento.
pub const MAXIMO: usize = MAX_POINT_COLORS;
/// Las órdenes de Lightcraft que toca este módulo.
pub const ORDENES: [&str; 3] = ["pointColor.pick", "pointColor.delete", "develop.targeted"];
/// Lo que se ajusta arrastrando sobre la foto (el cuarto de Lightcraft, `curve`, es de la curva: T080).
pub const ARRASTRES: [&str; 3] = ["hue", "sat", "lum"];

/// Los controles de un punto: el campo, el nombre y si es de los esenciales.
pub const CONTROLES: [(&str, &str, bool); 8] = [
    ("hueShift", "Tono", true),
    ("satShift", "Saturación", true),
    ("lumShift", "Luminancia", true),
    ("range", "Alcance", true),
    ("variance", "Variación", false),
    ("hueRange", "Alcance: tono", false),
    ("satRange", "Alcance: saturación", false),
    ("lumRange", "Alcance: luminancia", false),
];

pub const MOTIVO_BN: &str = "en blanco y negro no hay color que mover: usa la mezcla de blanco y negro";
pub const MOTIVO_GRIS: &str = "ahí no hay color: es gris";
pub const MOTIVO_LLENO: &str = "ya hay 8 colores cogidos: quita uno";

/// Con menos croma que esto (OkLCh), el tono es ruido: la banda que saliera sería al azar. El mezclador ahí tampoco hace nada: su
/// efecto baja con el croma, y en este ya es un doceavo.
const GRIS: f64 = 0.01;
/// Una banda que pesa menos que esto respecto a la que más, no se mueve (como en Lightcraft).
const PESO_MINIMO: f64 = 0.05;

fn invalido<T>(que: impl Into<String>) -> Result<T> {
    Err(Error::InvalidEdit(que.into()))
}

/// Un color en OkLCh: luz, croma y tono en grados.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub luz: f64,
    pub croma: f64,
    pub tono: f64,
}

impl Color {
    fn de(p: &Value) -> Result<Self> {
        let n = |k: &str| p.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
        let (Some(luz), Some(croma), Some(tono)) = (n("lum"), n("chroma"), n("hue")) else {
            return invalido("falta el color (`lum`, `chroma` y `hue`)");
        };
        Ok(Color { luz, croma, tono: tono.rem_euclid(360.0) })
    }

    pub fn json(&self) -> Value {
        json!({"lum": self.luz, "chroma": self.croma, "hue": self.tono})
    }
}

/// Lo que un documento no puede llevar: más puntos de los que se revelan, o un color que no es de ninguna foto.
pub(crate) fn comprobar(s: &DevelopSettings) -> Result<()> {
    if s.point_colors.len() > MAXIMO {
        return invalido(format!("{} colores por punto (caben {MAXIMO})", s.point_colors.len()));
    }
    for (i, p) in s.point_colors.iter().enumerate() {
        // la luz pasa de 1 en lo que está por encima del blanco
        let cabe = (0.0..=4.0).contains(&p.lum) && (0.0..=2.0).contains(&p.chroma) && (0.0..=360.0).contains(&p.hue);
        if !cabe {
            return invalido(format!("el color por punto {i} no es un color: {}, {}, {}", p.lum, p.chroma, p.hue));
        }
    }
    Ok(())
}

/// Las bandas que mueve arrastrar `que` sobre `color`, con lo que pesa cada una (la que más, 1). En blanco y negro, las de su mezcla.
pub fn bandas(d: &Develop, que: &str, color: Color) -> Result<Vec<(String, f64)>> {
    if !ARRASTRES.contains(&que) {
        return invalido(format!("no se puede arrastrar «{que}»"));
    }
    if d.interpretation.material == Material::NegativeBw || color.croma < GRIS {
        return invalido(MOTIVO_GRIS);
    }
    let bn = d.renders_bw();
    // de −180 a 180, como lo da Lightcraft: con una vuelta de más, el redondeo a 32 bits ya cambia los pesos
    let tono = (color.tono + 180.0).rem_euclid(360.0) - 180.0;
    let pesos = colorops::band_weights(tono.to_radians() as f32);
    let mayor = pesos.iter().copied().fold(0.0f32, f32::max).max(1e-6);
    Ok(MIXER_BANDS
        .iter()
        .zip(pesos)
        .map(|(banda, w)| (if bn { format!("bw.{banda}") } else { format!("mixer.{banda}.{que}") }, (w / mayor) as f64))
        .filter(|(_, k)| *k >= PESO_MINIMO)
        .collect())
}

/// Una de `ORDENES` con el color ya medido ([`medir`]): `pointColor.pick` (`{lum, chroma, hue}`), que añade el punto al final sin
/// cambiar la foto; `pointColor.delete` (`{index}`); y `develop.targeted` (`{target, lum, chroma, hue, delta}`), que suma `delta` a la
/// banda que más pesa y a su vecina lo que le toque, sin pasar del tope de ninguna.
pub fn aplicar(d: &Develop, orden: &str, p: &Value) -> Result<Develop> {
    let d = &*d.con_encendida(match orden {
        "develop.targeted" if d.renders_bw() => "bn",
        "develop.targeted" => "mezcla",
        _ => inspector::COLOR_PUNTO,
    });
    let mut out = d.clone();
    match orden {
        "pointColor.pick" => {
            let c = Color::de(p)?;
            if d.interpretation.material == Material::NegativeBw {
                return invalido(inspector::MOTIVO_GRIS);
            }
            if d.develop.point_colors.len() >= MAXIMO {
                return invalido(MOTIVO_LLENO);
            }
            let punto = PointColor { lum: c.luz, chroma: c.croma, hue: c.tono, ..PointColor::default() };
            out.develop.point_colors.push(punto);
        }
        "pointColor.delete" => {
            let i = p.get("index").and_then(Value::as_u64).and_then(|i| usize::try_from(i).ok());
            let Some(i) = i.filter(|i| *i < d.develop.point_colors.len()) else {
                return invalido("no hay ningún color cogido con ese número");
            };
            out.develop.point_colors.remove(i);
        }
        "develop.targeted" => {
            let que = p.get("target").and_then(Value::as_str).unwrap_or_default();
            let Some(delta) = p.get("delta").and_then(Value::as_f64).filter(|v| v.is_finite()) else {
                return invalido("falta cuánto se arrastra (`delta`)");
            };
            for (id, peso) in bandas(d, que, Color::de(p)?)? {
                let v = out.get(&id)?;
                // `controls::set` de Lightcraft se queda en el tope
                controls::set(&mut out.develop, &id, v + delta * peso);
            }
        }
        _ => return invalido(format!("orden de color «{orden}» desconocida")),
    }
    out.validate()?;
    Ok(out)
}

/// Dónde se mide el color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etapa {
    /// Lo que recibiría un punto nuevo: detrás del mezclador y de los puntos que ya hay.
    Punto,
    /// Lo que recibe el mezclador; en blanco y negro, lo que recibe su mezcla.
    Mezclador,
}

/// El color que hay en el punto (`x`, `y`) de la vista, de 0 a 1, donde actúa la herramienta (`colorops::sample`: la media de 3 × 3
/// píxeles de la foto a 384 de lado).
pub(crate) fn medir(src: &Arc<Rgb32f>, info: &SourceInfo, d: &Develop, en: Point, etapa: Etapa) -> Result<Color> {
    let entrada = match etapa {
        Etapa::Punto => ColorInput::Point,
        Etapa::Mezclador if d.renders_bw() => ColorInput::Bw,
        Etapa::Mezclador => ColorInput::Mixer,
    };
    // un punto nuevo enciende los suyos, y va detrás de ellos
    let d = if etapa == Etapa::Punto { d.con_encendida(inspector::COLOR_PUNTO) } else { Cow::Borrowed(d) };
    let [l, c, h] = colorops::sample(src, info, &d.effective(), en, entrada).map_err(Error::InvalidEdit)?;
    Ok(Color { luz: l as f64, croma: c as f64, tono: (h as f64).to_degrees().rem_euclid(360.0) })
}

/// Cuánto se oscurece lo que un punto no alcanza: sin esto, un gris cogido no se distingue de lo que queda en gris.
const APAGADO: f32 = 0.45;

/// La vista (RGBA de 8 bits en P3) con lo que pesa 0 en gris y más oscuro, lo que pesa 1 como está, y entre medias por la raíz de lo
/// que pesa: un píxel alcanzado al 2 % ya cambia varios niveles al mover el color, y con el peso tal cual salía apagado.
pub(crate) fn apagar_lo_demas(vista: &mut cedar_engine::tone::RenderData, pesos: &[f32]) {
    let cedar_engine::tone::RenderData::U8(v) = vista else { unreachable!("la vista es de 8 bits") };
    for (px, a) in v.as_chunks_mut::<4>().0.iter_mut().zip(pesos) {
        let [r, g, b, _] = px.map(f32::from);
        let gris = (0.229 * r + 0.6917 * g + 0.0793 * b) * APAGADO;
        for c in &mut px[..3] {
            *c = (gris + (*c as f32 - gris) * a.max(0.0).sqrt()).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Un color de OkLCh (en el espacio de trabajo) en sRGB codificado, de 0 a 1, para enseñarlo.
fn muestra(lch: [f32; 3]) -> [f64; 3] {
    let rec = lightcraft_color::perceptual::oklab_to_2020(lightcraft_color::perceptual::lch_to_lab(lch));
    let lineal = REC2020.to_space(&SRGB).apply_f32(rec);
    lineal.map(|v| {
        let v = lightcraft_color::transfer::linear_to_srgb(v.clamp(0.0, 1.0)) as f64;
        (v * 1e4).round() / 1e4
    })
}

/// Lo que dibuja el editor, en JSON: `puntos` (`color`, el cogido, y `queda`, en qué se convierte, en sRGB de 0 a 1; `neutro` si no
/// cambia nada; y `controles`, como los del inspector), `maximo` y `motivo` (por qué ahora no actúan, o `null`).
pub fn vista_json(d: &Develop) -> String {
    let puntos: Vec<Value> = d
        .develop
        .point_colors
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let lch = [p.lum as f32, p.chroma as f32, (p.hue as f32).to_radians()];
            let controles: Vec<Value> = CONTROLES
                .iter()
                .map(|(campo, nombre, esencial)| inspector::control_de_punto(i, campo, nombre, *esencial))
                .collect();
            json!({
                "color": muestra(lch),
                "queda": muestra(colorops::point_k(p).apply(lch)),
                "neutro": p.is_neutral(),
                "controles": controles,
            })
        })
        .collect();
    json!({"puntos": puntos, "maximo": MAXIMO, "motivo": d.renders_bw().then_some(MOTIVO_BN)}).to_string()
}
