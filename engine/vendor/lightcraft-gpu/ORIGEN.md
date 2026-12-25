# lightcraft-gpu, copia parcheada (T038, T071–T073, T081)

**Qué es.** `crates/gpu` de [Lightcraft](https://github.com/storytold/lightcraft) en la rev
`3fce8cc399e982319f362c7d819221fd1b379562` (su 0.24.0; la misma que el resto de crates de Lightcraft del motor), con seis cambios de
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

3. **Lo que pintó un pincel, guardado entre vistas** (T071, DT099; `Painted`, `paint`, `KEEP_PAINTED`, `STROKES_PAINTED`): la
   cobertura de un pincel sin «Auto Mask» depende sólo de los trazos, del encuadre y del tamaño; se guarda en la GPU y la vista
   siguiente hace sólo los trazos que faltan. Un pincel de más de 4.096 toques, que iba a la CPU, se hace por tandas en la GPU,
   y un trazo que no cabe en una, por partes. Los mismos bits que sin guardar (`crates/cedar-develop/tests/mascaras_guardadas.rs`).
4. **Un rango de color, también sin el grano** (T072, DT101; `select_lab`): lo mismo que `lightcraft-pipeline` en su copia, con
   su mismo radio (`crates/cedar-develop/tests/rango_grano.rs`, que compara los dos).
5. **Un color cogido, también sin el grano** (T081, DT114; `PROBE`, `gauss_h3`, `gauss_v3`): con puntos de color puestos, una pasada antes
   escribe en OkLab el color que les llega, se emborrona, y la pasada de siempre lo mira además del píxel, con la regla de
   `lightcraft-pipeline` en su copia (`crates/cedar-develop/tests/color_punto_grano.rs`, que compara los dos).
6. **Una foto ya revelada, como salía** (T073, DT128). Sus procesos anteriores al 22 (`REVISED_V18`, en la copia de
   `lightcraft-pipeline`) guardan lo que su 0.24 mueve: los núcleos que muestrean la foto no cuentan sus teselas (`band_pixel`),
   sombras y altas luces van en una suma y el tono en su rama, porque Metal redondea el último bit de otra manera si el núcleo
   cambia, y donde una máscara vale casi cero ese bit decide qué tinte coge un punto; y la presión del lápiz, «rellenar» y el
   desenfoque siguen en la CPU. En una foto de su proceso 22 en adelante, los dos últimos van por la GPU, como en el suyo. Cada
   uno, con el caso que cae sin él, en `crates/cedar-develop/tests/proceso_de_antes.rs`.
   Además, la caché de máscaras acabadas de su 0.24 no guarda las que son sólo pincel: ya las guarda el cambio 3, con un límite.

**Qué falta respecto a su crate.** Sus `tests/` y `examples/` (necesitan crates de desarrollo de su workspace) y las
funciones `denoise` y `sam` activadas (se declaran y no se activan: CedarLabs no las usa). Su `Cargo.toml` original está en
`Cargo.toml.original`; el de aquí resuelve las dependencias de su workspace a sus valores.

**Cómo se comprueba.** `scripts/comprobar_vendor.sh` (lo corre `scripts/verificar.sh`): aplica `CEDARLABS.patch` al `src/`
de esa rev en el checkout de cargo y exige que salga esta copia, y que `Cargo.toml.original` y las licencias sean las suyas.

**Contado a Lightcraft**: los dos primeros, en storytold/lightcraft#6366 (20-dic-2026), con las medidas y el parche sin los nombres de CedarLabs. El pincel (T071), en storytold/lightcraft#6691 (23-dic): su `main` guarda ya las máscaras enteras entre vistas, pero al pintar rehace el pincel entero. El rango de color (T072), en storytold/lightcraft#6693 (23-dic).

**Cómo se actualiza** a otra rev de Lightcraft: copiar su `crates/gpu/src`, aplicar `CEDARLABS.patch` (si no casa,
rehacer los cambios a mano), regenerar el parche con `diff -ruN a/src b/src`, cambiar la rev en este `Cargo.toml` y pasar
los tests de cada cambio. Si Lightcraft acepta los cambios (issue de DT057), esta copia se borra junto con el `[patch]`.
