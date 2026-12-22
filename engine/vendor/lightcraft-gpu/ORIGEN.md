# lightcraft-gpu, copia parcheada (T038)

**Qué es.** `crates/gpu` de [Lightcraft](https://github.com/storytold/lightcraft) en la rev
`8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023` (la misma que el resto de crates de Lightcraft del motor), con dos cambios de
CedarLabs. `engine/Cargo.toml` la usa en lugar de la del repositorio (`[patch."https://github.com/storytold/lightcraft"]`);
todo lo demás de Lightcraft sigue viniendo de su repositorio. Licencia: la suya, MIT o Apache-2.0 (`LICENSE-MIT`,
`LICENSE-APACHE` y `NOTICE`, copiados de la raíz de su repositorio).

**Por qué** (DT059). El primer paso de un arrastre del ruido de color tardaba 64–108 ms y los demás ~31 ms frente a los
33 ms de A8 (I13.6), y no hay forma de arreglarlo desde fuera de este crate: el modelo de ruido lo calcula su render y los
núcleos son suyos. Decisión (DT057): corregirlo bien, sin aflojar A8, y contribuirlo después a Lightcraft.

**Los cambios** (`CEDARLABS.patch`, generado con `diff -ruN a/src b/src` contra su `src/`):

1. **El modelo de ruido, calculado antes** (`prewarm_noise`, `GpuStages::prewarmed`, `NOISE_MODELS_COMPUTED`): las mismas
   funciones (`lightcraft_pipeline::colour_noise` y `black_noise`) sobre el mismo plan, calculadas antes del render que las
   necesita y guardadas por fuente y `noise_key`; el render las toma en vez de calcularlas. Mismo resultado byte a byte
   (`crates/cedar-develop/tests/ruido_precalentado.rs`).
2. **La difusión de la reducción de ruido de color conjunta en un pase** (`nrcj_dhv`, `NRCJ_FUSED`): `nrcj_dh` y después
   `nrcj_dv` en un solo núcleo, que recalcula el resultado horizontal en las tres filas que lee el vertical; mismas
   operaciones en el mismo orden, los mismos bits en coma flotante (`crates/cedar-develop/tests/nrcj_fusion.rs`).
   Se descartó reutilizar `links1` como los pesos de escala 1: coinciden salvo en un píxel con la guía en NaN.

**Qué falta respecto a su crate.** Sus `tests/` y `examples/` (necesitan crates de desarrollo de su workspace) y las
funciones `denoise` y `sam` activadas (se declaran y no se activan: CedarLabs no las usa). Su `Cargo.toml` original está en
`Cargo.toml.original`; el de aquí resuelve las dependencias de su workspace a sus valores.

**Cómo se comprueba.** `scripts/comprobar_vendor.sh` (lo corre `scripts/verificar.sh`): aplica `CEDARLABS.patch` al `src/`
de esa rev en el checkout de cargo y exige que salga esta copia, y que `Cargo.toml.original` y las licencias sean las suyas.

**Contado a Lightcraft**: storytold/lightcraft#6366 (20-dic-2026), con las medidas y el parche sin los nombres de CedarLabs.

**Cómo se actualiza** a otra rev de Lightcraft: copiar su `crates/gpu/src`, aplicar `CEDARLABS.patch` (si no casa,
rehacer los cambios a mano), regenerar el parche con `diff -ruN a/src b/src`, cambiar la rev en este `Cargo.toml` y pasar
los dos tests. Si Lightcraft acepta los cambios (issue de DT057), esta copia se borra junto con el `[patch]`.
