//! T038 (I13.6, A8): el tamaño del borrador de un arrastre, contra la regla de Lightcraft. El juez es su código tal cual,
//! compilado aquí dentro (enlazar su `ui-egui` traería 161 crates más, DT045), en la rev fijada:
//!
//! - `fixtures/lightcraft/loupe_plan.rs`: las líneas 59–95 y 300–328 de `crates/ui-egui/src/region.rs` (`WINDOW_RATIO`,
//!   `ViewSizes`, `LoupePlan` y `plan`), SHA-256 `d10b6728…3b53`;
//! - `loupe_edge_consts.rs`: las líneas 356–368 de `crates/ui-egui/src/state/settings.rs`, SHA-256 `56b40fa5…ef7`;
//! - `loupe_edge_impl.rs`: sus líneas 397–408 y 423–430 (`loupe_edge` y `window_frame_edge`), SHA-256 `b21c9cb8…6fe4`, que se
//!   compila desde `loupe_edge_impl_envuelto.rs` (la misma copia dentro de su `impl`);
//! - sus tests de `plan`, `loupe_plan_tests.rs`: las líneas 4–75, 322–373, 381–434 y 551–561 de `region/tests.rs` (fuera,
//!   el de `same_aspect`, que no es de esta regla), SHA-256 `9973b9c3…06e`;
//! - y `CPU_DRAFT_SCALE`, de `drag_scale.rs` (`tests/arrastre.rs`).
//!
//! Criterio, escrito antes de comparar: para cualquier vista (dibujado, lienzo, nativo, escala; también NaN, infinitos,
//! negativos y ceros), `lado_borrador` = el `main_edge` de su `plan` con ventanas y un arrastre cuando su plan no pone
//! ventana, y = el de su `plan` sin ventanas, con el tope del nivel de vista previa, siempre. Diferencia aprobada antes de
//! comparar: cuando su plan con ventanas pone una (la vista ampliada más de 1,25 veces lo que cabe en el lienzo), Lightcraft
//! reduce el borrador oculto de la foto entera a 0,6; CedarLabs no tiene ventanas (lo que se ve ampliado es ese revelado), y
//! no lo reduce.

use cedar_develop::arrastre::{self, lado_borrador};

/// Lo que su código importa de `lightcraft_catalog`.
mod lightcraft_catalog {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub struct PhotoId(pub u64);
}

/// Lo que su `plan` lee de `lightcraft_engine`: el nivel de vista previa (`crates/engine/src/media/source.rs`, líneas 68–74,
/// `SourceLevel::Preview => 2560`).
mod lightcraft_engine {
    pub enum SourceLevel {
        Preview,
    }
    impl SourceLevel {
        pub fn max_edge(self) -> usize {
            match self {
                SourceLevel::Preview => 2560,
            }
        }
    }
}

/// Sus ajustes, con el único campo que su regla lee (`preview_limit`; 0 = automático, el valor por defecto) y sus métodos
/// tal cual.
mod state {
    #[rustfmt::skip]
    #[allow(clippy::all, dead_code)]
    mod constantes {
        include!("../../../fixtures/lightcraft/loupe_edge_consts.rs");
    }
    pub use constantes::*;

    #[derive(Clone, Debug, Default)]
    pub struct AppSettings {
        pub preview_limit: u32,
    }

    // Sus métodos van dentro de un `impl` (Rust no admite `include!` ahí): `loupe_edge_impl_envuelto.rs` es su copia tal cual
    // entre `impl AppSettings {` y `}`, y `el_envoltorio_es_su_copia` lo comprueba.
    #[rustfmt::skip]
    #[allow(clippy::all, dead_code)]
    mod metodos {
        use super::*;
        include!("../../../fixtures/lightcraft/loupe_edge_impl_envuelto.rs");
    }
}

/// Su regla, tal cual, y sus tests, que corren con éstos. Sin `rustfmt`: lo reformatearía y dejaría de ser el suyo.
#[rustfmt::skip]
#[allow(clippy::all, dead_code, unused_imports)]
mod lightcraft {
    use crate::{lightcraft_catalog, lightcraft_engine};
    include!("../../../fixtures/lightcraft/drag_scale.rs");
    include!("../../../fixtures/lightcraft/loupe_plan.rs");

    mod tests {
        use super::*;
        use crate::state::AppSettings;
        include!("../../../fixtures/lightcraft/loupe_plan_tests.rs");
    }
}

use lightcraft::{CPU_DRAFT_SCALE, ViewSizes, plan};
use state::AppSettings;

#[test]
fn el_envoltorio_es_su_copia() {
    let envuelto = include_str!("../../../fixtures/lightcraft/loupe_edge_impl_envuelto.rs");
    let suyo = include_str!("../../../fixtures/lightcraft/loupe_edge_impl.rs");
    assert_eq!(envuelto, format!("impl AppSettings {{\n{suyo}}}\n"));
}

#[test]
fn las_constantes_son_las_suyas() {
    assert_eq!(arrastre::TOPE_LADO, state::LOUPE_EDGE_CEILING as usize);
    assert_eq!(arrastre::PASO_LADO, state::LOUPE_EDGE_STEP);
    assert_eq!(arrastre::LADO_TEXTURA_MIN, state::MIN_TEXTURE_SIDE);
    assert_eq!(arrastre::LADO_VISTA_PREVIA, lightcraft_engine::SourceLevel::Preview.max_edge());
    assert_eq!(arrastre::ESCALA_CPU, CPU_DRAFT_SCALE);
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
    /// Un tamaño en px: casi siempre de una pantalla real (de 0 a 30000, con decimales), a veces hostil.
    fn px(&mut self) -> f32 {
        match self.sig() % 10 {
            0 => self.de(&[f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -3.0, 0.0, 7.9, 8.0, 1e30]),
            1 => self.de(&[2560.0, 2560.1, 2559.9, 2048.0, 2047.5, 2000.0, 1856.0, 64.0, 63.9]),
            _ => (self.sig() % 3_000_000) as f32 / 100.0,
        }
    }
}

/// Muchas vistas al azar: los dos juicios del criterio, y cuántas cayeron en la diferencia aprobada (para saber que se
/// ejercitó).
#[test]
fn el_lado_es_el_de_su_plan() {
    let ajustes = AppSettings::default();
    let mut azar = Azar(0x7038_2026_1221_0001);
    let (mut con_ventana, mut sin_ventana) = (0, 0);
    for i in 0..200_000 {
        let dibujado = azar.px();
        let lienzo = azar.px();
        let nativo = azar.de(&[0, 1, 7, 8, 9, 500, 1856, 2559, 2560, 2561, 4240, 6000, 9000, 20000]);
        let escala = azar.de(&[1.0, CPU_DRAFT_SCALE, 0.05, 0.1, 0.99, 1.5, f32::NAN, f32::INFINITY, -1.0]);
        let vista = |windows| ViewSizes {
            drawn_long: dibujado,
            canvas_long: lienzo,
            native_long: nativo,
            texture_side: arrastre::LADO_TEXTURA,
            draft: Some(escala),
            windows,
        };
        let nuestro = lado_borrador(dibujado, lienzo, nativo, escala);
        let sin = plan(&ajustes, vista(false)).main_edge.min(lightcraft_engine::SourceLevel::Preview.max_edge());
        assert_eq!(
            nuestro, sin,
            "caso {i}: dibujado {dibujado}, lienzo {lienzo}, nativo {nativo}, escala {escala}: el nuestro {nuestro}, su plan sin ventanas {sin}"
        );
        let con = plan(&ajustes, vista(true));
        if con.window_edge.is_none() {
            sin_ventana += 1;
            assert_eq!(
                nuestro, con.main_edge,
                "caso {i}: dibujado {dibujado}, lienzo {lienzo}, nativo {nativo}, escala {escala}: el nuestro {nuestro}, su plan {con:?}"
            );
        } else {
            con_ventana += 1;
        }
    }
    assert!(
        sin_ventana > 50_000 && con_ventana > 10_000,
        "muestra pobre: {sin_ventana} sin ventana, {con_ventana} con ella"
    );
}

/// Los casos de este Mac (pantalla Retina de 3024 × 1964, la foto de 12 MP del banco, de 4240 px), a mano: lo que se pide
/// con la ventana a pantalla completa (dibujada a 2000 px) y con la ventana de partida (unos 1100), a tamaño completo y a 0,6.
#[test]
fn los_casos_de_esta_pantalla() {
    assert_eq!(lado_borrador(2000.0, 2000.0, 4240, 1.0), 2048);
    assert_eq!(lado_borrador(2000.0, 2000.0, 4240, CPU_DRAFT_SCALE), 1216);
    assert_eq!(lado_borrador(1100.0, 1400.0, 4240, 1.0), 1152);
    // ampliada al 100 % (dibujada a 4240) en el mismo lienzo: el borrador no pasa del lienzo
    assert_eq!(lado_borrador(4240.0, 2000.0, 4240, 1.0), 2048);
    // un lienzo de 5K: el borrador no pasa del nivel de vista previa
    assert_eq!(lado_borrador(4800.0, 5000.0, 6000, 1.0), 2560);
    // una foto pequeña: no pasa de su tamaño
    assert_eq!(lado_borrador(2000.0, 2000.0, 1500, 1.0), 1500);
}
