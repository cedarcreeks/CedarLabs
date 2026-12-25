//! Nombres, subcarpetas y destino de la exportación (I13.4, X8, DT042).
//!
//! Portado de Lightcraft en el commit 8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023 (MIT/Apache-2.0): el nombre de cada fichero
//! (`crates/engine/src/export/params.rs`: `ExportOptions::file_name_for`), la subcarpeta (`subfolder_for`,
//! `expand_subfolder_for`, `push_level`, `subfolder_parts`) y su limpieza (`place.rs`: `clean_subfolder`), sobre su crate de
//! plantillas, `craft-naming`, que es una dependencia y no una copia. Las fichas se llenan con lo que CedarLabs sabe de cada
//! foto ([`Facts`]); las de carrete son fichas extra de su `expand_tokens_with`. Las diferencias con Lightcraft, aprobadas
//! antes de comparar, están en DT042; las juzga la tabla del oráculo (`engine/fixtures/oraculo_plantillas.json`).

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use cedar_engine::codec::ExportFormat;
use craft_naming::{MAX_EXPANDED_BYTES, NameInput, expand_tokens_with, replace_reserved};
use serde::{Deserialize, Serialize};

/// Adónde va el lote (su `DestinationMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DestinationMode {
    /// La carpeta del lote.
    #[default]
    SpecificFolder,
    /// La carpeta de cada original («junto al original»).
    SameAsOriginal,
}

impl DestinationMode {
    /// `specificFolder` o `sameAsOriginal`, en cualquier caja y con espacios alrededor (su `parse`).
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "specificfolder" => Some(Self::SpecificFolder),
            "sameasoriginal" => Some(Self::SameAsOriginal),
            _ => None,
        }
    }
}

/// Cómo se llaman los ficheros de un lote y adónde van: las cuatro claves de Lightcraft (`naming`, `startNumber`,
/// `destinationMode`, `subfolder`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Naming {
    /// La plantilla del nombre; en blanco, `{name}`.
    pub naming: String,
    /// El primer `{seq}` (0 cuenta como 1, como en Lightcraft).
    pub start_number: u32,
    pub destination_mode: DestinationMode,
    /// La plantilla de la subcarpeta, tal como se escribió si lleva fichas; si no, ya limpia ([`clean_subfolder`]).
    pub subfolder: String,
}

impl Default for Naming {
    fn default() -> Self {
        Naming {
            naming: "{name}".into(),
            start_number: 1,
            destination_mode: DestinationMode::SpecificFolder,
            subfolder: String::new(),
        }
    }
}

/// Lo que CedarLabs sabe de una foto para llenar las fichas (DT042): del original, su nombre y su carpeta; de sus metadatos
/// (como los lee la importación de Lightcraft), la fecha, la cámara, el objetivo, la sensibilidad, el título y el autor; y
/// de la biblioteca, el carrete, el fotograma y la emulsión. Un texto vacío (o `None`) es «esta foto no lo tiene».
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// El nombre del original con su extensión.
    pub file_name: String,
    /// El nombre de la carpeta del original (`{folder}`).
    pub folder: String,
    /// La fecha en ISO 8601 y hora local (`{date}`).
    pub date: String,
    pub camera: String,
    pub lens: String,
    pub iso: Option<u32>,
    pub title: String,
    pub creator: String,
    /// `{carrete}`: el nombre del carrete.
    pub roll: String,
    /// `{fotograma}`: el número del fotograma en su carrete.
    pub frame: Option<i64>,
    /// `{emulsion}`: la emulsión del carrete.
    pub emulsion: String,
}

impl Facts {
    /// El nombre y la carpeta del original en `path`; lo demás, vacío.
    pub fn of_path(path: &Path) -> Facts {
        Facts {
            file_name: path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
            folder: path
                .parent()
                .and_then(Path::file_name)
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default(),
            ..Facts::default()
        }
    }

    /// La entrada de `craft-naming`; `creator`, el autor de la receta, sustituye al de la foto (su `with_creator_override`).
    fn input(&self, creator: Option<&str>) -> NameInput {
        let mut i = NameInput::new(self.file_name.clone());
        i.folder = self.folder.clone();
        i.date = self.date.clone();
        i.camera = self.camera.clone();
        i.lens = self.lens.clone();
        i.iso = self.iso;
        i.title = self.title.clone();
        i.creator = match creator {
            Some(c) => replace_reserved(c.trim()).trim().to_string(),
            None => self.creator.clone(),
        };
        i
    }

    /// Las fichas de carrete (DT042, 3): `{carrete}`, `{fotograma}` o `{fotograma:N}` (con N cifras, de 1 a 9) y
    /// `{emulsion}`. `None` para las demás.
    fn film(&self, name: &str, arg: Option<&str>) -> Option<String> {
        match name {
            "carrete" => Some(self.roll.clone()),
            "fotograma" => Some(self.frame.map_or(String::new(), |n| {
                let w = arg.and_then(|a| a.parse::<usize>().ok()).unwrap_or(1).min(9);
                format!("{n:0w$}")
            })),
            "emulsion" => Some(self.emulsion.clone()),
            _ => None,
        }
    }
}

/// La extensión del fichero exportado.
pub fn extension(format: ExportFormat) -> &'static str {
    match format {
        ExportFormat::Jpeg { .. } => "jpg",
        ExportFormat::Tiff8 | ExportFormat::Tiff16 => "tif",
    }
}

/// El número de `{seq}` de la foto `seq` del lote (desde 1).
fn sequence_number(start: u32, seq: usize) -> usize {
    seq + start.max(1) as usize - 1
}

/// Lo que un nombre de fichero no puede llevar, cambiado por `_`.
fn clean_name(s: &str) -> String {
    s.chars()
        .map(
            |c| {
                if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                    '_'
                } else {
                    c
                }
            },
        )
        .collect()
}

/// El nombre del fichero exportado de la foto `seq` (desde 1) del lote (su `file_name_for`): la plantilla con sus fichas
/// llenas (`{seq}` a secas, con 3 cifras), sin lo que un nombre no puede llevar ni puntos delante, y la extensión del
/// formato; si no queda nada, el nombre del original. Sin la regla de los nombres de dispositivo de Windows (DT039, 6).
pub fn file_name_for(n: &Naming, creator: Option<&str>, f: &Facts, seq: usize, format: ExportFormat) -> String {
    let base = if n.naming.trim().is_empty() { "{name}" } else { n.naming.as_str() };
    let s = sequence_number(n.start_number, seq);
    let name = expand_tokens_with(base, &f.input(creator), s, 3, &|name, arg, _| f.film(name, arg));
    let mut name = clean_name(&name).trim_start_matches('.').to_string();
    if name.trim().trim_matches('.').is_empty() {
        let (stem, _) = f.file_name.rsplit_once('.').unwrap_or((&f.file_name, ""));
        name = clean_name(stem);
    }
    let ext = extension(format);
    // Con sitio para el número que le pone el lote si ya está cogido (`-999999`).
    format!("{}.{ext}", hasta(&name, NOMBRE_MAX - ext.len() - 1 - 7))
}

/// Lo que mide como mucho un nombre en el disco, en bytes.
const NOMBRE_MAX: usize = 255;
/// Lo que mide como mucho la subcarpeta entera: la ruta completa no puede pasar de 1.024 (T090).
const SUBCARPETA_MAX: usize = 512;

/// `s`, recortado si pasa de `n` bytes, sin partir una letra ni acabar en espacio.
fn hasta(s: &str, n: usize) -> &str {
    if s.len() <= n { s } else { s[..s.floor_char_boundary(n)].trim_end() }
}

/// La subcarpeta, con cada nivel de un largo que el disco admita, y los que quepan. Lightcraft sólo recorta los que llevan
/// fichas.
fn que_quepa(ruta: &str) -> String {
    let mut sale = String::new();
    for nivel in ruta.split('/').map(|n| hasta(n, NOMBRE_MAX)).filter(|n| !matches!(*n, "" | "." | "..")) {
        if sale.len() + 1 + nivel.len() > SUBCARPETA_MAX {
            break;
        }
        if !sale.is_empty() {
            sale.push('/');
        }
        sale.push_str(nivel);
    }
    sale
}

/// Una subcarpeta que se queda dentro de la carpeta de destino (su `clean_subfolder`): `\`, `:` y NUL pasan a `_`, y los
/// niveles vacíos, `.` y `..` desaparecen.
pub fn clean_subfolder(s: &str) -> String {
    let s = s.trim().replace(['\\', ':', '\0'], "_");
    s.split('/').map(str::trim).filter(|p| !p.is_empty() && *p != "." && *p != "..").collect::<Vec<_>>().join("/")
}

/// La subcarpeta de la foto `seq` (desde 1) del lote (su `subfolder_for`), relativa al destino. `now` es la hora local del
/// lote en ISO 8601 (`2026-12-18T14:10`), para `{date}` y `{hour}` a secas.
pub fn subfolder_for(n: &Naming, creator: Option<&str>, f: &Facts, seq: usize, now: &str) -> String {
    if !n.subfolder.contains('{') {
        return que_quepa(&clean_subfolder(&n.subfolder));
    }
    let input = f.input(creator);
    let seq = sequence_number(n.start_number, seq);
    let extra = |name: &str, arg: Option<&str>, _: &str| match (name, arg) {
        ("date", None) => Some(craft_naming::format_date(now, "%Y%m%d")),
        ("hour", None) => Some(craft_naming::format_date(now, "%H%M")),
        _ => f.film(name, arg),
    };
    // El presupuesto de la expansión cuenta lo expandido aunque un nivel se recorte después.
    let mut room = MAX_EXPANDED_BYTES;
    let mut path = String::new();
    let mut level = String::new();
    let mut first_token = None;
    for part in subfolder_parts(&n.subfolder) {
        let value;
        let text = match part {
            FolderPart::Text(s) => s,
            FolderPart::Token(tag) => {
                let expanded = expand_tokens_with(tag, &input, seq, 1, &extra);
                if expanded == tag {
                    tag
                } else {
                    first_token.get_or_insert(level.len());
                    value = replace_reserved(&expanded);
                    &value
                }
            }
        };
        let k = text.floor_char_boundary(room);
        for (i, chunk) in text[..k].split('/').enumerate() {
            if i != 0 {
                push_level(&mut path, &level, first_token);
                level.clear();
                first_token = None;
            }
            level.push_str(chunk);
        }
        room -= k;
        if k < text.len() || room == 0 {
            break;
        }
    }
    push_level(&mut path, &level, first_token);
    que_quepa(&path)
}

/// Añade un nivel a la subcarpeta (su `push_level`): limpio, sin los puntos que ponga una ficha al principio (un punto
/// escrito delante de la ficha sí cuenta), y con una ficha, cortado a 255 bytes y sin puntos ni espacios al final. Sin la
/// regla de los nombres de dispositivo de Windows (DT042, 4).
fn push_level(path: &mut String, level: &str, first_token: Option<usize>) {
    let metadata_prefix = first_token.is_some_and(|i| level[..i].trim().is_empty());
    let clean = clean_subfolder(level);
    let mut level = clean.as_str();
    let room = MAX_EXPANDED_BYTES.saturating_sub(path.len() + usize::from(!path.is_empty()));
    let limit = if first_token.is_some() { room.min(255) } else { room };
    let trim = |c: char| c.is_whitespace() || c == '.';
    if metadata_prefix {
        level = level.trim_start_matches(trim);
    }
    level = level[..level.floor_char_boundary(limit)].trim_end();
    if first_token.is_some() {
        level = level.trim_end_matches(trim);
    }
    if !matches!(level, "" | "." | "..") {
        if !path.is_empty() {
            path.push('/');
        }
        path.push_str(level);
    }
}

enum FolderPart<'a> {
    Text(&'a str),
    Token(&'a str),
}

/// La plantilla de subcarpeta en texto y fichas (su `subfolder_parts`): distingue la `/` de un formato de fecha de la que
/// separa dos carpetas.
fn subfolder_parts(mut rest: &str) -> impl Iterator<Item = FolderPart<'_>> {
    let mut closing = None;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let mut end = rest.find('{').unwrap_or(rest.len());
        let mut token = false;
        if end == 0 {
            end = rest[1..].find(['{', '}']).map_or(rest.len(), |i| i + 1);
            if rest[end..].starts_with('}') {
                end += 1;
                token = true;
            } else if let Some((key, format)) = rest[1..end].split_once(':')
                && key.trim().eq_ignore_ascii_case("date")
                && end < rest.len()
            {
                let close = *closing.get_or_insert_with(|| rest.find('}').unwrap_or(rest.len()));
                if close == rest.len() {
                    end = rest.len();
                } else if !format.ends_with('/') || rest[close + 1..].starts_with('}') {
                    end = close + 1;
                    token = true;
                }
            }
        }
        closing = closing.and_then(|i: usize| i.checked_sub(end));
        let (part, tail) = rest.split_at(end);
        rest = tail;
        Some(if token { FolderPart::Token(part) } else { FolderPart::Text(part) })
    })
}

/// Las fichas de CedarLabs, para los mensajes.
pub const TOKENS: &str = "{name}, {num}, {seq} o {seq:N}, {date} o {date:formato}, {folder}, {camera}, {lens}, {iso}, \
                          {title}, {creator}, {ext}, {carrete}, {fotograma} o {fotograma:N} y {emulsion}";

/// Por qué CedarLabs no puede llenar una plantilla, si no puede (DT042, 1): una ficha que no conoce (que Lightcraft dejaría
/// escrita tal cual), `{rating}` (CedarLabs no guarda valoraciones) o `{album}` (no tiene álbumes); y en un nombre,
/// `{hour}`, que sólo es de la subcarpeta. Las fichas son las que ve la expansión de Lightcraft: en un nombre, de cada `{`
/// a la `}` siguiente; en una subcarpeta, las de su `subfolder_parts`. Una llave sin cerrar es texto, como allí.
pub fn template_error(template: &str, subfolder: bool) -> Option<String> {
    let tags: Vec<&str> = if subfolder {
        subfolder_parts(template)
            .filter_map(|p| match p {
                FolderPart::Token(t) => Some(t),
                FolderPart::Text(_) => None,
            })
            .collect()
    } else {
        let mut v = Vec::new();
        let mut rest = template;
        while let Some(i) = rest.find('{') {
            let Some(j) = rest[i..].find('}') else { break };
            v.push(&rest[i..i + j + 1]);
            rest = &rest[i + j + 1..];
        }
        v
    };
    let muestra = Facts {
        file_name: "IMG_0042.CR3".into(),
        folder: "DCIM".into(),
        date: "2026-01-14T05:58:48".into(),
        roll: "Carrete 1".into(),
        frame: Some(7),
        emulsion: "HP5 Plus".into(),
        ..Facts::default()
    };
    let input = NameInput::sample();
    for tag in tags {
        let inner = &tag[1..tag.len() - 1];
        let name = inner.split_once(':').map_or(inner, |(a, _)| a);
        match name.trim().to_ascii_lowercase().as_str() {
            "rating" => return Some(format!("«{tag}»: CedarLabs no guarda valoraciones, así que no puede llenarla")),
            "album" => return Some(format!("«{tag}»: CedarLabs no tiene álbumes, así que no puede llenarla")),
            _ => {}
        }
        let extra = |n: &str, a: Option<&str>, _: &str| match (n, a) {
            ("date" | "hour", None) if subfolder => Some("x".into()),
            _ => muestra.film(n, a),
        };
        if expand_tokens_with(tag, &input, 1, 1, &extra) == tag {
            let donde = if subfolder { "una subcarpeta" } else { "un nombre" };
            let hora = if subfolder { " (y {hour}, la hora del lote)" } else { "" };
            return Some(format!("«{tag}» no es una ficha de {donde}: las de CedarLabs son {TOKENS}{hora}"));
        }
    }
    None
}

/// `t` como fecha y hora local en ISO 8601 (`2026-12-18T14:10:05`), con el desfase de la zona del Mac en ese instante.
pub fn local_civil(t: SystemTime) -> String {
    let secs = match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    };
    let tt = secs as libc::time_t;
    // SAFETY: `localtime_r` sólo escribe en `tm`, que es nuestro y del tamaño de su tipo.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = !unsafe { libc::localtime_r(&tt, &mut tm) }.is_null();
    if !ok {
        // SAFETY: igual que arriba; sin zona, la hora universal.
        unsafe { libc::gmtime_r(&tt, &mut tm) };
    }
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            file_name: "scan 007.tif".into(),
            folder: "Carrete 12".into(),
            date: "2026-05-17T08:09:10".into(),
            roll: "Verano / Cabo".into(),
            frame: Some(7),
            emulsion: "HP5 Plus".into(),
            ..Facts::default()
        }
    }

    fn con(naming: &str, subfolder: &str) -> Naming {
        Naming { naming: naming.into(), subfolder: subfolder.into(), ..Naming::default() }
    }

    #[test]
    fn las_fichas_de_carrete() {
        let f = facts();
        let jpg = ExportFormat::Jpeg { quality: 90 };
        let n = con("{carrete}_{fotograma:2}_{emulsion}", "{carrete}/{fotograma:3}");
        assert_eq!(file_name_for(&n, None, &f, 1, jpg), "Verano _ Cabo_07_HP5 Plus.jpg");
        assert_eq!(subfolder_for(&n, None, &f, 1, "2026-12-18T14:10"), "Verano - Cabo/007");
        // Sin carrete: el hueco, y si el nombre se queda vacío, el del original.
        let suelta = Facts { roll: String::new(), frame: None, emulsion: String::new(), ..f.clone() };
        assert_eq!(file_name_for(&n, None, &suelta, 1, jpg), "__.jpg");
        assert_eq!(file_name_for(&con("{carrete}{fotograma}", ""), None, &suelta, 1, jpg), "scan 007.jpg");
        assert_eq!(subfolder_for(&n, None, &suelta, 1, "2026-12-18T14:10"), "");
        // `{fotograma:N}` de 1 a 9 cifras; un argumento que no es un número, 1.
        assert_eq!(file_name_for(&con("{fotograma:12}", ""), None, &f, 1, jpg), "000000007.jpg");
        assert_eq!(file_name_for(&con("{fotograma:x}", ""), None, &f, 1, jpg), "7.jpg");
        assert_eq!(file_name_for(&con("{FOTOGRAMA}", ""), None, &f, 1, jpg), "7.jpg");
    }

    #[test]
    fn la_hora_del_lote_en_la_subcarpeta() {
        let f = facts();
        let n = con("{name}", "{date}/{hour}/{date:%Y}");
        assert_eq!(subfolder_for(&n, None, &f, 1, "2026-12-18T14:10:05"), "20261218/1410/2026");
    }

    #[test]
    fn las_fichas_que_no_se_pueden_llenar() {
        for (t, sub, texto) in [
            ("{rating}", false, "valoraciones"),
            ("x/{RATING}", true, "valoraciones"),
            ("{album}", true, "álbumes"),
            ("{name}{album}", false, "álbumes"),
            ("{typo}", false, "«{typo}» no es una ficha de un nombre"),
            ("{hour}", false, "«{hour}» no es una ficha de un nombre"),
            ("{hour:x}", true, "«{hour:x}» no es una ficha de una subcarpeta"),
            ("{date:%Y/{typo}", true, "«{typo}»"),
            ("{seq}{{name}}", false, "«{{name}»"),
        ] {
            let e = template_error(t, sub).unwrap_or_else(|| panic!("{t:?} debería fallar"));
            assert!(e.contains(texto), "{t:?}: {e}");
        }
        for (t, sub) in [
            ("", false),
            ("{name}", false),
            ("a{b", false),
            ("x}y", false),
            ("{seq:4}_{date:%Y-%m-%d}_{carrete}_{fotograma:2}_{emulsion}", false),
            ("{date}/{hour}", true),
            ("{date:%Y/{title}", true),
            ("{date:%Y/}", true),
            ("{ Name }{filename}{n:3}{EXT}", false),
        ] {
            assert_eq!(template_error(t, sub), None, "{t:?}");
        }
    }

    #[test]
    fn la_hora_local() {
        // 1-ene-2026 12:00 UTC: en cualquier zona del mundo, 1-ene (de −12 a +14 h, entre el 1 y el 2).
        let t = UNIX_EPOCH + std::time::Duration::from_secs(1_767_268_800);
        let s = local_civil(t);
        assert!(s.starts_with("2026-01-01T") || s.starts_with("2026-01-02T"), "{s}");
        assert_eq!(s.len(), 19, "{s}");
        assert_eq!(&s[17..], "00", "{s}: los segundos no dependen de la zona");
    }
}
