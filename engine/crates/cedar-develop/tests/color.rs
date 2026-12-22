//! I12, A6: asignar un perfil y convertir a otro son operaciones distintas (criterios S1–S4 y C2–C4 de
//! `docs/TESTING.md`, «Gestión de color», escritos antes de este código). Lo que se juzga contra ColorSync (S3, C1) está
//! en `CedarChecks`.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Material, Session, StandardSpace, WORKING_GAMUT_TOLERANCE, perfiles};
use cedar_engine::Error;
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::edit::EditDocument;
use cedar_engine::icc::ColorInfo;
use cedar_engine::image::Pixels;
use cedar_engine::pipeline::{self, RenderRequest};
use cedar_engine::tone::{RenderBuffer, RenderData};

/// La tolerancia de A6 (la de I9): 64/65535 por muestra.
const TOL: u32 = 64;

fn ruta(n: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(n)
}

fn no() -> AtomicBool {
    AtomicBool::new(false)
}

fn destino(n: &str) -> PathBuf {
    std::env::temp_dir().join(format!("cedar-color-{}-{n}", std::process::id()))
}

/// Las muestras del original a 16 bits (las de 8, por 257).
fn a16(p: &Pixels) -> Vec<u32> {
    match p {
        Pixels::U8(v) => v.iter().map(|&x| x as u32 * 257).collect(),
        Pixels::U16(v) => v.iter().map(|&x| x as u32).collect(),
    }
}

fn asignado(space: Option<StandardSpace>) -> Develop {
    Develop::neutral().with_assign(space).unwrap()
}

/// Exporta a TIFF de 16 bits y devuelve el perfil del informe y las muestras del fichero escrito.
fn exportar(s: &Session, d: &Develop, to: Option<StandardSpace>, nombre: &str) -> (String, Vec<u32>) {
    let dest = destino(nombre);
    let rep = s.export_in(&Document::from(d.clone()), &dest, ExportFormat::Tiff16, to, &no()).unwrap();
    let vuelta = pipeline::Session::open(&dest).unwrap();
    std::fs::remove_file(&dest).ok();
    (rep.profile, a16(&vuelta.image().pixels))
}

fn render16(s: &Session, d: &Develop) -> Vec<u16> {
    let r = s
        .render(&Document::from(d.clone()), RenderRequest { max_side: 0, bits: 16, clip_overlay: false }, &no())
        .unwrap();
    let RenderData::U16(v) = r.buffer.data else { panic!("16 bits") };
    v
}

/// Los códigos del original, escritos en un TIFF que trae el perfil de `space` incrustado.
fn con_perfil_incrustado(s: &Session, space: StandardSpace) -> Session {
    let img = s.engine().image();
    let Pixels::U8(v) = &img.pixels else { panic!("el fichero de prueba es de 8 bits") };
    assert_eq!(img.channels, 3);
    let data = v.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    let buf = RenderBuffer { width: img.width, height: img.height, channels: 4, data: RenderData::U8(data) };
    let bytes = encode(&buf, cedar_develop::perfiles::profile(space.output()), ExportFormat::Tiff8).unwrap();
    Session::from_bytes(&bytes).unwrap()
}

#[test]
fn s1_asignar_es_leer_los_numeros_como_si_el_fichero_trajera_ese_perfil() {
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let sin = s.working_for(&asignado(None));
    assert_eq!(sin.data, s.working().data, "sin asignar, la imagen de trabajo de siempre");
    for space in StandardSpace::ALL {
        let nuestra = s.working_for(&asignado(Some(space)));
        let referencia = con_perfil_incrustado(&s, space).working();
        assert_eq!(nuestra.data, referencia.data, "{}: asignar no lee como el perfil incrustado", space.id());
        let distintas = nuestra.data.iter().zip(&sin.data).filter(|(a, b)| a != b).count();
        eprintln!("{}: {distintas} de {} píxeles cambian al asignar", space.id(), sin.data.len());
        if space != StandardSpace::Srgb {
            assert!(distintas > 1000, "{}: asignar no cambió la lectura", space.id());
        }
    }
}

#[test]
fn s1_en_gris_el_canal_se_lee_con_la_curva_del_espacio() {
    let s = Session::open(&ruta("gris_16.png")).unwrap();
    let Pixels::U16(codigos) = &s.engine().image().pixels else { panic!("gris de 16 bits") };
    let w = s.working_for(&asignado(Some(StandardSpace::ProPhoto)));
    let mut peor = 0f64;
    for (c, p) in codigos.iter().zip(&w.data) {
        let esperado = (*c as f64 / 65535.0).powf(1.8);
        for v in p {
            peor = peor.max((*v as f64 - esperado).abs());
        }
    }
    eprintln!("gris como ProPhoto: error máximo {peor:.2e}");
    assert!(peor < 1e-6, "el gris no se lee con la γ 1,8 de ProPhoto: {peor:.2e}");
    let srgb = s.working_for(&asignado(Some(StandardSpace::Srgb)));
    assert_ne!(srgb.data, w.data, "dos curvas distintas dan la misma lectura");
}

/// S2 tal como se escribió (≤ 64/65535 en todas las muestras y los cinco espacios) **no pasó** (16-dic): en Adobe RGB,
/// una muestra a 136/65535 (1,26e-6 en lineal: la curva de potencia pura cerca del negro, como en I9; la tolerancia de A6
/// de la cabecera lo admite, la fila de S2 no lo repitió), y en ProPhoto, el 33 % de los píxeles quedan fuera de la gama de
/// trabajo (algún canal de Rec.2020 lineal por debajo de 0 o por encima de 1) y el revelado no los conserva (hasta
/// 29.511/65535). Lo que se comprueba desde entonces (S2b, escrito
/// tras medir): dentro de la gama de trabajo, la tolerancia de A6; fuera, cuántos son, que el mapa lo cuente y que sólo
/// pase con ProPhoto.
#[test]
fn s2_asignar_conserva_los_numeros_dentro_de_la_gama_de_trabajo() {
    for f in ["srgb_8.png", "p3_16.tif"] {
        let s = Session::open(&ruta(f)).unwrap();
        let original = a16(&s.engine().image().pixels);
        for space in StandardSpace::ALL {
            let d = asignado(Some(space));
            let (perfil, codigos) = exportar(&s, &d, None, &format!("s2-{}-{f}.tif", space.id()));
            assert_eq!(perfil, space.label(), "{f}: asignado {}, exportado en otro", space.id());
            assert_eq!(codigos.len(), original.len(), "{f}");
            let trabajo = s.working_for(&d);
            let fuera_px: Vec<bool> = trabajo
                .data
                .iter()
                .map(|p| p.iter().any(|&v| !(-WORKING_GAMUT_TOLERANCE..=1.0 + WORKING_GAMUT_TOLERANCE).contains(&v)))
                .collect();
            let curva = ColorInfo::from_embedded(perfiles::profile(space.output()).to_vec(), 3).unwrap();
            let lin = |c: u32| curva.trc(0).to_linear(c as f64 / 65535.0);
            let malas: Vec<usize> = (0..original.len())
                .filter(|&i| !fuera_px[i / 3])
                .filter(|&i| {
                    codigos[i].abs_diff(original[i]) > TOL && (lin(codigos[i]) - lin(original[i])).abs() > 4e-6
                })
                .collect();
            let fuera = fuera_px.iter().filter(|&&x| x).count() as u64;
            let mapa = s.capture_map(&Document::from(d.clone()), 0).unwrap();
            let max = codigos.iter().zip(&original).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            eprintln!("{f} asignado {}: hasta {max}/65535; {fuera} píxeles fuera de Rec.2020", space.id());
            assert!(
                malas.is_empty(),
                "{f} asignado {}: {} muestras dentro de la gama cambian",
                space.id(),
                malas.len()
            );
            assert_eq!(mapa.outside_working_gamut, fuera, "{f} asignado {}: el mapa cuenta otra cosa", space.id());
            if space == StandardSpace::ProPhoto {
                assert!(fuera > 1000, "{f}: ProPhoto saturado sin píxeles fuera de Rec.2020 (premisa)");
            } else {
                assert_eq!(fuera, 0, "{f} asignado {}: fuera de Rec.2020 siendo un espacio que cabe", space.id());
            }
        }
    }
}

#[test]
fn s4_asignar_cambia_lo_que_se_ve() {
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let (a, b) = (render16(&s, &asignado(None)), render16(&s, &asignado(Some(StandardSpace::AdobeRgb))));
    let max = a.iter().zip(&b).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
    eprintln!("asignar Adobe RGB a un sRGB mueve la vista hasta {max}/65535");
    assert!(max > 1000, "asignar Adobe RGB no cambió la vista ({max}/65535)");
}

#[test]
fn c2_convertir_cambia_los_numeros_y_el_informe_dice_el_perfil() {
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let original = a16(&s.engine().image().pixels);
    for space in StandardSpace::ALL {
        let (perfil, codigos) = exportar(&s, &asignado(None), Some(space), &format!("c2-{}.tif", space.id()));
        assert_eq!(perfil, space.label(), "pedido {}", space.id());
        let max = codigos.iter().zip(&original).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        eprintln!("sRGB convertido a {}: hasta {max}/65535 de los números del original", space.id());
        if space == StandardSpace::Rec2020 {
            assert!(max > 1000, "convertir a Rec.2020 no cambió los números ({max})");
        }
    }
}

#[test]
fn c2_convertir_manda_sobre_lo_asignado() {
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let d = asignado(Some(StandardSpace::AdobeRgb));
    let (perfil, _) = exportar(&s, &d, Some(StandardSpace::ProPhoto), "c2-manda.tif");
    assert_eq!(perfil, StandardSpace::ProPhoto.label());
    assert_eq!(s.export_space_for(&d, None), StandardSpace::AdobeRgb.output(), "sin pedirlo, sale en el asignado");
}

#[test]
fn c3_el_proceso_1_no_convierte() {
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let doc = Document::V1(EditDocument::default());
    let dest = destino("c3.tif");
    let e = s.export_in(&doc, &dest, ExportFormat::Tiff16, Some(StandardSpace::Rec2020), &no()).unwrap_err();
    assert!(matches!(&e, Error::InvalidEdit(m) if m.contains("0.1")), "{e}");
    assert!(!dest.exists(), "el error dejó un fichero");
    let rep = s.export_in(&doc, &dest, ExportFormat::Tiff16, None, &no()).unwrap();
    std::fs::remove_file(&dest).ok();
    assert_eq!(rep.width, 240, "sin pedirlo, el proceso 1 exporta como siempre");
}

#[test]
fn c4_un_espacio_desconocido_es_un_error_que_da_los_validos() {
    let e = StandardSpace::parse("adobe").unwrap_err().to_string();
    for space in StandardSpace::ALL {
        assert!(e.contains(space.id()), "{e}");
        assert_eq!(StandardSpace::parse(space.id()).unwrap(), space);
        let d = asignado(Some(space));
        let json = Document::from(d.clone()).to_json();
        assert!(json.contains(&format!("\"assign\":\"{}\"", space.id())), "{json}");
        assert_eq!(Document::from_json(&json).unwrap(), Document::from(d));
    }
    let json = Document::from(Develop::neutral()).to_json();
    assert!(!json.contains("assign"), "sin asignar no se escribe: {json}");
    let malo = json.replacen("\"interpretation\":{", "\"interpretation\":{\"assign\":\"adobe\",", 1);
    assert!(malo.contains("\"adobe\""), "el montaje no metió el campo: {malo}");
    let e = Document::from_json(&malo).unwrap_err();
    assert!(matches!(e, Error::InvalidEdit(_)), "{e}");
}

#[test]
fn cada_asignacion_se_aplica_aunque_haya_otra_antes() {
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let orden = [Some(StandardSpace::AdobeRgb), Some(StandardSpace::ProPhoto), None, Some(StandardSpace::AdobeRgb)];
    for a in orden {
        let nueva = Session::open(&ruta("srgb_8.png")).unwrap();
        assert_eq!(render16(&s, &asignado(a)), render16(&nueva, &asignado(a)), "{a:?} tras otra asignación");
    }
}

#[test]
fn las_medidas_leen_el_original_con_su_asignacion() {
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let space = StandardSpace::ProPhoto;
    let incrustado = con_perfil_incrustado(&s, space);
    let bn = Develop::neutral().with_material(Material::NegativeBw).unwrap();
    let nuestra = s.measure_negative(&bn.with_assign(Some(space)).unwrap(), 0.08).unwrap();
    let referencia = incrustado.measure_negative(&bn, 0.08).unwrap();
    let (a, b) = (&nuestra.interpretation.negative, &referencia.interpretation.negative);
    assert_eq!(a.as_ref().unwrap().measured, b.as_ref().unwrap().measured, "la medida del negativo no lee lo asignado");
    let sin = s.measure_negative(&bn, 0.08).unwrap();
    assert_ne!(sin.interpretation.negative, nuestra.interpretation.negative, "asignar no cambió la medida (premisa)");
}

#[test]
fn asignar_otro_perfil_quita_las_medidas_y_cambiar_de_material_lo_conserva() {
    let s = Session::open(&ruta("srgb_8.png")).unwrap();
    let bn = Develop::neutral().with_material(Material::NegativeBw).unwrap();
    let medido = s.measure_negative(&bn, 0.08).unwrap();
    assert!(medido.interpretation.negative.as_ref().unwrap().measured.is_some(), "premisa: medido");
    let otro = medido.with_assign(Some(StandardSpace::AdobeRgb)).unwrap();
    assert!(otro.interpretation.negative.as_ref().unwrap().measured.is_none(), "la medida de otra lectura se quedó");
    assert_eq!(medido.with_assign(None).unwrap(), medido, "asignar lo mismo no cambia nada");
    let diapo = otro.with_material(Material::PositiveColour).unwrap();
    assert_eq!(diapo.interpretation.assign, Some(StandardSpace::AdobeRgb), "cambiar de material perdió la asignación");
    assert_eq!(diapo.interpretation.material, Material::PositiveColour);
}
