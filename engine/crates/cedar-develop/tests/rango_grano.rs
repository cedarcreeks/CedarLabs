//! T072: un color pinchado en una foto con grano se coge entero, en la vista y en lo exportado. Criterios G1–G4 escritos antes
//! (`docs/PENDIENTES.md`); aquí, sobre una carta de colores con el grano plantado, y en `examples/rango_grano.rs`, sobre los
//! escaneos. El juez es la máscara que el revelado enseña (`Overlay::Mask` en blanco y negro).

use cedar_develop::{DEFAULT_BORDER, Develop, Interpretation, Session};
use lightcraft_pipeline::{MaskView, Overlay, RenderRequest, SourceInfo};
use serde_json::json;

#[path = "comun/grano.rs"]
mod grano;
use grano::*;

type Mapa = (usize, usize, Vec<u8>);

fn cobertura(s: &Session, d: &Develop, id: u32, lado: usize, gpu: bool) -> Mapa {
    let overlay = Overlay::Mask { id: id as u16, view: MaskView::WhiteOnBlack, color: [255; 3], opacity: 100 };
    let req = RenderRequest { overlay, ..RenderRequest::fit(lado, lado) };
    let (src, info, aj) = (s.working_for(d), SourceInfo::default(), d.effective());
    let r = if gpu {
        lightcraft_gpu::try_render(&src, &info, &aj, &req, None)
            .unwrap_or_else(|_| panic!("no fue por la GPU: {:?}", lightcraft_gpu::unavailable_reason()))
    } else {
        lightcraft_pipeline::render(&src, &info, &aj, &req)
    };
    (r.image.width, r.image.height, r.image.data.iter().map(|p| p[0]).collect())
}

/// La máscara del color de la columna `k`, pinchado en su centro.
fn pinchada(s: &Session, base: &Develop, k: usize) -> (Develop, u32) {
    let p = json!({"clase": "colorRange", "name": "R"});
    let (d, id) = s.pick_range(base, None, (k as f64 + 0.5) / 8.0, 0.5, &p).unwrap();
    (d, id.unwrap())
}

/// La cobertura media de la columna `k`, sin sus bordes.
fn media(m: &Mapa, k: usize) -> f64 {
    let (w, h, v) = m;
    let (a, b) = ((k as f64 + 0.1) / 8.0 * *w as f64, (k as f64 + 0.9) / 8.0 * *w as f64);
    let (mut s, mut n) = (0.0, 0.0);
    for y in h / 5..h - h / 5 {
        for x in a as usize..b as usize {
            s += f64::from(v[y * w + x]) / 255.0;
            n += 1.0;
        }
    }
    s / n
}

/// G1, G2 y G4: con grano, el color pinchado se coge entero, los demás no, y lo mismo a la mitad de tamaño que al del original.
#[test]
fn con_grano_el_color_se_coge_entero_y_a_cualquier_tamano() {
    let s = carta(0.25);
    let mut fuera = vec![];
    for k in 0..8 {
        let (d, id) = pinchada(&s, &Develop::neutral(), k);
        let (todo, medio) = (cobertura(&s, &d, id, W, false), cobertura(&s, &d, id, W / 2, false));
        assert_eq!((todo.0, medio.0), (W, W / 2));
        let (a, b) = (media(&todo, k), media(&medio, k));
        assert!(a >= 0.97, "color {k}, al tamaño del original: dentro {a:.3}");
        assert!(b >= 0.97, "color {k}, a la mitad: dentro {b:.3}");
        assert!((a - b).abs() <= 0.03, "color {k}: {a:.3} al tamaño del original y {b:.3} a la mitad");
        fuera.extend((0..8).filter(|q| *q != k).map(|q| media(&todo, q)));
    }
    // el amarillo y el naranja se parecen, y con este grano algún píxel suelto cae en el otro: también antes
    fuera.sort_by(f64::total_cmp);
    let (mitad, peor) = (fuera[fuera.len() / 2], fuera[fuera.len() * 9 / 10]);
    assert!(mitad <= 0.02 && peor <= 0.05, "los otros colores: {mitad:.3} de mediana y {peor:.3} en el décimo peor");
}

/// G4 en un negativo: invertirlo tuerce el grano (es una potencia), y promediado en luz lineal corre el color, más cuanto más
/// grande sale la foto. La máscara de lo exportado tiene que ser la de la vista.
#[test]
fn en_un_negativo_lo_exportado_es_lo_que_se_ve() {
    let s = negativo(0.4);
    let c41 = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    let base = s.measure_negative(&c41, DEFAULT_BORDER).unwrap();
    for k in 1..7 {
        let (d, id) = pinchada(&s, &base, k);
        let (a, b) = (media(&cobertura(&s, &d, id, W, false), k), media(&cobertura(&s, &d, id, W / 3, false), k));
        assert!(a >= 0.97 && b >= 0.97, "color {k}: {a:.3} al tamaño del original y {b:.3} a un tercio");
    }
}

/// G3: sin grano, el paso de un color a otro no se ensancha más del 0,5 % del lado largo, tampoco en una vista pequeña.
#[test]
fn sin_grano_el_borde_sigue_siendo_estrecho() {
    let s = carta(0.0);
    for (k, lado) in (0..8).flat_map(|k| [(k, W), (k, W / 4)]) {
        let (d, id) = pinchada(&s, &Develop::neutral(), k);
        let (w, h, v) = cobertura(&s, &d, id, lado, false);
        let fila = &v[h / 2 * w..(h / 2 + 1) * w];
        assert!(fila[(2 * k + 1) * w / 16] == 255, "color {k} a {lado}: su centro no está entero");
        let m = w / 32;
        for borde in [k, k + 1].into_iter().filter(|b| (1..8).contains(b)).map(|b| b * w / 8) {
            let cerca = &fila[borde - m..borde + m];
            let medios = cerca.iter().filter(|v| (26..230).contains(*v)).count();
            assert!(medios * 200 <= w, "color {k} a {lado}, borde en {borde}: el paso ocupa {medios} px");
            // y cae donde está el borde de la foto
            let dentro = cerca.iter().map(|v| f64::from(*v) / 255.0).sum::<f64>();
            let corrido = (dentro - m as f64).abs();
            assert!(corrido * 200.0 <= w as f64, "color {k} a {lado}, borde en {borde}: corrido {corrido:.1} px");
        }
    }
}

/// G4 con el grano grueso y en una franja estrecha, que es donde se nota un radio de más: no la llena.
#[test]
fn una_franja_estrecha_se_coge_igual_a_cualquier_tamano() {
    let (a, s) = (40, con_grano_de(4, 0.25, |_, (x, _, c)| franja(x, c, 40)));
    let (d, id) =
        s.pick_range(&Develop::neutral(), None, 0.25, 0.5, &json!({"clase": "colorRange", "name": "R"})).unwrap();
    let dentro = |lado: usize| {
        let (w, h, v) = cobertura(&s, &d, id.unwrap(), lado, false);
        let (x, n) = (3 * w / 4..3 * w / 4 + a * w / W, a * w / W * h);
        (0..h).flat_map(|y| x.clone().map(move |x| y * w + x)).map(|i| f64::from(v[i]) / 255.0).sum::<f64>() / n as f64
    };
    let (todo, cuarto) = (dentro(W), dentro(W / 4));
    assert!(
        todo >= 0.9 && cuarto >= 0.9,
        "una franja de {a} px: {todo:.3} al tamaño del original y {cuarto:.3} a un cuarto"
    );
}

/// El radio va con la foto: 3 px por cada 2.560 de su lado largo, a cualquier tamaño, y el mismo si se recorta sin ampliar.
#[test]
fn el_radio_va_con_la_foto() {
    let radio = |d: &Develop, w: usize| {
        let f = lightcraft_pipeline::geometry::Frame::new(5120, 3840, &d.effective(), true);
        lightcraft_pipeline::masks::color_range_blur(&f, w)
    };
    let d = Develop::neutral();
    for (w, espera) in [(2560, 3.0), (5120, 6.0), (640, 0.75)] {
        assert!((radio(&d, w) - espera).abs() < 1e-3, "a {w} px: {} y no {espera}", radio(&d, w));
    }
    let mut mitad = d.clone();
    mitad.develop.crop.geometry.rect = lightcraft_geom::Rect::new(0.25, 0.25, 0.75, 0.75);
    assert!((radio(&mitad, 1280) - 3.0).abs() < 1e-3, "recortada a la mitad: {}", radio(&mitad, 1280));
}

/// G6: donde se juntan otros dos colores, su mezcla puede parecerse al pinchado: lo que se coge ahí de más es tan estrecho como
/// el paso.
#[test]
fn la_mezcla_de_otros_dos_colores_no_se_coge() {
    let s = carta(0.0);
    for (k, lado) in (0..8).flat_map(|k| [(k, W), (k, W / 4)]) {
        let (d, id) = pinchada(&s, &Develop::neutral(), k);
        let (w, h, v) = cobertura(&s, &d, id, lado, false);
        let fila = &v[h / 2 * w..(h / 2 + 1) * w];
        for b in (1..8).filter(|b| ![k, k + 1].contains(b)) {
            let demas: f64 = fila[b * w / 8 - w / 32..b * w / 8 + w / 32].iter().map(|v| f64::from(*v) / 255.0).sum();
            assert!(demas * 200.0 <= w as f64, "color {k} a {lado}: entre el {} y el {b} coge {demas:.1} px", b - 1);
        }
    }
}

/// G5: un color en un trazo fino (una rama, una letra) no se pierde al quitar el grano: sin él sale entero, y con él, como
/// mucho un poco menos de lo que da mirar píxel a píxel (0,81 con este grano).
#[test]
fn lo_fino_no_se_pierde() {
    let anchos = [1, 2, 4, 6, 8, 12, 20, 30];
    let x0 = |j: usize| W / 2 + 60 + j * 140;
    for (fondo, sigma, minimo) in [(7, 0.0, 0.99), (5, 0.0, 0.99), (2, 0.0, 0.99), (7, 0.25, 0.78), (2, 0.25, 0.78)] {
        let s = con_grano(sigma, |_, (x, _, c)| {
            let trazo = anchos.iter().enumerate().any(|(j, a)| (x0(j)..x0(j) + a).contains(&x));
            COLORES[if x < W / 2 || trazo { 0 } else { fondo }][c]
        });
        let (d, id) =
            s.pick_range(&Develop::neutral(), None, 0.25, 0.5, &json!({"clase": "colorRange", "name": "R"})).unwrap();
        for gpu in [false, true].into_iter().take(if sin_gpu() { 1 } else { 2 }) {
            let (w, h, v) = cobertura(&s, &d, id.unwrap(), W, gpu);
            for (j, a) in anchos.iter().enumerate() {
                let dentro = (h / 4..3 * h / 4)
                    .flat_map(|y| (x0(j)..x0(j) + a).map(move |x| y * w + x))
                    .map(|i| f64::from(v[i]) / 255.0);
                let m = dentro.sum::<f64>() / (a * (3 * h / 4 - h / 4)) as f64;
                assert!(m >= minimo, "un trazo de {a} px sobre el {fondo}, con grano {sigma} (GPU {gpu}): {m:.2}");
            }
        }
    }
}

/// La GPU, que pinta la vista, y la CPU, que exporta, dan la misma máscara.
#[test]
fn la_gpu_da_la_de_la_cpu() {
    if sin_gpu() {
        return;
    }
    let s = carta(0.25);
    let mut girada = Develop::neutral();
    girada.develop.crop.geometry =
        serde_json::from_value(json!({"rect": {"x0": 0.1, "y0": 0.1, "x1": 0.9, "y1": 0.9}, "angle": 3.0})).unwrap();
    girada.develop.light.exposure = 0.7;
    for (nombre, base) in [("entera", Develop::neutral()), ("recortada, girada y más clara", girada)] {
        for (k, lado) in [(1, W), (4, 1500), (6, W)] {
            let (d, id) = pinchada(&s, &base, k);
            let (c, g) = (cobertura(&s, &d, id, lado, false), cobertura(&s, &d, id, lado, true));
            assert_eq!((c.0, c.1), (g.0, g.1));
            let peor = c.2.iter().zip(&g.2).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(peor <= 2, "{nombre}, color {k} a {lado}: se separan {peor} niveles");
            assert!(c.2.contains(&255) && c.2.contains(&0), "{nombre}, color {k}: la máscara no tiene de todo");
        }
    }
}

/// El radio va con la foto y no con el recorte: la mitad de la foto, a la misma escala, da la misma máscara que entera.
#[test]
fn recortada_a_la_misma_escala_es_la_misma() {
    let s = carta(0.25);
    let (d, id) = pinchada(&s, &Develop::neutral(), 1);
    let mut mitad = d.clone();
    mitad.develop.crop.geometry.rect = lightcraft_geom::Rect::new(0.0, 0.0, 0.5, 1.0);
    let (toda, media) = (cobertura(&s, &d, id, W, false), cobertura(&s, &mitad, id, W / 2, false));
    assert_eq!((media.0, media.1), (W / 2, toda.1));
    let mut distintos = 0;
    for y in 0..media.1 {
        // lejos del corte, donde la foto se acaba
        for x in 0..media.0 - 40 {
            distintos += usize::from(toda.2[y * toda.0 + x].abs_diff(media.2[y * media.0 + x]) > 1);
        }
    }
    assert_eq!(distintos, 0, "píxeles distintos");
}
