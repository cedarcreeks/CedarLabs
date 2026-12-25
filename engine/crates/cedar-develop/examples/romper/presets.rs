//! Presets de Lightroom rotos: `.xmp` y `.lrtemplate` con números imposibles, cortados, repetidos o anidados sin fin.

use cedar_develop::lightroom::{escribir, leer};
use cedar_develop::presets::{PRESETS, ajustes_de};
use cedar_develop::{Develop, Document};

use crate::Azar;

pub const RAROS: [&str; 24] = [
    "0",
    "-0",
    "+7",
    "-1",
    "1e308",
    "-1e308",
    "1e999",
    "NaN",
    "inf",
    "-inf",
    "99999999999999999999",
    "0.0000000001",
    "",
    " ",
    "true",
    "0x10",
    "50%",
    "1,5",
    "½",
    "--5",
    "255, 255",
    "\u{202e}12",
    "100",
    "-100",
];

pub fn romper(mut a: Azar) -> (String, Vec<u8>) {
    let p = &PRESETS[a.hasta(PRESETS.len())];
    let mut v = escribir(p.nombre, "Prueba", &ajustes_de(p).unwrap()).unwrap().xmp;
    let mut que = p.id.to_string();
    if a.hasta(3) == 0 {
        // Con la forma de los de antes de 2018.
        let campos: String = (0..1 + a.hasta(30))
            .map(|i| {
                format!(
                    "\t\t\t{} = {},\n",
                    ["Exposure2012", "Contrast2012", "Sharpness", "ToneCurvePV2012"][i % 4],
                    RAROS[a.hasta(RAROS.len())]
                )
            })
            .collect();
        v = format!(
            "s = {{\n\tid = \"A\",\n\tinternalName = \"x\",\n\ttitle = \"x\",\n\tvalue = {{\n\t\tsettings = {{\n{campos}\t\t}},\n\t}},\n}}\n"
        );
        que = "lrtemplate".into();
    }
    for _ in 0..1 + a.hasta(6) {
        // Un valor entre comillas, por uno imposible.
        let sitios: Vec<usize> = v.match_indices("=\"").map(|x| x.0 + 2).collect();
        match a.hasta(6) {
            0..=2 if !sitios.is_empty() => {
                let i = sitios[a.hasta(sitios.len())];
                let j = i + v[i..].find('"').unwrap_or(0);
                v.replace_range(i..j, RAROS[a.hasta(RAROS.len())]);
            }
            3 => {
                let n = [10, 200, 5_000, 60_000][a.hasta(4)];
                let abre = ["<rdf:Seq><rdf:li>", "<a>", "{ x = ", "{"][a.hasta(4)].repeat(n);
                let i = (0..=a.hasta(v.len())).rev().find(|&i| v.is_char_boundary(i)).unwrap();
                v.insert_str(i, &abre);
                que += &format!(", {n} niveles");
            }
            4 => {
                let i = (0..=a.hasta(v.len())).rev().find(|&i| v.is_char_boundary(i)).unwrap();
                v.truncate(i);
                que += ", cortado";
            }
            _ => {
                let mut b = std::mem::take(&mut v).into_bytes();
                for _ in 0..1 + a.hasta(6) {
                    if !b.is_empty() {
                        let i = a.hasta(b.len());
                        b[i] = a.n() as u8;
                    }
                }
                v = String::from_utf8_lossy(&b).into_owned();
                que += ", bytes al azar";
            }
        }
    }
    (que, v.into_bytes())
}

/// Leerlo, ponerlo en un revelado a varias cantidades, y guardar lo que salga.
pub fn usar(v: &[u8]) -> Result<(), String> {
    let nombre = if v.starts_with(b"s = ") { "x.lrtemplate" } else { "x.xmp" };
    let l = leer(nombre, v).map_err(|e| format!("leer: {e}"))?;
    for cantidad in [100.0, 37.5, 200.0, 0.0] {
        let d = Develop::neutral()
            .with_settings(&l.ajustes, cantidad)
            .map_err(|e| format!("MAL se lee y no se puede poner: {e}"))?;
        d.validate().map_err(|e| format!("MAL se pone y no vale: {e}"))?;
        let doc = Document::from(d);
        let otra =
            Document::from_json(&doc.to_json()).map_err(|e| format!("MAL se guarda y no se vuelve a abrir: {e}"))?;
        if otra != doc {
            return Err("MAL se guarda y vuelve distinto".into());
        }
    }
    Ok(())
}
