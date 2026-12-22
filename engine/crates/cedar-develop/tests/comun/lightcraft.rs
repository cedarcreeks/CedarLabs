//! El código de Lightcraft a la rev fijada, para comparar con lo que se porta de él (I13.2, D4 y D5). Lo que vive en
//! crates que CedarLabs no enlaza (su `engine`: catálogo, GPU, raw…) se porta como datos, y estos tests lo comparan con su
//! fuente: si al subir la rev cambia, fallan.
//!
//! La ruta del checkout sale de `cargo metadata` (la de `lightcraft-develop`), no de una ruta escrita a mano: el
//! directorio de cargo lleva un hash que cambia de una máquina a otra.

use std::path::PathBuf;

/// La raíz del repositorio de Lightcraft que compila este workspace.
pub fn raiz() -> PathBuf {
    let out = std::process::Command::new(env!("CARGO"))
        .args(["metadata", "--offline", "--format-version", "1"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo metadata");
    assert!(out.status.success(), "cargo metadata: {}", String::from_utf8_lossy(&out.stderr));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let m = v["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "lightcraft-develop")
        .expect("lightcraft-develop en el grafo")["manifest_path"]
        .as_str()
        .unwrap()
        .to_string();
    // …/crates/develop/Cargo.toml → …
    PathBuf::from(m).ancestors().nth(3).unwrap().to_path_buf()
}

/// Un fichero de Lightcraft, por su ruta desde la raíz.
pub fn fuente(ruta: &str) -> String {
    let p = raiz().join(ruta);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// El valor de `campo: "…"` en una línea, si lo tiene.
pub fn campo<'a>(linea: &'a str, campo: &str) -> Option<&'a str> {
    let i = linea.find(&format!("{campo}: \""))? + campo.len() + 3;
    let n = linea[i..].find('"')?;
    Some(&linea[i..i + n])
}
