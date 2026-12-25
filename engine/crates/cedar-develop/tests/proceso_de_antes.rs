//! T073: con el motor sobre Lightcraft 0.24, una foto ya revelada sale como salía sobre `8bafed2`. Las referencias
//! (`fixtures/antes`) las reveló aquel motor (`scripts/entre_versiones.py guardar`) y no se rehacen con uno más nuevo. Nueve
//! documentos, elegidos entre unos 18.000 porque cada parche de T073 que se quita los mueve más de un nivel (medido uno a uno):
//!
//! | parche | sin él, por la tarjeta gráfica | por la CPU |
//! |---|---|---|
//! | el muestreo no cuenta sus teselas (`geom.wgsl`) | 0, 1 y 4, hasta 15 niveles | |
//! | sombras y altas luces, en una suma (`finish.wgsl`) | 8, 2 niveles | |
//! | el tono de siempre, en su rama (`finish.wgsl`) | 0, 1, 4 y 8, hasta 15 niveles | |
//! | la presión del lápiz, en la CPU (`render.rs`) | 1 y 7, hasta 17 niveles | |
//! | «rellenar», en la CPU (`lib.rs`) | 2 y 3, hasta 27 niveles | |
//! | el desenfoque, en la CPU (`render.rs`) | 4, 4 niveles | |
//! | el mezclador en blanco y negro (`colorops.rs`) | 5, 6 y 8, hasta 23 niveles | los mismos |
//! | lo de su proceso 22, sólo desde él (`REVISED_V18`) | los nueve, hasta 175 niveles | los nueve |
//!
//! El último, la curva exacta en las imágenes de 8 bits, mueve un nivel en uno de cada diez mil puntos: lo juzga su propia prueba.
//! La GPU de las referencias es la de un M5. Otra puede redondear distinto el último bit, y donde una máscara vale casi cero eso
//! decide un punto: si en otro Mac falla sólo la tarjeta y en puntos sueltos, es eso (`CEDAR_SIN_GPU` la salta).

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use cedar_develop::{Document, Session};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::RenderData;

/// Lo aprobado antes de comparar (L1): un nivel de 255.
const MAYOR: u8 = 1;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn referencia(i: usize, motor: &str) -> (u32, u32, Vec<u8>) {
    let f = std::fs::File::open(fixtures().join(format!("antes/{i}_{motor}.tif"))).unwrap();
    let mut d = tiff::decoder::Decoder::new(std::io::BufReader::new(f)).unwrap();
    let (w, h) = d.dimensions().unwrap();
    match d.read_image().unwrap() {
        tiff::decoder::DecodingResult::U8(v) => (w, h, v),
        _ => panic!("{i}_{motor}: la referencia no es de 8 bits"),
    }
}

fn como_antes(motor: &str) {
    let casos = std::fs::File::open(fixtures().join("antes/casos.jsonl")).unwrap();
    let (mut vistos, mut mal) = (0, vec![]);
    for (i, l) in std::io::BufReader::new(casos).lines().enumerate() {
        let c: serde_json::Value = serde_json::from_str(&l.unwrap()).unwrap();
        let s = Session::open(&fixtures().join(c["foto"].as_str().unwrap())).unwrap();
        s.set_gpu(motor == "gpu");
        let doc = Document::from_json(c["doc"].as_str().unwrap()).unwrap();
        let req = RenderRequest { max_side: 0, bits: 8, clip_overlay: false };
        let v = s.render_view(&doc, req, &AtomicBool::new(false)).unwrap();
        let RenderData::U8(px) = &v.buffer.data else { panic!("{i}: la vista no es de 8 bits") };
        let (w, h, antes) = referencia(i, motor);
        assert_eq!((v.buffer.width as u32, v.buffer.height as u32), (w, h), "{i}: otro tamaño");
        assert_eq!((px.len() / 4, antes.len() / 3), ((w * h) as usize, (w * h) as usize), "{i}: faltan puntos");
        let distancia = |(a, b): (&[u8; 4], &[u8; 3])| (0..3).map(|k| a[k].abs_diff(b[k])).max().unwrap();
        let d: Vec<u8> = px.as_chunks().0.iter().zip(antes.as_chunks().0).map(distancia).collect();
        let (mayor, pasan) = (*d.iter().max().unwrap(), d.iter().filter(|x| **x > MAYOR).count());
        if mayor > MAYOR {
            mal.push(format!("{i}, {}: {mayor} niveles, {pasan} de {} puntos pasan de {MAYOR}", c["que"], d.len()));
        }
        vistos += 1;
    }
    assert_eq!(vistos, 9, "faltan casos");
    assert!(mal.is_empty(), "por la {motor}, fotos ya reveladas que cambian:\n{}", mal.join("\n"));
}

#[test]
fn una_foto_ya_revelada_no_cambia_por_la_cpu() {
    como_antes("cpu8");
}

#[test]
fn una_foto_ya_revelada_no_cambia_por_la_gpu() {
    if std::env::var_os("CEDAR_SIN_GPU").is_some() {
        eprintln!("saltado a sabiendas: CEDAR_SIN_GPU");
        return;
    }
    como_antes("gpu");
}

/// La curva de una imagen de 8 bits es la de una de 16, al bit: Lightcraft 0.24 la aproxima con una tabla, y `8bafed2` no.
#[test]
fn la_curva_de_8_bits_es_la_exacta() {
    let casos = std::fs::read_to_string(fixtures().join("antes/casos.jsonl")).unwrap();
    let (mut curvas, mut puntos) = (0, 0);
    for l in casos.lines() {
        let c: serde_json::Value = serde_json::from_str(l).unwrap();
        let Document::V2(d) = Document::from_json(c["doc"].as_str().unwrap()).unwrap() else {
            panic!("un caso de 0.1")
        };
        let Some(e) = lightcraft_pipeline::curve_stage::CurveStage::new(&d.develop) else { continue };
        curvas += 1;
        for k in 0..4096u32 {
            let d = [k % 16, k / 16 % 16, k / 256].map(|x| x as f32 / 15.0 * 1.1 - 0.03);
            assert_eq!(e.apply_preview(d).map(f32::to_bits), e.apply(d).map(f32::to_bits), "{d:?}");
            puntos += 1;
        }
    }
    assert!(curvas >= 4 && puntos == curvas * 4096, "{curvas} curvas: la prueba no mira nada");
}
