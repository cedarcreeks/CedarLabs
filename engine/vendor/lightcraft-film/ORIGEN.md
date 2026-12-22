# lightcraft-film, copia parcheada (B1)

**Qué es.** `crates/film` de [Lightcraft](https://github.com/storytold/lightcraft) en la rev
`8bafed2d3c1555b7fff7252e3ae15ff5ef5ee023` (la misma que el resto de crates de Lightcraft del motor), con un cambio de
CedarLabs. `engine/Cargo.toml` la usa en lugar de la del repositorio (`[patch."https://github.com/storytold/lightcraft"]`).
Licencia: la suya, MIT o Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE` y `NOTICE`, copiados de la raíz de su repositorio).

**Por qué** (DT061). La medida de un negativo (`measure::measure`) toma la base, el negro y el blanco de cada canal de un
histograma de 1024 cajas sobre los valores codificados en sRGB, y devuelve el borde inferior de la caja. En la zona densa
de un canal (transmitancia ~0,001, el tramo lineal de sRGB) una caja es un 7 % del valor: el blanco del canal denso de un
negativo color (el azul, con la máscara) salía hasta un 2 % más denso, y la prueba de respuesta conocida del negativo color
(`crates/cedar-develop/tests/negativo_color.rs`, P1c) se iba a 0,0329 frente a 0,03. Con el negro y el blanco exactos,
0,0018. No se arregla desde fuera: la medida es suya y la usa su `lightcraft-pipeline`.

**El cambio** (`CEDARLABS.patch`, generado con `diff -ruN a/src b/src` contra su `src/`): cada cuantil es la muestra de su
rango (`ceil(q·n)`-ésima, la misma que busca la caja), exacta, con `select_nth_unstable`, sobre las mismas muestras
codificadas. Se descartó interpolar dentro de la caja: inventa rango entre muestras iguales (una imagen plana dejaba de ser
un error).

**Su test que cambia.** `measures_base_levels_and_balance_of_a_synthetic_negative` pedía un equilibrio neutro para un azul
multiplicado por 0,8: es una densidad constante, que el negro y el blanco quitan exactos, y sólo daba equilibrio por las
cajas (medido exacto sale 1). Ahora el azul recorre los mismos pasos por una rampa curvada (extremos iguales, medios
tonos no), y el test pasa con el código de Lightcraft y con este (comprobado los dos).

**Cómo se comprueba.** `crates/cedar-develop/tests/cuantil_medida.rs` (la medida contra el valor exacto de su rango; falla
con la de Lightcraft) y `scripts/comprobar_vendor.sh` (lo corre `scripts/verificar.sh`): aplica `CEDARLABS.patch` al `src/`
de esa rev en el checkout de cargo y exige que salga esta copia, y que `Cargo.toml.original` y las licencias sean las suyas.
