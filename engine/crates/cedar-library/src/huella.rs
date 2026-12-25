//! La huella de cada fila (T091, DT142): un disco que cambia una cifra de un revelado deja una biblioteca que SQLite da por buena.
//! La pone la propia base al escribir, con disparadores, así que ninguna orden puede olvidarla; se mira al abrir.

use cedar_engine::Result;
use rusqlite::Connection;
use rusqlite::functions::{Context, FunctionFlags};
use rusqlite::types::ValueRef;

use crate::db;

/// Desde qué esquema la tienen.
pub(crate) const DESDE: i64 = 12;

/// Las tablas con huella, y cómo se dice una fila de cada una.
const TABLAS: [(&str, &str); 10] = [
    ("photos", "una foto"),
    ("frames", "una foto"),
    ("rolls", "un carrete"),
    ("versions", "el revelado de una foto"),
    ("history", "un paso del historial de una foto"),
    ("recipes", "una receta"),
    ("export_recipes", "una receta de exportar"),
    ("favorite_presets", "un preset favorito"),
    ("removed", "una foto quitada"),
    ("mask_effects", "unos ajustes de máscara"),
];

/// Para una migración: la huella de lo que ya hay en una tabla y sus dos disparadores, con todas sus columnas en su orden. Quien
/// añada una columna quita los dos que hubiera y los pone otra vez con ella: al mirar cuentan todas.
macro_rules! disparadores {
    ($t:literal: $a:literal $($c:literal)*) => {
        concat!(
            "UPDATE ", $t, " SET checksum = cedar_huella(", $a $(, ", ", $c)*, ");
             CREATE TRIGGER ", $t, "_huella_i AFTER INSERT ON ", $t, " BEGIN UPDATE ", $t,
                " SET checksum = cedar_huella(new.", $a $(, ", new.", $c)*, ") WHERE rowid = new.rowid; END;
             CREATE TRIGGER ", $t, "_huella_u AFTER UPDATE ON ", $t, " BEGIN UPDATE ", $t,
                " SET checksum = cedar_huella(new.", $a $(, ", new.", $c)*, ") WHERE rowid = new.rowid; END;\n"
        )
    };
}

macro_rules! con_huella {
    ($($t:literal: $($c:literal)*;)*) => {
        concat!($("ALTER TABLE ", $t, " ADD COLUMN checksum INTEGER; ", disparadores!($t: $($c)*)),*)
    };
}

/// 11 → 12. No se cambia nunca.
pub(crate) const MIGRACION: &str = con_huella! {
    "photos": "id" "path" "file_bytes" "sha256" "width" "height" "channels" "bits" "format" "color_source" "added_at" "scanner"
        "resolution_dpi" "scan_mode" "scanned_at" "orientation";
    "frames": "id" "photo_id" "roll_id" "number" "current_version" "notes" "flag" "rating";
    "rolls": "id" "name" "manufacturer" "emulsion" "iso_nominal" "iso_exposed" "process" "shot_date" "notes" "shared" "created_at";
    "versions": "id" "frame_id" "name" "document" "engine" "created_at" "updated_at" "follows_roll";
    "history": "version_id" "seq" "name" "document" "engine" "created_at";
    "recipes": "id" "name" "document" "engine" "created_at" "groups" "favorite";
    "export_recipes": "id" "name" "params" "created_at";
    "favorite_presets": "preset_id";
    "removed": "frame_id" "photo_id" "last_version" "path" "sha256" "rows" "removed_at";
    "mask_effects": "id" "name" "adjust" "created_at";
};

/// 12 → 13 (T026, DT143; T071, DT144): la carpeta de una receta de revelado y la de unos ajustes de máscara.
pub(crate) const MIGRACION_CARPETA: &str = concat!(
    "ALTER TABLE recipes ADD COLUMN folder TEXT; DROP TRIGGER recipes_huella_i; DROP TRIGGER recipes_huella_u; ",
    disparadores!("recipes": "id" "name" "document" "engine" "created_at" "groups" "favorite" "folder"),
    "ALTER TABLE mask_effects ADD COLUMN folder TEXT; DROP TRIGGER mask_effects_huella_i; DROP TRIGGER mask_effects_huella_u; ",
    disparadores!("mask_effects": "id" "name" "adjust" "created_at" "folder")
);

/// 13 → 14 (T018, DT145): lo que se escribe a mano de una foto.
pub(crate) const MIGRACION_DATOS: &str = concat!(
    "ALTER TABLE frames ADD COLUMN info TEXT; DROP TRIGGER frames_huella_i; DROP TRIGGER frames_huella_u; ",
    disparadores!("frames": "id" "photo_id" "roll_id" "number" "current_version" "notes" "flag" "rating" "info")
);

/// Con `h` fija, dos `x` distintas dan distinto, y al revés: un cambio dentro de ocho bytes seguidos se nota siempre, no casi
/// siempre. Es contra un disco que falla, no contra alguien, y tres veces más rápida que SHA-256.
fn mezclar(h: u64, x: u64) -> u64 {
    let y = (h ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    y ^ (y >> 32)
}

/// La de unos valores: de cada uno, qué es, cuánto ocupa y lo que dice.
fn huella(x: &Context<'_>) -> i64 {
    (0..x.len()).fold(0, |h, i| match x.get_raw(i) {
        ValueRef::Null => mezclar(h, 1),
        ValueRef::Integer(n) => mezclar(mezclar(h, 2), n as u64),
        ValueRef::Real(r) => mezclar(mezclar(h, 3), r.to_bits()),
        v @ (ValueRef::Text(b) | ValueRef::Blob(b)) => {
            let h = mezclar(mezclar(h, if matches!(v, ValueRef::Text(_)) { 4 } else { 5 }), b.len() as u64);
            let (ochos, resto) = b.as_chunks::<8>();
            let h = ochos.iter().fold(h, |h, o| mezclar(h, u64::from_le_bytes(*o)));
            resto.iter().fold(h, |h, o| mezclar(h, u64::from(*o)))
        }
    }) as i64
}

/// Da a la conexión la función que usan los disparadores. Con otro programa la biblioteca se puede leer, pero no cambiar: sin
/// ella no escribe, y no puede dejar una fila sin su huella.
pub(crate) fn preparar(c: &Connection) -> Result<()> {
    let f = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC | FunctionFlags::SQLITE_INNOCUOUS;
    c.create_scalar_function("cedar_huella", -1, f, |x| Ok(huella(x))).map_err(db)
}

/// Lo primero que no es como se guardó, si hay algo.
pub(crate) fn mirar(c: &Connection) -> Result<Option<&'static str>> {
    for (tabla, que) in TABLAS {
        // Las que tenga, que dependen de su esquema: se mira también antes de migrar.
        let columnas: String = c
            .query_row(
                "SELECT group_concat(name, ', ' ORDER BY cid) FROM pragma_table_info(?1) WHERE name != 'checksum'",
                [tabla],
                |r| r.get(0),
            )
            .map_err(db)?;
        let sql = format!("SELECT EXISTS (SELECT 1 FROM {tabla} WHERE checksum IS NOT cedar_huella({columnas}))");
        if c.query_row(&sql, [], |r| r.get(0)).map_err(db)? {
            return Ok(Some(que));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Library;

    /// Ninguna columna se queda fuera: la que se añada un día, tampoco.
    #[test]
    fn t091_todas_las_columnas() {
        let lib = Library::open_in_memory().unwrap();
        let c = lib.conn();
        let lista = |sql: &str| -> Vec<String> {
            c.prepare(sql).unwrap().query_map([], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect()
        };
        let mut tablas = lista("SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'");
        for (t, _) in TABLAS {
            let suyas = lista(&format!("SELECT 'new.' || name FROM pragma_table_info('{t}') WHERE name != 'checksum'"));
            let sql = lista(&format!("SELECT sql FROM sqlite_schema WHERE type = 'trigger' AND tbl_name = '{t}'"));
            assert_eq!(
                sql.iter().filter(|s| s.contains(&format!("({})", suyas.join(", ")))).count(),
                2,
                "{t}: {sql:?}"
            );
            tablas.retain(|x| x != t);
        }
        assert!(tablas.is_empty(), "{tablas:?} no tienen huella");
    }

    /// Las que ya están escritas en las bibliotecas de la gente: no puede cambiar nunca.
    #[test]
    fn t091_la_cuenta_no_cambia() {
        let c = Connection::open_in_memory().unwrap();
        preparar(&c).unwrap();
        let h = |sql: &str| c.query_row(&format!("SELECT cedar_huella({sql})"), [], |r| r.get::<_, i64>(0)).unwrap();
        let v = ["", "NULL", "0", "-7, 0.5", "'x'", "x'78'", "'a','b'", "'ab',''", "'{\"exposure\":-0.55}', 12, NULL"]
            .map(h);
        assert_eq!(v, FIJAS);
        let mut sin = v.to_vec();
        sin.sort();
        sin.dedup();
        assert_eq!(sin.len(), v.len(), "dos distintas dan igual");
    }
    const FIJAS: [i64; 9] = [
        0,
        -7046029252738873940,
        -2962593004552761501,
        4654257706780869800,
        4247179067654803274,
        -4323638980100864996,
        -5111944303127801267,
        326076569435748299,
        8298080177255844546,
    ];
}
