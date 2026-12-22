# Lightcraft en CedarLabs: el inventario

El revelado de CedarLabs es el de [Lightcraft](https://github.com/storytold/lightcraft) (15-dic-2026:
«tiene justo las herramientas que espero, aunque haya que mejorar la UX»; DT020). Este fichero existe para que ninguna de sus
herramientas se pierda en el plan. Aquí están **cada sección de controles y cada crate** de Lightcraft,
en el commit fijado (`8bafed2`), y las funciones de su app que no tienen crate propio. Cada una lleva su destino.

**Lo comprueba un test**, no la memoria: `engine/crates/cedar-develop/tests/inventario_lightcraft.rs` lee las secciones del
código de Lightcraft y sus crates de la copia fijada. Falla si alguna no tiene fila aquí, si un destino no es uno de los de
abajo, si una iteración (I8–I14) no existe en `docs/ROADMAP.md`, o si una fila «sin plan» no dice por qué. Al actualizar
Lightcraft, lo nuevo sale en ese test.

**Destinos**: `hecho` (con dónde), una iteración de 0.2 (`I10`–`I14`), una versión (`0.3`–`0.7`, `1.0`), `después de 1.0`,
o `sin plan`, con el motivo. Las versiones después de 0.2 son una propuesta: se revisan al cerrar cada versión, como el
resto del plan.

## Secciones de controles (lo que se mueve con un deslizador)

| sección | controles | qué hace | destino | nota |
|---|---|---|---|---|
| Light | 13 | exposición, contraste, altas luces, sombras, blancos, negros, con tono local | I13 | `light.exposure` ya se mueve por la frontera (I9); los siete `hdr.*` son de la salida HDR: sin plan (§27.2 pide JPEG y TIFF), no se enseñan |
| Tone Curve | 8 | curva por regiones y curvas de puntos RGB, R, G, B | I13 | |
| Color | 4 | balance de blancos (temperatura y tinte), intensidad, saturación | I13 | en la diapositiva, también I11 (A5); en una imagen no raw, la temperatura y el matiz se enseñan de −100 a 100, como en Lightcraft |
| Color Mixer | 24 | tono, saturación y luminancia en 8 bandas | I13 | |
| B&W Mixer | 8 | la mezcla en blanco y negro por 8 bandas | I13 | **hecho (I13.2, DT028)**: «Mezcla de blanco y negro», activa en blanco y negro (por el interruptor o por un perfil B/N); en un negativo B/N no se enseña |
| Color Grading | 14 | ruedas de sombras, medios y altas luces | I13 | el virado de copias B/N |
| Effects | 3 | textura, claridad, neblina | I13 | |
| Vignette | 5 | viñeta tras el recorte | I13 | |
| Grain | 3 | grano sintético | I13 | en 0.5 se mide frente al grano real de la película (§10) |
| Detail | 11 | enfoque y reducción de ruido | I13 | `enhance.denoise` es el modelo de `denoise`: 0.5, donde se evalúa también el resto de la reducción de ruido |
| Optics | 14 | correcciones de objetivo: distorsión, aberración, franjas, viñeteo | I13 | los manuales; `optics.profile*` necesitan `lensdb` (0.3) y `optics.aiDefringe`, un modelo (0.4) |
| Geometry | 8 | enderezar, transformaciones verticales y horizontales, escala | I13 | **hecho (I13.5, G4, DT048)**: los 7 `geometry.*` en «Geometría», por la frontera del recorte (con «Restringir al recorte» lo reencajan, como su `set_develop`), con la perspectiva automática y «Restringir»; `crop.angle`, en la herramienta de recorte (deslizador, gestos y la de enderezar) |
| Profile | 1 | la intensidad del perfil | I13 | **hecho (I13.2, DT028)**: «Perfil y tratamiento», con los 22 perfiles por grupos y el interruptor de blanco y negro; la cantidad, activa con un perfil elegido |
| Calibration | 7 | calibración de primarios | I13 | |
| Channel Mixer | 9 | mezclador de canales | I13 | |
| Point Color | 8 por punto | color por punto elegido | I13 | son controles por instancia: la frontera aún no los crea |
| Red Eye | 2 por punto | ojos rojos | 0.5 | retoque, con la restauración |
| Lens Blur | 3 | desenfoque por profundidad | 0.4 | `lensBlur.*`, con las máscaras (0.4): allí se mira qué necesita |
| Convert Negative | 13 | Film Lab: la conversión del negativo | hecho (I10, DT022) | en B/N; `negative.temp`, `negative.tint` y `negative.saturation` son de la conversión en color, 0.3. Siete actúan sólo en «Avanzado» (I13.1). En «Avanzado», el tono (los 13) y la base con el cuentagotas (`negativePick`, portado; I13.2, DT033); el aspecto, el balance y el gris elegido, con el color en 0.3 (en B/N no actúan, medido) |

## Crates

| crate | qué es | destino | nota |
|---|---|---|---|
| `pipeline` | la tubería del revelado (CPU, la referencia) | hecho (I9, DT020) | |
| `develop` | el documento del revelado, la tabla de controles, los presets | hecho (I9, DT020) | los presets de fábrica, en I13.2 (DT032) |
| `film` | la conversión del negativo | hecho (I10, DT022) | color en 0.3 |
| `color` | color: espacios y conversiones | hecho (I9, DT021; I12, DT025) | lo usa la tubería. Rec.2020 se aparta: Lightcraft lo codifica con la OETF de BT.709 y el Mac lo lee con γ 2,4; CedarLabs lo codifica con γ 2,4 (DT025) |
| `geom` | geometría | hecho (I9) | lo usa la tubería |
| `raster` | imágenes en memoria | hecho (I9) | lo usa la tubería |
| `gpu` | la misma tubería en wgpu (Metal) | hecho (I13.6, DT051) | la vista de 8 bits del revelado de 0.2: medida contra la CPU, la misma imagen y de 3 a 35 veces más rápida a 12 MP; la exportación sigue en la CPU; su `warm_up` se llama al arrancar y su `shutdown` al salir, como en su app (F4, DT053) |
| `preview` | caché de miniaturas y vistas, cola de trabajos | I13 | las miniaturas de los carretes en Studio |
| `meta` | EXIF, XMP, IPTC | hecho (I12, DT026) | se leen al abrir y se reescriben al exportar con su lista; un EXIF truncado lo lee a medias sin avisar, y lo dice el motor |
| `catalog` | biblioteca: valoraciones, marcas, búsqueda, orden | 1.0 | la organización de Studio; la biblioteca sigue siendo `cedar-library` (carretes y fotogramas), y se toma de aquí lo que añade |
| `raw` | RAW y DNG: lectura y revelado de color | 0.3 | escanear con cámara da RAW, y es habitual con negativo color |
| `lensdb` | perfiles de objetivo | 0.3 | con `raw`: el objetivo macro de un escaneo con cámara |
| `segment` | segmentación (SAM 3) | 0.4 | máscaras de sujeto, cielo y fondo |
| `fetch` | descarga de modelos con huella | 0.4 | sólo si se usan modelos |
| `inpaint` | relleno de huecos (PatchMatch) | 0.5 | polvo, arañazos, manchas |
| `denoise` | reducción de ruido con un modelo | 0.5 | frente al grano: §10 pide distinguirlos |
| `denoise-core` | lo común del anterior | 0.5 | |
| `merge` | HDR y panorámicas | después de 1.0 | unir un escaneo con cámara hecho por trozos (medio formato) |
| `engine` | su sesión, historial y registro de órdenes | sin plan: CedarLabs tiene su sesión (`cedar-develop`) y su deshacer, que llaman a la tubería directamente (DT020); se toma de él lo que falte | |
| `ui-egui` | su interfaz (egui) | sin plan: la interfaz es SwiftUI nativa (la spec, «Swift y SwiftUI», y DT001); de ella se toman las teclas y el orden, en I13 | el tamaño del borrador de un arrastre (`region::DragScale`), copiado al motor y juzgado con su código y sus tests compilados dentro (I13.6, F4, DT053) |
| `codecs` | lectura y escritura de imágenes | sin plan: CedarLabs lee y escribe con su motor desde 0.1, contrastado con ImageIO y ColorSync en `CedarChecks` | |
| `mcp` | servidor MCP para agentes | sin plan: la spec no lo pide; la frontera JSON de CedarLabs serviría de base si hace falta | |
| `faces` | caras (modelo ONNX) | sin plan: la spec no lo pide; por decidir | |
| `geocode` | GPS a lugar | sin plan: un escaneo no trae GPS | |
| `slideshow` | pases de diapositivas | sin plan: la spec no lo pide; por decidir | |
| `scenes` | escenas sintéticas para sus demos y tests | hecho (I13.5, G4, DT048: sólo en pruebas; sus 24 escenas son la entrada idéntica al bit con que se juzga el port del «Auto» y la perspectiva) | dependencia de desarrollo de `cedar-develop`, no entra en la app |
| `sysmem` | devolver memoria al sistema | sin plan: es de su gestión de memoria; si el perfil de memoria de I13 lo pide, entra | |
| `testkit` | herramienta de sus tests | sin plan: es de sus tests | |
| `wincolor` | el perfil del monitor en Windows | sin plan: es de Windows; en macOS el perfil del monitor lo pone ColorSync (DT021) | |

## Funciones de su app sin crate propio

| función | destino | nota |
|---|---|---|
| Máscaras: pincel, degradados, rangos de luminancia y color, combinar | 0.4 | con 17 ajustes locales cada una |
| Presets (41, con intensidad), propios y favoritos | I13 | **los de fábrica, hechos (I13.2, DT032)**: portados como datos de `engine` y aplicados con `apply_on` de `develop`; **los propios, hechos como recetas de revelado (I13.4, X7, DT041)**: el revelado y sus grupos, aplicados como pegar (no con su formato de preset: omite `hdr` y añade máscaras, DT031); **la cantidad en los propios y los favoritos, hechos (I13.4, X9, DT043)**: la cantidad es su `apply_on` sobre lo que dejaría pegar la receta (al 100 %, pegar), juzgada contra el suyo con tres diferencias aprobadas; los favoritos, en la biblioteca, arriba de cada menú y también en su sitio; se marcan por menú, no con el botón derecho |
| Copiar, pegar y sincronizar ajustes por grupos | I13 | |
| Antes y después (`\`, `Y`, `Shift+Y`) | I13 | 0.1 ya compara |
| Recorte con proporciones y guías | I13 | I13.5: las órdenes de recorte, giro y volteo, en el motor (G1, DT044: 0 diferencias en 1.863 órdenes); las guías, en el motor (G2, DT045: bit a bit); la herramienta en la app, su estilo por defecto (G3, DT046: cada gesto da el recorte de su orden); enderezar y perspectiva automáticos (G4, DT048: `crop.autoStraighten` y `geometry.upright` al bit sobre sus 24 escenas, la herramienta de enderezar con su doble clic «Auto» y ⌘); la marca de recorte y el mapa de lo no capturado sobre la foto recortada, girada o deformada (G5, DT050); las guías dibujadas a mano de la perspectiva (`Guided`), con las máscaras (0.4) |
| Avisos de recorte (`J`) y vistas de recorte con `Alt` (`pipeline::visualize`) | I13 | dibujarlos sobre la vista; su regla (un canal en 255 o en 0) ya la usa el mapa de lo no capturado de I11, que añade lo que el original no capturó (DT024) |
| Deshacer de todo | hecho (0.1) | lo nuevo de 0.2 entra en I13 |
| Exportar: política de metadatos (todo, sin cámara, sólo copyright, nada; quitar la ubicación) y derechos por exportación | I13 | **la política y quitar la ubicación, hechas (I13.4, X3)**: las cuatro de `export_metadata`, campo a campo, releídas del fichero; **los derechos por exportación, hechos (I13.4, X4)**: los de la receta en lugar de los del original, antes de la política, como su `RightsOverride` |
| Exportar: recetas (sus *export presets*), cambio de tamaño, nombres, destino y conflictos | I13 | **el cambio de tamaño, hecho (I13.4, X1, DT037)**: sus 8 modos portados y juzgados con una tabla de Lightcraft (0 diferencias en 8.448 casos); **las recetas, hechas (I13.4, X4, DT038)**: sus parámetros de `app.export` leídos como en Lightcraft (0 diferencias en 444 casos de su oráculo fuera de las 4 aprobadas), 6 de sus 8 de fábrica y las propias en la biblioteca (esquema 4); **nombres y conflictos, hechos con los lotes (I13.4, X5, DT039)**: su `file_name_for` con `{name}` (0 diferencias en 52 casos de su oráculo fuera de los nombres de dispositivo de Windows) y su `Placer` (numerar, sobrescribir, omitir; nunca sobre un original). **Las plantillas de nombre, el destino y las subcarpetas, hechos (I13.4, X8, DT042)**: su crate `craft-naming` como dependencia (en el commit que fija Lightcraft) y su `file_name_for`, su `subfolder_for` y su `clean_subfolder` portados, con las fichas llenas con lo que CedarLabs sabe de cada foto y tres de carrete (`{carrete}`, `{fotograma}`, `{emulsion}`); 0 diferencias en 1.008 nombres y 693 subcarpetas de su oráculo fuera de las aprobadas (los nombres de dispositivo de Windows, y `{rating}`, `{album}`, `{hour}` en el nombre y las fichas que no existen, que aquí son un error de la receta). **La hoja de exportar, hecha (X6)**: elegir una receta, cambiar sus campos, guardarla como propia, renombrarla y borrarla, y exportar la activa o las elegidas con progreso y cancelación |
| Exportar: enfoque de salida (pantalla, papel mate o brillo) | I13 | **hecho (I13.4, X2, DT037)**: portado y juzgado con la tabla de Lightcraft (0 diferencias en 8 y 16 bits) |
| Exportar por lotes | I13 | **hecho en el motor (I13.4, X5, DT039)**: su `batch.rs` portado (revelar y codificar en paralelo hasta `export_parallelism`, colocar y escribir en orden), con dos cambios aprobados antes de comparar: un fallo no para el lote y el hilo que espera trabaja (medido: con 2 carriles, 219–275 ms frente a 270–381 de su cola en 8 fotos de 50 ms); sin sus ficheros de ajustes ni su puerta de memoria (DT039); **en la app, hecho (X6)**: la hoja de exportar y la barra de progreso con su cancelar |
| Exportar: marca de agua | 1.0 | con la impresión y la hoja de contactos |
| Exportar a PNG, WebP, AVIF, JPEG XL, PSD, DNG y HDR (PQ, HLG) | sin plan: §27.2 pide JPEG y TIFF de 8 y 16 bits; el resto, por decidir | |
| Hoja de contactos en PDF | 1.0 | |
| Impresión | 1.0 | |
| Importar catálogos de Lightroom y Apple Photos | sin plan: la spec no lo pide; por decidir | |
