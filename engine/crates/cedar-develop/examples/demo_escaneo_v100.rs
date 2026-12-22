//! Demostración de la cadena con un escaneo real del Epson V100 (B2): la película escaneada en bruto, sin invertir, por
//! V100Scan, revelada como negativo color (C-41) por la sesión de CedarLabs, como lo hace la app.
//!
//! 1. La tira entera tal como sale del escáner (material digital, sin tocar): el negativo naranja.
//! 2. La tira como negativo color: se mide (la base naranja y los puntos negro y blanco, dejando fuera un 8 % de cada
//!    borde) y se convierte con los ajustes por defecto (preset Standard, equilibrio neutral).
//! 3. Un fotograma escaneado a más resolución, tal como sale del escáner.
//! 4. Ese fotograma medido sobre sí mismo (sin película sin exponer alrededor: la base se estima de la imagen).
//! 5. Ese fotograma con la medida de la tira, como hace la app al compartir la interpretación en un carrete (A4), y
//!    girado 180° si `girar180` (se escaneó girado hacia el lado que no era).
//!
//! La demostración no recorta, así que mide la imagen entera (menos el 8 % de cada borde): la TIRA tiene que ser sólo
//! película. Con el portanegativos dentro, su negro pasaría por el punto blanco; en la app se recorta y se mide (DT065).
//!
//! Uso: cargo run --release -p cedar-develop --example demo_escaneo_v100 -- TIRA.tif FOTOGRAMA.tif CARPETA [girar180]

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cedar_develop::{DEFAULT_BORDER, Develop, Document, Interpretation, Session};
use cedar_engine::codec::ExportFormat;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (tira, fotograma, dir) = (PathBuf::from(&a[1]), PathBuf::from(&a[2]), PathBuf::from(&a[3]));
    std::fs::create_dir_all(&dir).unwrap();
    let no = AtomicBool::new(false);
    let jpg = ExportFormat::Jpeg { quality: 92 };
    let exportar = |s: &Session, d: &Develop, nombre: &str| {
        let ruta = dir.join(nombre);
        s.export(&Document::from(d.clone()), &ruta, jpg, &no).unwrap();
        println!("  {}", ruta.display());
    };
    let medida = |d: &Develop| {
        let m = d.interpretation.negative.as_ref().unwrap().measured.unwrap();
        let f = |v: [f64; 3]| format!("R {:.3} G {:.3} B {:.3}", v[0], v[1], v[2]);
        format!("base {} · negro {} · blanco {}", f(m.base), f(m.black), f(m.white))
    };

    let s = Session::open(&tira).unwrap();
    let i = s.info();
    println!("tira: {}×{} px, {} canales, {} bits", i.width, i.height, i.channels, i.bits);
    let bruto = Develop::neutral();
    exportar(&s, &bruto, "1_tira_en_bruto.jpg");
    let c41 = bruto.with_interpretation(Interpretation::negative_colour()).unwrap();
    let medida_tira = s.measure_negative(&c41, DEFAULT_BORDER).unwrap();
    println!("medida de la tira (luz lineal): {}", medida(&medida_tira));
    exportar(&s, &medida_tira, "2_tira_negativo_color.jpg");

    let f = Session::open(&fotograma).unwrap();
    let j = f.info();
    println!("fotograma: {}×{} px, {} canales, {} bits", j.width, j.height, j.channels, j.bits);
    exportar(&f, &bruto, "3_fotograma_en_bruto.jpg");
    let solo = f.measure_negative(&c41, DEFAULT_BORDER).unwrap();
    println!("medida del fotograma solo: {}", medida(&solo));
    exportar(&f, &solo, "4_fotograma_medido_solo.jpg");
    // La interpretación de la tira, medida incluida, sobre el fotograma: lo que hace «compartir con el carrete».
    let mut con_tira = bruto.with_interpretation(medida_tira.interpretation.clone()).unwrap();
    if a.get(4).map(String::as_str) == Some("girar180") {
        for _ in 0..2 {
            con_tira = cedar_develop::recorte::aplicar(
                &con_tira,
                j.width,
                j.height,
                "photo.rotateRight",
                &serde_json::json!({}),
            )
            .unwrap();
        }
    }
    exportar(&f, &con_tira, "5_fotograma_con_la_medida_de_la_tira.jpg");
}
