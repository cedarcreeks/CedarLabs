//! Los siete encuadres en que se juzgan las máscaras sobre la foto (T069).

use cedar_develop::Develop;
use serde_json::json;

pub const CASOS: usize = 7;

/// La foto, en siete encuadres: tal cual, girada, volteada, recortada y enderezada, con perspectiva, y todo a la vez.
pub fn encuadre(k: usize) -> (&'static str, Develop) {
    let mut d = Develop::neutral();
    let s = &mut d.develop;
    let recorte = |s: &mut lightcraft_develop::DevelopSettings| {
        s.crop.geometry =
            serde_json::from_value(json!({"rect": {"x0": 0.2, "y0": 0.15, "x1": 0.85, "y1": 0.8}, "angle": 7.0}))
                .unwrap();
    };
    let nombre = match k {
        0 => "tal cual",
        1 => {
            s.orientation = serde_json::from_value(json!("Rotate90")).unwrap();
            "girada"
        }
        2 => {
            s.crop.flip_h = true;
            "volteada"
        }
        3 => {
            recorte(s);
            "recortada y enderezada"
        }
        4 => {
            s.geometry.vertical = 45.0;
            s.geometry.horizontal = -30.0;
            "con perspectiva"
        }
        5 => {
            s.orientation = serde_json::from_value(json!("Rotate270")).unwrap();
            s.crop.flip_v = true;
            recorte(s);
            "girada, volteada y recortada"
        }
        _ => {
            s.orientation = serde_json::from_value(json!("Rotate90")).unwrap();
            s.crop.flip_h = true;
            recorte(s);
            s.geometry.vertical = -40.0;
            s.geometry.horizontal = 25.0;
            "todo a la vez"
        }
    };
    (nombre, d)
}
