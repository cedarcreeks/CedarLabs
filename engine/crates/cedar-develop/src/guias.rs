//! Las guías de composición del recorte (I13.5, G2, DT045): las de Lightcraft (`ui-egui`, `panels/crop_overlay.rs`, en el
//! commit de [`crate::LIGHTCRAFT_REV`]), portadas con las mismas operaciones en `f32` para que salgan bit a bit. Cada guía
//! son polilíneas en coordenadas del recorte (`(u, v)` de 0 a 1: `u` a lo ancho, `v` hacia abajo); quien las dibuja las
//! lleva al marco girado. El juez es el fichero de Lightcraft tal cual, compilado en `tests/guias.rs` con sus tests.

/// Una guía del menú «Superposición» de la herramienta de recorte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guia {
    Tercios,
    Rejilla,
    Aurea,
    Diagonal,
    Triangulo,
    Espiral,
    Ninguna,
}

/// Las guías en el orden del menú de Lightcraft, con su id (el suyo) y su nombre en español.
pub const GUIAS: &[(Guia, &str, &str)] = &[
    (Guia::Tercios, "thirds", "Tercios"),
    (Guia::Rejilla, "grid", "Rejilla"),
    (Guia::Aurea, "golden", "Proporción áurea"),
    (Guia::Diagonal, "diagonal", "Diagonal"),
    (Guia::Triangulo, "triangle", "Triángulo"),
    (Guia::Espiral, "spiral", "Espiral"),
    (Guia::Ninguna, "none", "Ninguna"),
];

/// La guía de un id de [`GUIAS`].
pub fn guia(id: &str) -> Option<Guia> {
    GUIAS.iter().find(|(_, i, _)| *i == id).map(|(g, _, _)| *g)
}

/// Las polilíneas de `guia` sobre un recorte de `w` × `h` (píxeles o cualquier unidad). `orientacion` (0..4) refleja las
/// asimétricas (el triángulo y la espiral): el bit 0, a lo ancho; el 1, a lo alto (`⇧O` en Lightcraft).
pub fn trazos(guia: Guia, orientacion: u8, w: f32, h: f32) -> Vec<Vec<(f32, f32)>> {
    let (w, h) = (w.max(1e-3), h.max(1e-3));
    let lineas = |fracciones: &[f32]| {
        fracciones.iter().flat_map(|&f| [vec![(f, 0.0), (f, 1.0)], vec![(0.0, f), (1.0, f)]]).collect()
    };
    let salida: Vec<Vec<(f32, f32)>> = match guia {
        Guia::Ninguna => vec![],
        Guia::Tercios => lineas(&[1.0 / 3.0, 2.0 / 3.0]),
        Guia::Rejilla => lineas(&(1..8).map(|i| i as f32 / 8.0).collect::<Vec<_>>()),
        Guia::Aurea => lineas(&[0.382, 0.618]),
        // a 45° (en píxeles) desde cada esquina hasta el lado de enfrente
        Guia::Diagonal => {
            let (du, dv) = (w.min(h) / w, w.min(h) / h);
            vec![
                vec![(0.0, 0.0), (du, dv)],
                vec![(1.0, 0.0), (1.0 - du, dv)],
                vec![(0.0, 1.0), (du, 1.0 - dv)],
                vec![(1.0, 1.0), (1.0 - du, 1.0 - dv)],
            ]
        }
        // la diagonal principal y las perpendiculares a ella desde las otras dos esquinas
        Guia::Triangulo => {
            let pie = |px: f32, py: f32| {
                let n = (w * w + h * h).sqrt();
                let (dx, dy) = (w / n, h / n);
                let t = px * dx + py * dy;
                (t * dx / w, t * dy / h)
            };
            vec![vec![(0.0, 0.0), (1.0, 1.0)], vec![(1.0, 0.0), pie(w, 0.0)], vec![(0.0, 1.0), pie(0.0, h)]]
        }
        Guia::Espiral => espiral(w, h),
    };
    let (fu, fv) = (orientacion & 1 == 1, orientacion & 2 == 2);
    let reflejar = |(u, v): (f32, f32)| (if fu { 1.0 - u } else { u }, if fv { 1.0 - v } else { v });
    match guia {
        Guia::Triangulo | Guia::Espiral => salida.into_iter().map(|l| l.into_iter().map(reflejar).collect()).collect(),
        _ => salida,
    }
}

/// La espiral áurea: cuadrados quitados a un rectángulo áureo (izquierda, arriba, derecha, abajo…), un cuarto de círculo
/// en cada uno, unidos en una curva; y los bordes de los cuadrados. Los cuadrados salen de un rectángulo `PHI × 1` sea cual
/// sea el recorte, y se estira al final: así la guía está completa en cualquier proporción (Lightcraft #2393).
fn espiral(w: f32, h: f32) -> Vec<Vec<(f32, f32)>> {
    const PHI: f32 = std::f32::consts::GOLDEN_RATIO;
    // se trabaja apaisado y se traspone en un recorte vertical
    let vertical = h > w;
    let (rw, rh) = (PHI, 1.0);
    let (mut x, mut y, mut cw, mut ch) = (0.0f32, 0.0f32, rw, rh);
    let mut curva = Vec::new();
    let mut cuadrados = Vec::new();
    for k in 0..10 {
        let s = cw.min(ch);
        if s < rw.min(rh) * 0.01 {
            break;
        }
        // esquina del cuadrado, centro del arco y ángulo de partida (grados, y hacia abajo)
        let (sx, sy, cx, cy, a0) = match k % 4 {
            0 => (x, y, x + s, y + s, 180.0f32),
            1 => (x, y, x, y + s, 270.0),
            2 => (x + cw - s, y, x + cw - s, y, 0.0),
            _ => (x, y + ch - s, x + s, y + ch - s, 90.0),
        };
        for i in 0..=12 {
            let a = (a0 + 90.0 * i as f32 / 12.0).to_radians();
            curva.push((cx + s * a.cos(), cy + s * a.sin()));
        }
        cuadrados.push(vec![(sx, sy), (sx + s, sy), (sx + s, sy + s), (sx, sy + s), (sx, sy)]);
        match k % 4 {
            0 => {
                x += s;
                cw -= s;
            }
            1 => {
                y += s;
                ch -= s;
            }
            2 => cw -= s,
            _ => ch -= s,
        }
    }
    let normalizar = |(px, py): (f32, f32)| if vertical { (py / rh, px / rw) } else { (px / rw, py / rh) };
    cuadrados.push(curva);
    cuadrados.into_iter().map(|l| l.into_iter().map(normalizar).collect()).collect()
}
