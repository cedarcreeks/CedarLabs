//! I11, A5: la diapositiva contra su respuesta conocida (R1–R4 de la ficha en `docs/RESEARCH.md`, escritas antes que este
//! código, commit 2c8b6bb y su v2). La diapositiva sintética sale de `comun/diapositiva.rs`, se escribe como la daría un
//! escáner (TIFF RGB de 16 bits con perfil sRGB) y se revela por la sesión entera.

#[path = "comun/diapositiva.rs"]
mod sintetica;

use std::sync::atomic::AtomicBool;

use cedar_develop::{Develop, Document, Interpretation, SLIDE_BORDER, Session, SlideMeasure, capture};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_profile;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use sintetica::{Diapositiva, Escaner, Zona, diapositiva, srgb_codificar, srgb_decodificar};

/// El error de las sombras que midió la v2 para B (media de tres semillas): R4 admite un 10 % más.
const ERROR_V2_B: f64 = 0.2160;

fn tiff_de_codigos(d: &Diapositiva) -> Vec<u8> {
    let v: Vec<u16> = d.codigo.iter().flat_map(|q| [q[0], q[1], q[2], u16::MAX]).collect();
    let buf = RenderBuffer { width: d.w as u32, height: d.h as u32, channels: 4, data: RenderData::U16(v) };
    encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()
}

fn tiff_lineal(d: &Diapositiva, lineal: impl Fn(usize) -> [f64; 3]) -> Vec<u8> {
    let q = |x: f64| (srgb_codificar(x.clamp(0.0, 1.0)) * 65535.0).round() as u16;
    let v: Vec<u16> = (0..d.w * d.h)
        .flat_map(|i| {
            let l = lineal(i);
            [q(l[0]), q(l[1]), q(l[2]), u16::MAX]
        })
        .collect();
    let buf = RenderBuffer { width: d.w as u32, height: d.h as u32, channels: 4, data: RenderData::U16(v) };
    encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()
}

fn con(material: Interpretation, ajustes: &[(&str, f64)]) -> Develop {
    let mut d = Develop::neutral().with_interpretation(material).unwrap();
    for (id, v) in ajustes {
        d.set(id, *v).unwrap();
    }
    d
}

fn revelar(s: &Session, d: &Develop) -> Vec<u16> {
    let no = AtomicBool::new(false);
    let r = s.render(&Document::from(d.clone()), RenderRequest { max_side: 0, bits: 16, clip_overlay: false }, &no);
    let RenderData::U16(v) = r.unwrap().buffer.data else { panic!("la vista de 16 bits") };
    v
}

/// La vista de 8 bits, la que enseña la app y sobre la que el mapa marca el recorte del revelado.
fn revelar8(s: &Session, d: &Develop) -> Vec<u8> {
    let no = AtomicBool::new(false);
    let r = s.render(&Document::from(d.clone()), RenderRequest { max_side: 0, bits: 8, clip_overlay: false }, &no);
    let RenderData::U8(v) = r.unwrap().buffer.data else { panic!("la vista de 8 bits") };
    v
}

fn mapa(s: &Session, d: &Develop) -> cedar_develop::CaptureMap {
    s.capture_map(&Document::from(d.clone()), 0).unwrap()
}

/// R1: lo que el escáner recortó se marca como del original, píxel a píxel, con cualquier ajuste; el recorte del revelado
/// sale aparte y desaparece al bajar la exposición.
#[test]
fn r1_el_recorte_del_original_se_marca_y_no_se_recupera() {
    // Con la película logística el cielo queda en D ≈ 0,32 (no llega a D_min): `fondo` 1,6 lo pone por encima de 1.
    let esc = Escaner { fondo: 1.6, ..Escaner::ficha(16) };
    let d = diapositiva(0.0, &esc, 5);
    let recortados: Vec<bool> = d.codigo.iter().map(|q| q.contains(&d.maximo)).collect();
    let n = recortados.iter().filter(|&&r| r).count();
    assert!(n > 10_000, "el montaje necesita una zona recortada en el original: {n}");
    let s = Session::from_bytes(&tiff_de_codigos(&d)).unwrap();
    for ajustes in
        [vec![], vec![("light.exposure", -2.0)], vec![("light.exposure", -2.0), ("light.highlights", -100.0)]]
    {
        let m = mapa(&s, &con(Interpretation::positive_colour(), &ajustes));
        assert_eq!((m.width as usize, m.height as usize), (d.w, d.h));
        let marcados: Vec<bool> = m.codes.iter().map(|&c| c == capture::SOURCE_HIGH).collect();
        let distintos = marcados.iter().zip(&recortados).filter(|(a, b)| a != b).count();
        assert_eq!(distintos, 0, "{ajustes:?}: el recorte del original marcado no es el del original");
        assert_eq!(m.counts[capture::SOURCE_HIGH as usize] as usize, n);
    }
    // El recorte del revelado: la diapositiva sin recorte en el original, sobreexpuesta al revelar.
    let d = diapositiva(0.0, &Escaner::ficha(16), 5);
    let s = Session::from_bytes(&tiff_de_codigos(&d)).unwrap();
    // +4 y no +2: con el proceso de las fotos nuevas la exposición comprime antes de llegar al blanco (T094)
    let mas = mapa(&s, &con(Interpretation::positive_colour(), &[("light.exposure", 4.0)]));
    assert_eq!(mas.counts[capture::SOURCE_HIGH as usize], 0, "sin recorte en el original");
    assert!(mas.counts[capture::RENDER_HIGH as usize] > 10_000, "con +4 el revelado recorta: {:?}", mas.counts);
    let igual = mapa(&s, &con(Interpretation::positive_colour(), &[]));
    assert_eq!(igual.counts[capture::RENDER_HIGH as usize], 0, "sin subir, nada recortado: {:?}", igual.counts);
    // Y lo marcado como recortado por el revelado es justo lo que tiene un canal en 255 en la vista de 8 bits; hay
    // píxeles en el borde (254) que no lo están.
    let v = revelar8(&s, &con(Interpretation::positive_colour(), &[("light.exposure", 4.0)]));
    let mut borde = 0;
    for (i, &c) in mas.codes.iter().enumerate() {
        let p = &v[i * 4..i * 4 + 3];
        borde += (p.iter().max() == Some(&254)) as usize;
        assert_eq!(c == capture::RENDER_HIGH, p.contains(&255), "píxel {i}: código {c}, vista {p:?}");
    }
    assert!(borde > 100, "el montaje necesita píxeles en el borde (254): {borde}");
}

/// R2 (rehecha): lo que el original perdió por abajo (un canal en 0) se marca como del original y sigue así al levantar la
/// exposición. La R2 de la ficha (el suelo de ruido medido en la montura) no pasó: marcaba el 83 % de lo que estaba bajo
/// el ruido, y el 80 % sin luz parásita, porque un umbral de 3σ deja sin marcar casi la mitad de lo que tiene 1–3σ de
/// señal. Salió del mapa (`examples/diapositiva_suelo.rs` repite la medida).
#[test]
fn r2_lo_que_el_original_perdio_abajo_se_marca() {
    // Sin velo ni ruido, a 8 bits y con el escáner corto de exposición (`fondo` 0,2: lo más denso queda en ~10⁻⁴, que en
    // sRGB de 8 bits es el código 0), la densa deja muchos píxeles con canales en 0, y no siempre los tres.
    let esc =
        Escaner { negro: [0.0; 3], parasita: 0.0, sigma_lectura: 0.0, fotones: 0.0, fondo: 0.2, ..Escaner::ficha(8) };
    let d = diapositiva(2.0, &esc, 1);
    let ceros: Vec<bool> = d.codigo.iter().map(|q| q.contains(&0)).collect();
    let n = ceros.iter().filter(|&&z| z).count();
    let todos = d.codigo.iter().filter(|q| q.iter().all(|&c| c == 0)).count();
    assert!(n > todos + 1000, "el montaje necesita píxeles con sólo algún canal en 0: {n} frente a {todos}");
    let imagen_en_cero = (0..ceros.len()).filter(|&i| ceros[i] && d.zona[i] != Zona::Montura).count();
    assert!(imagen_en_cero > 10_000, "el montaje necesita imagen en 0: {imagen_en_cero}");
    let v: Vec<u8> = d.codigo.iter().flat_map(|q| [q[0] as u8, q[1] as u8, q[2] as u8, 255]).collect();
    let buf = RenderBuffer { width: d.w as u32, height: d.h as u32, channels: 4, data: RenderData::U8(v) };
    let s = Session::from_bytes(&encode(&buf, &srgb_profile(), ExportFormat::Tiff8).unwrap()).unwrap();
    for ev in [0.0, 3.5] {
        let m = mapa(&s, &con(Interpretation::positive_colour(), &[("light.exposure", ev)]));
        let distintos = m.codes.iter().zip(&ceros).filter(|(c, z)| (**c == capture::SOURCE_LOW) != **z).count();
        assert_eq!(distintos, 0, "exposición {ev}: lo marcado abajo no es lo que el original tiene en 0");
        assert_eq!(m.counts[capture::SOURCE_LOW as usize] as usize, n);
    }
}

/// R3: sin velo medido, la diapositiva se revela exactamente como el positivo digital; con un velo de cero, también.
#[test]
fn r3_sin_velo_la_diapositiva_se_revela_como_digital() {
    let d = diapositiva(0.0, &Escaner::ficha(16), 3);
    let s = Session::from_bytes(&tiff_de_codigos(&d)).unwrap();
    let ajustes = [
        ("light.exposure", 0.7),
        ("wb.temp", 6000.0),
        ("wb.tint", 10.0),
        ("light.highlights", -30.0),
        ("light.shadows", 20.0),
    ];
    let digital = revelar(&s, &con(Interpretation::digital(), &ajustes));
    let diapo = revelar(&s, &con(Interpretation::positive_colour(), &ajustes));
    assert!(digital == diapo, "sin medida, la diapositiva no se revela como el digital");
    let mut cero = Interpretation::positive_colour();
    cero.slide = Some(SlideMeasure { black: [0.0; 3] });
    assert!(revelar(&s, &con(cero, &ajustes)) == digital, "con un velo de cero, tampoco");
}

/// El error de la ficha en la caja conjunta [2⁻⁸, 2⁻⁴) del G lineal de la referencia.
fn error_sombras(d: &Diapositiva, referencia: &[u16], estimado: &[u16], umbral: f64) -> f64 {
    let lin = |v: u16| srgb_decodificar(v as f64 / 65535.0);
    let mut e = Vec::new();
    for i in 0..d.senal.len() {
        if d.zona[i] == Zona::Montura || !(2f64.powi(-8)..2f64.powi(-4)).contains(&lin(referencia[i * 4 + 1])) {
            continue;
        }
        for c in 0..3 {
            let r = lin(referencia[i * 4 + c]);
            if d.senal[i][c] <= umbral || r <= 0.0 {
                continue;
            }
            let x = lin(estimado[i * 4 + c]);
            e.push(if x <= 0.0 { 4.0 } else { (x / r).log2().abs().min(4.0) });
        }
    }
    e.sort_by(|a, b| a.total_cmp(b));
    e[e.len() / 2]
}

/// R4: la diapositiva densa con el velo medido por la sesión y levantada como en la v2 no pasa del error medido + 10 %; y
/// sin restar, el error es el de L (el control: la resta es lo que lo baja). Medir en una zona con imagen es un error.
#[test]
fn r4_la_densa_con_el_velo_restado_y_su_control() {
    let esc = Escaner::ficha(16);
    let d = diapositiva(2.0, &esc, 11);
    let s = Session::from_bytes(&tiff_de_codigos(&d)).unwrap();
    let limpia = Session::from_bytes(&tiff_lineal(&d, |i| d.senal[i])).unwrap();
    let subir = [("light.exposure", 3.5)];
    let referencia = revelar(&limpia, &con(Interpretation::digital(), &subir));
    let medido = s.measure_slide(&con(Interpretation::positive_colour(), &subir), SLIDE_BORDER).unwrap();
    let m = medido.interpretation.slide.unwrap();
    println!("R4: negro medido {:.5} {:.5} {:.5}", m.black[0], m.black[1], m.black[2]);
    let umbral = 3.0 * esc.sigma_lectura;
    let b = error_sombras(&d, &referencia, &revelar(&s, &medido), umbral);
    let sin = error_sombras(&d, &referencia, &revelar(&s, &con(Interpretation::positive_colour(), &subir)), umbral);
    println!("R4: error de las sombras con la resta {b:.4} (≤ {:.4}), sin ella {sin:.4}", ERROR_V2_B * 1.1);
    assert!(b <= ERROR_V2_B * 1.1, "con el velo restado, {b:.4} > {:.4}", ERROR_V2_B * 1.1);
    assert!(sin > 2.0 * b, "sin restar el velo el error debería ser mucho mayor: {sin:.4} frente a {b:.4}");
    // Medir donde hay imagen: la franja del 20 % entra en el cielo.
    let mal = s.measure_slide(&con(Interpretation::positive_colour(), &[]), 0.2);
    match mal {
        Err(e) => assert!(e.to_string().contains("no parece una montura"), "{e}"),
        Ok(d) => panic!("midió el velo sobre la imagen: {:?}", d.interpretation.slide),
    }
    // Y en un documento que no es una diapositiva: lo dice antes de medir.
    let e = s.measure_slide(&con(Interpretation::digital(), &[]), SLIDE_BORDER).unwrap_err().to_string();
    assert!(e.contains("no es una diapositiva"), "{e}");
}

/// El mapa con geometría sale desde G5 (I13.5; antes era un error): cuadra con sus cuentas y la orientación cambia su forma.
/// Lo que pinta cada píxel lo juzga `marca_geometria.rs`. Un documento de 0.1 sigue siendo un error que lo dice.
#[test]
fn el_mapa_sale_con_geometria_y_no_en_el_proceso_1() {
    let d = diapositiva(0.0, &Escaner::ficha(16), 2);
    let s = Session::from_bytes(&tiff_de_codigos(&d)).unwrap();
    let cuadra = |m: &cedar_develop::sesion::CaptureMap, que: &str| {
        assert_eq!(m.counts.iter().sum::<u64>(), (m.width * m.height) as u64, "{que}: las cuentas no suman el mapa");
        assert_eq!(m.codes.len(), (m.width * m.height) as usize, "{que}");
    };
    let recto = s.capture_map(&Document::from(con(Interpretation::positive_colour(), &[])), 256).unwrap();
    for (id, v) in [("geometry.rotate", 5.0), ("crop.angle", 3.0), ("optics.distortion", 20.0)] {
        let g = con(Interpretation::positive_colour(), &[(id, v)]);
        let m = s.capture_map(&Document::from(g), 256).unwrap_or_else(|e| panic!("{id}: {e}"));
        cuadra(&m, id);
    }
    // El viñeteo no mueve píxeles: el mapa sale por el camino de siempre.
    let vin = con(Interpretation::positive_colour(), &[("optics.vignetting", 40.0)]);
    assert!(s.capture_map(&Document::from(vin), 256).is_ok(), "con viñeteo el mapa tiene que salir");
    // La orientación no es un control: llega en el JSON del documento. Girada un cuarto, ancho y alto se cambian.
    let mut j: serde_json::Value =
        serde_json::from_str(&con(Interpretation::positive_colour(), &[]).to_json()).unwrap();
    j["develop"]["orientation"] = serde_json::json!("Rotate90");
    let girada = Develop::from_json(&j.to_string()).unwrap();
    assert_ne!(girada.develop.orientation, Develop::neutral().develop.orientation, "el montaje no giró");
    let m = s.capture_map(&Document::from(girada), 256).unwrap();
    cuadra(&m, "orientación");
    assert_eq!((m.width, m.height), (recto.height, recto.width), "orientación: girada, ancho y alto se cambian");
    let v1: Document = Document::from_json(r#"{"schema":1,"ops":[]}"#).unwrap();
    assert!(s.capture_map(&v1, 256).unwrap_err().to_string().contains("proceso 2"));
}

/// Los bloques del mapa reducido: arriba manda un solo píxel del original en el máximo; abajo, más de la mitad con un
/// canal en 0. Lo
/// esperado se cuenta aquí, bloque a bloque, desde los códigos del original.
#[test]
fn el_mapa_reducido_cuenta_cada_bloque_como_dice() {
    let bloques = |w: usize, h: usize, rw: usize, rh: usize| {
        (0..rw * rh).map(move |r| {
            let (rx, ry) = (r % rw, r / rw);
            let xs = rx * w / rw..((rx + 1) * w / rw).max(rx * w / rw + 1);
            let ys = ry * h / rh..((ry + 1) * h / rh).max(ry * h / rh + 1);
            ys.flat_map(move |y| xs.clone().map(move |x| y * w + x)).collect::<Vec<_>>()
        })
    };
    // Arriba: la del cielo recortado.
    let d = diapositiva(0.0, &Escaner { fondo: 1.6, ..Escaner::ficha(16) }, 5);
    let s = Session::from_bytes(&tiff_de_codigos(&d)).unwrap();
    let m = s.capture_map(&Document::from(con(Interpretation::positive_colour(), &[])), 256).unwrap();
    let (rw, rh) = (m.width as usize, m.height as usize);
    assert!(rw < d.w && rh < d.h);
    let mut mezclados = 0;
    for (r, b) in bloques(d.w, d.h, rw, rh).enumerate() {
        let n = b.iter().filter(|&&i| d.codigo[i].contains(&d.maximo)).count();
        mezclados += (n > 0 && n < b.len()) as usize;
        assert_eq!(m.codes[r] == capture::SOURCE_HIGH, n > 0, "bloque {r}: {n} de {} en el máximo", b.len());
    }
    assert!(mezclados > 50, "el montaje necesita bloques a medias: {mezclados}");
    // Abajo: la densa sin ruido a 8 bits.
    let esc =
        Escaner { negro: [0.0; 3], parasita: 0.0, sigma_lectura: 0.0, fotones: 0.0, fondo: 0.2, ..Escaner::ficha(8) };
    let d = diapositiva(2.0, &esc, 1);
    let v: Vec<u8> = d.codigo.iter().flat_map(|q| [q[0] as u8, q[1] as u8, q[2] as u8, 255]).collect();
    let buf = RenderBuffer { width: d.w as u32, height: d.h as u32, channels: 4, data: RenderData::U8(v) };
    let s = Session::from_bytes(&encode(&buf, &srgb_profile(), ExportFormat::Tiff8).unwrap()).unwrap();
    let m = s.capture_map(&Document::from(con(Interpretation::positive_colour(), &[])), 256).unwrap();
    let (mut minoria, mut mayoria) = (0, 0);
    for (r, b) in bloques(d.w, d.h, m.width as usize, m.height as usize).enumerate() {
        let n = b.iter().filter(|&&i| d.codigo[i].contains(&0)).count();
        minoria += (n > 0 && 2 * n <= b.len()) as usize;
        mayoria += (2 * n > b.len() && n < b.len()) as usize;
        assert_eq!(m.codes[r] == capture::SOURCE_LOW, 2 * n > b.len(), "bloque {r}: {n} de {} en 0", b.len());
    }
    assert!(minoria > 20 && mayoria > 20, "el montaje necesita las dos clases de bloque: {minoria}, {mayoria}");
}

fn uniforme(ancho: usize, alto: usize, f: impl Fn(usize, usize) -> f64) -> Session {
    let q = |x: f64| (srgb_codificar(x) * 65535.0).round() as u16;
    let v: Vec<u16> = (0..ancho * alto)
        .flat_map(|i| {
            let c = q(f(i % ancho, i / ancho));
            [c, c, c, u16::MAX]
        })
        .collect();
    let buf = RenderBuffer { width: ancho as u32, height: alto as u32, channels: 4, data: RenderData::U16(v) };
    Session::from_bytes(&encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap()).unwrap()
}

/// Las dos negativas de la medida, cada una sola: una franja oscura pero no uniforme (media bajo el tope, apertura
/// grande) y una uniforme pero clara. Y una montura de verdad, oscura y uniforme, que sí se mide, con su valor.
#[test]
fn la_medida_rechaza_cada_franja_que_no_es_montura() {
    let diapo = con(Interpretation::positive_colour(), &[]);
    let mitades = uniforme(200, 200, |x, _| if x < 100 { 0.002 } else { 0.04 });
    let e = mitades.measure_slide(&diapo, SLIDE_BORDER).unwrap_err().to_string();
    assert!(e.contains("no parece una montura"), "oscura y no uniforme: {e}");
    let clara = uniforme(200, 200, |_, _| 0.2);
    let e = clara.measure_slide(&diapo, SLIDE_BORDER).unwrap_err().to_string();
    assert!(e.contains("no parece una montura"), "uniforme y clara: {e}");
    let montura = uniforme(200, 200, |x, y| if (20..180).contains(&x) && (20..180).contains(&y) { 0.5 } else { 0.003 });
    let m = montura.measure_slide(&diapo, SLIDE_BORDER).unwrap().interpretation.slide.unwrap();
    for c in m.black {
        assert!((c - 0.003).abs() < 2e-4, "el negro medido {c} no es el de la montura (0,003)");
    }
}

/// Lo que el revelado lleva a 0 sin que el original lo tenga en 0 es recortado por el revelado, abajo: lo marcado es
/// justo lo que tiene un canal en 0 (y ninguno en 255) en la vista de 8 bits, con los negros hundidos y sin hundir.
#[test]
fn lo_que_el_revelado_hunde_se_marca_como_suyo() {
    let d = diapositiva(0.0, &Escaner::ficha(16), 4);
    let s = Session::from_bytes(&tiff_de_codigos(&d)).unwrap();
    // Exposición y negros al mínimo no llegan a 0 (el mínimo queda en el código 40, medido); con la curva y la neblina, sí.
    let hundir = con(
        Interpretation::positive_colour(),
        &[("light.exposure", -5.0), ("light.blacks", -100.0), ("curve.shadows", -100.0), ("effects.dehaze", 100.0)],
    );
    let mut cuentas = Vec::new();
    for d in [&hundir, &con(Interpretation::positive_colour(), &[])] {
        let m = mapa(&s, d);
        let v = revelar8(&s, d);
        // A 16 bits con velo, el ruido deja algún canal en 0 en unos pocos píxeles (4, medido): son del original.
        assert!(m.counts[capture::SOURCE_LOW as usize] < 100, "{:?}", m.counts);
        let mut borde = 0;
        for (i, &c) in m.codes.iter().enumerate() {
            let p = &v[i * 4..i * 4 + 3];
            borde += (p.iter().min() == Some(&1)) as usize;
            if c == capture::SOURCE_LOW || c == capture::SOURCE_HIGH {
                continue;
            }
            let hundido = p.contains(&0) && !p.contains(&255);
            assert_eq!(c == capture::RENDER_LOW, hundido, "píxel {i}: código {c}, vista {p:?}");
        }
        cuentas.push((m.counts[capture::RENDER_LOW as usize], borde));
    }
    // El montaje: con los negros hundidos, muchos y con borde (canales en 1); sin hundir, casi ninguno (1, medido).
    let [(hundidos, borde), (neutros, _)] = cuentas[..] else { unreachable!() };
    assert!(hundidos > 10_000 && borde > 100, "el montaje necesita sombras hundidas: {hundidos}, borde {borde}");
    assert!(neutros < 100, "sin hundir: {neutros}");
}

/// Dos medidas distintas en la misma sesión: cada render usa la suya, igual que una sesión nueva con esa medida.
#[test]
fn cada_medida_del_velo_se_aplica_aunque_haya_otra_antes() {
    let d = diapositiva(2.0, &Escaner::ficha(16), 9);
    let bytes = tiff_de_codigos(&d);
    let s = Session::from_bytes(&bytes).unwrap();
    let con_velo = |b: f64| {
        let mut i = Interpretation::positive_colour();
        i.slide = Some(SlideMeasure { black: [b, b, b * 1.5] });
        con(i, &[("light.exposure", 3.0)])
    };
    let primera = revelar(&s, &con_velo(0.004));
    let segunda = revelar(&s, &con_velo(0.002));
    assert!(primera != segunda, "dos velos distintos dieron el mismo render");
    let nueva = Session::from_bytes(&bytes).unwrap();
    assert!(segunda == revelar(&nueva, &con_velo(0.002)), "la segunda medida no es la de una sesión nueva");
    assert!(primera == revelar(&s, &con_velo(0.004)), "volver a la primera no da lo mismo");
}
