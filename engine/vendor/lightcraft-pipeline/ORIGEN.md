# lightcraft-pipeline, copia parcheada (T072, T073, T081)

**Qué es.** `crates/pipeline` de [Lightcraft](https://github.com/storytold/lightcraft) en la rev
`3fce8cc399e982319f362c7d819221fd1b379562` (su 0.24.0; la misma que el resto de crates de Lightcraft del motor), con tres cambios de
CedarLabs. `engine/Cargo.toml` la usa en lugar de la del repositorio (`[patch."https://github.com/storytold/lightcraft"]`).
Licencia: la suya, MIT o Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE` y `NOTICE`, copiados de la raíz de su repositorio).

**Por qué** (DT101). Es el revelado por la CPU, el que exporta. Un rango de color compara cada píxel con una muestra
promediada en una vista de 384 px, y píxel a píxel el grano de un escaneo se sale de la tolerancia: lo pinchado salía
moteado en la vista y a la mitad al exportar. No se arregla desde fuera: la máscara la calcula este crate, y su gemelo es
`lightcraft-gpu`, que lleva el mismo cambio en su copia.

**Los cambios** (`CEDARLABS.patch`, generado con `diff -ruN a/src b/src` contra su `src/`; en el código, «CedarLabs» y su
tarea). **1.** En `masks::shape_alpha`, `MaskShape::ColorRange` mide cada píxel como es y sin el grano (la foto en OkLab, emborronada 3 px
de una vista de 2.560) y se queda con lo más cercano a la muestra. `color_range_blur` da ese radio y lo usa también la GPU.
Ningún píxel queda menos cogido que antes. Los demás rangos y formas no cambian.

**2.** En `colorops`, lo mismo para el color por punto (DT114): `PointsSoft` guarda la foto sin grano tal como les llega a los
puntos; cada punto coge un píxel tanto como a su entorno, y un detalle (`own_share`) tanto como él mismo. Donde no hay grano ni
bordes, el revelado es el de Lightcraft. Medir un color (`sample`, a 384 px) sigue como en su crate. Y `point_range` y `point_k`
dicen qué coge cada punto, medido donde actúa.

**3.** Una foto ya revelada sale como salía (T073, DT128). La rev que CedarLabs usó hasta el 25-dic, `8bafed2`, está entre dos
versiones suyas: guardaba con el número 19, y después metieron en el 18, sin publicar aún, el mezclador y la gradación medidos,
otras altas luces y otra curva de partida. Aquí todo eso empieza en su proceso 22 (`REVISED_V18`). Además, en una foto en
blanco y negro anterior, el mezclador de color sigue moviendo los colores que la mezcla pesa, y la curva de una imagen de 8 bits
es la exacta y no la de su tabla. `crates/cedar-develop/tests/proceso_de_antes.rs` cae si se quita cualquiera de las tres.

**Qué falta respecto a su crate.** Sus tests y ejemplos de fuera de `src/` (necesitan crates de desarrollo de su workspace).
Su `Cargo.toml` original está en `Cargo.toml.original`; el de aquí resuelve las dependencias de su workspace a sus valores.

**Cómo se comprueba.** `crates/cedar-develop/tests/color_punto_grano.rs`, `crates/cedar-develop/tests/rango_grano.rs` (tres de sus nueve pruebas caen si se mira
sólo cada píxel, como en Lightcraft) y `scripts/comprobar_vendor.sh` (lo corre `scripts/verificar.sh`): aplica `CEDARLABS.patch` al `src/` de esa rev
en el checkout de cargo y exige que salga esta copia, y que `Cargo.toml.original` y las licencias sean las suyas.

**Contado a Lightcraft** en storytold/lightcraft#6693 (23-dic-2026), con las medidas y el parche de los dos crates.

**Cómo se actualiza** a otra rev: copiar su `crates/pipeline/src`, aplicar el parche, regenerarlo, cambiar la rev en este
`Cargo.toml` y pasar esos tests. Si Lightcraft acepta el cambio, la copia se borra junto con su línea del `[patch]`.
