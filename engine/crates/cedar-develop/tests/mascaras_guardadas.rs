//! T071: lo que pintó un pincel se guarda entre vistas en la GPU (parche de CedarLabs en `vendor/lightcraft-gpu`). Criterios
//! escritos antes (`docs/PENDIENTES.md`): lo guardado no cambia ni un bit de la vista, sólo se hace lo que falta, y se cuenta en
//! la memoria de la vista. Los contadores son del proceso: los tests de aquí van de uno en uno.

#[path = "comun/prueba.rs"]
#[allow(dead_code)]
mod prueba;

use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard};

use cedar_develop::{Develop, Session, manos, mascaras};
use lightcraft_pipeline::{MaskView, OutputDepth, OutputSpace, Overlay, RenderRequest, SourceInfo, StageCache};
use prueba::{ALTO, ANCHO};
use serde_json::{Value, json};

static UNO: Mutex<()> = Mutex::new(());

/// El turno, o nada si se pidió sin GPU (a sabiendas, y se dice).
fn turno() -> Option<MutexGuard<'static, ()>> {
    if std::env::var_os("CEDAR_SIN_GPU").is_some() {
        eprintln!("saltado a sabiendas: CEDAR_SIN_GPU");
        return None;
    }
    Some(UNO.lock().unwrap_or_else(|e| e.into_inner()))
}

const TAM: (u32, u32) = (ANCHO as u32, ALTO as u32);

/// La vista por la GPU, a `lado`, con la máscara `roja` encima si la hay.
fn vista(s: &Session, d: &Develop, lado: usize, roja: Option<u16>, etapas: &StageCache) -> Vec<[u8; 4]> {
    let mut r =
        RenderRequest { space: OutputSpace::DisplayP3, depth: OutputDepth::U8, ..RenderRequest::fit(lado, lado) };
    if let Some(id) = roja {
        r.overlay = Overlay::Mask { id, view: MaskView::WhiteOnBlack, color: [255; 3], opacity: 100 };
    }
    match lightcraft_gpu::try_render(&s.working_for(d), &SourceInfo::default(), &d.effective(), &r, Some(etapas)) {
        Ok(r) => r.image.data,
        Err(_) => panic!("la vista no fue por la GPU: {:?}", lightcraft_gpu::unavailable_reason()),
    }
}

/// La misma vista por la CPU de Lightcraft, que no guarda ningún pincel.
fn por_la_cpu(s: &Session, d: &Develop, lado: usize, roja: Option<u16>) -> Vec<[u8; 4]> {
    let mut r =
        RenderRequest { space: OutputSpace::DisplayP3, depth: OutputDepth::U8, ..RenderRequest::fit(lado, lado) };
    if let Some(id) = roja {
        r.overlay = Overlay::Mask { id, view: MaskView::WhiteOnBlack, color: [255; 3], opacity: 100 };
    }
    lightcraft_pipeline::render(&s.working_for(d), &SourceInfo::default(), &d.effective(), &r).image.data
}

/// Lo que más se separan dos vistas, en niveles.
fn peor(a: &[[u8; 4]], b: &[[u8; 4]]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).flat_map(|(p, q)| (0..3).map(|c| p[c].abs_diff(q[c]))).max().unwrap()
}

/// La vista sin guardar nada: cada pincel, entero.
fn sin_guardar(s: &Session, d: &Develop, lado: usize, roja: Option<u16>) -> Vec<[u8; 4]> {
    lightcraft_gpu::KEEP_PAINTED.store(false, Ordering::Relaxed);
    let v = vista(s, d, lado, roja, &StageCache::default());
    lightcraft_gpu::KEEP_PAINTED.store(true, Ordering::Relaxed);
    v
}

/// Los trazos que hizo `f`.
fn trazos(f: impl FnOnce()) -> usize {
    let antes = lightcraft_gpu::STROKES_PAINTED.load(Ordering::Relaxed);
    f();
    lightcraft_gpu::STROKES_PAINTED.load(Ordering::Relaxed) - antes
}

struct Azar(u64);
impl Azar {
    fn n(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
    fn f(&mut self) -> f64 {
        self.n(10_000) as f64 / 10_000.0
    }
    fn puntos(&mut self, n: usize) -> Vec<[f64; 2]> {
        let (a, b) = ([self.f(), self.f()], [self.f(), self.f()]);
        (0..n).map(|i| i as f64 / n as f64).map(|t| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t * t]).collect()
    }
}

fn orden(d: &Develop, id: Option<u32>, orden: &str, p: Value) -> (Develop, Option<u32>) {
    mascaras::aplicar(d, TAM.0, TAM.1, id, orden, &p).unwrap()
}

/// `n` trazos seguidos de lado a lado, en una máscara.
fn pintada(n: usize, tam: f64, extra: Value) -> (Develop, Option<u32>) {
    let (mut d, mut id) = (Develop::neutral(), None);
    for k in 0..n {
        (d, id) = trazo(&d, id, k, 60, tam, &extra);
    }
    (d, id)
}

/// Un trazo ondulado, el `k`, por sus primeros `n` puntos de 60.
fn trazo(d: &Develop, id: Option<u32>, k: usize, n: usize, tam: f64, extra: &Value) -> (Develop, Option<u32>) {
    let y = 0.1 + 0.8 * (k as f64 * 0.37).fract();
    let puntos: Vec<_> =
        (0..n).map(|i| i as f64 / 59.0).map(|t| [0.05 + 0.9 * t, y + 0.05 * (t * 25.0).sin()]).collect();
    let mut p = json!({"size": tam, "feather": 50.0, "flow": 60.0, "name": "Pincel"});
    p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    manos::pintar(d, TAM.0, TAM.1, id, &puntos, &p).unwrap()
}

/// C1: en 24 secuencias al azar de 14 cambios, cada vista con lo guardado es, bit a bit, la de una caché recién hecha.
#[test]
fn lo_guardado_no_cambia_ni_un_bit() {
    let Some(_uno) = turno() else { return };
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let mut hechos = [0usize; 12];
    let (mut con, mut sin) = (0, 0);
    for semilla in 1..=24u64 {
        let mut z = Azar(semilla.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let etapas = StageCache::default();
        let mut pila = vec![(Develop::neutral(), None::<u32>)];
        for paso in 0..14 {
            let (d, id) = pila.last().unwrap().clone();
            let otra = id.filter(|_| z.n(4) > 0);
            let que = if d.develop.masks.is_empty() { 0 } else { z.n(12) };
            hechos[que] += 1;
            let nuevo = match que {
                0..=3 => {
                    let n = 2 + z.n(40);
                    let p = json!({"size": 0.01 + 0.1 * z.f(), "feather": 100.0 * z.f(), "flow": 20.0 + 80.0 * z.f(),
                        "density": 40.0 + 60.0 * z.f(), "erase": z.n(3) == 0, "autoMask": z.n(9) == 0});
                    manos::pintar(&d, TAM.0, TAM.1, otra, &z.puntos(n), &p).unwrap()
                }
                4 | 5 => {
                    let mut e = d.clone();
                    e.set("light.exposure", 2.0 * z.f() - 1.0).unwrap();
                    (e, id)
                }
                6 if pila.len() > 1 => {
                    pila.pop();
                    pila.pop().unwrap()
                }
                7 => {
                    let mut e = d.clone();
                    e.develop.crop.geometry.rect = lightcraft_geom::Rect::new(0.1 * z.f(), 0.1 * z.f(), 0.9, 0.95);
                    e.develop.crop.geometry.angle = 6.0 * z.f() - 3.0;
                    (e, id)
                }
                8 => orden(&d, id, "mask.invert", json!({"id": id.unwrap()})),
                9 => {
                    let mut e = d.clone();
                    let vertical = if z.n(2) == 0 { 0.0 } else { 40.0 * z.f() };
                    e.set("geometry.vertical", vertical).unwrap();
                    (e, id)
                }
                10 => orden(&d, id, "mask.component", json!({"id": id.unwrap(), "component": 0, "action": "invert"})),
                _ => orden(
                    &d,
                    id,
                    "mask.adjust",
                    json!({"id": id.unwrap(), "values": {"exposure": 3.0 * z.f() - 1.5, "amount": 100.0 * z.f()}}),
                ),
            };
            pila.push(nuevo);
            let (d, id) = pila.last().unwrap();
            let lado = [384, 384, 384, 230][z.n(4)];
            let roja = id.filter(|_| z.n(2) == 0).map(|i| i as u16);
            let (mut a, mut b) = (vec![], vec![]);
            con += trazos(|| a = vista(&s, d, lado, roja, &etapas));
            sin += trazos(|| b = sin_guardar(&s, d, lado, roja));
            assert_eq!(a.len(), b.len());
            let distintos = a.iter().zip(&b).filter(|(p, q)| p != q).count();
            assert_eq!(distintos, 0, "secuencia {semilla}, paso {paso}, cambio {que}, lado {lado}, máscara {roja:?}");
        }
    }
    assert!(hechos.iter().all(|n| *n > 3), "cambios sin probar: {hechos:?}");
    eprintln!("trazos hechos con lo guardado: {con}; sin guardar: {sin}");
    assert!(con * 2 < sin, "lo guardado apenas se usa: {con} de {sin}");
}

/// C2 y C3, contados y no cronometrados: un deslizador no vuelve a pintar nada, y pintar hace sólo el trazo que crece.
#[test]
fn se_hace_solo_lo_que_falta() {
    let Some(_uno) = turno() else { return };
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let (nada, etapas) = (json!({}), StageCache::default());
    let (d, id) = pintada(30, 0.04, nada.clone());
    assert_eq!(trazos(|| drop(vista(&s, &d, 384, None, &etapas))), 30);
    let mut otro = d.clone();
    for i in 1..5 {
        otro.set("light.exposure", 0.1 * f64::from(i)).unwrap();
        assert_eq!(trazos(|| drop(vista(&s, &otro, 384, None, &etapas))), 0, "la exposición volvió a pintar");
    }
    for n in [5, 20, 40, 60] {
        let (e, _) = trazo(&d, id, 30, n, 0.04, &nada);
        assert_eq!(trazos(|| drop(vista(&s, &e, 384, None, &etapas))), 1, "con {n} puntos del trazo");
    }
    // en un tamaño nuevo (el borrador del arrastre) se pinta todo una vez, y después sólo el que crece
    let (e, _) = trazo(&d, id, 30, 10, 0.04, &nada);
    assert_eq!(trazos(|| drop(vista(&s, &e, 230, None, &etapas))), 31);
    let (e, _) = trazo(&d, id, 30, 25, 0.04, &nada);
    assert_eq!(trazos(|| drop(vista(&s, &e, 230, None, &etapas))), 1);
    // deshacer el trazo no pinta nada: es lo que había antes de él
    assert_eq!(trazos(|| drop(vista(&s, &d, 230, None, &etapas))), 0);
    assert_eq!(trazos(|| drop(vista(&s, &d, 384, None, &etapas))), 0);
}

/// Un pincel de más de 4.096 toques lo hace la GPU por tandas, y da lo que la CPU, a un nivel como mucho.
#[test]
fn un_pincel_de_muchos_toques_va_por_la_gpu_y_da_lo_de_la_cpu() {
    let Some(_uno) = turno() else { return };
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let (d, id) = pintada(40, 0.01, json!({}));
    let id = id.unwrap() as u16;
    let puntos: usize = d.develop.masks[0]
        .components
        .iter()
        .map(|c| match &c.shape {
            lightcraft_develop::MaskShape::Brush { strokes } => strokes.iter().map(|t| t.points.len()).sum(),
            _ => 0,
        })
        .sum();
    assert!(puntos > 2 * 4096, "la prueba no pasa de una tanda: {puntos} toques");
    let gpu = vista(&s, &d, 384, Some(id), &StageCache::default());
    let peor = peor(&gpu, &por_la_cpu(&s, &d, 384, Some(id)));
    assert!(peor <= 1, "la GPU y la CPU se separan {peor} niveles");
    assert!(gpu.iter().any(|p| p[0] > 200) && gpu.iter().any(|p| p[0] < 5), "la máscara no tiene de todo");
}

/// El pincel invertido, el que lleva un trazo con «Auto Mask» y dos máscaras con los mismos trazos, una sobre la foto y otra sobre
/// la foto ya corregida (así las guardaba Lightcraft antes), dan lo de la CPU con lo guardado puesto.
#[test]
fn invertido_automatico_y_sobre_la_corregida_dan_lo_de_la_cpu() {
    let Some(_uno) = turno() else { return };
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let etapas = StageCache::default();
    let (d, id) = pintada(2, 0.1, json!({}));
    let mirar = |d: &Develop, id: u32, que: &str| {
        let g = vista(&s, d, 384, Some(id as u16), &etapas);
        let peor = peor(&g, &por_la_cpu(&s, d, 384, Some(id as u16)));
        assert!(peor <= 1, "{que}: la GPU y la CPU se separan {peor} niveles");
        g
    };
    let roja = id.unwrap();
    let normal = mirar(&d, roja, "tal cual");
    let (inv, _) = orden(&d, id, "mask.component", json!({"id": roja, "component": 0, "action": "invert"}));
    assert!(mirar(&inv, roja, "invertido") != normal);
    assert!(mirar(&d, roja, "tal cual, tras invertir") == normal, "invertir tocó lo guardado");
    let (auto, _) = trazo(&d, id, 5, 60, 0.1, &json!({"autoMask": true}));
    let con_auto = mirar(&auto, roja, "con un trazo automático");
    let (no_auto, _) = trazo(&d, id, 5, 60, 0.1, &json!({}));
    assert!(
        mirar(&no_auto, roja, "con el mismo trazo sin automático") != con_auto,
        "«Auto Mask» no hace nada en esta foto"
    );
    // la segunda máscara, con los mismos trazos, sobre la foto ya corregida: con perspectiva, cae en otro sitio
    let mut dos = d.clone();
    let mut otra = dos.develop.masks[0].clone();
    (otra.id, otra.on_photo) = (roja + 1, !otra.on_photo);
    dos.develop.masks.push(otra);
    dos.set("geometry.vertical", 40.0).unwrap();
    let una = mirar(&dos, roja, "sobre la foto");
    assert!(
        mirar(&dos, roja + 1, "sobre la corregida") != una,
        "las dos máscaras salen iguales: la prueba no distingue"
    );
}

/// Con la presión de un lápiz pinta la CPU: se guarda igual, y un deslizador tampoco la repite.
#[test]
fn la_presion_tambien_se_guarda() {
    let Some(_uno) = turno() else { return };
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let presion: Vec<f64> = (0..60).map(|i| 0.2 + 0.8 * f64::from(i) / 59.0).collect();
    let (d, id) = pintada(3, 0.05, json!({"pressure": presion}));
    let etapas = StageCache::default();
    assert_eq!(trazos(|| drop(vista(&s, &d, 384, None, &etapas))), 3);
    let mut e = d.clone();
    e.set("light.exposure", 0.7).unwrap();
    let mut a = vec![];
    assert_eq!(trazos(|| a = vista(&s, &e, 384, None, &etapas)), 0);
    assert!(a == vista(&s, &e, 384, None, &StageCache::default()));
    // y un trazo sin presión detrás no parte de lo que hizo la CPU: la vista no puede depender de lo guardado
    let (f, _) = trazo(&e, id, 9, 60, 0.05, &json!({}));
    let mut a = vec![];
    assert_eq!(trazos(|| a = vista(&s, &f, 384, None, &etapas)), 4);
    assert!(a == vista(&s, &f, 384, None, &StageCache::default()));
}

/// Un trazo de `n` toques, el `k`, de lado a lado: sus puntos quedan a menos de un cuarto de radio, y cada uno es un toque.
fn raya(k: usize, n: usize, tam: f64) -> lightcraft_develop::BrushStroke {
    let y = 0.05 + 0.9 * (k as f64 * 0.37).fract();
    let points = (0..n).map(|i| lightcraft_geom::Point { x: 0.1 + 0.8 * i as f64 / n as f64, y }).collect();
    lightcraft_develop::BrushStroke { points, size: tam, flow: 30.0, ..Default::default() }
}

fn con_trazos(d: &Develop, trazos: Vec<lightcraft_develop::BrushStroke>) -> Develop {
    let mut d = d.clone();
    match &mut d.develop.masks[0].components[0].shape {
        lightcraft_develop::MaskShape::Brush { strokes } => *strokes = trazos,
        _ => unreachable!(),
    }
    d
}

/// Quién pinta, la GPU o la CPU, lo deciden los trazos y el tamaño, no lo guardado: pasado el tope de trabajo, la CPU los hace
/// todos aunque la GPU tuviera ya los de antes. El tope son 2^37 toques por píxel de la zona de cada trazo.
#[test]
fn el_tope_de_trabajo_no_depende_de_lo_guardado() {
    let Some(_uno) = turno() else { return };
    let (w, h) = (4000usize, 3000usize);
    let src =
        std::sync::Arc::new(lightcraft_raster::Rgb32f { width: w, height: h, data: vec![[0.2, 0.3, 0.25]; w * h] });
    let mirar = |d: &Develop, etapas: &StageCache| {
        let r = RenderRequest { space: OutputSpace::DisplayP3, depth: OutputDepth::U8, ..RenderRequest::fit(w, h) };
        match lightcraft_gpu::try_render(&src, &SourceInfo::default(), &d.effective(), &r, Some(etapas)) {
            Ok(r) => r.image.data,
            Err(_) => panic!("la vista no fue por la GPU: {:?}", lightcraft_gpu::unavailable_reason()),
        }
    };
    let (d, id) =
        manos::pintar(&Develop::neutral(), w as u32, h as u32, None, &[[0.5, 0.5]], &json!({"size": 0.05})).unwrap();
    let (d, _) =
        mascaras::aplicar(&d, w as u32, h as u32, id, "mask.adjust", &json!({"values": {"exposure": 1.0}})).unwrap();
    // de arriba abajo de la foto, la zona de un trazo es casi toda: 0,82 × 1,00 de 12 MP, y con 4.000 toques, 3,9e10. Tres caben
    // en 2^37 (1,37e11); cuatro, no. Con el mismo pincel y 4.000 toques de lado a lado, cabrían los cuatro.
    let zeta = |k: usize, n: usize| {
        let mut r = raya(k, n, 0.004);
        for (i, p) in r.points.iter_mut().enumerate() {
            p.y = 0.004 + 0.992 * i as f64 / n as f64;
            p.x += 0.001 * k as f64;
        }
        r
    };
    for (cuantos, de_que, sigue) in [(4, "de esquina a esquina", false), (4, "de lado a lado", true)] {
        let con = |n: usize| {
            con_trazos(&d, (0..n).map(|k| if sigue { raya(k, 4000, 0.004) } else { zeta(k, 4000) }).collect())
        };
        let etapas = StageCache::default();
        assert_eq!(trazos(|| drop(mirar(&con(cuantos - 1), &etapas))), cuantos - 1);
        let mut a = vec![];
        let hechos = trazos(|| a = mirar(&con(cuantos), &etapas));
        assert_eq!(hechos, if sigue { 1 } else { cuantos }, "{de_que}: ¿la GPU o la CPU?");
        assert!(a == mirar(&con(cuantos), &StageCache::default()), "{de_que}");
    }
}

/// Un trazo de más de 4.096 toques, en varias partes, da lo de la CPU: al pintar, al borrar y con otro trazo antes y después.
#[test]
fn un_trazo_muy_largo_va_por_partes_y_da_lo_de_la_cpu() {
    let Some(_uno) = turno() else { return };
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let (d, id) = pintada(1, 0.05, json!({}));
    let id = id.unwrap() as u16;
    for (tam, borrar) in [(0.02, false), (0.12, false), (0.05, true)] {
        // una espiral de 10.000 toques, que se pisa a sí misma: lo acumulado en una parte cuenta en la siguiente
        let mut largo = raya(0, 10_000, tam);
        for (i, p) in largo.points.iter_mut().enumerate() {
            let (a, r) = (f64::from(i as u32) * 0.004, 0.05 + 0.3 * i as f64 / 10_000.0);
            *p = lightcraft_geom::Point { x: 0.5 + r * a.cos(), y: 0.5 + r * a.sin() };
        }
        (largo.flow, largo.erase) = (0.4, borrar);
        let mut trazos_ = vec![raya(1, 300, 0.2), largo, raya(4, 300, 0.05)];
        trazos_[0].flow = 80.0;
        let e = con_trazos(&d, trazos_);
        let etapas = StageCache::default();
        let mut gpu = vec![];
        assert_eq!(trazos(|| gpu = vista(&s, &e, 384, Some(id), &etapas)), 3, "no fue por la GPU");
        let peor = peor(&gpu, &por_la_cpu(&s, &e, 384, Some(id)));
        assert!(peor <= 1, "tamaño {tam}, borrar {borrar}: la GPU y la CPU se separan {peor} niveles");
        // y la vista siguiente, con lo guardado, es la misma
        assert!(gpu == vista(&s, &e, 384, Some(id), &etapas));
        let corto = con_trazos(&d, vec![raya(1, 300, 0.2)]);
        assert!(gpu != vista(&s, &corto, 384, Some(id), &etapas), "el trazo largo no se ve: la prueba no mira nada");
    }
}

/// Con 12 MP un plano son 46 MB y caben cinco. Cinco máscaras de dos trazos piden diez: se quedan las cinco enteras, y un
/// deslizador no vuelve a pintar ninguna. Con seis ya no caben, pero la memoria no pasa del tope.
#[test]
fn en_grande_se_quedan_los_pinceles_enteros() {
    let Some(_uno) = turno() else { return };
    let (w, h) = (4000usize, 3000usize);
    let src =
        std::sync::Arc::new(lightcraft_raster::Rgb32f { width: w, height: h, data: vec![[0.2, 0.3, 0.25]; w * h] });
    let mirar = |d: &Develop, etapas: &StageCache| {
        let r = RenderRequest { space: OutputSpace::DisplayP3, depth: OutputDepth::U8, ..RenderRequest::fit(w, h) };
        assert!(lightcraft_gpu::try_render(&src, &SourceInfo::default(), &d.effective(), &r, Some(etapas)).is_ok());
    };
    let (etapas, vacia) = (StageCache::default(), StageCache::default());
    let mut d = Develop::neutral();
    for k in 0..5 {
        let mut id = None;
        for t in 0..2 {
            let y = 0.1 + 0.16 * f64::from(k) + 0.05 * f64::from(t);
            (d, id) = manos::pintar(&d, w as u32, h as u32, id, &[[0.2, y], [0.7, y]], &json!({"size": 0.02})).unwrap();
        }
        (d, _) = mascaras::aplicar(&d, w as u32, h as u32, id, "mask.adjust", &json!({"values": {"exposure": 0.2}}))
            .unwrap();
    }
    assert_eq!(trazos(|| mirar(&d, &etapas)), 10);
    let mut otro = d.clone();
    otro.set("light.exposure", 0.4).unwrap();
    assert_eq!(trazos(|| mirar(&otro, &etapas)), 0, "se echan unas a otras");
    (d, _) = manos::pintar(&d, w as u32, h as u32, None, &[[0.2, 0.95], [0.7, 0.95]], &json!({"size": 0.02})).unwrap();
    mirar(&d, &etapas);
    mirar(&Develop::neutral(), &vacia);
    let pintado = lightcraft_gpu::stage_bytes(&etapas) - lightcraft_gpu::stage_bytes(&vacia);
    assert!((200 << 20..=256 << 20).contains(&pintado), "{} MB de lo pintado", pintado >> 20);
}

/// Pintar en una máscara no echa de lo guardado las otras: cada paso ocupa el sitio del anterior.
#[test]
fn pintar_no_echa_las_otras() {
    let Some(_uno) = turno() else { return };
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let (nada, etapas) = (json!({}), StageCache::default());
    let (mut d, _) = pintada(3, 0.05, nada.clone());
    let mut id = None;
    for k in 0..3 {
        (d, id) = trazo(&d, None, k, 60, 0.03, &nada);
    }
    vista(&s, &d, 384, None, &etapas);
    for n in 5..30 {
        let (e, _) = trazo(&d, id, 7, n, 0.04, &nada);
        assert_eq!(trazos(|| drop(vista(&s, &e, 384, None, &etapas))), 1, "con {n} puntos");
    }
}

/// Si la GPU falla a mitad de una vista, lo pintado puede haberse quedado a medias: se tira y se vuelve a pintar.
#[test]
fn un_fallo_de_la_gpu_tira_lo_guardado() {
    let Some(_uno) = turno() else { return };
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let etapas = StageCache::default();
    let (d, _) = pintada(4, 0.05, json!({}));
    let bien = vista(&s, &d, 384, None, &etapas);
    assert!(lightcraft_gpu::stage_bytes(&etapas) > 0);
    lightcraft_gpu::inject_fault(lightcraft_gpu::Fault::DropWork);
    let r = RenderRequest { space: OutputSpace::DisplayP3, depth: OutputDepth::U8, ..RenderRequest::fit(384, 384) };
    let fallo =
        lightcraft_gpu::try_render(&s.working_for(&d), &SourceInfo::default(), &d.effective(), &r, Some(&etapas));
    lightcraft_gpu::reset_failures();
    assert!(fallo.is_err(), "el fallo simulado no hizo fallar la vista");
    assert_eq!(lightcraft_gpu::stage_bytes(&etapas), 0, "quedó algo de la vista que falló");
    let mut otra = vec![];
    assert_eq!(trazos(|| otra = vista(&s, &d, 384, None, &etapas)), 4, "se sirvió lo de la vista que falló");
    assert!(otra == bien);
}

/// C4: lo guardado cuenta en la memoria de la vista, tiene tope y se suelta con la foto.
#[test]
fn lo_guardado_se_cuenta_y_se_suelta() {
    let Some(_uno) = turno() else { return };
    let s = Session::from_bytes(&prueba::tiff()).unwrap();
    let etapas = StageCache::default();
    let plano = ANCHO * ALTO * 4;
    vista(&s, &Develop::neutral(), 384, None, &etapas);
    let base = lightcraft_gpu::stage_bytes(&etapas);
    let (mut d, id) = pintada(2, 0.05, json!({}));
    vista(&s, &d, 384, None, &etapas);
    assert_eq!(
        lightcraft_gpu::stage_bytes(&etapas),
        base + 2 * plano,
        "el pincel entero, y todo menos su último trazo"
    );
    // mientras crece un trazo, siguen siendo dos: cada paso ocupa el sitio del anterior
    for n in 5..30 {
        let (e, _) = trazo(&d, id, 1, n, 0.05, &json!({}));
        vista(&s, &e, 384, None, &etapas);
        let hay = lightcraft_gpu::stage_bytes(&etapas) - base;
        assert!(hay <= 3 * plano, "con {n} puntos hay {} planos", hay / plano);
    }
    // de cada pincel, dos: con trece trazos en éste y otras tres máscaras de un trazo, 2 + 3
    for k in 2..13 {
        (d, _) = trazo(&d, id, k, 60, 0.05, &json!({}));
        vista(&s, &d, 384, None, &etapas);
    }
    for k in 0..3 {
        (d, _) = trazo(&d, None, k, 60, 0.03, &json!({}));
        vista(&s, &d, 384, None, &etapas);
    }
    assert_eq!(lightcraft_gpu::stage_bytes(&etapas), base + 5 * plano, "dos planos de cada pincel como mucho");
    let otra = Session::from_bytes(&prueba::tiff()).unwrap();
    // de tamaños, los dos que guarda la vista: lo pintado en los demás se va con ellos
    let (una, _) = pintada(1, 0.05, json!({}));
    let (con, sin) = (StageCache::default(), StageCache::default());
    let mut puntos = vec![];
    for lado in [384, 230, 300] {
        puntos.push(vista(&s, &una, lado, None, &con).len());
        vista(&s, &Develop::neutral(), lado, None, &sin);
    }
    let pintado = lightcraft_gpu::stage_bytes(&con) - lightcraft_gpu::stage_bytes(&sin);
    assert_eq!(pintado, 4 * (puntos[1] + puntos[2]), "sólo los dos últimos tamaños");
    drop((s, con, sin));
    assert_eq!(lightcraft_gpu::stage_bytes(&etapas), 0, "sin la foto no queda nada suyo");
    vista(&otra, &Develop::neutral(), 384, None, &etapas);
    let queda = lightcraft_gpu::stage_bytes(&etapas);
    assert_eq!(queda, base, "la foto de antes dejó algo: {queda} y no {base}");
}
