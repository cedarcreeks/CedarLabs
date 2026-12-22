//! T041: la medida del negativo se hace dentro del recorte, como la de Lightcraft (`negative::measure_scan`). Un escaneo del
//! V100 trae el portanegativos, que es opaco: más denso que cualquier película, y medido con ella pasa por el blanco del
//! positivo. El juez es el mismo negativo sin portanegativos en el fichero: medido dentro del recorte tiene que dar lo mismo,
//! al bit (la entrada va píxel a píxel).

use cedar_develop::{DEFAULT_BORDER, Develop, Interpretation, Session};
use cedar_engine::codec::{ExportFormat, encode};
use cedar_engine::icc::srgb_profile;
use cedar_engine::tone::{RenderBuffer, RenderData};
use lightcraft_geom::{Orientation, Rect};

/// Lo que mide el fotograma, y lo que queda a cada lado: izquierda, derecha, arriba y abajo.
const FOTO: (usize, usize) = (240, 160);
const FUERA: (usize, usize, usize, usize) = (60, 24, 40, 16);
const OPACO: [u16; 3] = [12, 9, 7];

/// Un píxel del fotograma: un negativo color con su rampa y `textura`, una trama fina.
fn pixel(x: usize, y: usize, textura: f64) -> [u16; 3] {
    let t = x as f64 / (FOTO.0 - 1) as f64;
    let v = 0.80 - 0.55 * t + textura * ((x * 7 + y * 13) % 17) as f64 / 17.0 - 0.04 * y as f64 / FOTO.1 as f64;
    [v, v * 0.72, v * 0.48].map(|c| (c * 65535.0).round() as u16)
}

fn pelicula(x: usize, y: usize) -> [u16; 3] {
    pixel(x, y, 0.03)
}

/// Sin textura, para lo que se mide interpolando: promediar la trama quita sus picos y mueve el blanco un 2,5 %.
fn pelicula_lisa(x: usize, y: usize) -> [u16; 3] {
    pixel(x, y, 0.0)
}

fn sesion(w: usize, h: usize, px: impl Fn(usize, usize) -> [u16; 3]) -> Session {
    let datos: Vec<u16> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let p = px(x, y);
            [p[0], p[1], p[2], u16::MAX]
        })
        .collect();
    let buf = RenderBuffer { width: w as u32, height: h as u32, channels: 4, data: RenderData::U16(datos) };
    let tiff = encode(&buf, &srgb_profile(), ExportFormat::Tiff16).unwrap();
    Session::from_bytes(&tiff).unwrap()
}

fn sin_portanegativos() -> Session {
    sesion(FOTO.0, FOTO.1, pelicula)
}

/// El mismo fotograma dentro de un escaneo con el portanegativos alrededor.
fn con_portanegativos() -> Session {
    let (izq, der, arr, aba) = FUERA;
    sesion(FOTO.0 + izq + der, FOTO.1 + arr + aba, |x, y| {
        if (izq..izq + FOTO.0).contains(&x) && (arr..arr + FOTO.1).contains(&y) {
            pelicula(x - izq, y - arr)
        } else {
            OPACO
        }
    })
}

fn negativo() -> Develop {
    Develop { interpretation: Interpretation::negative_colour(), ..Develop::neutral() }
}

/// El fotograma dentro del escaneo, de 0 a 1, visto con la orientación `o`.
fn recuadro(o: Orientation) -> Rect {
    let (izq, der, arr, aba) = FUERA;
    let (w, h) = ((FOTO.0 + izq + der) as f64, (FOTO.1 + arr + aba) as f64);
    let (x0, y0, x1, y1) = (izq as f64 / w, arr as f64 / h, (izq + FOTO.0) as f64 / w, (arr + FOTO.1) as f64 / h);
    use Orientation::*;
    match o {
        Normal => Rect::new(x0, y0, x1, y1),
        FlipH => Rect::new(1.0 - x1, y0, 1.0 - x0, y1),
        Rotate180 => Rect::new(1.0 - x1, 1.0 - y1, 1.0 - x0, 1.0 - y0),
        FlipV => Rect::new(x0, 1.0 - y1, x1, 1.0 - y0),
        Transpose => Rect::new(y0, x0, y1, x1),
        Rotate90 => Rect::new(1.0 - y1, x0, 1.0 - y0, x1),
        Transverse => Rect::new(1.0 - y1, 1.0 - x1, 1.0 - y0, 1.0 - x0),
        Rotate270 => Rect::new(y0, 1.0 - x1, y1, 1.0 - x0),
    }
}

const ORIENTACIONES: [Orientation; 8] = {
    use Orientation::*;
    [Normal, FlipH, Rotate180, FlipV, Transpose, Rotate90, Transverse, Rotate270]
};

fn medida(s: &Session, d: &Develop) -> lightcraft_develop::NegativeMeasurement {
    s.measure_negative(d, DEFAULT_BORDER).unwrap().interpretation.negative.unwrap().measured.unwrap()
}

#[test]
fn el_portanegativos_fuera_del_recorte_no_cuenta() {
    let buena = medida(&sin_portanegativos(), &negativo());
    let s = con_portanegativos();
    // El control: sin recorte, el portanegativos es lo más denso y la medida sale otra.
    assert_ne!(medida(&s, &negativo()), buena, "el escaneo de prueba no engaña a nadie");
    for o in ORIENTACIONES {
        let mut d = negativo();
        d.develop.orientation = o;
        d.develop.crop.geometry.rect = recuadro(o);
        assert_eq!(medida(&s, &d), buena, "{o:?}");
    }
}

/// Si algo opaco se cuela en la medida, se dice: la conversión sale oscura y plana, y no parece culpa del recorte.
#[test]
fn se_avisa_si_la_medida_cogio_algo_opaco() {
    let s = con_portanegativos();
    let mut d = negativo();
    assert!(!d.measured_opaque(), "sin medir no hay nada que avisar");
    assert!(s.measure_negative(&d, DEFAULT_BORDER).unwrap().measured_opaque(), "con el portanegativos dentro");
    d.develop.crop.geometry.rect = recuadro(Orientation::Normal);
    assert!(!s.measure_negative(&d, DEFAULT_BORDER).unwrap().measured_opaque(), "recortado a la película");
}

/// Con el recorte girado se mide el fotograma enderezado, con cualquier orientación. El fotograma está torcido en el escaneo
/// justo lo que el recorte lo endereza: al revés, o sin orientar, el recorte se llevaría esquinas del portanegativos. El
/// muestreo interpola, así que la medida no sale al bit: a menos de un 0,5 % de la del fotograma suelto
/// (medido, 0,08 % como mucho).
#[test]
fn un_recorte_girado_mide_el_fotograma_enderezado() {
    let buena = medida(&sesion(FOTO.0, FOTO.1, pelicula_lisa), &negativo());
    let r = recuadro(Orientation::Normal);
    let (izq, der, arr, aba) = FUERA;
    let (w, h) = (FOTO.0 + izq + der, FOTO.1 + arr + aba);
    for angulo in [-9.0f64, 7.0] {
        for o in ORIENTACIONES {
            // El escaneo, como lo da el escáner; `o` lo pone derecho (w × h) y el giro endereza el fotograma.
            let (sw, sh) = if o.swaps_axes() { (h, w) } else { (w, h) };
            let s = sesion(sw, sh, |x, y| {
                let (x, y) = orientado(o, x, y, sw, sh);
                let (sen, cos) = angulo.to_radians().sin_cos();
                let (dx, dy) = (x as f64 + 0.5 - w as f64 / 2.0, y as f64 + 0.5 - h as f64 / 2.0);
                let (fx, fy) = (cos * dx - sen * dy + w as f64 / 2.0, sen * dx + cos * dy + h as f64 / 2.0);
                let (fx, fy) = (fx - izq as f64, fy - arr as f64);
                if (0.0..FOTO.0 as f64).contains(&fx) && (0.0..FOTO.1 as f64).contains(&fy) {
                    pelicula_lisa(fx as usize, fy as usize)
                } else {
                    OPACO
                }
            });
            let mut d = negativo();
            d.develop.orientation = o;
            d.develop.crop.geometry.rect = r;
            d.develop.crop.geometry.angle = angulo;
            let m = medida(&s, &d);
            for (que, a, b) in
                [("base", m.base, buena.base), ("negro", m.black, buena.black), ("blanco", m.white, buena.white)]
            {
                for c in 0..3 {
                    assert!((a[c] / b[c] - 1.0).abs() < 0.005, "{o:?} {angulo}°, {que}: {a:?} y no {b:?}");
                }
            }
        }
    }
}

/// Dónde queda el píxel (x, y) de una imagen de w × h vista con la orientación `o`.
fn orientado(o: Orientation, x: usize, y: usize, w: usize, h: usize) -> (usize, usize) {
    use Orientation::*;
    match o {
        Normal => (x, y),
        FlipH => (w - 1 - x, y),
        Rotate180 => (w - 1 - x, h - 1 - y),
        FlipV => (x, h - 1 - y),
        Transpose => (y, x),
        Rotate90 => (h - 1 - y, x),
        Transverse => (h - 1 - y, w - 1 - x),
        Rotate270 => (y, w - 1 - x),
    }
}

/// Un recorte sin nada que medir es un error que lo dice: no se mide el escaneo entero en su lugar.
#[test]
fn un_recorte_sin_pixeles_se_dice() {
    let s = con_portanegativos();
    for (que, rect, angulo) in [
        ("fino", Rect::new(0.5, 0.2, 0.5005, 0.8), 0.0),
        ("fino y girado", Rect::new(0.5, 0.2, 0.5005, 0.8), 12.0),
        ("del todo fuera", Rect::new(1.2, 0.2, 1.6, 0.8), 0.0),
        // Girado, el revelado cambia un recorte del todo fuera por la imagen entera.
        ("del todo fuera y girado", Rect::new(1.6, 0.2, 1.9, 0.8), 5.0),
        ("en la esquina que el giro deja vacía", Rect::new(0.0, 0.0, 0.02, 0.02), 40.0),
        // Toca el escaneo sólo por su borde, que la medida deja fuera.
        ("con el escaneo sólo en su borde", Rect::new(0.0, 0.0, 0.22, 0.22), -40.0),
    ] {
        let mut d = negativo();
        d.develop.crop.geometry.rect = rect;
        d.develop.crop.geometry.angle = angulo;
        match s.measure_negative(&d, DEFAULT_BORDER) {
            Ok(m) => panic!("{que}: midió {:?}", m.interpretation.negative.unwrap().measured),
            Err(e) => assert!(e.to_string().contains("el recorte es demasiado pequeño para medir"), "{que}: {e}"),
        }
    }
}
