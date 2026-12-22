//! El tamaño del borrador de un arrastre de deslizador (I13.6, F4): `DragScale` de Lightcraft (`ui-egui/src/region.rs`, en el
//! commit fijado), copiado a Rust tal cual, con la foto como número y el control como texto. Se juzga contra el suyo con las
//! mismas secuencias de llamadas (`tests/arrastre.rs`, la tabla del oráculo `arrastre`): cada respuesta, igual.
//!
//! Un arrastre va a tamaño completo cuando la GPU dibuja la vista y ese control en esa foto no se sabe lento a ese tamaño; si
//! no, a [`ESCALA_CPU`]. Si en mitad del arrastre sus borradores de tamaño completo pasan de largo el presupuesto, baja a
//! [`ESCALA_CPU`] hasta que acaba. Un par (foto, control) es lento sólo tras dos arrastres seguidos por encima de
//! [`VEREDICTO_MS`], y sólo un rato: tras [`REINTENTO_S`] prueba otra vez tamaño completo; uno rápido lo olvida y uno lento
//! dobla la espera, hasta [`REINTENTO_MAX_S`].

use std::collections::VecDeque;

/// El tamaño de un borrador cuando el completo sería lento, frente al de la vista en reposo (`CPU_DRAFT_SCALE`).
pub const ESCALA_CPU: f32 = 0.6;

/// La etiqueta de editar una máscara sobre la foto: sus borradores van siempre a tamaño completo (`SHARP_DRAG`).
pub const ARRASTRE_NITIDO: &str = "Edit Mask";

/// El presupuesto de un deslizador (ms): un borrador es su revelado más el fotograma que lo enseña (`DRAFT_BUDGET_MS`).
pub const PRESUPUESTO_MS: f64 = 16.0;

/// Borradores de tamaño completo tantas veces por encima del presupuesto abandonan el tamaño completo a mitad del
/// arrastre (`GIVE_UP_FACTOR`).
const FACTOR_ABANDONO: f64 = 2.0;

/// Los borradores de tamaño completo (sin el primero) que se miden antes de poder abandonarlo (`GIVE_UP_AFTER`).
const ABANDONO_TRAS: usize = 3;

/// Los pares (foto, control) de los que se guarda veredicto; pasado el tope, se olvida el más antiguo (`VERDICTS_KEPT`).
const VEREDICTOS_GUARDADOS: usize = 256;

/// Un fotograma más largo que esto (ms) no es una subida de textura sino una ventana oculta o parada: cuenta como
/// desconocido (`FRAME_MS_KNOWN`).
const FOTOGRAMA_MS_CONOCIDO: f64 = 1000.0;

/// Un arrastre cuenta contra su par sólo si sus borradores de tamaño completo pasaron de esto (`VERDICT_MS`).
pub const VEREDICTO_MS: f64 = PRESUPUESTO_MS * 1.25;

/// Cuánto (s) tarda un par lento en probar otra vez tamaño completo (`RETRY_AFTER_S`).
pub const REINTENTO_S: f64 = 30.0;

/// La espera más larga (s) antes de que un par lento pruebe otra vez tamaño completo (`RETRY_MAX_S`).
pub const REINTENTO_MAX_S: f64 = 240.0;

/// Lo que se recuerda de los arrastres de un control en una foto (`Verdict`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Veredicto {
    /// Un arrastre pasó del presupuesto a tamaño completo: quizá un momento ocupado, el siguiente sigue a tamaño completo.
    Sospechoso,
    /// Dos seguidos: borradores pequeños hasta `hasta` (s, el reloj de quien llama); `espera` es lo que dura.
    Lento { hasta: f64, espera: f64 },
}

type Par = (u64, String);

/// El tamaño del borrador de un arrastre de deslizador (`DragScale`): se elige al empezar y se mantiene hasta que acaba,
/// salvo que sus borradores de tamaño completo pasen de largo el presupuesto.
#[derive(Clone, Debug, Default)]
pub struct EscalaArrastre {
    /// El arrastre en curso: (foto, control) y su escala.
    actual: Option<(Par, f32)>,
    /// Lo que tardaron en verse sus borradores de tamaño completo (ms).
    muestras: Vec<f64>,
    /// La clave del último revelado medido (cada revelado se mide una vez).
    visto: Option<u64>,
    /// El tiempo (ms) de un borrador que llegó a la pantalla en este fotograma: el del fotograma que lo sube se sabe en el
    /// siguiente.
    pendiente: Option<f64>,
    /// Los pares cuyos borradores de tamaño completo pasaron del presupuesto, el más antiguo primero.
    veredictos: VecDeque<(Par, Veredicto)>,
}

impl EscalaArrastre {
    /// La escala del borrador de este fotograma, o `None` sin arrastre (`scale`). `arrastre`, la foto y el control que se
    /// arrastra; `gpu`, si la GPU dibuja la vista; `visto`, la clave del revelado en pantalla (uno de antes del arrastre no es
    /// borrador suyo); `ahora`, el reloj de quien llama (s).
    pub fn escala(&mut self, arrastre: Option<(u64, &str)>, gpu: bool, visto: Option<u64>, ahora: f64) -> Option<f32> {
        let Some((foto, control)) = arrastre else {
            self.acabar(ahora);
            return None;
        };
        match &self.actual {
            Some(((f, c), s)) if *f == foto && c == control => return Some(*s),
            Some(_) => self.acabar(ahora),
            None => {}
        }
        let par = (foto, control.to_string());
        let pequeno = matches!(self.veredicto(&par), Some(Veredicto::Lento { hasta, .. }) if ahora < hasta);
        let s = if control == ARRASTRE_NITIDO || (gpu && !pequeno) { 1.0 } else { ESCALA_CPU };
        self.actual = Some((par, s));
        self.visto = visto;
        Some(s)
    }

    /// Una vez por fotograma (`observe`): `clave` identifica el revelado en pantalla y `revelado_ms` lo que tardó;
    /// `fotograma_ms`, lo que tardó el fotograma anterior con el pintado (`None` sin esa medida). Mide los borradores de
    /// tamaño completo del arrastre en curso, cada uno como su revelado más el fotograma que lo subió y lo enseñó, y
    /// abandona el tamaño completo si pasan de largo el presupuesto.
    pub fn observar(&mut self, clave: u64, revelado_ms: f64, fotograma_ms: Option<f64>) {
        let medido = matches!(&self.actual, Some(((_, control), s)) if *s >= 1.0 && control != ARRASTRE_NITIDO);
        if !medido {
            self.pendiente = None;
            return;
        }
        if let Some(revelado) = self.pendiente.take() {
            let fotograma =
                fotograma_ms.filter(|ms| ms.is_finite() && (0.0..=FOTOGRAMA_MS_CONOCIDO).contains(ms)).unwrap_or(0.0);
            if self.muestras.len() < 1024 {
                self.muestras.push(revelado + fotograma);
            }
            if self.muestras.len() > ABANDONO_TRAS
                && mediana_sin_el_primero(&self.muestras).is_some_and(|m| m > PRESUPUESTO_MS * FACTOR_ABANDONO)
                && let Some((_, s)) = self.actual.as_mut()
            {
                *s = ESCALA_CPU;
                return;
            }
        }
        if self.visto == Some(clave) {
            return;
        }
        self.visto = Some(clave);
        if revelado_ms.is_finite() && revelado_ms >= 0.0 {
            self.pendiente = Some(revelado_ms);
        }
    }

    fn veredicto(&self, par: &Par) -> Option<Veredicto> {
        self.veredictos.iter().find(|(p, _)| p == par).map(|(_, v)| *v)
    }

    /// Fija o (`None`) olvida el veredicto de un par; uno nuevo con la lista llena olvida el más antiguo (`set_verdict`).
    fn fijar_veredicto(&mut self, par: Par, veredicto: Option<Veredicto>) {
        let en = self.veredictos.iter().position(|(p, _)| *p == par);
        match (en, veredicto) {
            (Some(i), Some(v)) => {
                if let Some(entrada) = self.veredictos.get_mut(i) {
                    entrada.1 = v;
                }
            }
            (Some(i), None) => {
                self.veredictos.remove(i);
            }
            (None, Some(v)) => {
                while self.veredictos.len() >= VEREDICTOS_GUARDADOS {
                    self.veredictos.pop_front();
                }
                self.veredictos.push_back((par, v));
            }
            (None, None) => {}
        }
    }

    /// El arrastre acabó (`finish`): si se midió a tamaño completo, pone al día el veredicto de su par.
    fn acabar(&mut self, ahora: f64) {
        if let Some((par, _)) = self.actual.take()
            && let Some(mediana) = mediana_sin_el_primero(&self.muestras)
        {
            let veredicto = if mediana > VEREDICTO_MS {
                let espera = match self.veredicto(&par) {
                    None => None,
                    Some(Veredicto::Sospechoso) => Some(REINTENTO_S),
                    Some(Veredicto::Lento { espera, .. }) => Some((espera * 2.0).min(REINTENTO_MAX_S)),
                };
                Some(espera.map_or(Veredicto::Sospechoso, |espera| Veredicto::Lento { hasta: ahora + espera, espera }))
            } else {
                None
            };
            self.fijar_veredicto(par, veredicto);
        }
        self.muestras.clear();
        self.visto = None;
        self.pendiente = None;
    }
}

/// La mediana de los tiempos de un arrastre (ms) sin el primero, que reconstruye las cachés que los demás reusan
/// (`median_after_first`); `None` antes del segundo.
fn mediana_sin_el_primero(muestras: &[f64]) -> Option<f64> {
    let mut resto: Vec<f64> = muestras.iter().skip(1).copied().collect();
    resto.sort_by(f64::total_cmp);
    resto.get(resto.len() / 2).copied()
}

// ── El tamaño de un borrador (T038) ─────────────────────────────────────────────────────────────────────────────────

/// Lo más que la vista revela de una vez (`LOUPE_EDGE_CEILING` de Lightcraft).
pub const TOPE_LADO: usize = 8192;
/// Los tamaños de la vista van en pasos de tantos píxeles (`LOUPE_EDGE_STEP`): redimensionar la ventana no revela a cada píxel.
pub const PASO_LADO: usize = 64;
/// El lado de textura más pequeño con que se cuenta (`MIN_TEXTURE_SIDE`).
pub const LADO_TEXTURA_MIN: usize = 512;
/// El lado de textura mayor que admite la GPU de la app: 16384 en Metal con Apple silicon (`max_texture_dimension_2d`).
pub const LADO_TEXTURA: usize = 16384;
/// El nivel de vista previa de Lightcraft (`SourceLevel::Preview.max_edge()`): el revelado en reposo de la vista entera, y lo
/// más que llega un borrador de la foto entera.
pub const LADO_VISTA_PREVIA: usize = 2560;

/// El lado mayor (px) del borrador de un paso de arrastre, con la foto dibujada a `dibujado` px (su lado mayor tal como se
/// ve, con el aumento) en un lienzo de `lienzo` px (su lado mayor), los dos en píxeles físicos; `nativo`, el lado mayor de la
/// foto tal como se enseña, y `escala`, la de [`EscalaArrastre::escala`] (1 o [`ESCALA_CPU`]).
///
/// Es la regla de Lightcraft (`region::plan`, T038): el borrador va al tamaño al que se dibuja la foto, nunca mayor que el
/// lienzo («un arrastre a 1:1 no debe revelar cada píxel de la foto en cada fotograma»), por la escala, en pasos de
/// [`PASO_LADO`] (`loupe_edge`), sin pasar del nativo ni de [`LADO_VISTA_PREVIA`]. Antes CedarLabs revelaba cada borrador a
/// 2560 se dibujara la foto a lo que se dibujara. Como CedarLabs no tiene ventanas (la vista ampliada es el revelado entero),
/// no reduce el borrador a [`ESCALA_CPU`] cuando la vista está ampliada; ésa es la única diferencia, aprobada antes de
/// comparar con su código (`tests/lado_borrador.rs`).
pub fn lado_borrador(dibujado: f32, lienzo: f32, nativo: usize, escala: f32) -> usize {
    let lienzo = if lienzo.is_finite() { lienzo.max(8.0) } else { 8.0 };
    let dibujado = if dibujado.is_finite() { dibujado.max(8.0) } else { lienzo };
    let escala = if escala.is_finite() { escala.clamp(0.1, 1.0) } else { 1.0 };
    lado_de_vista(dibujado.min(lienzo) * escala, nativo, LADO_TEXTURA).min(LADO_VISTA_PREVIA)
}

/// El lado (px) al que revelar la vista dibujada a `px` px (`loupe_edge`, sin límite de usuario): ese tamaño, redondeado hacia
/// arriba a [`PASO_LADO`], sin pasar del `nativo`, de [`TOPE_LADO`] ni del lado de textura.
fn lado_de_vista(px: f32, nativo: usize, textura: usize) -> usize {
    let tope = TOPE_LADO.min(textura.max(LADO_TEXTURA_MIN));
    let quiere = if px.is_nan() { 8.0 } else { px.clamp(8.0, tope as f32) } as usize;
    (quiere.div_ceil(PASO_LADO) * PASO_LADO).min(nativo.max(8)).min(tope)
}
