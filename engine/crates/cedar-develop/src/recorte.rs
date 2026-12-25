//! El recorte, el enderezado, el giro y el volteo (I13.5, G1, DT044): las órdenes `crop.*`, `photo.rotate*` y
//! `photo.flip*` de Lightcraft (`engine::cmd::develop` y `engine::cmd::library::selection`, en el commit de
//! [`crate::LIGHTCRAFT_REV`]), portadas sobre su crate `geom`, que es donde está la geometría de verdad (las asas, la caja,
//! encajar un recorte girado). Lo de su `Session` (la foto activa, el historial) lo pone aquí quien llama: el documento
//! y el tamaño del original. Mismas órdenes y mismos parámetros que allí, para juzgarlas con su oráculo
//! (`tests/recorte.rs`, `fixtures/oraculo_recorte.json`).

use std::borrow::Cow;

use cedar_engine::{Error, Result};
use lightcraft_develop::DevelopSettings;
use lightcraft_geom::{
    Affine, CropGeometry, CropHandle, MAX_RATIO, MIN_CROP_FRACTION, Orientation, Point, Rect, crop_box, crop_fit_angle,
    drag_crop,
};
use lightcraft_pipeline::geometry::Frame;
use serde_json::Value;

use crate::{Develop, apagadas};

/// Las órdenes que entiende [`aplicar`], con los nombres de Lightcraft.
pub const ORDENES: &[&str] = &[
    "crop.set",
    "crop.drag",
    "crop.box",
    "crop.straighten",
    "crop.aspect",
    "crop.rotateAspect",
    "crop.reset",
    "photo.rotateLeft",
    "photo.rotateRight",
    "photo.flipHorizontal",
    "photo.flipVertical",
];

/// Las órdenes de los deslizadores de «Geometría» (I13.5, G4, DT048), que [`aplicar`] también entiende: `develop.set` de
/// un `geometry.*` (`{"control": id, "value": v}`) y `develop.merge` de «Restringir al recorte»
/// (`{"settings": {"geometry": {"constrain_crop": b}}}`). En Lightcraft pasan por su `set_develop`, que reencaja el recorte
/// restringido: por eso van aquí, con el tamaño de la foto, y no por `Develop::set`. Se juzgan con su oráculo
/// (`tests/geometria.rs`, `deslizadores`).
pub const ORDENES_GEOMETRIA: &[&str] = &["develop.set", "develop.merge", "geometry.guides"];

/// Los controles que `develop.set` acepta: los de las secciones que deforman la foto, con las que `encajar_restringido`
/// reencaja el recorte restringido (la geometría y la óptica entera, como el `fit_constrained_crop` de Lightcraft, que
/// compara la sección: con «Restringir», también el viñeteo reencaja un recorte que no estaba encajado; T034).
pub const POR_EL_RECORTE: &[&str] = &["geometry.", "optics."];

/// Una proporción con nombre: lo que se pasa a `crop.aspect`, cómo se llama en el menú y su grupo («» para las que van
/// sueltas arriba).
pub struct Proporcion {
    pub id: &'static str,
    pub nombre: &'static str,
    pub grupo: &'static str,
}

const fn pro(id: &'static str, nombre: &'static str, grupo: &'static str) -> Proporcion {
    Proporcion { id, nombre, grupo }
}

const FOTO: &str = "Foto, papel y pantalla";
const CINE: &str = "Cine y panorámica";

/// Primero las del panel de recorte de Lightcraft (`ui-egui`, `panels/right/crop.rs`, `ASPECT_PRESETS`), en su orden; detrás,
/// las de CedarLabs (T049). Hay recortes guardados con ellas: un id no se cambia.
pub const PROPORCIONES: &[Proporcion] = &[
    pro("free", "Libre", ""),
    pro("original", "Original", ""),
    pro("1x1", "1 × 1", FOTO),
    pro("4x5", "4 × 5 / 8 × 10", FOTO),
    pro("8.5x11", "8,5 × 11", FOTO),
    pro("5x7", "5 × 7", FOTO),
    pro("2x3", "2 × 3 / 4 × 6", FOTO),
    pro("4x3", "4 × 3", FOTO),
    pro("16x9", "16 × 9", FOTO),
    pro("16x10", "16 × 10", FOTO),
    pro("13x18", "13 × 18", FOTO),
    pro("210x297", "A4", FOTO),
    // La del cine sonoro primitivo (Movietone, 1926) y la de *El faro* (2019).
    pro("1.19x1", "1,19 : 1 (El faro)", CINE),
    // 1,375 exacto: el motor guarda la proporción en centésimas, y «1.375x1» quedaría en 1,38.
    pro("11x8", "1,375 : 1 (Academia)", CINE),
    pro("1.66x1", "1,66 : 1", CINE),
    pro("1.85x1", "1,85 : 1", CINE),
    pro("2.39x1", "2,39 : 1", CINE),
    pro("65x24", "65 × 24 (XPan)", CINE),
];

/// El ancho y el alto del marco en el que vive el recorte: los del original, cambiados si la orientación gira la foto
/// un cuarto de vuelta (`crop_dims` de Lightcraft).
pub fn marco(ancho: u32, alto: u32, d: &DevelopSettings) -> (f64, f64) {
    let (w, h) = (ancho.max(1) as f64, alto.max(1) as f64);
    if d.orientation.swaps_axes() { (h, w) } else { (w, h) }
}

/// Aplica una orden de recorte al documento de una foto de `ancho` × `alto` (el original, sin orientar). Un error deja
/// el documento como estaba, como en Lightcraft.
///
/// Con secciones apagadas (T083), se recorta lo que se ve; mover algo de la geometría o de la óptica las enciende, y girar la foto
/// gira también la geometría apagada.
pub fn aplicar(doc: &Develop, ancho: u32, alto: u32, orden: &str, p: &Value) -> Result<Develop> {
    let suya = match orden {
        "develop.set" => p.get("control").and_then(Value::as_str).and_then(apagadas::seccion_de),
        "develop.merge" | "geometry.guides" => Some("geometria"),
        _ => None,
    };
    let doc = suya.map_or(Cow::Borrowed(doc), |s| doc.con_encendida(s));
    let mut out = doc.sobre_lo_visible(&[], |d| aplicar_a(d, ancho, alto, orden, p), |d| d)?;
    if matches!(orden, "photo.rotateLeft" | "photo.rotateRight") && out.sections_off.contains("geometria") {
        apagadas::geometria_de(&mut out, &aplicar_a(&doc.con_encendida("geometria"), ancho, alto, orden, p)?);
    }
    Ok(out)
}

fn aplicar_a(doc: &Develop, ancho: u32, alto: u32, orden: &str, p: &Value) -> Result<Develop> {
    let antes = &doc.develop;
    let mut d = antes.clone();
    let (w, h) = marco(ancho, alto, antes);
    match orden {
        "crop.set" => fijar(&mut d, w, h, p)?,
        "crop.drag" => arrastrar(&mut d, w, h, p)?,
        "crop.box" => caja(&mut d, w, h, p)?,
        "crop.straighten" => enderezar(&mut d, w, h, p)?,
        "crop.aspect" => proporcion(&mut d, w, h, p)?,
        "crop.rotateAspect" => {
            let r = d.crop.geometry.rect_px(w, h);
            // un recorte degenerado no tiene proporción que girar: se toma la de la imagen
            let a = Some(r.height() / r.width()).filter(|a| a.is_finite() && *a > 0.0);
            d.crop.aspect = d.crop.aspect.map(|(x, y)| (y, x));
            d.crop.geometry = crop_fit_angle(w, h, d.crop.geometry.angle, a);
        }
        "crop.reset" => d.crop = Default::default(),
        "develop.set" => {
            let id = p.get("control").and_then(Value::as_str).ok_or_else(|| mal(orden, "falta `control`"))?;
            let v = p.get("value").and_then(Value::as_f64).ok_or_else(|| mal(orden, "falta `value`"))?;
            if !POR_EL_RECORTE.iter().any(|s| id.starts_with(s)) {
                return Err(mal(orden, format!("«{id}» no deforma la foto: va por el inspector")));
            }
            // el rango y el control, los de `Develop::set` (fuera de rango es un error, no se recorta)
            let mut con = Develop { develop: d, ..doc.clone() };
            con.set(id, v)?;
            d = con.develop;
        }
        "develop.merge" => {
            let c = p
                .pointer("/settings/geometry/constrain_crop")
                .and_then(Value::as_bool)
                .filter(|_| p.get("settings").and_then(Value::as_object).is_some_and(|s| s.len() == 1))
                .filter(|_| p.pointer("/settings/geometry").and_then(Value::as_object).is_some_and(|g| g.len() == 1))
                .ok_or_else(|| {
                    mal(
                        orden,
                        "sólo se fija «Restringir al recorte»: {\"settings\": {\"geometry\": {\"constrain_crop\": b}}}",
                    )
                })?;
            d.geometry.constrain_crop = c;
        }
        "geometry.guides" => crate::lineas::fijar(&mut d, p),
        // girar y voltear no pasan por `set_develop` en Lightcraft (van en un lote de `develop_op`): no reencajan
        "photo.rotateLeft" | "photo.rotateRight" => {
            girar(&mut d, antes, ancho, alto, orden == "photo.rotateRight");
            return Ok(Develop { develop: reparaciones(ancho, alto, antes, d), ..doc.clone() });
        }
        "photo.flipHorizontal" | "photo.flipVertical" => {
            if orden == "photo.flipHorizontal" {
                d.crop.flip_h = !d.crop.flip_h;
            } else {
                d.crop.flip_v = !d.crop.flip_v;
            }
            return Ok(Develop { develop: reparaciones(ancho, alto, antes, d), ..doc.clone() });
        }
        _ => return Err(mal(orden, "orden de recorte desconocida")),
    }
    Ok(Develop { develop: guardar(ancho, alto, antes, d), ..doc.clone() })
}

/// Lo que Lightcraft hace con cada edición de la foto antes de guardarla (`set_develop`): reencajar el recorte
/// restringido ([`encajar_restringido`]) y llevar las reparaciones a la foto ([`reparaciones`]).
pub fn guardar(ancho: u32, alto: u32, antes: &DevelopSettings, d: DevelopSettings) -> DevelopSettings {
    let d = encajar_restringido(ancho, alto, antes, d);
    reparaciones(ancho, alto, antes, d)
}

/// El marco sin recortar en el que viven las máscaras de una foto (`mask_frame` de Lightcraft), sin objetivo.
fn marco_de_mascaras(ancho: u32, alto: u32, d: &DevelopSettings) -> lightcraft_pipeline::geometry::Frame {
    lightcraft_pipeline::geometry::Frame::with_lens(
        ancho.max(1) as usize,
        alto.max(1) as usize,
        &d.effective(),
        false,
        None,
    )
}

/// `develop_op` de Lightcraft: las máscaras antiguas (en el marco corregido) pasan a la foto, desde el marco en que se
/// dibujaron (las que la edición conserva, con los ajustes de antes; las nuevas, con los suyos), y las que se conservan
/// giran con un cambio de orientación, como los puntos de clonar y los ojos rojos.
pub fn reparaciones(ancho: u32, alto: u32, antes: &DevelopSettings, mut d: DevelopSettings) -> DevelopSettings {
    use lightcraft_pipeline::mask_space;
    let giro = cambio_de_orientacion(antes.orientation, d.orientation);
    if d.masks.iter().any(|m| !m.on_photo) || giro.is_some() {
        let (de_antes, nuevo) = (marco_de_mascaras(ancho, alto, antes), marco_de_mascaras(ancho, alto, &d));
        for m in &mut d.masks {
            let conservada = antes.masks.contains(m);
            mask_space::attach(m, if conservada { &de_antes } else { &nuevo });
            if let (true, Some(t)) = (conservada, giro) {
                mask_space::turn(m, t);
            }
        }
    }
    if let Some(t) = giro {
        let punto_conservado = |s: &lightcraft_develop::Spot| antes.spots.contains(s);
        let ojo_conservado = |e: &lightcraft_develop::RedEye| antes.red_eye.contains(e);
        if d.spots.iter().any(punto_conservado) || d.red_eye.iter().any(ojo_conservado) {
            let (viejo, nuevo) = (marco_de_mascaras(ancho, alto, antes), marco_de_mascaras(ancho, alto, &d));
            for s in d.spots.iter_mut().filter(|s| punto_conservado(s)) {
                mask_space::turn_spot(s, t, &viejo, &nuevo);
            }
            for e in d.red_eye.iter_mut().filter(|e| ojo_conservado(e)) {
                mask_space::turn_red_eye(e, t, &viejo, &nuevo);
            }
        }
    }
    d
}

/// El giro o volteo que lleva la orientación `de` a `a` (`orientation_change` de Lightcraft); `None` si son la misma.
fn cambio_de_orientacion(de: Orientation, a: Orientation) -> Option<Orientation> {
    if de == a {
        return None;
    }
    let inv = de.inverse();
    let sondas = [(0.2, 0.3), (0.7, 0.1), (0.4, 0.9)];
    let cerca = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).abs() < 1e-9 && (p.1 - q.1).abs() < 1e-9;
    (0..8u8).map(|k| Orientation::from_parts(k >= 4, k % 4)).find(|t| {
        sondas.iter().all(|&(x, y)| {
            let (rx, ry) = inv.map(x, y, 1.0, 1.0);
            let (tx, ty) = de.map(rx, ry, 1.0, 1.0);
            cerca(t.map(tx, ty, 1.0, 1.0), a.map(rx, ry, 1.0, 1.0))
        })
    })
}

/// Con «Restringir al recorte» (`geometry.constrain_crop`), lo que cambia la deformación (geometría, óptica,
/// orientación) sin tocar el recorte lo vuelve a encajar dentro de la foto deformada: lo que hace `set_develop` de
/// Lightcraft en cada edición (`fit_constrained_crop`). Un escaneo no trae objetivo, así que va sin él.
pub fn encajar_restringido(ancho: u32, alto: u32, antes: &DevelopSettings, mut d: DevelopSettings) -> DevelopSettings {
    if !d.geometry.constrain_crop {
        return d;
    }
    let encendido = !antes.geometry.constrain_crop;
    let deformacion = antes.geometry != d.geometry
        || antes.optics != d.optics
        || antes.orientation != d.orientation
        || ["geometry", "optics"].iter().any(|s| antes.section_enabled(s) != d.section_enabled(s));
    let recorte_editado = antes.crop.geometry != d.crop.geometry;
    if !(encendido || (deformacion && !recorte_editado)) {
        return d;
    }
    let frame =
        lightcraft_pipeline::geometry::Frame::with_lens(ancho.max(1) as usize, alto.max(1) as usize, &d, true, None);
    d.crop.geometry.rect = frame.crop.rect;
    d
}

fn mal(orden: &str, msg: impl std::fmt::Display) -> Error {
    Error::InvalidEdit(format!("{orden}: {msg}"))
}

fn numeros(v: Option<&Value>) -> Option<Vec<f64>> {
    v?.as_array()?.iter().map(Value::as_f64).collect()
}

/// El lado más corto que puede dibujar la herramienta (por debajo, una exportación sale de 1 × 1).
fn lado_minimo(w: f64, h: f64) -> f64 {
    MIN_CROP_FRACTION * w.min(h) * (1.0 - 1e-9)
}

fn punto(orden: &str, p: &Value, k: &str) -> Result<Point> {
    match numeros(p.get(k)).as_deref() {
        Some([x, y]) if x.is_finite() && y.is_finite() => Ok(Point::new(*x, *y)),
        _ => Err(mal(orden, format!("«{k}» pide [x, y]"))),
    }
}

fn fijar(d: &mut DevelopSettings, w: f64, h: f64, p: &Value) -> Result<()> {
    const O: &str = "crop.set";
    let min = lado_minimo(w, h);
    let pequeno = |r: Rect| {
        (r.width() * w < min || r.height() * h < min).then(|| {
            mal(O, format!("el recorte es menor que el mínimo ({} % del lado corto)", MIN_CROP_FRACTION * 100.0))
        })
    };
    let explicito = p.get("rect").and_then(Value::as_array);
    if let Some(a) = explicito {
        let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
        if v.len() != 4 {
            return Err(mal(O, "«rect» pide 4 números"));
        }
        let r = Rect::new(v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3]));
        if let Some(e) = pequeno(r) {
            return Err(e);
        }
        d.crop.geometry.rect = r;
    }
    let angulo = p.get("angle").and_then(Value::as_f64).map(|a| a.clamp(-45.0, 45.0));
    d.crop.geometry = match (p.get("rect"), angulo) {
        // un ángulo solo gira el recorte como enderezar (Lightcraft #742)
        (None, Some(a)) => d.crop.geometry.with_angle(a, w, h),
        (_, a) => CropGeometry { angle: a.unwrap_or(d.crop.geometry.angle), ..d.crop.geometry }.constrained(w, h),
    };
    // un rectángulo mucho mayor que la foto se encoge para caber, y puede quedar en una tira
    if explicito.is_some()
        && let Some(e) = pequeno(d.crop.geometry.rect)
    {
        return Err(e);
    }
    Ok(())
}

fn arrastrar(d: &mut DevelopSettings, w: f64, h: f64, p: &Value) -> Result<()> {
    const O: &str = "crop.drag";
    let asa = match p.get("handle") {
        Some(Value::String(n)) => CropHandle::from_name(n),
        Some(v) => v.as_u64().and_then(|i| u8::try_from(i).ok()).and_then(CropHandle::from_index),
        None => None,
    }
    .ok_or_else(|| mal(O, "asa desconocida"))?;
    let (desde, hasta) = (punto(O, p, "from")?, punto(O, p, "to")?);
    let dado = match (p.get("start"), numeros(p.get("start")).as_deref()) {
        (None | Some(Value::Null), _) => None,
        (_, Some(&[x0, y0, x1, y1])) if [x0, y0, x1, y1].iter().all(|v| v.is_finite()) => {
            Some(Rect::new(x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)))
        }
        _ => return Err(mal(O, "«start» pide 4 números")),
    };
    let mantener = p.get("keepRatio").and_then(Value::as_bool).unwrap_or(false);
    let inicio = CropGeometry { rect: dado.unwrap_or(d.crop.geometry.rect), angle: d.crop.geometry.angle };
    // Un recorte con la proporción bloqueada conserva la forma que tiene: el bloqueo guarda ancho:alto y su orientación
    // se reinterpreta en cada imagen, así que manda el marco. `keepRatio` (mayúsculas pulsadas) lo pide para un gesto.
    let razon = (d.crop.aspect.is_some() || mantener)
        .then(|| inicio.rect_px(w, h).aspect())
        .filter(|a| a.is_finite() && *a > 0.0);
    d.crop.geometry = drag_crop(inicio, asa, desde, hasta, w, h, razon);
    Ok(())
}

fn caja(d: &mut DevelopSettings, w: f64, h: f64, p: &Value) -> Result<()> {
    const O: &str = "crop.box";
    let (desde, hasta) = (punto(O, p, "from")?, punto(O, p, "to")?);
    let mantener = p.get("keepRatio").and_then(Value::as_bool).unwrap_or(false);
    let razon = (d.crop.aspect.is_some() || mantener)
        .then(|| d.crop.geometry.rect_px(w, h).aspect())
        .filter(|a| a.is_finite() && *a > 0.0);
    d.crop.geometry = crop_box(desde, hasta, d.crop.geometry.angle, w, h, razon)
        .ok_or_else(|| mal(O, "no cabe una caja del tamaño mínimo en «from»; el recorte no cambia"))?;
    Ok(())
}

/// `{rect: [x0, y0, x1, y1], angle}` (el `opt_crop` de Lightcraft): el recorte con el que empezó un gesto.
fn recorte_de(p: &Value, k: &str) -> std::result::Result<Option<CropGeometry>, String> {
    let Some(o) = p.get(k).filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let mal = || format!("«{k}» pide {{rect: [x0, y0, x1, y1], angle: grados}}");
    let angle = o.get("angle").and_then(Value::as_f64).filter(|a| a.is_finite()).ok_or_else(mal)?;
    let Some(v) = o.get("rect").filter(|v| !v.is_null()) else {
        return Err(mal());
    };
    let a = v.as_array().filter(|a| a.len() == 4).ok_or_else(mal)?;
    let n: Vec<f64> = a.iter().filter_map(Value::as_f64).filter(|n| n.is_finite()).collect();
    let [x0, y0, x1, y1] = n[..] else { return Err(mal()) };
    if !(x1 > x0 && y1 > y0) {
        return Err(mal());
    }
    Ok(Some(CropGeometry { rect: Rect::new(x0, y0, x1, y1), angle }))
}

fn enderezar(d: &mut DevelopSettings, w: f64, h: f64, p: &Value) -> Result<()> {
    const O: &str = "crop.straighten";
    let angulo =
        p.get("angle").and_then(Value::as_f64).ok_or_else(|| mal(O, "falta el número «angle»"))?.clamp(-45.0, 45.0);
    // `from` es el recorte con el que empezó el gesto: un giro arrastrando vuelve aquí en cada movimiento, y encoger el
    // del paso anterior pierde el dibujado (Lightcraft #1794)
    let desde = recorte_de(p, "from").map_err(|e| mal(O, e))?;
    let min = lado_minimo(w, h);
    let sobre_minimo = |g: CropGeometry| g.rect.width() * w >= min && g.rect.height() * h >= min;
    // uno por debajo del mínimo (lo puede traer un documento importado) no es un recorte al que volver
    let desde = desde.filter(|c| sobre_minimo(*c));
    let encajado = match desde {
        Some(c) => d.crop.geometry.with_angle_from(c.rect, c.angle, angulo, w, h),
        None => d.crop.geometry.with_angle(angulo, w, h),
    };
    if sobre_minimo(desde.unwrap_or(d.crop.geometry)) && !sobre_minimo(encajado) {
        return Err(mal(
            O,
            format!(
                "el recorte no puede girar a {angulo}° sin salirse de la foto o quedar por debajo del mínimo ({} % del \
                 lado corto)",
                MIN_CROP_FRACTION * 100.0
            ),
        ));
    }
    d.crop.geometry = encajado;
    Ok(())
}

/// Ancho × alto en centésimas, como lo guarda Lightcraft; entre 1:20 y 20:1.
fn proporcion_valida(x: f64, y: f64) -> Result<(u32, u32)> {
    const O: &str = "crop.aspect";
    let razon = x / y;
    if !(x.is_finite()
        && y.is_finite()
        && x > 0.0
        && y > 0.0
        && razon.is_finite()
        && (1.0 / MAX_RATIO..=MAX_RATIO).contains(&razon))
    {
        return Err(mal(O, "la proporción pide dos números positivos, entre 1:20 y 20:1"));
    }
    let a = |v: f64| (v * 100.0).round();
    let (a, b) = (a(x), a(y));
    if a < 1.0 || b < 1.0 || a > f64::from(u32::MAX) || b > f64::from(u32::MAX) {
        return Err(mal(O, "números de la proporción fuera de rango"));
    }
    Ok((a as u32, b as u32))
}

fn proporcion(d: &mut DevelopSettings, w: f64, h: f64, p: &Value) -> Result<()> {
    const O: &str = "crop.aspect";
    // Como está el recorte (`LikeCrop`): una proporción con nombre queda apaisada en un recorte apaisado y vertical en uno
    // vertical; uno cuadrado sigue a la imagen. Tal cual (`AsGiven`): un [w, h] más alto que ancho es vertical.
    let como_recorte = match p.get("orientation") {
        Some(Value::String(o)) if o == "crop" => true,
        Some(Value::String(o)) if o == "given" => false,
        Some(_) => return Err(mal(O, "«orientation» es \"crop\" o \"given\"")),
        None => !matches!(p.get("aspect"), Some(Value::Array(_))),
    };
    let bloqueado = d.crop.aspect.is_some();
    let fijar_actual = match p.get("aspect").and_then(Value::as_str) {
        Some("current") => true,
        Some("toggle") => !bloqueado,
        _ => false,
    };
    if fijar_actual {
        // bloquear la forma que tiene el rectángulo, sin reencajarlo
        let r = d.crop.geometry.rect_px(w, h);
        d.crop.aspect =
            Some(((r.width() * 100.0).round().max(1.0) as u32, (r.height() * 100.0).round().max(1.0) as u32));
        return Ok(());
    }
    let pedida = match p.get("aspect") {
        Some(Value::String(a)) if a == "toggle" || a == "free" => None,
        Some(Value::String(a)) if a == "original" => Some(((w * 100.0) as u32, (h * 100.0) as u32)),
        Some(Value::String(a)) => {
            let (x, y) = a.split_once('x').ok_or_else(|| mal(O, "se escribe AxB"))?;
            let (x, y): (f64, f64) = (
                x.parse().map_err(|_| mal(O, "número no válido"))?,
                y.parse().map_err(|_| mal(O, "número no válido"))?,
            );
            Some(proporcion_valida(x, y)?)
        }
        Some(v @ Value::Array(_)) => match numeros(Some(v)).as_deref() {
            Some(&[x, y]) => Some(proporcion_valida(x, y)?),
            _ => return Err(mal(O, "[w, h] pide dos números")),
        },
        _ => return Err(mal(O, "falta «aspect»")),
    };
    let Some((aw, ah)) = pedida else {
        d.crop.aspect = None;
        return Ok(());
    };
    let r = d.crop.geometry.rect_px(w, h);
    let apaisado =
        if (r.width() - r.height()).abs() > 1e-6 * r.width().max(r.height()) { r.width() > r.height() } else { w >= h };
    let (aw, ah) = if como_recorte && (aw >= ah) != apaisado { (ah, aw) } else { (aw, ah) };
    d.crop.aspect = Some((aw, ah));
    d.crop.geometry = crop_fit_angle(w, h, d.crop.geometry.angle, Some(aw as f64 / ah as f64));
    Ok(())
}

/// Un cuarto de vuelta: la orientación, el recorte (que vive en el marco orientado) y las máscaras giran con la foto, y
/// la proporción bloqueada se da la vuelta (`rotate` de Lightcraft). El volteo va después de la orientación: con uno solo, para que
/// lo que se ve gire a la derecha, la orientación tiene que girar a la izquierda. Lightcraft no lo mira, y gira al revés (T074).
fn girar(d: &mut DevelopSettings, antes: &DevelopSettings, ancho: u32, alto: u32, derecha: bool) {
    let horario = derecha != (d.crop.flip_h != d.crop.flip_v);
    d.orientation = d.orientation.rotated(horario);
    let vuelta = Orientation::Normal.rotated(horario);
    d.crop.geometry.rect = vuelta.map_norm_rect(d.crop.geometry.rect);
    // las máscaras, primero sobre la foto (las de antes de `on_photo`), después giradas con ella
    if !d.masks.iter().all(|m| m.on_photo) {
        let frame = marco_de_mascaras(ancho, alto, antes);
        for m in &mut d.masks {
            lightcraft_pipeline::mask_space::attach(m, &frame);
        }
    }
    for m in &mut d.masks {
        lightcraft_pipeline::mask_space::turn(m, vuelta);
    }
    d.crop.aspect = d.crop.aspect.map(|(w, h)| (h, w));
    crate::geometria::girar(&mut d.geometry, horario);
    // Las guías de la perspectiva van con lo que marcan; en Lightcraft se quedan donde estaban (T034, G4).
    for (a, b) in &mut d.geometry.guides {
        for p in [a, b] {
            let (x, y) = vuelta.map(p.x, p.y, 1.0, 1.0);
            *p = lightcraft_geom::Point::new(x, y);
        }
    }
}

// ------------------------------------------------------------------ la vista de la herramienta (I13.5, G3)

/// El marco de la foto entera, sin recortar ni enderezar, como lo enseña la herramienta de recorte de Lightcraft en su
/// estilo por defecto («photoshop»): orientada y volteada (`Frame` con `apply_crop` apagado).
fn marco_sin_recorte(ancho: u32, alto: u32, d: &DevelopSettings) -> Frame {
    Frame::new(ancho.max(1) as usize, alto.max(1) as usize, d, false)
}

/// Las cuatro esquinas del recorte sobre la foto entera sin recortar (la que revela `Session::render_sin_recorte`), en
/// coordenadas de la vista (0–1 desde arriba a la izquierda), en el orden de las asas de Lightcraft: arriba a la izquierda,
/// arriba a la derecha, abajo a la derecha y abajo a la izquierda del recorte. Con un ángulo, un cuadrilátero girado
/// (`frame_crop_quad` de Lightcraft, `ui-egui/src/panels/detail/crop.rs`).
pub fn cuadro(ancho: u32, alto: u32, d: &DevelopSettings) -> [[f64; 2]; 4] {
    let f = marco_sin_recorte(ancho, alto, d);
    let a_vista = f.out_to_norm(1, 1).inverse().unwrap_or(Affine::IDENTITY);
    Frame { crop: d.crop.geometry, ..f }.crop_quad_norm().map(|q| {
        let v = a_vista.apply(q);
        [v.x, v.y]
    })
}

/// Un punto de la vista sin recortar (0–1 desde arriba a la izquierda) en las coordenadas del recorte, las de
/// `crop.drag` y `crop.box`: el marco enderezado con el ángulo `angulo` (el del recorte al empezar el gesto). Es
/// `to_straight(map.norm(q), angle, frame)` de Lightcraft (`ui-egui/src/panels/detail/crop.rs`).
pub fn al_recorte(ancho: u32, alto: u32, d: &DevelopSettings, x: f64, y: f64, angulo: f64) -> [f64; 2] {
    let f = marco_sin_recorte(ancho, alto, d);
    let n = f.out_to_norm(1, 1).apply(Point::new(x, y));
    let (w, h) = (f.ow, f.oh);
    let r = Affine::rotate_about(angulo.to_radians(), Point::new(w / 2.0, h / 2.0)).apply(Point::new(n.x * w, n.y * h));
    [r.x / w, r.y / h]
}

/// El tamaño de la foto entera sin recortar (orientada), en píxeles: el de la vista de la herramienta.
pub fn tamano_sin_recorte(ancho: u32, alto: u32, d: &DevelopSettings) -> (f64, f64) {
    let f = marco_sin_recorte(ancho, alto, d);
    (f.ow, f.oh)
}

/// El tamaño del revelado recortado y orientado, en píxeles (`native_output_size` de Lightcraft): el de la vista con la
/// herramienta cerrada.
pub fn tamano_recortado(ancho: u32, alto: u32, d: &DevelopSettings) -> (f64, f64) {
    lightcraft_pipeline::native_output_size(ancho.max(1) as usize, alto.max(1) as usize, d)
}

/// El «antes» de una comparación con el encuadre del revelado actual (I13.5, G3, DT047): el recorte (con su proporción y sus
/// volteos), la orientación y la geometría de `de` sobre `base`, para que las dos mitades enseñen lo mismo de la foto.
pub fn con_geometria_de(base: &Develop, de: &Develop) -> Develop {
    let de = de.visible();
    let mut d = base.con_encendida("geometria").into_owned();
    d.develop.crop = de.develop.crop;
    d.develop.orientation = de.develop.orientation;
    d.develop.geometry = de.develop.geometry.clone();
    d
}
