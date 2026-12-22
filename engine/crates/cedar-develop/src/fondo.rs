//! El trabajo de fondo (los lotes de exportación), aparte de la vista (T037, §18.2, «priorizar las interacciones del
//! usuario»). Un render de Lightcraft reparte sus filas en el pool global de rayon, el mismo que usa la vista (su histograma,
//! partes de la GPU); con un lote en marcha, la vista esperaba en esa cola: medido en el guion, los deslizadores pasaban de
//! p95 21–25 ms a 94–100 ms. Aquí el trabajo de fondo corre en un pool propio, con el mismo número de hilos que el global
//! (las mismas particiones de rayon: los mismos bytes) y con QoS `utility` en macOS, que el sistema pone detrás de la vista.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

static TRABAJOS: AtomicU64 = AtomicU64::new(0);

/// Cuántos trabajos han pasado por el pool de fondo en este proceso (para los tests y el diagnóstico).
pub fn trabajos_de_fondo() -> u64 {
    TRABAJOS.load(Ordering::Relaxed)
}

/// Corre `f` en el pool de fondo, y lo que `f` reparta con rayon, también allí; espera a que acabe.
pub fn de_fondo<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    TRABAJOS.fetch_add(1, Ordering::Relaxed);
    match pool() {
        Some(p) => p.install(f),
        // sin pool propio (no se pudo crear), en el global: más lento para la vista, pero el lote sale igual
        None => f(),
    }
}

/// La QoS del hilo que llama, en macOS (`qos_class_t` como número); `None` en otros sistemas.
pub fn qos_del_hilo() -> Option<u32> {
    #[cfg(target_os = "macos")]
    {
        let mut q = libc::qos_class_t::QOS_CLASS_UNSPECIFIED;
        let mut rel = 0;
        // SAFETY: punteros a variables locales válidas, sobre el propio hilo.
        let r = unsafe { libc::pthread_get_qos_class_np(libc::pthread_self(), &mut q, &mut rel) };
        (r == 0).then_some(q as u32)
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// El pool de fondo: tantos hilos como el global, con QoS `utility` desde que arrancan. `None` si no se pudo crear.
fn pool() -> Option<&'static rayon::ThreadPool> {
    static POOL: OnceLock<Option<rayon::ThreadPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(rayon::current_num_threads())
            .thread_name(|i| format!("cedar-fondo-{i}"))
            .start_handler(|_| bajar_qos())
            .build()
            .ok()
    })
    .as_ref()
}

/// Pone el hilo que llama en QoS `utility` (macOS): el sistema lo deja detrás de la vista y de la interfaz.
fn bajar_qos() {
    #[cfg(target_os = "macos")]
    // SAFETY: sólo cambia la QoS del propio hilo.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rayon::prelude::*;

    #[cfg(target_os = "macos")]
    const UTILITY: u32 = libc::qos_class_t::QOS_CLASS_UTILITY as u32;

    #[test]
    #[cfg(target_os = "macos")]
    fn el_trabajo_de_fondo_corre_con_qos_utility_y_lo_que_reparte_tambien() {
        assert_ne!(qos_del_hilo(), Some(UTILITY), "control: el hilo del test ya era utility");
        assert_eq!(de_fondo(qos_del_hilo), Some(UTILITY), "el trabajo de fondo no corrió con QoS utility");
        let repartido: Vec<Option<u32>> = de_fondo(|| (0..4096).into_par_iter().map(|_| qos_del_hilo()).collect());
        let otros = repartido.iter().filter(|q| **q != Some(UTILITY)).count();
        assert_eq!(otros, 0, "{otros} de {} trozos de su par_iter no corrieron con QoS utility", repartido.len());
    }

    #[test]
    fn el_pool_de_fondo_tiene_los_hilos_del_global_y_no_es_el_global() {
        let global = rayon::current_num_threads();
        assert_eq!(de_fondo(rayon::current_num_threads), global, "otro número de hilos: otras particiones de rayon");
        let nombre = de_fondo(|| std::thread::current().name().map(str::to_string));
        assert!(
            nombre.as_deref().is_some_and(|n| n.starts_with("cedar-fondo-")),
            "el trabajo de fondo no corrió en su pool: hilo {nombre:?}"
        );
    }

    #[test]
    fn cada_trabajo_de_fondo_se_cuenta() {
        let antes = trabajos_de_fondo();
        de_fondo(|| ());
        de_fondo(|| ());
        assert!(trabajos_de_fondo() >= antes + 2);
    }
}
