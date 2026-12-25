//! Lo que mide tiempos, en su fichero y en una sola prueba: así corre solo. Entre las demás, que escriben en el mismo disco, un guardado
//! de 0,6 ms salía por 5 (25-dic-2026), y lo que caía no era lo que se quería vigilar.

use cedar_develop::{Develop, Document};
use cedar_engine::pipeline::ImageInfo;
use cedar_library::{Library, PASOS_MAX};

fn info() -> ImageInfo {
    ImageInfo {
        path: Some("/fotos/0001.tif".into()),
        format: "tiff",
        width: 6000,
        height: 4000,
        channels: 3,
        bits: 16,
        sha256: format!("{:064x}", 1),
        file_bytes: 1,
        color_source: "embedded",
        profile: "sRGB".into(),
        trc: "sRGB".into(),
        notes: vec![],
        engine: "de prueba",
    }
}

/// (T084, H6) Guardar con la lista llena, lo de siempre: 2 ms más como mucho, en disco. Medido sola: 0,4 ms más, y 0,6 con la CPU ocupada;
/// el tope era 5 cuando corría entre las demás.
#[test]
fn t084_guardar_con_la_lista_llena() {
    let d = std::env::temp_dir().join(format!("cedar-tiempos-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let lib = Library::open(&d.join("b.sqlite")).unwrap();
    let f = lib.import(&info(), None).unwrap().id;
    let mut tardan = Vec::new();
    for k in 0..450usize {
        let mut paso = Develop::neutral();
        paso.set("light.exposure", (k + 1) as f64 * 0.01).unwrap();
        let paso = Document::from(paso);
        let t = std::time::Instant::now();
        lib.save_edit_step(f, &paso, Some(&k.to_string())).unwrap();
        tardan.push(t.elapsed().as_secs_f64() * 1e3);
    }
    let v = lib.versions(f).unwrap()[0].id;
    assert_eq!(lib.history(v).unwrap().len(), PASOS_MAX, "la lista no se llenó: no se mide nada");
    let mediana = |v: &[f64]| {
        let mut v = v.to_vec();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let (vacia, llena) = (mediana(&tardan[..40]), mediana(&tardan[tardan.len() - 40..]));
    println!("guardar: {vacia:.2} ms con la lista vacía, {llena:.2} con {PASOS_MAX} pasos");
    drop(lib);
    std::fs::remove_dir_all(&d).ok();
    assert!(llena - vacia <= 2.0, "{vacia:.2} y {llena:.2} ms");
}
