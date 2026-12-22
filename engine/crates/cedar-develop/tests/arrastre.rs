//! I13.6, F4: el tamaño del borrador de un arrastre, contra el `DragScale` de Lightcraft. El juez es su código tal cual
//! (`fixtures/lightcraft/drag_scale.rs`, las líneas 97–299 de `crates/ui-egui/src/region.rs` en la rev fijada, SHA-256
//! `5dfdf116…466e`, con sus tests, `drag_scale_tests.rs`: las líneas 76–321 y 654–678 de `region/tests.rs`, SHA-256
//! `c8aaca0e…f7e`), compilado aquí dentro: enlazar su `ui-egui` traería 161 crates más (DT045). Criterio escrito antes
//! (`docs/ROADMAP.md`, F4): cada respuesta de `escala`, igual a la de su `scale`, en las mismas secuencias de llamadas, también
//! con relojes hostiles (NaN, infinito, hacia atrás) y tiempos imposibles.
//!
//! Diferencias aprobadas antes de comparar: ninguna.

use cedar_develop::arrastre::{self, EscalaArrastre};

/// Lo que su código importa de `lightcraft_catalog`.
mod lightcraft_catalog {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub struct PhotoId(pub u64);
}

/// Su código, tal cual, y sus tests, que corren con éstos. Sin `rustfmt`: lo reformatearía y dejaría de ser el suyo.
#[rustfmt::skip]
#[allow(clippy::all, dead_code, unused_imports)]
mod lightcraft {
    use crate::lightcraft_catalog;
    include!("../../../fixtures/lightcraft/drag_scale.rs");

    mod tests {
        use super::*;
        use crate::lightcraft_catalog;
        include!("../../../fixtures/lightcraft/drag_scale_tests.rs");
    }
}

use lightcraft::DragScale;
use lightcraft_catalog::PhotoId;

#[test]
fn las_constantes_son_las_suyas() {
    assert_eq!(arrastre::ESCALA_CPU, lightcraft::CPU_DRAFT_SCALE);
    assert_eq!(arrastre::ARRASTRE_NITIDO, lightcraft::SHARP_DRAG);
    assert_eq!(arrastre::PRESUPUESTO_MS, lightcraft::DRAFT_BUDGET_MS);
}

/// Un generador fijo (xorshift): la misma muestra en cada corrida.
struct Azar(u64);

impl Azar {
    fn sig(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn de<T: Copy>(&mut self, v: &[T]) -> T {
        v[(self.sig() % v.len() as u64) as usize]
    }
}

/// Secuencias al azar de arrastres (fotos, controles, GPU sí o no, la máscara), fotogramas (claves repetidas o nuevas,
/// tiempos dentro y fuera del presupuesto, negativos, infinitos, NaN; fotogramas desconocidos o de segundos) y relojes
/// (adelante, quieto, atrás, NaN, infinito): las mismas llamadas a los dos, y cada `escala` igual.
#[test]
fn cada_respuesta_es_la_suya_en_secuencias_al_azar() {
    let controles = ["Exposure", "Contrast", "Grain", arrastre::ARRASTRE_NITIDO];
    let revelados = [3.0, 12.0, 15.9, 16.0, 19.9, 20.0, 20.1, 25.0, 33.0, 40.0, 190.0, -1.0, f64::INFINITY, f64::NAN];
    let fotogramas = [None, Some(0.0), Some(4.0), Some(16.0), Some(999.0), Some(1000.0), Some(1000.1), Some(f64::NAN)];
    let mut azar = Azar(0x9E37_79B9_7F4A_7C15);
    let (mut llamadas, mut reducidas, mut con_veredicto) = (0usize, 0usize, 0usize);
    for sec in 0..3000 {
        let mut suyo = DragScale::default();
        let mut mio = EscalaArrastre::default();
        let mut ahora = 0.0f64;
        let mut clave = 0u64;
        for paso in 0..120 {
            match azar.sig() % 10 {
                // el reloj avanza (a veces mucho: los reintentos son de 30 a 240 s), o hace cosas raras
                0 => {
                    ahora = match azar.sig() % 12 {
                        0 => f64::NAN,
                        1 => f64::INFINITY,
                        2 => ahora - 50.0,
                        3 => ahora,
                        _ => {
                            let base = if ahora.is_finite() { ahora } else { 0.0 };
                            base + azar.de(&[0.1, 1.0, 10.0, 29.9, 30.0, 31.0, 61.0, 120.0, 250.0])
                        }
                    };
                }
                // empieza, sigue o acaba un arrastre
                1..=4 => {
                    let arr = if azar.sig().is_multiple_of(4) {
                        None
                    } else {
                        Some((1 + azar.sig() % 3, azar.de(&controles)))
                    };
                    let gpu = !azar.sig().is_multiple_of(5);
                    let visto = if azar.sig().is_multiple_of(3) { None } else { Some(clave) };
                    let a = suyo.scale(arr.map(|(f, c)| (PhotoId(f), c)), gpu, visto, ahora);
                    let b = mio.escala(arr, gpu, visto, ahora);
                    assert_eq!(a, b, "secuencia {sec}, paso {paso}: {arr:?} gpu {gpu} visto {visto:?} ahora {ahora}");
                    llamadas += 1;
                    if b == Some(arrastre::ESCALA_CPU) {
                        reducidas += 1;
                    }
                }
                // un fotograma: el mismo revelado otra vez o uno nuevo
                _ => {
                    if !azar.sig().is_multiple_of(3) {
                        clave += 1;
                    }
                    let (ms, fotograma) = (azar.de(&revelados), azar.de(&fotogramas));
                    suyo.observe(clave, ms, fotograma);
                    mio.observar(clave, ms, fotograma);
                }
            }
        }
        // al acabar, la misma respuesta para cada par: lo que recuerda cada uno, igual
        for f in 1..=3 {
            for c in controles {
                let a = suyo.scale(Some((PhotoId(f), c)), true, None, ahora);
                let b = mio.escala(Some((f, c)), true, None, ahora);
                assert_eq!(a, b, "secuencia {sec}, al final: ({f}, {c})");
                if b == Some(arrastre::ESCALA_CPU) {
                    con_veredicto += 1;
                }
                suyo.scale(None, true, None, ahora);
                mio.escala(None, true, None, ahora);
            }
        }
    }
    // la muestra recorre de verdad los caminos: borradores pequeños a mitad de arrastre y veredictos que duran
    assert!(llamadas > 100_000, "sólo {llamadas} llamadas");
    assert!(reducidas > 1_000, "sólo {reducidas} respuestas reducidas: la muestra no llega a los arrastres lentos");
    assert!(con_veredicto > 100, "sólo {con_veredicto} pares lentos al final: la muestra no llega a los veredictos");
}

/// Un arrastre lento por la GPU, como el ruido de color a 12 MP (~56 ms por borrador): a mitad del primero baja a
/// [`arrastre::ESCALA_CPU`]; tras dos así, el siguiente empieza pequeño, y a los 30 s prueba otra vez el tamaño completo.
#[test]
fn un_control_lento_por_la_gpu_baja_a_mitad_del_arrastre_y_recuerda() {
    let mut d = EscalaArrastre::default();
    let ruido = Some((7, "detail.nrColor"));
    let mut escalas = Vec::new();
    for clave in 1..=10 {
        escalas.push(d.escala(ruido, true, Some(clave - 1), 0.0).unwrap());
        d.observar(clave, 56.0, Some(4.0));
    }
    assert_eq!(escalas[0], 1.0);
    let primera_pequena = escalas.iter().position(|s| *s < 1.0).expect("nunca bajó");
    assert!(primera_pequena <= 6, "bajó en el borrador {primera_pequena}: {escalas:?}");
    d.escala(None, true, None, 1.0);
    // el primer arrastre bajó a mitad: sus muestras de tamaño completo cuentan, y otro igual lo deja lento
    for clave in 11..=20 {
        d.escala(ruido, true, Some(clave - 1), 2.0);
        d.observar(clave, 56.0, Some(4.0));
    }
    d.escala(None, true, None, 3.0);
    assert_eq!(d.escala(ruido, true, None, 4.0), Some(arrastre::ESCALA_CPU), "el tercero empieza pequeño");
    d.escala(None, true, None, 4.0);
    assert_eq!(d.escala(ruido, true, None, 34.0), Some(1.0), "a los 30 s, prueba otra vez el tamaño completo");
}

/// Más pares lentos de los que se recuerdan (256): los dos olvidan el mismo, el más antiguo, y responden igual para todos.
#[test]
fn con_mas_pares_de_los_que_caben_olvidan_lo_mismo() {
    let mut suyo = DragScale::default();
    let mut mio = EscalaArrastre::default();
    let mut clave = 0u64;
    // dos vueltas sobre 300 fotos: la primera deja cada par «sospechoso», la segunda (al revés: en orden, cada par nuevo
    // echaría al siguiente que va a mirar) lo deja lento si aún lo recordaba
    for vuelta in 0..2 {
        let orden: Vec<u64> = if vuelta == 0 { (0..300).collect() } else { (0..300).rev().collect() };
        for f in orden {
            // la segunda, toda en el mismo instante: sus veredictos «lento» siguen vigentes al mirar, un segundo después
            let ahora = if vuelta == 0 { f as f64 } else { 1000.0 };
            assert_eq!(
                suyo.scale(Some((PhotoId(f), "Exposure")), true, None, ahora),
                mio.escala(Some((f, "Exposure")), true, None, ahora),
                "vuelta {vuelta}, foto {f}"
            );
            for _ in 0..6 {
                clave += 1;
                suyo.observe(clave, 25.0, None);
                mio.observar(clave, 25.0, None);
            }
            suyo.scale(None, true, None, ahora);
            mio.escala(None, true, None, ahora);
        }
    }
    let mut lentos = 0;
    for f in 0..300u64 {
        let a = suyo.scale(Some((PhotoId(f), "Exposure")), true, None, 1001.0);
        let b = mio.escala(Some((f, "Exposure")), true, None, 1001.0);
        assert_eq!(a, b, "al final, foto {f}");
        lentos += usize::from(b == Some(arrastre::ESCALA_CPU));
        suyo.scale(None, true, None, 1001.0);
        mio.escala(None, true, None, 1001.0);
    }
    assert!(lentos > 0 && lentos < 300, "{lentos} lentos de 300: la prueba no llega al tope");
}

/// Un par que sigue lento en cada reintento: la espera se dobla (30, 60, 120, 240 s) y no pasa del tope; los dos responden
/// igual justo antes y justo después de cada vencimiento posible.
#[test]
fn la_espera_de_un_par_lento_se_dobla_hasta_el_tope() {
    let mut suyo = DragScale::default();
    let mut mio = EscalaArrastre::default();
    let (mut ahora, mut clave) = (0.0f64, 0u64);
    let mut pequenos = Vec::new();
    for intento in 0..8 {
        // un arrastre lento (si empieza pequeño no se mide: entonces no cuenta, y se prueba más tarde)
        suyo.scale(Some((PhotoId(1), "Exposure")), true, None, ahora);
        mio.escala(Some((1, "Exposure")), true, None, ahora);
        for _ in 0..6 {
            clave += 1;
            suyo.observe(clave, 25.0, None);
            mio.observar(clave, 25.0, None);
        }
        suyo.scale(None, true, None, ahora);
        mio.escala(None, true, None, ahora);
        let mut n = 0;
        for d in [0.5, 29.5, 30.5, 59.5, 60.5, 119.5, 120.5, 239.5, 240.5, 480.5] {
            let a = suyo.scale(Some((PhotoId(1), "Exposure")), true, None, ahora + d);
            let b = mio.escala(Some((1, "Exposure")), true, None, ahora + d);
            assert_eq!(a, b, "intento {intento}, {d} s después");
            n += usize::from(b == Some(arrastre::ESCALA_CPU));
            suyo.scale(None, true, None, ahora + d);
            mio.escala(None, true, None, ahora + d);
        }
        pequenos.push(n);
        ahora += 481.0;
    }
    // sospechoso, y después 30, 60, 120, 240, 240… s pequeño: cuántas sondas caen dentro de la espera
    assert_eq!(pequenos, vec![0, 2, 4, 6, 8, 8, 8, 8], "las esperas no son las de Lightcraft");
}
