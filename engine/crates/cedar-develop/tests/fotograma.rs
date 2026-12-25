//! «Recortar al fotograma» (T097) contra su respuesta conocida: película de 35 mm sintética, con su base, su fotograma, el de al lado y
//! un portanegativos con sombra, puesta donde se quiera. Lo medido con película de verdad está en `docs/PENDIENTES.md`.

use std::sync::atomic::AtomicBool;

use cedar_develop::fotograma::{Fotograma, Motivo, halla};
use cedar_develop::{DEFAULT_BORDER, Develop, Document, Interpretation, Material, Session};
use cedar_engine::codec::{ExportFormat, encode_with};
use cedar_engine::icc::srgb_linear_profile;
use cedar_engine::metadata::{ExportMeta, Resolution, ResolutionUnit};
use cedar_engine::pipeline::RenderRequest;
use cedar_engine::tone::{RenderBuffer, RenderData};
use lightcraft_geom::Orientation;
use lightcraft_raster::Rgb32f;
use rayon::prelude::*;

/// A 600 ppi, la ventana de un portanegativos: 25,2 × 39,9 mm.
const PPI: f64 = 600.0;
const W: usize = 596;
const H: usize = 942;
const MM: f64 = PPI / 25.4;
/// El fotograma y lo que lo separa del siguiente, en mm.
const FOTO: (f64, f64) = (24.3, 36.4);
const HUECO: f64 = 1.6;
const BASE: [f64; 3] = [0.40, 0.147, 0.062];
const BASE_BN: [f64; 3] = [0.46, 0.46, 0.55];

#[derive(Clone, Copy, Debug)]
struct Escaneo {
    /// La esquina de arriba a la izquierda del fotograma, en píxeles, antes de torcer la película.
    x: f64,
    y: f64,
    /// Lo torcida que está la película, en grados.
    giro: f64,
    /// Lo que tapa el portanegativos por cada lado (izquierda, arriba, derecha, abajo), en píxeles: recto, no torcido.
    tapa: [f64; 4],
    /// La densidad de lo menos expuesto de la foto: 0, igual que la película.
    suelo: f64,
    /// La luz que le entró a la película por encima del fotograma, en densidad.
    velo: f64,
    /// Lo que la foto deja sin exponer por arriba (un cielo de noche), en mm: ahí no se ve dónde empieza.
    noche: f64,
    /// Qué parte de la foto se queda sin exponer, a manchas: con más de la mitad, sus filos no son un salto de toda la línea.
    ralo: f64,
    bn: bool,
    semilla: u64,
}

const LIMPIO: Escaneo = Escaneo {
    x: 11.0,
    y: 40.0,
    giro: 0.0,
    tapa: [0.0; 4],
    suelo: 0.15,
    velo: 0.0,
    noche: 0.0,
    ralo: 0.0,
    bn: false,
    semilla: 1,
};

/// Un número de 0 a 1 que sólo depende de lo que se le da.
fn azar(a: u64, b: u64, c: u64) -> f64 {
    let mut v = a.wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ b.wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
        ^ c.wrapping_mul(0x1656_67b1_9e37_79f9);
    for _ in 0..3 {
        v = (v ^ (v >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }
    ((v ^ (v >> 33)) >> 11) as f64 / (1u64 << 53) as f64
}

impl Escaneo {
    /// Del escaneo a la película sin torcer.
    fn recto(&self, x: f64, y: f64) -> (f64, f64) {
        let (s, c) = self.giro.to_radians().sin_cos();
        let (dx, dy) = (x - W as f64 / 2.0, y - H as f64 / 2.0);
        (W as f64 / 2.0 + dx * c + dy * s, H as f64 / 2.0 - dx * s + dy * c)
    }

    /// La densidad sobre la base que hay en un punto de la película.
    fn densidad(&self, x: f64, y: f64) -> f64 {
        let (u, v) = ((x - self.x) / (FOTO.0 * MM), y - self.y);
        let paso = (FOTO.1 + HUECO) * MM;
        let (n, dentro) = ((v / paso).floor(), v.rem_euclid(paso) / (FOTO.1 * MM));
        if !(0.0..1.0).contains(&u) || dentro >= 1.0 {
            // El velo cae hacia fuera y no llega a todo lo ancho: por un lado la película sigue limpia.
            let velo = self.velo * (1.0 + v / (HUECO * MM)) * (2.5 * u - 0.4).clamp(0.0, 1.0);
            return if v < 0.0 && v > -HUECO * MM { velo } else { 0.0 };
        }
        if dentro * FOTO.1 < self.noche {
            return 0.0;
        }
        // Manchas de tamaños distintos, ninguna alineada con otra.
        let cuadro = |k: f64, i: u64| {
            let (a, b) = (u * k * 0.67 + v * 0.004, dentro * k + u * 1.7);
            azar(self.semilla + i, a.floor() as u64 + 1000 * (n + 9.0) as u64, b.floor() as i64 as u64)
        };
        if cuadro(9.0, 0) < self.ralo {
            return 0.0;
        }
        self.suelo + 1.5 * (0.6 * cuadro(9.0, 0) + 0.4 * cuadro(31.0, 1)).powf(1.4)
    }

    fn pixel(&self, x: usize, y: usize) -> [f64; 3] {
        let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
        // Dos muestras por lado: un filo cae donde cae.
        let d = [-0.25, 0.25].iter().flat_map(|a| [-0.25, 0.25].map(|b| self.recto(px + a, py + b)));
        let d = d.map(|(x, y)| self.densidad(x, y)).sum::<f64>() / 4.0
            + (azar(self.semilla, x as u64, y as u64) - 0.5) * 0.03;
        // El portanegativos: opaco, y su sombra, que cae despacio y luego de golpe.
        let lejos = [px - self.tapa[0], py - self.tapa[1], W as f64 - px - self.tapa[2], H as f64 - py - self.tapa[3]];
        let sombra = lejos
            .iter()
            .zip(self.tapa)
            .filter(|(_, t)| *t > 0.0)
            .map(|(l, _)| if *l < 0.0 { 2.5 - 0.3 * (1.0 + l / 30.0).max(0.0) } else { (2.2 - l * 0.7).max(0.0) });
        let d = d + sombra.fold(0.0, f64::max);
        let base = if self.bn { BASE_BN } else { BASE };
        let cada = if self.bn { [1.0; 3] } else { [0.85, 1.0, 1.15] };
        [0, 1, 2].map(|c| base[c] * 10f64.powf(-d * cada[c]))
    }

    fn imagen(&self) -> Rgb32f {
        let data = (0..W * H).into_par_iter().map(|i| self.pixel(i % W, i / W).map(|v| v as f32)).collect();
        Rgb32f { width: W, height: H, data }
    }

    fn sesion(&self) -> Session {
        let px: Vec<[f64; 3]> = (0..W * H).into_par_iter().map(|i| self.pixel(i % W, i / W)).collect();
        let v = px.iter().flat_map(|p| [p[0], p[1], p[2], 1.0].map(|l| (65535.0 * l).round() as u16)).collect();
        let b = RenderBuffer { width: W as u32, height: H as u32, channels: 4, data: RenderData::U16(v) };
        let meta = ExportMeta::resolution_only(Resolution::new(PPI, PPI, ResolutionUnit::Inch));
        Session::from_bytes(&encode_with(&b, &srgb_linear_profile(), ExportFormat::Tiff16, &meta).unwrap()).unwrap()
    }

    /// Lo que se ve del fotograma fuera de la sombra: sus lados (izquierda, arriba, derecha, abajo) en la película sin torcer.
    fn lados(&self) -> [f64; 4] {
        let (x1, y1) = (self.x + FOTO.0 * MM, self.y + FOTO.1 * MM);
        // Con la película torcida, un portanegativos derecho tapa más por una punta que por la otra: cuenta donde más.
        let cuna = self.giro.to_radians().tan().abs() * MM / 2.0;
        let t = self.tapa;
        let t = [0, 1, 2, 3].map(|k| if t[k] > 0.0 { t[k] + 3.0 + cuna * [FOTO.1, FOTO.0][k % 2] } else { 0.0 });
        [self.x.max(t[0]).max(0.0), self.y.max(t[1]).max(0.0), x1.min(W as f64 - t[2]), y1.min(H as f64 - t[3])]
    }

    /// Lo que se come `f` del fotograma por cada lado, en % del lado corto (negativo: lo que deja de borde), en el sitio peor.
    fn come(&self, f: &Fotograma) -> [f64; 4] {
        let (s, c) = f.angulo.to_radians().sin_cos();
        let (cx, cy) = (W as f64 / 2.0, H as f64 / 2.0);
        let en = |x: f64, y: f64| {
            let (dx, dy) = (x * W as f64 - cx, y * H as f64 - cy);
            self.recto(cx + dx * c + dy * s, cy - dx * s + dy * c)
        };
        let [x0, y0, x1, y1] = f.caja;
        let e = [en(x0, y0), en(x1, y0), en(x1, y1), en(x0, y1)];
        let l = self.lados();
        let peor = |a: f64, b: f64| if a.abs() > b.abs() { a } else { b };
        [
            peor(e[0].0 - l[0], e[3].0 - l[0]),
            peor(e[0].1 - l[1], e[1].1 - l[1]),
            peor(l[2] - e[1].0, l[2] - e[2].0),
            peor(l[3] - e[2].1, l[3] - e[3].1),
        ]
        .map(|v| 100.0 * v / W as f64)
    }
}

fn busca(e: &Escaneo) -> Result<Fotograma, Motivo> {
    halla(&e.imagen(), Some(PPI), e.bn, None)
}

/// Su margen es de 0,1 mm: un 0,4 % del lado corto. Y nunca se come la foto.
#[track_caller]
fn acierta(e: &Escaneo) -> Fotograma {
    let f = busca(e).unwrap_or_else(|m| panic!("{m:?} en {e:?}"));
    let c = e.come(&f);
    assert!(c.iter().all(|v| (-0.3..=1.1).contains(v)), "se come {c:.2?} en {e:?}: {f:?}");
    f
}

#[test]
fn halla_el_fotograma_ponga_donde_se_ponga_la_pelicula() {
    let casos: Vec<Escaneo> = (0..240)
        .map(|i| {
            let r = |k: u64| azar(77, i, k);
            let tapa = [0, 1, 2, 3].map(|k| if r(k) < 0.4 { 4.0 + 20.0 * r(k + 10) } else { 0.0 });
            Escaneo {
                x: 6.0 + 10.0 * r(20),
                y: 8.0 + 66.0 * r(21),
                giro: if r(22) < 0.5 { 0.0 } else { 3.0 * (r(23) - 0.5) },
                tapa,
                suelo: 0.05 + 0.3 * r(24),
                velo: if r(25) < 0.2 { 0.25 * r(26) } else { 0.0 },
                noche: 0.0,
                ralo: 0.0,
                bn: r(27) < 0.4,
                semilla: i,
            }
        })
        .collect();
    let visto: Vec<(Escaneo, Result<Fotograma, Motivo>)> = casos.into_iter().map(|e| (e, busca(&e))).collect();
    let mut mal = vec![];
    let mut bien = 0;
    for (e, f) in &visto {
        let Ok(f) = f else { continue };
        let c = e.come(f);
        assert!(c.iter().all(|v| *v <= 3.4), "se come la foto: {c:.2?} en {e:?}");
        if c.iter().all(|v| (-1.0..=1.4).contains(v)) { bien += 1 } else { mal.push((c, e)) }
    }
    let no: Vec<_> = visto.iter().filter(|(_, f)| f.is_err()).collect();
    assert!(
        bien >= 228,
        "bien {bien} de 240; mal {}: {:.2?}; no lo ve en {}: {:?}",
        mal.len(),
        mal.first(),
        no.len(),
        no.first()
    );
}

#[test]
fn torcida_la_endereza_y_recta_no_la_gira() {
    assert_eq!(acierta(&LIMPIO).angulo, 0.0);
    for giro in [-1.5, -0.6, 0.6, 1.5] {
        let f = acierta(&Escaneo { giro, ..LIMPIO });
        assert!((f.angulo + giro).abs() < 0.06, "torcida {giro}: la gira {}", f.angulo);
    }
    // Una décima no merece ablandar la foto al girarla.
    for giro in [-0.17, -0.1, 0.1, 0.17] {
        assert_eq!(acierta(&Escaneo { giro, ..LIMPIO }).angulo, 0.0, "{giro}");
    }
}

#[test]
fn quita_el_portanegativos_y_su_sombra() {
    acierta(&Escaneo { x: 11.0, y: 10.0, tapa: [14.0, 0.0, 16.0, 0.0], ..LIMPIO });
    // Tapa una punta de la foto: se queda lo que se ve.
    acierta(&Escaneo { y: 60.0, tapa: [0.0, 0.0, 0.0, 60.0], ..LIMPIO });
    // La sombra que cae despacio: 0,3 de densidad en 30 líneas antes de caer de golpe (lo que dejaba borde en dos fotos del examen).
    acierta(&Escaneo { y: 50.0, tapa: [0.0, 0.0, 0.0, 70.0], bn: true, ..LIMPIO });
}

#[test]
fn la_pelicula_velada_tambien_es_pelicula() {
    for velo in [0.24, 0.4, 0.6] {
        for semilla in 0..4 {
            acierta(&Escaneo { velo, y: 60.0, suelo: 0.6, semilla, ..LIMPIO });
        }
    }
}

#[test]
fn lo_que_no_es_un_fotograma_se_queda_como_esta() {
    // Ya recortada: ni película ni borde.
    let e = LIMPIO;
    let img = e.imagen();
    let [x0, y0, x1, y1] = e.lados().map(|v| v.round() as usize);
    let sola = img.crop(x0 + 2, y0 + 2, x1 - x0 - 4, y1 - y0 - 4);
    assert!(matches!(halla(&sola, Some(PPI), false, None), Err(Motivo::SinBase | Motivo::SinBorde)));
    // Con la base elegida a mano, tampoco.
    assert!(halla(&sola, Some(PPI), false, Some(BASE)).is_err());
    // Un fotograma de otro formato, o de 35 mm con otros puntos por pulgada: no mide lo que uno de 35 mm.
    assert_eq!(halla(&img, Some(PPI * 1.2), false, None), Err(Motivo::NoCuadra));
    assert_eq!(halla(&img, Some(PPI * 2.0), false, None), Err(Motivo::NoCuadra));
    // Sin puntos por pulgada, o con los de una impresora, se toma la ventana por una de portanegativos.
    assert_eq!(halla(&img, None, false, None), halla(&img, Some(300.0), false, None));
    assert!(halla(&img, None, false, None).is_ok());
    // Sólo película.
    let vacia = Rgb32f { width: W, height: H, data: vec![BASE.map(|v| v as f32); W * H] };
    assert!(halla(&vacia, Some(PPI), false, None).is_err());
}

#[test]
fn con_cualquier_imagen_contesta() {
    let llena = |w: usize, h: usize, f: &dyn Fn(usize) -> [f32; 3]| Rgb32f {
        width: w,
        height: h,
        data: (0..w * h).map(f).collect(),
    };
    let base = BASE.map(|v| v as f32);
    let ruido = |i: usize| [0, 1, 2].map(|c| azar(3, i as u64, c) as f32);
    for (w, h) in [(1, 1), (3, 2), (16, 400), (99, 150), (100, 150), (101, 1300), (700, 100), (300, 300)] {
        for f in [&|_| [0.0; 3], &|_| [1.0; 3], &|_| base, &ruido, &|i| if i % 7 == 0 { [0.0; 3] } else { base }]
            as [&dyn Fn(usize) -> [f32; 3]; 5]
        {
            for elegida in [None, Some(BASE), Some([0.0; 3]), Some([1.0; 3])] {
                for bn in [false, true] {
                    if let Ok(q) = halla(&llena(w, h, f), Some(PPI), bn, elegida) {
                        let [x0, y0, x1, y1] = q.caja;
                        assert!(
                            x0 < x1 && y0 < y1 && q.caja.iter().all(|v| (-0.2..=1.2).contains(v)),
                            "{w}x{h}: {q:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn tumbada_o_del_reves_da_el_mismo_fotograma() {
    let e = Escaneo { giro: 0.8, tapa: [10.0, 0.0, 0.0, 0.0], ..LIMPIO };
    let img = e.imagen();
    let f = acierta(&e);
    let [x0, y0, x1, y1] = f.caja;
    let casi = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.004);
    let g = halla(&img.oriented(Orientation::Rotate180), Some(PPI), false, None).unwrap();
    assert!(
        casi(g.caja, [1.0 - x1, 1.0 - y1, 1.0 - x0, 1.0 - y0]) && (g.angulo - f.angulo).abs() < 0.05,
        "{f:?} {g:?}"
    );
    let g = halla(&img.oriented(Orientation::Rotate90), Some(PPI), false, None).unwrap();
    assert!(casi(g.caja, [1.0 - y1, x0, 1.0 - y0, x1]) && (g.angulo - f.angulo).abs() < 0.05, "{f:?} {g:?}");
}

/// De punta a punta: la orden, y en lo que se revela no queda ni película (negra en el positivo) ni portanegativos (blanco).
#[test]
fn la_orden_deja_la_foto_sola_y_medida_dentro() {
    let e = Escaneo { giro: 1.2, tapa: [16.0, 0.0, 0.0, 0.0], suelo: 0.4, ..LIMPIO };
    let s = e.sesion();
    let d = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
    let mut d = s.measure_negative(&d, DEFAULT_BORDER).unwrap();
    d.develop.light.exposure = 0.3;
    let r = s.crop_to_frame(&d).unwrap().unwrap();
    assert!((r.develop.crop.geometry.angle + 1.2).abs() < 0.12, "{:?}", r.develop.crop.geometry);
    // Sólo cambian el recorte y la medida, que es la de dentro.
    let mut sin = r.clone();
    sin.develop.crop.geometry = d.develop.crop.geometry;
    sin.interpretation = d.interpretation.clone();
    assert_eq!(sin, d);
    assert_eq!(s.measure_negative(&r, DEFAULT_BORDER).unwrap(), r);
    // Dos veces, una: y tampoco importa cómo estuviera recortada.
    assert_eq!(s.crop_to_frame(&r).unwrap(), Ok(r.clone()));
    // Girada por el usuario, el mismo trozo de película.
    let mut girada = d.clone();
    girada.develop.orientation = Orientation::Rotate90;
    let g = s.crop_to_frame(&girada).unwrap().unwrap().develop.crop.geometry;
    let (a, b) = (g.rect, r.develop.crop.geometry.rect);
    assert!((a.x1 - a.x0 - (b.y1 - b.y0)).abs() < 0.004 && (a.y0 - b.x0).abs() < 0.004, "{a:?} {b:?}");

    let filas = |d: &Develop| {
        let r = RenderRequest { max_side: 2048, bits: 16, clip_overlay: false };
        let r = s.render(&Document::from(d.clone()), r, &AtomicBool::new(false)).unwrap();
        let (w, h) = (r.buffer.width as usize, r.buffer.height as usize);
        let RenderData::U16(v) = r.buffer.data else { panic!("16 bits") };
        let p = v.as_chunks::<4>().0;
        let media = |v: Vec<usize>| v.iter().map(|i| f64::from(p[*i][1]) / 65535.0).sum::<f64>() / v.len() as f64;
        let y = |y: usize| media((0..w).map(|x| y * w + x).collect());
        let x = |x: usize| media((0..h).map(|y| y * w + x).collect());
        [x(0), y(0), x(w - 1), y(h - 1)]
    };
    let (antes, luego) = (filas(&d), filas(&r));
    assert!(antes.iter().any(|v| !(0.1..0.9).contains(v)), "el caso no tiene borde que quitar: {antes:.2?}");
    assert!(luego.iter().all(|v| (0.15..0.85).contains(v)), "queda borde: {luego:.2?}, antes {antes:.2?}");
}

#[test]
fn es_de_un_negativo() {
    let s = LIMPIO.sesion();
    assert!(s.crop_to_frame(&Develop::neutral()).is_err());
    let bn = Escaneo { bn: true, ..LIMPIO }.sesion();
    let d = Develop::neutral().with_interpretation(Interpretation::negative_bw()).unwrap();
    assert_eq!(d.interpretation.material, Material::NegativeBw);
    assert!(bn.crop_to_frame(&d).unwrap().is_ok());
}

/// Un cielo de noche deja la película como sin exponer: donde acaba parece el filo de la foto. Con el otro filo a la vista no mide lo que
/// un fotograma, y se deja como está antes que comérselo.
#[test]
fn un_cielo_de_noche_no_se_corta() {
    for noche in [1.0, 2.0, 3.0, 4.0] {
        for y in [20.0, 40.0, 60.0] {
            for tapa in [[0.0; 4], [12.0, 0.0, 12.0, 0.0]] {
                let e = Escaneo { y, noche, tapa, ..LIMPIO };
                if let Ok(f) = busca(&e) {
                    let c = e.come(&f);
                    assert!(c.iter().all(|v| *v <= 1.4), "se come {c:.2?} en {e:?}");
                }
            }
        }
    }
}

/// Con la película torcida y pegada a un lado del escaneo, una esquina del recorte se saldría: se quita por ese lado, sin moverlo, que
/// volvería a meter borde por el otro.
#[test]
fn si_una_esquina_se_sale_el_recorte_no_se_mueve() {
    for (x, y) in [(2.0, 40.0), (20.0, 40.0), (11.0, 3.0), (11.0, 79.0)] {
        for giro in [-1.4, 1.4] {
            let e = Escaneo { x, y, giro, ..LIMPIO };
            let f = busca(&e).unwrap_or_else(|m| panic!("{m:?} en {e:?}"));
            let s = e.sesion();
            let d = Develop::neutral().with_interpretation(Interpretation::negative_colour()).unwrap();
            let d = s.measure_negative(&d, DEFAULT_BORDER).unwrap();
            let g = s.crop_to_frame(&d).unwrap().unwrap().develop.crop.geometry;
            assert!(g.is_within_image(W as f64, H as f64), "{g:?}");
            let r = [g.rect.x0 - f.caja[0], g.rect.y0 - f.caja[1], f.caja[2] - g.rect.x1, f.caja[3] - g.rect.y1];
            assert!(r.iter().all(|v| (-0.002..0.03).contains(v)), "{r:.4?} en {e:?}");
        }
    }
}

/// El escáner sin recortar: el portanegativos sigue por fuera de los dos lados largos, y no cuenta al buscar las puntas. Con una foto
/// de noche, que casi no se distingue de la película.
#[test]
fn con_el_portanegativos_entero_da_el_mismo_fotograma() {
    const MAS: usize = 92;
    let mut bien = 0;
    for semilla in 0..40 {
        let e = Escaneo { suelo: 0.1, ralo: 0.6, tapa: [6.0, 0.0, 6.0, 0.0], semilla, ..LIMPIO };
        let dentro = e.imagen();
        let negro = [0, 1, 2].map(|c| (BASE[c] * 10f64.powf(-2.4)) as f32);
        let ancho = W + 2 * MAS;
        let data = (0..ancho * H).map(|i| {
            let (x, y) = (i % ancho, i / ancho);
            if (MAS..MAS + W).contains(&x) { dentro.data[y * W + x - MAS] } else { negro }
        });
        let Ok(f) = halla(&Rgb32f { width: ancho, height: H, data: data.collect() }, Some(PPI), false, None) else {
            continue;
        };
        let x = |v: f64| (v * ancho as f64 - MAS as f64) / W as f64;
        let [x0, y0, x1, y1] = f.caja;
        let c = e.come(&Fotograma { caja: [x(x0), y0, x(x1), y1], ..f });
        // Sin un filo claro en ninguna punta, lo que falta para 36,4 mm se reparte: como mucho, medio 4,5 % del largo por una (3,4 % del
        // lado corto) y el margen. Darle a cada una todo lo que falta dejaba borde en la foto de noche de verdad.
        assert!(c.iter().all(|v| *v <= 3.8), "se come {c:.2?} con {semilla}");
        bien += usize::from(c.iter().all(|v| (-1.0..=1.4).contains(v)));
    }
    assert!(bien >= 32, "{bien} de 40");
}

/// Lo que parece un filo debajo de la sombra no lo es (de 3.000 películas al azar, las que lo enseñaban).
#[test]
fn debajo_de_la_sombra_no_hay_filos() {
    let casos = [
        Escaneo { y: 39.72, giro: 1.496, tapa: [40.54, 0.0, 4.56, 0.0], suelo: 0.316, semilla: 206, ..LIMPIO },
        Escaneo {
            x: 8.94,
            y: 40.71,
            giro: 1.446,
            tapa: [5.53, 20.61, 30.38, 62.3],
            suelo: 0.156,
            semilla: 303,
            ..LIMPIO
        },
        Escaneo {
            x: 10.55,
            y: 57.29,
            giro: 1.458,
            tapa: [0.0, 59.74, 5.92, 0.0],
            suelo: 0.344,
            semilla: 385,
            ..LIMPIO
        },
    ];
    for e in casos {
        let c = e.come(&busca(&e).unwrap());
        assert!(c.iter().all(|v| (-1.0..=1.4).contains(v)), "{c:.2?} en {e:?}");
    }
}
