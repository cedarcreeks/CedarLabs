//! El técnico de laboratorio (T060, DT086) contra su respuesta conocida: un negativo sintético, con su base, su escena y lo que
//! le sobra o le falta puestos a mano. Lo medido con película y copias de verdad está en `docs/RESEARCH.md`.

use std::sync::atomic::AtomicBool;

use cedar_develop::tecnico::{Juicio, PRESET};
use cedar_develop::{DEFAULT_BORDER, Develop, Document, Interpretation, Session};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_linear_profile;
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use lightcraft_geom::Rect;

const W: usize = 480;
const H: usize = 720;
const BASE: [f64; 3] = [0.40, 0.147, 0.062];
/// Lo que sube cada canal de la película por cada paso de luz.
const PASO: [f64; 3] = [0.161, 0.196, 0.226];

/// Un negativo por hacer: lo que se le cambia a uno sano.
#[derive(Clone, Copy)]
struct Negativo {
    /// Pasos de más o de menos al disparar.
    pasos: f64,
    /// Los pasos sobre el pie de la película de lo más oscuro de la escena: por debajo de medio, las sombras se aplastan.
    suelo: f64,
    /// Lo que sube la densidad de cada canal en toda la foto: una luz de color.
    luz: [f64; 3],
    /// El borde de película sin exponer, en píxeles.
    borde: usize,
    /// Una franja de luz desnuda y otra de montura por fuera, en píxeles.
    fuera: usize,
    /// Arriba, en vez del borde, una franja de tantos píxeles y esta luz pegada a la foto: la montura o ninguna película.
    arriba: Option<(usize, f64)>,
}

const SANO: Negativo = Negativo { pasos: 0.0, suelo: 0.3, luz: [0.0; 3], borde: 30, fuera: 0, arriba: None };

impl Negativo {
    /// La escena: cuadros grises del suelo a 8 pasos sobre el pie de la película, con un tercio de ellos de color.
    fn escaneo(self) -> Session {
        let mut azar = 0x9e37_79b9_7f4a_7c15u64;
        let mut suerte = move || {
            azar ^= azar << 13;
            azar ^= azar >> 7;
            azar ^= azar << 17;
            (azar >> 11) as f64 / (1u64 << 53) as f64
        };
        let cuadros: Vec<[f64; 3]> = (0..96)
            .map(|i| {
                let luz = self.suelo + (8.0 - self.suelo) * i as f64 / 95.0;
                let tinte = if i % 3 == 0 { [0, 1, 2].map(|_| suerte() - 0.5) } else { [0.0; 3] };
                [0, 1, 2].map(|c| luz + tinte[c])
            })
            .collect();
        let mut v = Vec::with_capacity(W * H * 4);
        for y in 0..H {
            for x in 0..W {
                let b = self.fuera + self.borde;
                let grano = (suerte() - 0.5) * 0.02;
                let luz = if let Some((_, luz)) = self.arriba.filter(|(alto, _)| y < *alto) {
                    [luz; 3]
                } else if y < self.fuera / 2 {
                    [1e-4; 3]
                } else if y < self.fuera {
                    [0.9; 3]
                } else if x < b || y < b || x >= W - b || y >= H - b {
                    BASE.map(|l| l * 10f64.powf(-grano))
                } else {
                    let c = &cuadros[(((x - b) * 8 / (W - 2 * b)) * 37 + ((y - b) * 12 / (H - 2 * b)) * 8) % 96];
                    [0, 1, 2].map(|k| {
                        // Por debajo de medio paso ya no queda nada: el pie de la curva.
                        let pasos = 0.5 * ((c[k] + self.pasos) / 0.5).exp().ln_1p();
                        BASE[k] * 10f64.powf(-(PASO[k] * pasos + self.luz[k] + grano))
                    })
                };
                v.extend(luz.map(|l| (65535.0 * l).round() as u16));
                v.push(u16::MAX);
            }
        }
        let b = RenderBuffer { width: W as u32, height: H as u32, channels: 4, data: RenderData::U16(v) };
        Session::from_bytes(&encode(&b, &srgb_linear_profile(), ExportFormat::Tiff16).unwrap()).unwrap()
    }
}

fn medido(s: &Session) -> Develop {
    let d = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    s.measure_negative(&d, DEFAULT_BORDER).unwrap()
}

fn tiene(j: &Juicio, id: &str) -> bool {
    j.hallazgos.iter().any(|h| h.id == id)
}

fn dice(j: &Juicio) -> String {
    j.hallazgos.iter().map(|h| format!("{}: {}", h.titulo, h.detalle)).collect::<Vec<_>>().join(" · ")
}

/// El centro de la vista, de 0 a 255 y en RGB.
fn vista(s: &Session, d: &Develop) -> Vec<[f64; 3]> {
    let r = RenderRequest { max_side: 180, bits: 16, clip_overlay: false };
    let r = s.render(&Document::from(d.clone()), r, &AtomicBool::new(false)).unwrap();
    let (w, h) = (r.buffer.width as usize, r.buffer.height as usize);
    let RenderData::U16(v) = r.buffer.data else { panic!("16 bits") };
    let p = v.as_chunks::<4>().0;
    let dentro = |y: usize| (w / 6..w - w / 6).map(move |x| p[y * w + x]);
    (h / 6..h - h / 6).flat_map(dentro).map(|p| [0, 1, 2].map(|c| p[c] as f64 / 257.0)).collect()
}

/// Lo que se separan dos vistas, de media, de 0 a 255.
fn separa(a: &[[f64; 3]], b: &[[f64; 3]]) -> f64 {
    let suma: f64 = a.iter().zip(b).map(|(a, b)| (0..3).map(|c| (a[c] - b[c]).abs()).sum::<f64>()).sum();
    suma / (3 * a.len()) as f64
}

#[test]
fn ve_la_base_en_el_borde_con_montura_y_luz_alrededor() {
    let recortes = [Rect::new(0.0, 0.0, 1.0, 1.0), Rect::new(0.2, 0.2, 0.8, 0.8)];
    for (fuera, recorte) in [0, 30].into_iter().flat_map(|f| recortes.map(|r| (f, r))) {
        let s = Negativo { fuera, ..SANO }.escaneo();
        let mut d = medido(&s);
        d.develop.crop.geometry.rect = recorte;
        let l = s.read_negative(&d).unwrap();
        for (c, b) in BASE.iter().enumerate() {
            let lejos = (l.base[c] / b).log10().abs();
            assert!(lejos < 0.01, "fuera {fuera}, {recorte:?}: la base del canal {c} se va {lejos:.3}");
        }
        assert!(l.negro[1] > 0.08, "queda borde dentro de la foto: {l:?}");
        assert!(l.blanco[1] < 1.65, "queda montura dentro de la foto: {l:?}");
    }
}

#[test]
fn quita_lo_que_no_es_pelicula_tambien_pegado_a_la_foto() {
    let suya = SANO.escaneo();
    let suya = suya.read_negative(&medido(&suya)).unwrap();
    // 60 píxeles: más de lo que se sigue un filo torcido, que también quita lo que deja pasar tanta luz como la base
    for luz in [0.9, 1e-4] {
        let s = Negativo { arriba: Some((60, luz)), ..SANO }.escaneo();
        let l = s.read_negative(&medido(&s)).unwrap();
        assert!(l.foto[1] >= 60.0 / 720.0, "con {luz} arriba, la foto empieza en {}", l.foto[1]);
        for (a, b) in [(l.negro, suya.negro), (l.blanco, suya.blanco), (l.media, suya.media)] {
            assert!((a[1] - b[1]).abs() < 0.08, "con {luz} arriba se lee {a:?} y sin nada {b:?}");
        }
    }
}

#[test]
fn sin_borde_lo_dice_y_con_la_base_elegida_sigue() {
    let s = Negativo { borde: 0, ..SANO }.escaneo();
    let d = medido(&s);
    let e = s.judge_negative(&d).unwrap_err().to_string();
    assert!(e.contains("no se ve la base"), "{e}");
    assert!(s.with_lab_print(&d).is_err());
    let mut con = d.with_negative_advanced(true).unwrap();
    con.interpretation.negative.as_mut().unwrap().base = Some(BASE);
    assert_eq!(s.read_negative(&con).unwrap().base, BASE);
    // en «Simple» la conversión no usa la base elegida, y el juicio tampoco
    let simple = con.with_negative_advanced(false).unwrap();
    assert_eq!(simple.interpretation.negative.as_ref().unwrap().base, Some(BASE));
    assert!(s.read_negative(&simple).is_err());
    let copia = s.with_lab_print(&con).unwrap();
    let j = s.judge_negative(&copia).unwrap();
    assert!(!j.propone, "la copia hecha con la base elegida se vuelve a corregir: {}", dice(&j));
}

#[test]
fn con_mas_luz_sale_la_misma_copia() {
    // Con las sombras fuera del pie de la película, más exposición sólo suma densidad y la copia no se mueve. Con sombras en el
    // pie se separan al salir de él, y eso ya es otra foto: hasta 6, el tope de la ficha (J3).
    for (suelo, tope) in [(1.5, 1.5), (0.3, 6.0)] {
        let copia = |pasos| {
            let s = Negativo { pasos, suelo, ..SANO }.escaneo();
            vista(&s, &s.with_lab_print(&medido(&s)).unwrap())
        };
        let sana = copia(0.0);
        for pasos in [1.0, 2.0, 3.0] {
            let e = separa(&sana, &copia(pasos));
            println!("suelo {suelo}, {pasos} pasos de más: {e:.2}");
            assert!(e < tope, "suelo {suelo}: con {pasos} pasos de más la copia se separa {e:.1}");
        }
    }
}

#[test]
fn quita_la_mayor_parte_de_una_luz_de_color() {
    // La escena entera, con más densidad en un canal: sale de ese color si no se corrige. Se mira en los grises medios, los que
    // salen a media luz en la copia sin dominante: el blanco lo arregla cualquiera.
    let copia = |s: &Session| vista(s, &s.with_lab_print(&medido(s)).unwrap());
    let sano = SANO.escaneo();
    let neutra = copia(&sano);
    let medios: Vec<usize> = (0..neutra.len()).filter(|i| (95.0..150.0).contains(&neutra[*i][1])).collect();
    assert!(medios.len() > neutra.len() / 20, "la escena no tiene grises medios");
    let sobra = |v: &[[f64; 3]], c: usize| {
        medios.iter().map(|&i| (v[i][c] - v[i][1]) - (neutra[i][c] - neutra[i][1])).sum::<f64>() / medios.len() as f64
    };
    let sin_corregir = sano.with_lab_print(&medido(&sano)).unwrap();
    for (canal, parte) in [(0, 0.35), (2, 0.55)] {
        let mut luz = [0.0; 3];
        luz[canal] = 0.12;
        let s = Negativo { luz, ..SANO }.escaneo();
        let (habia, queda) = (sobra(&vista(&s, &sin_corregir), canal), sobra(&copia(&s), canal));
        println!("canal {canal}: de {habia:.1} quedan {queda:.1}");
        assert!(habia > 15.0, "la prueba no tiene dominante: {habia:.1}");
        assert!(queda.abs() < parte * habia, "canal {canal}: de {habia:.1} quedan {queda:.1}");
    }
}

#[test]
fn dice_lo_que_le_pasa_a_la_pelicula() {
    let juicio = |pasos| {
        let s = Negativo { pasos, ..SANO }.escaneo();
        s.judge_negative(&medido(&s)).unwrap()
    };
    let sano = juicio(0.0);
    for id in ["denso", "fino", "vacio"] {
        assert!(!tiene(&sano, id), "un negativo sano sale {id}: {}", dice(&sano));
    }
    let denso = juicio(3.0);
    assert!(tiene(&denso, "denso") && !tiene(&denso, "fino"), "{}", dice(&denso));
    let fino = juicio(-3.0);
    assert!(tiene(&fino, "fino") && tiene(&fino, "vacio") && !tiene(&fino, "denso"), "{}", dice(&fino));
    let vacio = fino.hallazgos.iter().find(|h| h.id == "vacio").unwrap();
    assert!(!vacio.arregla, "se promete arreglar lo que no está en la película");
}

#[test]
fn dice_como_sale_la_foto_de_ahora() {
    let s = Negativo { suelo: 1.5, ..SANO }.escaneo();
    let copia = s.with_lab_print(&medido(&s)).unwrap();
    let mueve = |f: &dyn Fn(&mut lightcraft_develop::Negative)| {
        let mut d = copia.clone();
        f(d.interpretation.negative.as_mut().unwrap());
        s.judge_negative(&d).unwrap()
    };
    let titulos = |j: &Juicio| j.hallazgos.iter().map(|h| h.titulo.clone()).collect::<Vec<_>>();
    assert_eq!(titulos(&mueve(&|_| ())), Vec::<String>::new());
    let mas = mueve(&|n| n.exposure = 1.0);
    assert!(titulos(&mas).contains(&"Sale clara".into()), "{}", dice(&mas));
    let menos = mueve(&|n| n.exposure = -1.0);
    assert!(titulos(&menos).contains(&"Sale oscura".into()), "{}", dice(&menos));
    let duro = mueve(&|n| n.contrast = 40.0);
    assert!(titulos(&duro).contains(&"Le sobra contraste".into()), "{}", dice(&duro));
    let blando = mueve(&|n| n.contrast = -40.0);
    assert!(titulos(&blando).contains(&"Le falta contraste".into()), "{}", dice(&blando));
    // Un canal que sube, cada uno por su lado: el nombre del color es el de la luz que sobra.
    for (canal, sube, color) in [(2, 1.3, "azulada"), (2, 0.75, "amarill"), (1, 1.3, "verdosa"), (1, 0.75, "magenta")] {
        let j = mueve(&|n| n.measured.as_mut().unwrap().balance[canal] /= sube);
        let t = titulos(&j).join(" ");
        assert!(t.contains(color), "canal {canal} × {sube}: se esperaba «{color}» y dice «{t}»");
        assert!(j.propone);
    }
}

#[test]
fn dice_lo_quemado_y_lo_empastado_de_la_foto_y_no_de_su_marco() {
    // Con montura negra, luz desnuda y borde alrededor: nada de eso es la foto. La escena, sin sombras en el pie de la película,
    // que en la copia sí son negras.
    let s = Negativo { fuera: 30, suelo: 1.5, ..SANO }.escaneo();
    let copia = s.with_lab_print(&medido(&s)).unwrap();
    let j = s.judge_negative(&copia).unwrap();
    assert!(!tiene(&j, "quemado") && !tiene(&j, "empastado"), "cuenta el marco: {}", dice(&j));
    let foto = j.lectura.foto;
    for (v, real) in foto.iter().zip([60.0 / 480.0, 60.0 / 720.0, 420.0 / 480.0, 660.0 / 720.0]) {
        assert!((v - real).abs() < 0.035, "la foto está en {foto:?}");
    }
    for (pasos, id) in [(3.0, "quemado"), (-3.0, "empastado")] {
        let mut d = copia.clone();
        d.interpretation.negative.as_mut().unwrap().exposure = pasos;
        let j = s.judge_negative(&d).unwrap();
        let h = j.hallazgos.iter().find(|h| h.id == id).unwrap_or_else(|| panic!("{pasos}: {}", dice(&j)));
        assert!(h.arregla && h.detalle.contains("con la corrección, el 0 %"), "{}", h.detalle);
    }
}

#[test]
fn aplicada_no_propone_nada_mas_y_repetirla_no_cambia_nada() {
    for s in [SANO, Negativo { pasos: 2.5, luz: [0.1, 0.0, 0.0], ..SANO }, Negativo { pasos: -2.0, ..SANO }] {
        let s = s.escaneo();
        for angulo in [0.0, 2.0] {
            let mut d = medido(&s);
            d.develop.crop.geometry.rect = Rect::new(0.15, 0.15, 0.85, 0.85);
            d.develop.crop.geometry.angle = angulo;
            let copia = s.with_lab_print(&d).unwrap();
            let j = s.judge_negative(&copia).unwrap();
            assert!(!j.propone && !j.preset, "{}", dice(&j));
            assert_eq!(s.with_lab_print(&copia).unwrap(), copia);
            assert_eq!(copia.develop.crop, d.develop.crop, "la copia no toca el encuadre");
        }
    }
}

#[test]
fn deja_lo_que_eligio_la_persona_y_pone_el_preset_solo_sin_aspecto() {
    let s = SANO.escaneo();
    let d = medido(&s);
    let con_preset = s.with_lab_print(&d).unwrap();
    assert_eq!(con_preset.develop, d.with_preset(PRESET, 100.0).unwrap().develop);

    // Un encuadre y un retoque no son un aspecto; un preset o una luz movida, sí.
    let mut recortada = d.clone();
    recortada.develop.crop.geometry.rect = Rect::new(0.1, 0.1, 0.9, 0.9);
    assert!(recortada.sin_aspecto());
    let mut con_aspecto = d.with_preset("cl.eggers", 100.0).unwrap();
    assert!(!con_aspecto.sin_aspecto());
    {
        let n = con_aspecto.interpretation.negative.as_mut().unwrap();
        (n.advanced, n.tone, n.exposure, n.temp, n.gray) = (true, "lab_hard".into(), 1.5, 20.0, Some([0.2; 3]));
    }
    let j = s.judge_negative(&con_aspecto).unwrap();
    assert!(j.propone && !j.preset);
    let copia = s.with_lab_print(&con_aspecto).unwrap();
    assert_eq!(copia.develop, con_aspecto.develop, "la copia cambió el aspecto elegido");
    let n = copia.interpretation.negative.as_ref().unwrap();
    assert_eq!((n.advanced, n.tone.as_str(), n.exposure, n.temp, n.gray), (true, "lab_hard", 0.0, 0.0, None));
}

#[test]
fn solo_en_un_negativo_color() {
    let s = SANO.escaneo();
    for i in [Interpretation::negative_bw(), Interpretation::positive_colour()] {
        let d = Develop::neutral().with_interpretation(i).unwrap();
        for e in [s.judge_negative(&d).err(), s.with_lab_print(&d).err()] {
            assert!(e.unwrap().to_string().contains("negativo color"));
        }
    }
    let mut minimo = medido(&s);
    minimo.develop.crop.geometry.rect = Rect::new(0.5, 0.5, 0.52, 0.52);
    assert!(s.judge_negative(&minimo).unwrap_err().to_string().contains("demasiado pequeño"));
}
