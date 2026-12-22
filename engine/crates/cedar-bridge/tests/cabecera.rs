//! La cabecera C está en el repo (la usa Swift sin cbindgen instalado) y no puede desviarse del código: este test la
//! regenera y la compara. Para actualizarla tras cambiar la frontera: `CEDAR_REGENERAR_CABECERA=1 cargo test -p
//! cedar-bridge --test cabecera`.

#[test]
fn la_cabecera_coincide_con_el_codigo() {
    let dir = env!("CARGO_MANIFEST_DIR");
    let config = cbindgen::Config::from_file(format!("{dir}/cbindgen.toml")).expect("cbindgen.toml");
    let mut generada = Vec::new();
    cbindgen::Builder::new()
        .with_crate(dir)
        .with_config(config)
        .generate()
        .expect("cbindgen genera la cabecera")
        .write(&mut generada);
    let ruta = format!("{dir}/include/cedar_bridge.h");
    if std::env::var_os("CEDAR_REGENERAR_CABECERA").is_some() {
        std::fs::write(&ruta, &generada).unwrap();
        return;
    }
    let en_repo = std::fs::read(&ruta).unwrap_or_default();
    assert!(
        en_repo == generada,
        "include/cedar_bridge.h no coincide con src/lib.rs: regenerarla con CEDAR_REGENERAR_CABECERA=1 y revisar el diff"
    );
}
