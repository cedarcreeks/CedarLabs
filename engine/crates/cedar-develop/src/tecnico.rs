//! El técnico de laboratorio (T060, DT086; la ficha, en `docs/RESEARCH.md`): lee un negativo color en densidad sobre la base
//! de su película, dice qué le pasa y propone la copia que haría un laboratorio.
//!
//! Lo que hace un laboratorio, medido en las copias de dos carretes: imprime con una curva casi fija y de una foto a otra sólo
//! mueve la densidad que sale gris (a medias, según la densidad media) y el color (quita unos dos tercios de la dominante).
//! La medida de Lightcraft hace otra cosa: el negro y el blanco, en los extremos de cada foto, y la media de la escena, gris.

use cedar_engine::{Error, Result};
use lightcraft_color::perceptual::srgb_to_cielab;
use lightcraft_color::transfer::linear_to_srgb;
use lightcraft_develop::{Negative, NegativeMeasurement};
use lightcraft_pipeline::negative::{converter, scan_colour};
use lightcraft_raster::Rgb32f;
use rayon::prelude::*;

use crate::documento::DEFAULT_BORDER;

/// Lo más adentro que se busca el borde de la película, en partes del lado.
const HASTA: f64 = 0.14;
/// Lo que se quita además a cada lado: el filo del fotograma, que mezcla las dos cosas.
const MARGEN: f64 = 0.015;
/// Hasta dónde se sigue un filo torcido, en partes del lado.
const TORCIDO: f64 = 0.05;
/// En cuántas losetas se parte el lado largo para buscar la base, cuántas hacen falta y lo que varía, en densidad, una lisa.
const LOSETAS: usize = 200;
const BASE_MINIMA: usize = 20;
const LOSETA_LISA: f64 = 0.03;
/// Una línea lisa, entre el 10 y el 90 % de sus puntos, y lo que se aparta de la base la que aún lo es: junto a la montura
/// llega menos luz (hasta 0,11 medido).
const LISA: f64 = 0.06;
const PENUMBRA: f64 = 0.15;
/// La máscara naranja de un negativo color.
const MASCARA_ROJO_AZUL: f64 = 2.0;
const MASCARA_ROJO_VERDE: f64 = 1.5;
/// Menos luz que ésta no es de la película: la montura.
const MONTURA: f64 = 0.0015;
/// La luz más pequeña que se distingue.
const LUZ_MINIMA: f64 = 1e-6;
/// En blanco y negro, más luz que ésta es que no hay película delante.
const DESNUDA: f64 = 0.7;
/// Por debajo de esta densidad sobre la base no hay imagen: es el pie de la curva.
pub(crate) const SIN_IMAGEN: f64 = 0.05;
/// La parte de la foto que se deja fuera a cada extremo al buscar su negro y su blanco: la de la medida de Lightcraft.
const EXTREMO: f64 = 0.003;

/// Un negativo, en densidad sobre la base de su película, por canal.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Lectura {
    /// La película sin exponer, en luz lineal sRGB, como la mide Lightcraft.
    pub base: [f64; 3],
    /// La densidad media de la foto.
    pub media: [f64; 3],
    /// Lo menos y lo más denso de la foto.
    pub negro: [f64; 3],
    pub blanco: [f64; 3],
    /// La parte de la foto sin imagen en la película.
    pub vacio: f64,
    /// Dónde está la foto dentro del recorte, sin el borde que quede: izquierda, arriba, derecha y abajo, de 0 a 1.
    pub foto: [f64; 4],
}

/// Una caja en píxeles, sin su último borde.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Caja {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl Caja {
    /// La caja sin la parte `quita` de cada lado: los bordes de una foto llevan restos del filo y la sombra de la montura, y
    /// leer sólo el centro acercó las copias a las del laboratorio (de 5,55 a 5,05 de diferencia media).
    fn centro(self, quita: f64) -> Caja {
        let (x, y) = (((self.x1 - self.x0) as f64 * quita) as usize, ((self.y1 - self.y0) as f64 * quita) as usize);
        Caja { x0: self.x0 + x, y0: self.y0 + y, x1: self.x1 - x, y1: self.y1 - y }
    }
}

/// Una fila o una columna del escaneo: la mediana de cada canal, y el verde de su décima parte más clara y de la más oscura.
struct Linea {
    luz: [f64; 3],
    claro: f64,
    oscuro: f64,
}

impl Linea {
    fn de(px: impl Iterator<Item = [f64; 3]>) -> Linea {
        let v: Vec<[f64; 3]> = px.collect();
        let canal = |c: usize| {
            let mut s: Vec<f64> = v.iter().map(|p| p[c]).collect();
            s.sort_unstable_by(f64::total_cmp);
            s
        };
        let en = |s: &[f64], q: f64| s[((s.len() - 1) as f64 * q).round() as usize];
        let [r, g, b] = [0, 1, 2].map(canal);
        Linea { luz: [en(&r, 0.5), en(&g, 0.5), en(&b, 0.5)], claro: en(&g, 0.9), oscuro: en(&g, 0.1) }
    }

    /// Película sin exponer de punta a punta.
    fn es(&self, base: [f64; 3]) -> bool {
        naranja(self.luz) && densidad(self.oscuro, self.claro) <= LISA && densidad(self.luz[1], base[1]) <= PENUMBRA
    }

    /// La décima parte más clara de la línea, película sin exponer o su penumbra.
    fn toca(&self, base: [f64; 3]) -> bool {
        densidad(self.claro, base[1]) <= PENUMBRA
    }

    /// Más luz que la película: no la hay delante.
    fn desnuda(&self, base: [f64; 3]) -> bool {
        densidad(self.luz[1], base[1]) < -0.1
    }
}

pub(crate) fn densidad(luz: f64, base: f64) -> f64 {
    (base.max(LUZ_MINIMA) / luz.max(LUZ_MINIMA)).log10()
}

/// Las líneas de cada lado (arriba, abajo, izquierda, derecha), de fuera adentro, hasta [`HASTA`].
fn lados(px: &[[f64; 3]], w: usize, h: usize) -> Vec<Vec<Linea>> {
    let linea = |lado: usize, i: usize| {
        let largo = if lado < 2 { w } else { h };
        let (a, b) = (largo / 10, largo - largo / 10);
        Linea::de((a..b).map(|j| match lado {
            0 => px[i * w + j],
            1 => px[(h - 1 - i) * w + j],
            2 => px[j * w + i],
            _ => px[j * w + w - 1 - i],
        }))
    };
    (0..4usize).into_par_iter().map(|l| (0..hondo(l, w, h)).map(|i| linea(l, i)).collect()).collect()
}

/// Cuántas líneas de un lado se miran.
fn hondo(lado: usize, w: usize, h: usize) -> usize {
    (if lado < 2 { h } else { w } as f64 * HASTA) as usize
}

/// La base de la película: lo más claro que hay en el escaneo que sea liso y naranja, mirado por losetas. Nada de una foto deja
/// pasar más luz que la película sin exponer, y la luz desnuda, que sí, no es naranja.
fn base(px: &[[f64; 3]], w: usize, h: usize) -> Option<[f64; 3]> {
    let k = (w.max(h) / LOSETAS).max(1);
    let (tw, th) = (w / k, h / k);
    let losetas: Vec<[f64; 3]> = (0..tw * th)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % tw * k, i / tw * k);
            let filas = px[y * w..(y + k) * w].chunks_exact(w);
            let suma = filas.flat_map(|f| &f[x..x + k]).fold([0.0; 3], |s, p| [0, 1, 2].map(|c| s[c] + p[c]));
            suma.map(|v| v / (k * k) as f64)
        })
        .collect();
    let lisa = |x: usize, y: usize| {
        let vecinas = || (y - 1..=y + 1).flat_map(|b| (x - 1..=x + 1).map(move |a| (a, b)));
        let verdes = || vecinas().map(|(a, b)| losetas[b * tw + a][1]);
        densidad(verdes().fold(f64::INFINITY, f64::min), verdes().fold(0.0, f64::max)) <= LOSETA_LISA
    };
    let mut c: Vec<[f64; 3]> = (1..th.saturating_sub(1))
        .flat_map(|y| (1..tw.saturating_sub(1)).map(move |x| (x, y)))
        .filter(|&(x, y)| naranja(losetas[y * tw + x]) && lisa(x, y))
        .map(|(x, y)| losetas[y * tw + x])
        .collect();
    if c.len() < BASE_MINIMA {
        return None;
    }
    c.sort_unstable_by(|a, b| b[1].total_cmp(&a[1]));
    let tope = c[BASE_MINIMA / 2][1];
    c.retain(|p| densidad(p[1], tope) <= 0.02);
    Some([0, 1, 2].map(|i| {
        let mut s: Vec<f64> = c.iter().map(|p| p[i]).collect();
        s.sort_unstable_by(f64::total_cmp);
        s[((s.len() - 1) as f64 * 0.9).round() as usize]
    }))
}

/// La base, si además se ve en el borde: alguna línea del escaneo es película sin exponer de punta a punta. En una foto sin borde
/// lo más claro y liso es una sombra de la propia foto, y pasaría por base sin serlo.
fn base_del_borde(px: &[[f64; 3]], w: usize, h: usize) -> Option<[f64; 3]> {
    base(px, w, h).filter(|b| lados(px, w, h).iter().flatten().any(|l| l.es(*b)))
}

/// La base de un negativo color, leída en las líneas del borde que son película sin exponer de punta a punta: vale con menos borde que
/// [`base`], que pide losetas enteras (T097).
pub(crate) fn base_de_lineas(px: &[[f64; 3]], w: usize, h: usize) -> Option<[f64; 3]> {
    let lados = lados(px, w, h);
    mas_clara(lados.iter().flatten().filter(|l| naranja(l.luz) && densidad(l.oscuro, l.claro) <= LISA).collect())
}

/// La base de un negativo en blanco y negro (T086). No tiene color que la delate: es lo más claro del borde que es liso de punta a
/// punta y no es la luz desnuda. En seis escaneos de una película (24-dic), la base deja pasar de 0,38 a 0,41 de la luz y la luz
/// desnuda sale a 0,94.
pub(crate) fn base_bn(px: &[[f64; 3]], w: usize, h: usize) -> Option<[f64; 3]> {
    let lisa =
        |l: &&Linea| densidad(l.oscuro, l.claro) <= LISA && l.luz[1] > MONTURA && l.luz[1] < DESNUDA && !naranja(l.luz);
    let lados = lados(px, w, h);
    mas_clara(lados.iter().flatten().filter(lisa).collect())
}

/// El color de las más claras de unas líneas de película sin exponer.
fn mas_clara(lisas: Vec<&Linea>) -> Option<[f64; 3]> {
    let tope = lisas.iter().map(|l| l.luz[1]).fold(0.0, f64::max);
    let cerca: Vec<&&Linea> = lisas.iter().filter(|l| densidad(l.luz[1], tope) <= 0.02).collect();
    // Una línea suelta puede ser el filo entre la montura y la luz; la película sin exponer ocupa un trozo.
    if cerca.len() < 3 {
        return None;
    }
    Some([0, 1, 2].map(|c| {
        let mut s: Vec<f64> = cerca.iter().map(|l| l.luz[c]).collect();
        s.sort_unstable_by(f64::total_cmp);
        s[s.len() / 2]
    }))
}

/// La base de un negativo en blanco y negro, si es más clara que todo lo que hay de película en `recorte`: si no, lo que parecía
/// el borde era una parte lisa de la foto.
pub(crate) fn base_bn_de(entero: &Rgb32f, recorte: &Rgb32f) -> Option<[f64; 3]> {
    let base = base_bn(&puntos(entero), entero.width, entero.height)?;
    let mut verde: Vec<f64> = puntos(recorte).iter().map(|p| p[1]).filter(|v| *v < DESNUDA).collect();
    if verde.is_empty() {
        return None;
    }
    let k = ((verde.len() - 1) as f64 * 0.999) as usize;
    (densidad(*verde.select_nth_unstable_by(k, f64::total_cmp).1, base[1]) >= -0.05).then_some(base)
}

/// Con el color de la máscara de un negativo color, y que no es la montura.
fn naranja([r, g, b]: [f64; 3]) -> bool {
    r >= MASCARA_ROJO_VERDE * g && r >= MASCARA_ROJO_AZUL * b && g > MONTURA
}

/// La foto, sin lo que haya a los lados que no lo es: la montura, la luz desnuda, el borde de la película o la foto de al
/// lado. Un lado sin nada de eso se deja como está.
fn sin_borde(lados: &[Vec<Linea>], base: [f64; 3], w: usize, h: usize) -> Caja {
    let desde = |lado: usize| {
        let l = &lados[lado];
        let montura = l.iter().take_while(|l| l.luz[1] <= MONTURA).count();
        let quita = l.iter().rposition(|l| l.es(base) || l.desnuda(base)).map_or(montura, |i| montura.max(i + 1));
        // El filo no va recto ni es limpio: se sigue mientras una décima parte de la línea sea aún película sin exponer.
        let todo = if lado < 2 { h } else { w } as f64;
        let filo = l.iter().skip(quita).take((todo * TORCIDO) as usize).take_while(|l| l.toca(base)).count();
        if quita + filo == 0 { 0 } else { quita + filo + (todo * MARGEN).ceil() as usize }
    };
    Caja { x0: desde(2), y0: desde(0), x1: w - desde(3), y1: h - desde(1) }
}

fn dentro(px: &[[f64; 3]], w: usize, c: Caja) -> impl Iterator<Item = &[f64; 3]> {
    px.chunks_exact(w).skip(c.y0).take(c.y1 - c.y0).flat_map(move |f| &f[c.x0..c.x1])
}

/// Los puntos de `img` (Rec.2020 lineal) como los lee la medida: sRGB lineal, de 0 a 1.
pub(crate) fn puntos(img: &Rgb32f) -> Vec<[f64; 3]> {
    img.data.par_iter().map(|p| scan_colour(*p)).collect()
}

/// Lee la foto que hay en `caja` sobre la base `base`.
pub(crate) fn lee(px: &[[f64; 3]], w: usize, foto: Caja, base: [f64; 3]) -> Result<Lectura> {
    let (h, caja) = (px.len() / w, foto.centro(DEFAULT_BORDER));
    let d: Vec<[f64; 3]> = dentro(px, w, caja).map(|p| [0, 1, 2].map(|c| densidad(p[c], base[c]))).collect();
    if d.is_empty() {
        return Err(Error::InvalidEdit("el recorte no deja foto que juzgar".into()));
    }
    let n = d.len() as f64;
    let extremo = |c: usize, q: f64| {
        let mut s: Vec<f64> = d.iter().map(|p| p[c]).collect();
        let k = ((s.len() - 1) as f64 * q).round() as usize;
        *s.select_nth_unstable_by(k, f64::total_cmp).1
    };
    Ok(Lectura {
        base,
        media: [0, 1, 2].map(|c| d.iter().map(|p| p[c]).sum::<f64>() / n),
        negro: [0, 1, 2].map(|c| extremo(c, EXTREMO)),
        blanco: [0, 1, 2].map(|c| extremo(c, 1.0 - EXTREMO)),
        vacio: d.iter().filter(|p| p[1] < SIN_IMAGEN).count() as f64 / n,
        foto: [(foto.x0, w), (foto.y0, h), (foto.x1, w), (foto.y1, h)].map(|(a, b)| a as f64 / b as f64),
    })
}

/// Lee la foto de `recorte` sobre la base `elegida` o, si no la hay, la que se ve en el borde de `entero`, que es el escaneo
/// sin recortar.
pub(crate) fn lee_escaneo(entero: &Rgb32f, recorte: &Rgb32f, elegida: Option<[f64; 3]>) -> Result<Lectura> {
    if recorte.width < 40 || recorte.height < 40 {
        return Err(Error::InvalidEdit("el recorte es demasiado pequeño para juzgarlo".into()));
    }
    let base = match elegida {
        Some(b) => b,
        None => base_del_borde(&puntos(entero), entero.width, entero.height).ok_or_else(sin_base)?,
    };
    let (px, w, h) = (puntos(recorte), recorte.width, recorte.height);
    let caja = sin_borde(&lados(&px, w, h), base, w, h);
    // Nada de la foto deja pasar más luz que la película sin exponer: si lo hay, lo de fuera no era la base.
    let mut verde: Vec<f64> = dentro(&px, w, caja).map(|p| p[1]).collect();
    let k = ((verde.len() - 1) as f64 * 0.999) as usize;
    if densidad(*verde.select_nth_unstable_by(k, f64::total_cmp).1, base[1]) < -0.05 {
        return Err(sin_base());
    }
    lee(&px, w, caja, base)
}

/// Lo que sube cada canal de la película por lo que sube el verde, cuando a todos les llega más luz. Dividiendo por esto, un
/// gris se separa lo mismo entre canales con cualquier exposición.
const ESCALA: [f64; 3] = [0.8239, 1.0000, 1.1549];
/// La regla del laboratorio, sacada de nueve copias (`docs/RESEARCH.md`, T060): la densidad del verde que sale gris medio es
/// la más baja de la foto, más un fijo, más una parte de lo que hay hasta la más alta y otra de lo que hay hasta la media. Los
/// pesos suman 1: un negativo con más exposición sale igual, que es lo que se espera de un técnico.
const GRIS: [f64; 3] = [0.2102, 0.2298, 0.2124];
/// Lo que se separan de esa densidad la del rojo y la del azul, en su escala: un fijo, y la parte de la dominante de la foto que
/// se quita.
const GRIS_ROJO: [f64; 2] = [-0.0157, 1.1142];
const GRIS_AZUL: [f64; 2] = [0.0127, 0.7028];
/// El papel: cuánto queda el negro por debajo del gris medio, por canal, y cuánto hay del negro al blanco en el verde.
const PAPEL_NEGRO: [f64; 3] = [0.4083, 0.4829, 0.8119];
const PAPEL: f64 = 1.4391;
/// Dónde queda el gris medio antes de la curva de tono, por canal (menos el logaritmo de su luz).
const PAPEL_GRIS: [f64; 3] = [1.5048, 1.4882, 1.5732];
/// Lo que queda el negro de la copia por debajo de lo más oscuro de la foto, en densidad.
const SOMBRA: f64 = 0.04;
/// Los pasos de escena entre el negro y el blanco de la conversión (`Negative::range`), los de siempre.
const RECORRIDO: f64 = 3.0;

/// La densidad de cada canal que sale gris medio en la copia.
pub(crate) fn gris(l: &Lectura) -> [f64; 3] {
    let [r, g, b] = [0, 1, 2].map(|c| l.media[c] / ESCALA[c]);
    let verde = l.negro[1] + GRIS[0] + GRIS[1] * (l.blanco[1] - l.negro[1]) + GRIS[2] * (g - l.negro[1]);
    let rojo = verde + GRIS_ROJO[0] + GRIS_ROJO[1] * (r - g);
    let azul = verde + GRIS_AZUL[0] + GRIS_AZUL[1] * (b - g);
    [rojo * ESCALA[0], verde, azul * ESCALA[2]]
}

/// La copia del laboratorio como medida del negativo: la misma forma que la de Lightcraft, con otro negro, otro blanco y otro
/// equilibrio. Todo parte del gris medio, y el equilibrio lo ata: mover el negro o el blanco cambia el contraste, no la luz.
///
/// - El negro, el del papel, pero nunca por encima de lo más oscuro de la foto: lo que la película guardó en las sombras, se ve.
/// - El blanco, a medias entre el del papel y lo más claro de la foto, y lo mismo de lejos en los tres canales: un cielo o una
///   camisa blanca salen blancos y no crema.
/// - En un negativo fino el negro topa con la base, y el papel se endurece lo justo para que el gris no se mueva.
pub(crate) fn copia(l: &Lectura) -> NegativeMeasurement {
    let gris = gris(l);
    let negro = [0, 1, 2].map(|c| (gris[c] - PAPEL_NEGRO[c]).max(0.0));
    let sobra = (negro[1] - (l.negro[1].max(0.0) - SOMBRA)).max(0.0);
    let negro = [0, 1, 2].map(|c| (negro[c] - sobra * ESCALA[c]).max(0.0));
    let papel =
        if gris[1] < PAPEL_NEGRO[1] { gris[1] * PAPEL / PAPEL_NEGRO[1] } else { gris[1] - PAPEL_NEGRO[1] + PAPEL };
    let lejos = 0.5 * (papel - l.blanco[1]);
    let canal = |c: usize| {
        let blanco = (l.blanco[c] + lejos * ESCALA[c]).max(negro[c] + 0.1);
        let u = ((gris[c] - negro[c]) / (blanco - negro[c])).clamp(0.03, 0.97);
        let luz = ((RECORRIDO * u).exp2() - 1.0) / (RECORRIDO.exp2() - 1.0);
        let en = |d: f64| l.base[c] * 10f64.powf(-d);
        (en(negro[c]), en(blanco), (-PAPEL_GRIS[c] / luz.ln()).clamp(0.4, 2.5))
    };
    let [r, g, b] = [0, 1, 2].map(canal);
    NegativeMeasurement { base: l.base, black: [r.0, g.0, b.0], white: [r.1, g.1, b.1], balance: [r.2, g.2, b.2] }
}

/// El preset con que se comparó con las copias del laboratorio, y el que acompaña a la copia en una foto sin aspecto.
pub const PRESET: &str = "cl.noritsu";

/// La conversión `n` con la copia del laboratorio: su medida, y sin nada de lo que la movería (los controles y el gris
/// elegido). Se quedan el tipo de película, el tono, el aspecto y la base elegida, que es con la que se ha leído.
pub(crate) fn negativo(n: &Negative, l: &Lectura) -> Negative {
    Negative {
        enabled: n.enabled,
        advanced: n.advanced,
        preset: n.preset.clone(),
        tone: n.tone.clone(),
        look: n.look.clone(),
        measure_neutral: n.measure_neutral,
        base: if n.advanced { n.base } else { None },
        measured: Some(copia(l)),
        ..Negative::default()
    }
}

/// Lo que se dice de un negativo: qué le pasa, con su cifra, y si la copia del laboratorio lo arregla.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Hallazgo {
    pub id: &'static str,
    pub titulo: String,
    pub detalle: String,
    pub arregla: bool,
}

/// El juicio de un negativo: lo leído, lo que le pasa y si se propone la copia del laboratorio.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Juicio {
    pub lectura: Lectura,
    pub hallazgos: Vec<Hallazgo>,
    pub propone: bool,
    /// Si la propuesta pone además el preset «Noritsu»: sólo cuando la foto no tiene ya un aspecto.
    pub preset: bool,
}

/// Lo que se aparta la copia de hoy de la del laboratorio para decirlo: la luz de un gris medio (L*), su color (a* y b*) y el
/// contraste a su alrededor (cociente).
const LUZ: f64 = 4.0;
const COLOR: f64 = 3.0;
const CONTRASTE: f64 = 1.18;
/// Un negativo denso: hasta lo más oscuro de la foto queda lejos de la base. Uno fino: ni lo más claro llega a esto.
const DENSO: f64 = 0.55;
const FINO: f64 = 1.36;
/// La parte de la foto sin imagen que ya se dice.
const VACIO: f64 = 0.05;

/// Compara la conversión `ahora` con la `copia` en tres grises: el medio del laboratorio y dos pasos de película a cada lado.
pub(crate) fn hallazgos(l: &Lectura, ahora: &Negative, copia: &Negative) -> Vec<Hallazgo> {
    let gris = gris(l);
    let sale = |n: &Negative, mueve: f64| {
        let c = converter(n);
        let luz = [0, 1, 2].map(|k| (l.base[k] * 10f64.powf(-(gris[k] + mueve * ESCALA[k]).max(0.0))) as f32);
        srgb_to_cielab(c.convert(luz).map(linear_to_srgb)).map(f64::from)
    };
    let mut h = Vec::new();
    let mut di = |id, titulo: &str, detalle: String, arregla| {
        h.push(Hallazgo { id, titulo: titulo.into(), detalle, arregla });
    };
    let (a, b) = (sale(ahora, 0.0), sale(copia, 0.0));
    let luz = a[0] - b[0];
    if luz.abs() > LUZ {
        let (titulo, sitio) = if luz < 0.0 { ("Sale oscura", "más oscuro") } else { ("Sale clara", "más claro") };
        di(
            "luz",
            titulo,
            format!("Un gris medio sale {:.0} puntos {sitio} que en un laboratorio (de 100).", luz.abs()),
            true,
        );
    }
    let (da, db) = (a[1] - b[1], a[2] - b[2]);
    if da.hypot(db) > COLOR {
        let (adjetivo, nombre) = tono(da, db);
        di(
            "color",
            &format!("Sale {adjetivo}"),
            format!("Los grises tiran al {nombre}: {:.0} puntos, y se nota desde {COLOR:.0}.", da.hypot(db)),
            true,
        );
    }
    let paso = |n: &Negative| (sale(n, CERCA)[0] - sale(n, -CERCA)[0]).max(1e-6);
    let contraste = paso(ahora) / paso(copia);
    if contraste > CONTRASTE {
        di(
            "contraste",
            "Le sobra contraste",
            format!("Un {:.0} % más que en la copia de un laboratorio.", 100.0 * (contraste - 1.0)),
            true,
        );
    } else if contraste < 1.0 / CONTRASTE {
        di(
            "contraste",
            "Le falta contraste",
            format!("Un {:.0} % menos que en la copia de un laboratorio.", 100.0 * (1.0 - contraste)),
            true,
        );
    }
    if l.negro[1] > DENSO {
        di(
            "denso",
            "Negativo denso: le sobró luz",
            "Las sombras tienen detalle de sobra. Las luces pueden rozar lo más denso que ve el escáner.".into(),
            false,
        );
    }
    if l.blanco[1] < FINO {
        di(
            "fino",
            "Negativo fino: le faltó luz",
            "Se puede copiar, con más grano y menos detalle en las sombras.".into(),
            false,
        );
    }
    if l.vacio > VACIO {
        di(
            "vacio",
            "Sombras sin imagen",
            format!(
                "El {:.0} % de la foto no dejó nada en la película: es negro y no hay qué recuperar.",
                100.0 * l.vacio
            ),
            false,
        );
    }
    h
}

/// La parte de una vista que ya se dice que está quemada o empastada, en tanto por ciento.
const TAPADO: f64 = 1.0;

/// Lo que la parte `foto` de una vista RGB de 16 bits y `w` de ancho tiene quemado (los tres canales en lo más alto) y empastado
/// (casi negro: L* por debajo de 3), en tanto por ciento.
pub(crate) fn tapado(rgb: &[u16], w: usize, foto: [f64; 4]) -> [f64; 2] {
    let p = rgb.as_chunks::<3>().0;
    let h = p.len() / w;
    let en = |v: f64, n: usize| ((v * n as f64).round() as usize).min(n);
    let filas = p.chunks_exact(w).take(en(foto[3], h)).skip(en(foto[1], h));
    let p: Vec<&[u16; 3]> = filas.flat_map(|f| &f[en(foto[0], w)..en(foto[2], w)]).collect();
    let parte = |f: &dyn Fn(u16) -> bool| {
        100.0 * p.iter().filter(|p| p.iter().all(|v| f(*v))).count() as f64 / p.len().max(1) as f64
    };
    [parte(&|v| v >= 64_550), parte(&|v| v < 2_810)]
}

/// Lo quemado y lo empastado de la foto, ahora y con la copia. Lo que la copia no arregla porque no hay imagen en la película ya
/// lo dice «Sombras sin imagen».
pub(crate) fn tapados(l: &Lectura, ahora: [f64; 2], copia: [f64; 2]) -> Vec<Hallazgo> {
    let que = [("quemado", "Luces quemadas", "blanco liso"), ("empastado", "Sombras empastadas", "negro liso")];
    let mut h = Vec::new();
    for (i, (id, titulo, como)) in que.into_iter().enumerate() {
        let arregla = copia[i] < 0.5 * ahora[i];
        if ahora[i] > TAPADO && (arregla || i == 0 || l.vacio <= VACIO) {
            let detalle = match arregla {
                true => {
                    format!("El {:.0} % de la foto sale en {como}; con la corrección, el {:.0} %.", ahora[i], copia[i])
                }
                false => {
                    format!("El {:.0} % de la foto sale en {como}, y así saldría también en un laboratorio.", ahora[i])
                }
            };
            h.push(Hallazgo { id, titulo: titulo.into(), detalle, arregla });
        }
    }
    h
}

/// Los dos pasos de película (de densidad en el verde) a cada lado del gris medio entre los que se mira el contraste.
const CERCA: f64 = 0.2;

/// Cómo se llama el color hacia el que tira un gris: para una foto y para el propio color. Los sectores no son iguales: del azul
/// al rojo el ojo distingue más nombres (el azul de una pantalla está a 306°, y su magenta, a 328°).
fn tono(a: f64, b: f64) -> (&'static str, &'static str) {
    const HASTA_GRADOS: [(f64, &str, &str); 10] = [
        (20.0, "rosada", "rosa"),
        (65.0, "anaranjada", "naranja"),
        (105.0, "amarillenta", "amarillo"),
        (125.0, "amarillo verdosa", "amarillo verdoso"),
        (180.0, "verdosa", "verde"),
        (235.0, "cian", "cian"),
        (298.0, "azulada", "azul"),
        (315.0, "violeta", "violeta"),
        (345.0, "magenta", "magenta"),
        (360.0, "rosada", "rosa"),
    ];
    let grados = b.atan2(a).to_degrees().rem_euclid(360.0);
    let (_, foto, color) = HASTA_GRADOS.iter().find(|t| grados < t.0).unwrap_or(&HASTA_GRADOS[0]);
    (foto, color)
}

fn sin_base() -> Error {
    Error::InvalidEdit(
        "no se ve la base de la película: escanea con un poco del borde sin exponer, o elígela con el cuentagotas"
            .into(),
    )
}
