//! Los RAW de una cámara (T067, DT091), leídos y revelados con el `raw` de Lightcraft: del mosaico del sensor al espacio
//! de trabajo (Rec.2020 lineal), con el balance que la cámara apuntó.
//!
//! Un RAW no tiene perfil ni un blanco de papel: lo que el balance sube por encima de 1 sigue ahí, y bajar la exposición lo
//! enseña. Por eso la sesión guarda dos cosas: la imagen de trabajo en coma flotante, que es la que se revela, y una copia de
//! 16 bits acotada, para lo que pide enteros (el tamaño, el recorte de origen, un documento de 0.1).
//!
//! El orden y las cuentas son los de `load_bytes_now` de Lightcraft (`engine::files::load`), sin su imitación del JPEG de la
//! cámara: ese crate es la app entera (16 minutos de compilación).

use cedar_engine::icc::{ColorInfo, ColorSource};
use cedar_engine::image::{Image, Pixels};
use cedar_engine::{Error, Result};
use lightcraft_color::{LUMA_2020, Mat3};
use lightcraft_pipeline::{OutputSpace, SourceInfo};
use lightcraft_raster::Rgb32f;
use lightcraft_raw::{
    Method, Opcode, RawError, RawFormat, RawImage, color, highlight, opcodes, profile::ProfileTables, spectral,
};
use rayon::prelude::*;

use crate::documento::Material;
use crate::perfiles;

/// Desde qué nivel del sensor se da un canal por quemado (`HIGHLIGHT_CLIP` de Lightcraft).
const QUEMADO: f32 = 0.99;

/// El espacio de la copia de 16 bits.
const COPIA: OutputSpace = OutputSpace::Rec2020;

/// Un RAW revelado al espacio de trabajo, sin girar (el giro de la cámara va en el documento, como en un JPEG; T018).
pub struct Revelado {
    pub formato: &'static str,
    pub trabajo: Rgb32f,
    pub copia: Image,
}

/// El RAW que es un fichero, por dentro (no por su extensión), o `None`. Un TIFF corriente no lo es, aunque lo haya escrito
/// una cámara o un escáner.
pub fn formato(bytes: &[u8]) -> Option<&'static str> {
    Some(match lightcraft_raw::probe(bytes)? {
        RawFormat::Dng => "DNG",
        RawFormat::Raf => "RAF",
        RawFormat::Cr2 => "CR2",
        RawFormat::Cr3 => "CR3",
        RawFormat::Crw => "CRW",
        RawFormat::Nef => "NEF",
        RawFormat::Nrw => "NRW",
        RawFormat::Arw => "ARW",
        RawFormat::Rw2 => "RW2",
        RawFormat::Orf => "ORF",
        RawFormat::Pef => "PEF",
        _ => "RAW",
    })
}

/// Cómo mira Lightcraft un RAW: con su curva de tono de cámara, y con el balance relativo al de la toma (6500 K y 0 son
/// «como la cámara»), que es como se enseñan los dos controles en todas las fotos de CedarLabs.
///
/// De una película fotografiada con una cámara, no: esa curva es la que hace de una escena una foto, y aquí la foto ya la
/// hizo la película. Se mira como el escaneo que es, y la misma tira sale igual por los dos caminos.
pub fn fuente(material: Material) -> SourceInfo {
    let escena = material == Material::Digital;
    SourceInfo { raw: escena, relative_wb: escena, ..SourceInfo::default() }
}

fn error(formato: &str, e: RawError) -> Error {
    match e {
        RawError::Unsupported(que) => {
            Error::UnsupportedFormat(format!("RAW ({formato}) de una variante que aún no se lee: {que}"))
        }
        otro => Error::Decode(format!("RAW ({formato}): {otro}")),
    }
}

/// Lee y revela un RAW.
pub fn revelar(bytes: &[u8]) -> Result<Revelado> {
    let formato = formato(bytes).ok_or_else(|| Error::UnsupportedFormat("no es un RAW".into()))?;
    let mut raw = lightcraft_raw::decode(bytes).map_err(|e| error(formato, e))?;
    let mut notas = Vec::new();
    // Un píxel del sensor que brilla solo se arregla en el mosaico, antes de que se extienda a sus vecinos.
    raw.suppress_hot_pixels();
    // Lo demás que mande el fichero lo hace el revelado; lo del objetivo, aquí al final, con las luces ya reconstruidas.
    let objetivo = del_objetivo(&raw);
    raw.opcodes.list3.retain(|op| !op.is_lens_correction());
    color_de_la_camara(&mut raw, &mut notas);
    let blanco = color::as_shot_white_xy(&raw);
    let t = color::camera_transform(&raw, blanco);
    let tablas = ProfileTables::new(&raw.color.profile, color::illuminant_weight(&raw.color, blanco));
    let (mut img, mascara) =
        raw.take_develop_balanced_masked(Method::Ahd, t.wb, QUEMADO).map_err(|e| error(formato, e))?;
    // Qué píxeles no capturó el sensor (un canal en su tope), antes de reconstruirlos y de que el color los mezcle.
    let mut quemados: Vec<bool> = img.data.par_iter().map(|p| p.iter().any(|&v| v >= QUEMADO)).collect();
    let claro = blanco_quemado(&t.matrix);
    match &mascara {
        Some(m) => highlight::reconstruct_masked(&mut img, t.wb, QUEMADO, claro, m),
        None => highlight::reconstruct_with(&mut img, t.wb, QUEMADO, claro),
    };
    let (m, ganancia) = (t.matrix.to_f32(), 2f32.powf(t.baseline_exposure as f32));
    img.map_in_place(|p| {
        let c = [0, 1, 2].map(|k| p[k] * t.wb[k]);
        let rgb = [0, 1, 2].map(|r| m[r][0] * c[0] + m[r][1] * c[1] + m[r][2] * c[2]);
        let rgb = match &tablas {
            Some(t) => t.apply(rgb, ganancia),
            None => rgb.map(|v| v * ganancia),
        };
        // Un canal negativo cerca del negro es ruido del sensor: ponerlo a 0 aquí teñiría las sombras (Lightcraft, `finite`).
        rgb.map(|v| if v.is_finite() { v } else { 0.0 })
    });
    if !objetivo.is_empty() {
        corregir_objetivo(&objetivo, &mut img, &mut quemados);
        notas.push("El objetivo, corregido con los datos que trae el fichero, como en la cámara.".into());
    }
    let copia = copia(&img, &quemados, notas)?;
    Ok(Revelado { formato, trabajo: img, copia })
}

/// Lo que el fichero dice de su objetivo (distorsión y viñeteo: una lista de un DNG, o las tablas de un RAF y las de otras
/// cámaras que lee Lightcraft), puesto para la foto recortada. Va alrededor del centro del sensor, no del recorte.
///
/// El viñeteo, delante: la luz que falta se mide donde el objetivo la dejó caer, antes de mover nada, como lo hace la tubería
/// de Lightcraft (`Warp::gain`). Los píxeles que no son cuadrados cambian el alto al revelar: ésos se quedan sin corregir.
fn del_objetivo(raw: &RawImage) -> Vec<Opcode> {
    let (w, h) = (raw.active_area.width, raw.active_area.height);
    if raw.pixel_aspect != 1.0 {
        return Vec::new();
    }
    let recorte = raw.develop_crop(w, h);
    let (vineteo, distorsion): (Vec<_>, Vec<_>) = opcodes::applied_ops(&raw.opcodes.list3)
        .filter(|op| op.is_lens_correction())
        .filter_map(|op| op.cropped(w, h, recorte))
        .partition(|op| matches!(op, Opcode::FixVignetteRadial { .. }));
    [vineteo, distorsion].concat()
}

/// Corrige la foto, y lleva con ella los píxeles que el sensor no capturó.
fn corregir_objetivo(objetivo: &[Opcode], img: &mut Rgb32f, quemados: &mut Vec<bool>) {
    let marca = |&q: &bool| [f32::from(u8::from(q)); 3];
    let mut marcas = quemados.contains(&true).then(|| Rgb32f {
        width: img.width,
        height: img.height,
        data: quemados.par_iter().map(marca).collect(),
    });
    // Una a una: la regla de saltarse una deformación de reserva ya se ha aplicado.
    for op in objetivo.chunks(1) {
        opcodes::apply_list3(op, img);
        if let (Some(m), false) = (&mut marcas, matches!(op, [Opcode::FixVignetteRadial { .. }])) {
            opcodes::apply_list3(op, m);
        }
    }
    if let Some(m) = marcas {
        *quemados = m.data.par_iter().map(|p| p[0] >= 0.5).collect();
    }
}

/// La matriz de color de la cámara: la del fichero o, si no la trae (sólo la traen los DNG), la medida para ese modelo.
fn color_de_la_camara(raw: &mut RawImage, notas: &mut Vec<String>) {
    let camara =
        [raw.metadata.make.as_deref(), raw.metadata.model.as_deref()].into_iter().flatten().collect::<Vec<_>>();
    let nombre = if camara.is_empty() { "una cámara sin nombre".to_string() } else { camara.join(" ") };
    if color::has_matrix(&raw.color) {
        notas.push(format!("RAW de {nombre}: el color, con la matriz que trae el fichero."));
        return;
    }
    let medida = raw.metadata.model.as_deref().and_then(|m| spectral::find(raw.metadata.make.as_deref(), m));
    match medida {
        Some(c) if c.fill(&mut raw.color) => notas.push(format!(
            "RAW de {nombre}: el color, con la matriz medida para el sensor de la {} {}.",
            c.make, c.model
        )),
        _ => notas.push(format!(
            "RAW de {nombre}: no hay una medida del color de su sensor; sale más apagado que en la cámara."
        )),
    }
}

/// El blanco de cámara que sale neutro por la matriz: a lo que se reconstruye una luz del todo quemada (`clipped_white` de
/// Lightcraft, portado).
fn blanco_quemado(modelo: &Mat3) -> [f32; 3] {
    const CAMARA: [f32; 3] = [1.0; 3];
    const CONDICION: f64 = 1e3;
    const REPARTO: f64 = 4.0;
    let norma = |m: &Mat3| m.0.iter().map(|f| f.iter().map(|v| v.abs()).sum::<f64>()).fold(0.0, f64::max);
    let Some(inversa) = modelo.inverse() else { return CAMARA };
    let condicion = norma(modelo) * norma(&inversa);
    if !condicion.is_finite() || condicion > CONDICION {
        return CAMARA;
    }
    let luma = |v: [f64; 3]| {
        let c = modelo.apply(v);
        (0..3).map(|i| c[i] * f64::from(LUMA_2020[i])).sum::<f64>()
    };
    let n = inversa.apply([1.0; 3]);
    let (meta, propia) = (luma([1.0; 3]), luma(n));
    if !(meta > 0.0 && propia > 0.0 && meta.is_finite() && propia.is_finite()) {
        return CAMARA;
    }
    let blanco = n.map(|v| v * meta / propia);
    if !blanco.iter().all(|v| v.is_finite() && (1.0 / REPARTO..=REPARTO).contains(v)) {
        return CAMARA;
    }
    let blanco = blanco.map(|v| v as f32);
    let m = modelo.to_f32();
    let sale: [f32; 3] = std::array::from_fn(|i| m[i][0] * blanco[0] + m[i][1] * blanco[1] + m[i][2] * blanco[2]);
    let (bajo, alto) = (sale[0].min(sale[1]).min(sale[2]), sale[0].max(sale[1]).max(sale[2]));
    if bajo > 0.0 && alto.is_finite() && alto - bajo <= 1e-3 * alto { blanco } else { CAMARA }
}

/// La copia de 16 bits, en Rec.2020 con su curva. Los códigos 0 y 65.535 quieren decir «no se capturó» en el mapa y en el
/// histograma: aquí sólo lleva el máximo lo que quemó el sensor (lo que pasa de 1 por el balance sí está capturado), y nada
/// lleva el 0 (un negro con ruido no es un recorte).
fn copia(img: &Rgb32f, quemados: &[bool], notas: Vec<String>) -> Result<Image> {
    let curva = perfiles::trc(COPIA);
    let datos: Vec<u16> = img
        .data
        .par_iter()
        .zip(quemados)
        .flat_map_iter(|(p, &quemado)| {
            p.map(|v| {
                if quemado {
                    return u16::MAX;
                }
                (curva.encode(v.clamp(0.0, 1.0)) * 65_535.0).round().clamp(1.0, 65_534.0) as u16
            })
        })
        .collect();
    let color =
        ColorInfo { source: ColorSource::CameraRaw, ..ColorInfo::from_embedded(perfiles::profile(COPIA).to_vec(), 3)? };
    let copia = Image {
        width: img.width as u32,
        height: img.height as u32,
        channels: 3,
        pixels: Pixels::U16(datos),
        color,
        notes: notas,
    };
    copia.validate()?;
    Ok(copia)
}
