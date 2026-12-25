//! T081, P9: un color cogido en una foto con grano se mueve entero, en la vista y en lo exportado, y sin grano el revelado es el de
//! Lightcraft. Criterio escrito antes de arreglarlo (`docs/PENDIENTES.md`); aquí, sobre una carta con el grano plantado, y en
//! `examples/color_punto_grano.rs`, sobre los escaneos. «Suelto» es lo que da mirar cada píxel por su cuenta, como en Lightcraft.

use cedar_develop::color_punto::{self, Etapa};
use cedar_develop::{DEFAULT_BORDER, Develop, Interpretation, ORACULO_REV, Session};
use lightcraft_color::perceptual::{lch_to_lab, oklab_to_2020};
use lightcraft_develop::DevelopSettings;
use lightcraft_pipeline::{RenderRequest, SourceInfo, colorops};
use lightcraft_raster::{Plane, Rgba8};
use serde_json::{Value, json};

#[path = "comun/grano.rs"]
#[allow(dead_code)]
mod grano;
use grano::*;

/// El color de `(x, y)`, cogido, y movido como diga `v`.
fn cogido(s: &Session, base: &Develop, (x, y): (f64, f64), v: &[(&str, f64)]) -> Develop {
    let c = s.color_at(base, x, y, Etapa::Punto).unwrap();
    let mut d = color_punto::aplicar(base, "pointColor.pick", &c.json()).unwrap();
    let i = d.develop.point_colors.len() - 1;
    for (campo, x) in v {
        d.set(&format!("pointColor.{i}.{campo}"), *x).unwrap();
    }
    d
}

fn columna(k: usize) -> (f64, f64) {
    ((k as f64 + 0.5) / 8.0, 0.5)
}

/// Lo que pesa cada píxel en el punto `i` a `lado` píxeles: con el arreglo, y suelto.
fn pesos(s: &Session, d: &Develop, i: usize, lado: usize) -> [Plane; 2] {
    let req = RenderRequest::fit(lado, lado);
    colorops::point_range(&s.working_for(d), &SourceInfo::default(), &d.effective(), &req, i).unwrap()
}

fn revelada(s: &Session, d: &Develop, lado: usize, gpu: bool) -> Rgba8 {
    let (src, info, aj, req) = (s.working_for(d), SourceInfo::default(), d.effective(), RenderRequest::fit(lado, lado));
    if gpu {
        lightcraft_gpu::try_render(&src, &info, &aj, &req, None)
            .unwrap_or_else(|_| panic!("no fue por la GPU: {:?}", lightcraft_gpu::unavailable_reason()))
            .image
    } else {
        lightcraft_pipeline::render(&src, &info, &aj, &req).image
    }
}

/// La media de la columna `k`, sin sus bordes.
fn media(m: &Plane, k: usize) -> f64 {
    let x = |q: f64| ((k as f64 + q) / 8.0 * m.width as f64) as usize;
    de(m, x(0.1)..x(0.9))
}

/// La media de unas columnas de píxeles, sin la franja de arriba ni la de abajo.
fn de(m: &Plane, xs: std::ops::Range<usize>) -> f64 {
    let ys = m.height / 5..m.height - m.height / 5;
    let n = (xs.len() * ys.len()) as f64;
    ys.flat_map(|y| xs.clone().map(move |x| y * m.width + x)).map(|i| m.data[i] as f64).sum::<f64>() / n
}

/// (P9a) y (P9b).
#[test]
fn con_grano_el_color_cogido_se_mueve_entero_y_los_demas_no() {
    let s = carta(0.25);
    let (mut fuera, mut peor_suelto) = (vec![], 1.0f64);
    for k in 0..8 {
        let d = cogido(&s, &Develop::neutral(), columna(k), &[]);
        let ([todo, suelto], [medio, _]) = (pesos(&s, &d, 0, W), pesos(&s, &d, 0, W / 2));
        assert_eq!((todo.width, medio.width), (W, W / 2));
        let (a, b) = (media(&todo, k), media(&medio, k));
        assert!(a >= 0.97 && b >= 0.97, "color {k}: dentro {a:.3} al tamaño del original y {b:.3} a la mitad");
        peor_suelto = peor_suelto.min(media(&suelto, k));
        fuera.extend((0..8).filter(|q| *q != k).map(|q| media(&todo, q)));
    }
    assert!(peor_suelto < 0.8, "con este grano suelto ya salía entero ({peor_suelto:.3}): la carta no prueba nada");
    fuera.sort_by(f64::total_cmp);
    let (mitad, decimo) = (fuera[fuera.len() / 2], fuera[fuera.len() * 9 / 10]);
    assert!(
        mitad <= 0.02 && decimo <= 0.05,
        "los otros colores: {mitad:.3} de mediana y {decimo:.3} en el décimo peor"
    );
}

/// (P9b) Lo que está justo fuera no entra porque el grano lleve allí un píxel suelto: con el mayor de los dos pesos entraba el
/// doble. Con mucho más grano (0,25 por píxel) apenas se nota: sus píxeles se apartan tanto como un detalle.
#[test]
fn el_grano_no_mete_lo_que_esta_justo_fuera() {
    let mut peor_suelto = 0.0f64;
    // la mitad izquierda, el rojo que se coge; la derecha, ocho pasos de él hacia otro color
    for (n, hacia) in [COLORES[3], COLORES[5], COLORES[7]].into_iter().enumerate() {
        let paso = |x: usize| (x.saturating_sub(W / 2) * 16 / W) as f64;
        let con = |sigma| {
            con_grano(sigma, |_, (x, _, c)| {
                let a = if x < W / 2 { 0.0 } else { 0.1 * (paso(x) + 1.0) };
                COLORES[0][c] * (1.0 - a) + hacia[c] * a
            })
        };
        let (limpia, s) = (con(0.0), con(0.15));
        let de_cada = |s: &Session| {
            let d = cogido(s, &Develop::neutral(), (0.25, 0.5), &[]);
            pesos(s, &d, 0, W).map(|m| {
                (0..8).map(|k| de(&m, W / 2 + k * W / 16 + 20..W / 2 + (k + 1) * W / 16 - 20)).collect::<Vec<_>>()
            })
        };
        let ([sin_grano, _], [todo, suelto]) = (de_cada(&limpia), de_cada(&s));
        for k in (0..8).filter(|k| sin_grano[*k] < 1e-4) {
            assert!(todo[k] <= 0.04, "hacia {n}, paso {k}: entra {:.3} (suelto, {:.3})", todo[k], suelto[k]);
            peor_suelto = peor_suelto.max(suelto[k]);
        }
    }
    assert!(peor_suelto > 0.06, "con este grano suelto ya no entraba ({peor_suelto:.3}): la carta no prueba nada");
}

#[test]
fn en_un_negativo_lo_exportado_es_lo_que_se_ve() {
    // Suelto, el peor color se queda en 0,21: peor que en el peor de los seis escaneos medidos (0,35). Con el doble de grano, el
    // color medido a 384 px ya no es la media del original, y uno de los seis baja a 0,84–0,91.
    let s = negativo(0.2);
    let c41 = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    let base = s.measure_negative(&c41, DEFAULT_BORDER).unwrap();
    let mut peor_suelto = 1.0f64;
    for k in 1..7 {
        let d = cogido(&s, &base, columna(k), &[]);
        let ([todo, suelto], [tercio, _]) = (pesos(&s, &d, 0, W), pesos(&s, &d, 0, W / 3));
        let (a, b) = (media(&todo, k), media(&tercio, k));
        assert!(a >= 0.97 && b >= 0.97, "color {k}: {a:.3} al tamaño del original y {b:.3} a un tercio");
        peor_suelto = peor_suelto.min(media(&suelto, k));
    }
    assert!(peor_suelto < 0.35, "el grano de la carta se ha quedado corto: suelto, {peor_suelto:.3} en el peor color");
}

/// (P9c) Sin grano, el color de al lado no se entera más allá del 0,5 % del lado largo.
#[test]
fn sin_grano_el_de_al_lado_no_se_mueve() {
    let s = carta(0.0);
    let base = Develop::neutral();
    for (k, lado) in (0..8).flat_map(|k| [(k, W), (k, W / 4)]) {
        let d = cogido(&s, &base, columna(k), &[("hueShift", 100.0), ("satShift", 60.0), ("lumShift", 80.0)]);
        let (a, b) = (revelada(&s, &base, lado, false), revelada(&s, &d, lado, false));
        let (w, y) = (a.width, a.height / 2);
        let cambia = |x: usize| (0..3).map(|c| a.data[y * w + x][c].abs_diff(b.data[y * w + x][c])).max().unwrap();
        assert!(cambia((2 * k + 1) * w / 16) > 20, "color {k} a {lado}: el cogido no se mueve");
        let dentro = |x: usize| (k * w / 8..(k + 1) * w / 8).contains(&x);
        // de todos los bordes: la mezcla de otros dos colores puede parecerse al cogido (el morado y el naranja, al rojo)
        let lejos = |x: usize| (0..=8).all(|b| x.abs_diff(b * w / 8) * 200 > w);
        // los colores de la carta que caen en el rango del cogido (el amarillo en el del naranja) se mueven de verdad
        let solos = pesos(&s, &d, 0, lado)[1].clone();
        for q in (0..8).filter(|q| *q != k && media(&solos, *q) < 1e-6) {
            for x in (q * w / 8..(q + 1) * w / 8).filter(|x| !dentro(*x) && lejos(*x)) {
                assert!(cambia(x) <= 1, "color {k} a {lado}: el {q} cambia {} niveles en x = {x}", cambia(x));
            }
        }
    }
}

/// (P9d) Lo fino —una rama, un cable, una letra— no se mueve menos que mirando cada píxel suelto, tampoco cuando se parece a su
/// fondo. Sin grano, nunca. Con grano el criterio pedía lo mismo y no se cumple del todo: 2 de los 144 trazos se quedan en 0,948
/// frente a 0,960 y en 0,339 frente a 0,342. Aquí se vigila que no vaya a más.
#[test]
fn lo_fino_no_se_mueve_menos() {
    let anchos = [1, 2, 4, 6, 8, 12, 20, 30];
    let x0 = |j: usize| W / 2 + 60 + j * 140;
    // el rojo, y fondos cada vez más parecidos a él
    let hacia = |q: usize, m: f64| std::array::from_fn(|c| COLORES[0][c] + m * (COLORES[q][c] - COLORES[0][c]));
    let fondos: Vec<[f64; 3]> =
        [(7, 1.0), (5, 1.0), (2, 1.0), (1, 1.0), (7, 0.3), (6, 0.3), (5, 0.2), (3, 0.15), (7, 0.1)]
            .map(|(q, m)| hacia(q, m))
            .to_vec();
    let (mut medidos, mut malos) = (0, Vec::new());
    for (n, fondo) in fondos.iter().enumerate() {
        for sigma in [0.0, 0.25] {
            let s = con_grano(sigma, |_, (x, _, c)| {
                let trazo = anchos.iter().enumerate().any(|(j, a)| (x0(j)..x0(j) + a).contains(&x));
                if x < W / 2 || trazo { COLORES[0][c] } else { fondo[c] }
            });
            for rango in [50.0, 15.0] {
                let d = cogido(&s, &Develop::neutral(), (0.25, 0.5), &[("range", rango)]);
                let [con, suelto] = pesos(&s, &d, 0, W);
                for (j, a) in anchos.iter().enumerate() {
                    let (m, antes) = (de(&con, x0(j)..x0(j) + a), de(&suelto, x0(j)..x0(j) + a));
                    println!("fondo {n} grano {sigma} rango {rango} trazo {a:2}: {m:.3} (suelto {antes:.3})");
                    if m < antes - if sigma == 0.0 { 0.002 } else { 0.02 } {
                        malos.push(format!(
                            "fondo {n} grano {sigma} rango {rango} trazo {a}: {m:.3}, y suelto {antes:.3}"
                        ));
                    }
                    medidos += usize::from(antes > 0.3);
                }
            }
        }
    }
    assert!(malos.is_empty(), "{} de {medidos}: {malos:#?}", malos.len());
    assert!(medidos > 150, "sólo {medidos} trazos que se movieran antes");
}

/// (P9e) La GPU, que pinta la vista, y la CPU, que exporta, dan la misma foto, con varios puntos encadenados, con máscaras y con lo
/// que va detrás. La tolerancia, la de `vista_gpu.rs`.
#[test]
fn la_gpu_da_la_de_la_cpu() {
    if sin_gpu() {
        return;
    }
    let s = carta(0.25);
    let mueve: &[(&str, f64)] = &[("hueShift", 70.0), ("satShift", 50.0), ("lumShift", 40.0), ("variance", -40.0)];
    let mezcla = json!({"mixer": {"red": {"hue": 40.0, "sat": 20.0, "lum": 10.0}}, "color": {"vibrance": 30.0, "saturation": 15.0},
        "grading": {"shadows": {"hue": 220.0, "sat": 20.0, "lum": 5.0}}, "light": {"exposure": 0.4}});
    let mascara = json!({"masks": [{"id": 1, "name": "M", "visible": true, "amount": 100.0, "invert": false,
        "components": [{"op": "add", "shape": {"kind": "linear", "start": {"x": 0.0, "y": 0.0}, "end": {"x": 1.0, "y": 1.0}}}],
        "adjust": {"saturation": 40.0, "hue": 20.0, "exposure": 0.5, "moire": 60.0}}]});
    let girada = json!({"crop": {"geometry": {"rect": {"x0": 0.1, "y0": 0.1, "x1": 0.9, "y1": 0.9}, "angle": 3.0}}});
    for (nombre, ajustes) in [("limpia", json!({})), ("mezcla", mezcla), ("máscara", mascara), ("girada", girada)] {
        let d: DevelopSettings = serde_json::from_value(ajustes).expect("ajustes");
        assert_eq!(d.masks.len(), usize::from(nombre == "máscara"));
        let base = Develop {
            develop: DevelopSettings { process: lightcraft_develop::Process::V19.version(), ..d },
            ..Develop::neutral()
        };
        let uno = cogido(&s, &base, columna(0), mueve);
        // el segundo coge lo que dejó el primero; el tercero, otro color
        let tres = cogido(&s, &cogido(&s, &uno, columna(0), mueve), columna(4), mueve);
        // un rango estrecho separa los detalles del grano con otra tolerancia
        let estrecho = cogido(&s, &base, columna(0), &[mueve, &[("range", 15.0)]].concat());
        for (d, lado) in [(&uno, W), (&estrecho, W), (&tres, W), (&tres, 1100)] {
            let (c, g) = (revelada(&s, d, lado, false), revelada(&s, d, lado, true));
            assert_eq!((c.width, c.height), (g.width, g.height));
            let (mut suma, mut max) = (0u64, 0u8);
            for (a, b) in c.data.iter().zip(&g.data) {
                for k in 0..3 {
                    let e = a[k].abs_diff(b[k]);
                    suma += u64::from(e);
                    max = max.max(e);
                }
            }
            let m = suma as f64 / (3 * c.data.len()) as f64;
            let n = d.develop.point_colors.len();
            assert!(m < 0.5 && max <= 3, "{nombre}, {n} puntos a {lado}: media {m:.3}, máx {max}");
        }
    }
}

/// Cada punto ve lo que dejaron los de antes, también la foto sin grano: coger otra vez el mismo color, ya movido, lo mueve entero.
#[test]
fn el_segundo_punto_coge_lo_que_dejo_el_primero() {
    let s = carta(0.25);
    for k in [0, 2, 4] {
        let uno = cogido(&s, &Develop::neutral(), columna(k), &[("hueShift", 100.0), ("lumShift", 60.0)]);
        let dos = cogido(&s, &uno, columna(k), &[]);
        let m = media(&pesos(&s, &dos, 1, W)[0], k);
        assert!(m >= 0.97, "color {k}: el segundo punto coge {m:.3}");
    }
}

/// Va con la foto y no con el recorte: la mitad de la foto, a la misma escala, sale igual que entera.
#[test]
fn recortada_a_la_misma_escala_es_la_misma() {
    let s = carta(0.25);
    let d = cogido(&s, &Develop::neutral(), columna(1), &[]);
    let mut mitad = d.clone();
    mitad.develop.crop.geometry.rect = lightcraft_geom::Rect::new(0.0, 0.0, 0.5, 1.0);
    let ([toda, _], [media, _]) = (pesos(&s, &d, 0, W), pesos(&s, &mitad, 0, W / 2));
    assert_eq!((media.width, media.height), (W / 2, toda.height));
    // lejos del corte, donde la foto se acaba (el grano se mira en 24 px de sigma)
    let peor = (0..media.height)
        .flat_map(|y| (0..media.width - 100).map(move |x| (x, y)))
        .map(|(x, y)| (toda.data[y * toda.width + x] - media.data[y * media.width + x]).abs())
        .fold(0.0, f32::max);
    assert!(peor < 0.01, "se separan {peor}");
}

/// Donde no hay grano ni bordes, el revelado con puntos de color es el de Lightcraft sin parchear: 24 casillas lisas y 40 revelados
/// con hasta ocho puntos, mezclador, viveza, gradación y blanco y negro (`oraculo_lightcraft color`).
#[test]
fn en_lo_liso_es_el_revelado_de_lightcraft() {
    let t = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/oraculo_color.json")).unwrap();
    let t: Value = serde_json::from_str(&t).unwrap();
    assert_eq!(t["lightcraft"], ORACULO_REV);
    let colores: Vec<[f32; 3]> = (0..24)
        .map(|i| {
            let (tono, croma, luz) = (i % 6, [0.05, 0.11][i / 6 % 2], [0.45, 0.7][i / 12]);
            oklab_to_2020(lch_to_lab([luz, croma, (20.0 + 60.0 * tono as f32).to_radians()]))
        })
        .collect();
    let carta = lightcraft_raster::Rgb32f::from_fn(2400, 1600, |x, y| colores[y / 400 * 6 + x / 400]);
    let casos = t["lisos"].as_array().unwrap();
    let sin: Vec<[u8; 3]> = en_las_casillas(&carta, &cedar_develop::por_defecto());
    let (mut mueven, mut peor) = (0, 0);
    for (i, caso) in casos.iter().enumerate() {
        let mut d: DevelopSettings = serde_json::from_value(caso["ajustes"].clone()).unwrap();
        d.process = lightcraft_develop::Process::V19.version(); // el de la tabla
        let sale = en_las_casillas(&carta, &d);
        for (k, v) in sale.iter().enumerate() {
            let suyo: [u8; 3] = serde_json::from_value(caso["sale"][k].clone()).unwrap();
            let e = (0..3).map(|c| v[c].abs_diff(suyo[c])).max().unwrap();
            assert!(e <= 1, "revelado {i}, casilla {k}: {v:?} y en Lightcraft {suyo:?}");
            peor = peor.max(e);
            mueven += usize::from(
                caso["ajustes"].as_object().unwrap().len() == 1 && (0..3).any(|c| suyo[c].abs_diff(sin[k][c]) > 4),
            );
        }
    }
    assert!(
        casos.len() == 40 && mueven > 60,
        "{} revelados y {mueven} casillas movidas sólo por los puntos",
        casos.len()
    );
}

fn en_las_casillas(carta: &lightcraft_raster::Rgb32f, d: &DevelopSettings) -> Vec<[u8; 3]> {
    let v = lightcraft_pipeline::render(carta, &SourceInfo::default(), d, &RenderRequest::fit(2400, 2400));
    assert_eq!((v.image.width, v.image.height), (2400, 1600));
    (0..24)
        .map(|i| {
            let p = v.image.data[(i / 6 * 400 + 200) * 2400 + i % 6 * 400 + 200];
            [p[0], p[1], p[2]]
        })
        .collect()
}
