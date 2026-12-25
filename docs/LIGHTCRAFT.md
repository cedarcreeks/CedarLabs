# Lightcraft en CedarLabs: el inventario

El revelado de CedarLabs es el de [Lightcraft](https://github.com/storytold/lightcraft) (15-dic-2026:
«tiene justo las herramientas que espero, aunque haya que mejorar la UX»; DT020). Este fichero existe para que ninguna de sus
herramientas se pierda en el plan. Aquí están **cada sección de controles y cada crate** de Lightcraft,
en el commit fijado (`3fce8cc`, su 0.24.0), y las funciones de su app que no tienen crate propio. Cada una lleva su destino.

**Lo comprueba un test**, no la memoria: `engine/crates/cedar-develop/tests/inventario_lightcraft.rs` lee las secciones del
código de Lightcraft y sus crates de la copia fijada, y la lista de sus órdenes. Falla si alguna no tiene fila aquí, si un destino no es uno de los de
abajo, si apunta a una iteración que no existe o **ya está cerrada**, o a un pendiente que no existe o ya está hecho, o si una fila «sin plan» no dice por qué. Al actualizar
Lightcraft, lo nuevo sale en ese test.

**Destinos**: `hecho` (con dónde), un pendiente abierto (`T080`, de `docs/PENDIENTES.md`), una iteración sin cerrar, una versión (`0.3`–`0.7`, `1.0`), `después de 1.0`,
o `sin plan`, con el motivo. Las versiones después de 0.2 son una propuesta: se revisan al cerrar cada versión, como el
resto del plan.

## Secciones de controles (lo que se mueve con un deslizador)

| sección | controles | qué hace | destino | nota |
|---|---|---|---|---|
| Light | 13 | exposición, contraste, altas luces, sombras, blancos, negros, con tono local | hecho (I13.1, DT027) | `light.exposure` ya se mueve por la frontera (I9); los siete `hdr.*` son de la salida HDR: sin plan (§27.2 pide JPEG y TIFF), no se enseñan |
| Tone Curve | 8 | curva por regiones y curvas de puntos RGB, R, G, B | hecho (I13.1; T080, DT112) | los 8 controles de esta tabla son los de las regiones; los puntos no son controles, y por eso se habían perdido |
| Color | 4 | balance de blancos (temperatura y tinte), intensidad, saturación | hecho (I13.1, DT027) | en la diapositiva, también I11 (A5); en una imagen no raw, la temperatura y el matiz se enseñan de −100 a 100, como en Lightcraft |
| Color Mixer | 24 | tono, saturación y luminancia en 8 bandas | hecho (I13.1, DT027) | |
| B&W Mixer | 8 | la mezcla en blanco y negro por 8 bandas | hecho (I13.2, DT028) | **hecho (I13.2, DT028)**: «Mezcla de blanco y negro», activa en blanco y negro (por el interruptor o por un perfil B/N); en un negativo B/N no se enseña |
| Color Grading | 14 | ruedas de sombras, medios y altas luces | hecho (I13.1, DT027) | el virado de copias B/N |
| Effects | 3 | textura, claridad, neblina | hecho (I13.1, DT027) | |
| Vignette | 5 | viñeta tras el recorte | hecho (I13.1, DT027) | |
| Grain | 3 | grano sintético | hecho (I13.1, DT027) | en 0.5 se mide frente al grano real de la película (§10) |
| Detail | 11 | enfoque y reducción de ruido | hecho (I13.1, DT027) | `enhance.denoise` es el modelo de `denoise`: 0.5, donde se evalúa también el resto de la reducción de ruido |
| Optics | 14 | correcciones de objetivo: distorsión, aberración, franjas, viñeteo | hecho (I13.1, DT027) | los manuales, y lo que trae un RAW, al abrirlo (DT092); `optics.profile*` necesitan `lensdb` (0.3) y `optics.aiDefringe`, un modelo (0.4) |
| Geometry | 8 | enderezar, transformaciones verticales y horizontales, escala | hecho (I13.5, DT048) | **hecho (I13.5, G4, DT048)**: los 7 `geometry.*` en «Geometría», por la frontera del recorte (con «Restringir al recorte» lo reencajan, como su `set_develop`), con la perspectiva automática, la guiada con líneas dibujadas (T034, DT106) y «Restringir»; enderezar con el recorte y con la perspectiva no se suma, y en Lightcraft sí (T075, DT107); girar la foto gira su perspectiva, y en Lightcraft se queda como estaba (T076, DT108); `crop.angle`, en la herramienta de recorte (deslizador, gestos y la de enderezar) |
| Profile | 1 | la intensidad del perfil | hecho (I13.2, DT028) | **hecho (I13.2, DT028)**: «Perfil y tratamiento», con los 22 perfiles por grupos y el interruptor de blanco y negro; la cantidad, activa con un perfil elegido |
| Calibration | 7 | calibración de primarios | hecho (I13.1, DT027) | |
| Channel Mixer | 9 | mezclador de canales | hecho (I13.1, DT027) | |
| Point Color | 8 por punto | color por punto elegido | hecho (T081, DT114) | hasta 8; en un escaneo, sin que el grano lo motee |
| Red Eye | 2 por punto | ojos rojos | 0.5 | retoque, con la restauración |
| Lens Blur | 3 | desenfoque por profundidad | 0.4 | `lensBlur.*`, con las máscaras (0.4): allí se mira qué necesita |
| Convert Negative | 24 | Film Lab: la conversión del negativo | hecho (I10, DT022) | en B/N; `negative.temp`, `negative.tint` y `negative.saturation` son de la conversión en color, 0.3. Siete actúan sólo en «Avanzado» (I13.1). En «Avanzado», el tono (los 13) y la base con el cuentagotas (`negativePick`, portado; I13.2, DT033); el aspecto, el balance y el gris elegido, con el color en 0.3 (en B/N no actúan, medido). Los once que llegan con la 0.24, en «Avanzado» (T095): las dos caídas, y en la sección «Virado de la copia», sólo con un negativo color, la separación y los virados de luces, medios y sombras |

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
| `preview` | caché de miniaturas y vistas, cola de trabajos | sin plan: Studio hace y guarda sus miniaturas con el motor de CedarLabs, y la fluidez se cumplió sin su cola (I13.6) | las miniaturas de los carretes en Studio |
| `meta` | EXIF, XMP, IPTC | hecho (I12, DT026) | se leen al abrir y se reescriben al exportar con su lista; un EXIF truncado lo lee a medias sin avisar, y lo dice el motor |
| `catalog` | biblioteca: valoraciones, marcas, búsqueda, orden | 1.0 | la organización de Studio; la biblioteca sigue siendo `cedar-library` (carretes y fotogramas), y se toma de aquí lo que añade. **Marcas, estrellas y filtro, hechos** (T078, DT110: sus nombres y sus teclas, código propio); faltan búsqueda y orden |
| `raw` | RAW y DNG: lectura y revelado de color | hecho (T067, DT091) | adelantado de 0.3: la pestaña de la cámara copia RAF, y escanear con cámara da RAW; el ajuste al JPEG de la cámara, que está en `engine`, no |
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
| Máscaras: pincel, degradados, rangos de luminancia y color, combinar | 0.4 | con 17 ajustes locales cada una; **las órdenes, en el motor (T069, DT094: 0 diferencias en 3.213)**; los degradados, en el inspector y con las manos sobre la foto (DT096); el pincel, con su círculo, y sumar, restar y cruzar partes (DT097); los rangos, con su cuentagotas (DT098) |
| Presets (41, con intensidad), propios y favoritos | hecho (I13.2, DT032; I13.4, DT041 y DT043) | **los de fábrica, hechos (I13.2, DT032)**: portados como datos de `engine` y aplicados con `apply_on` de `develop`; **los propios, hechos como recetas de revelado (I13.4, X7, DT041)**: el revelado y sus grupos, aplicados como pegar (no con su formato de preset: omite `hdr` y añade máscaras, DT031); **la cantidad en los propios y los favoritos, hechos (I13.4, X9, DT043)**: la cantidad es su `apply_on` sobre lo que dejaría pegar la receta (al 100 %, pegar), juzgada contra el suyo con tres diferencias aprobadas; los favoritos, en la biblioteca, arriba de cada menú y también en su sitio; se marcan por menú, no con el botón derecho |
| Copiar, pegar y sincronizar ajustes por grupos | hecho (I13.2, DT031; I13.3) | |
| Antes y después (`\`, `Y`, `Shift+Y`) | hecho (I13.2, DT029) | 0.1 ya compara |
| Recorte con proporciones y guías | hecho (I13.5, DT044–DT050) | I13.5: las órdenes de recorte, giro y volteo, en el motor (G1, DT044: 0 diferencias en 1.863 órdenes; con la foto volteada, girar va aquí en el sentido del botón y en Lightcraft al revés, T074); las guías, en el motor (G2, DT045: bit a bit); la herramienta en la app, su estilo por defecto (G3, DT046: cada gesto da el recorte de su orden); enderezar y perspectiva automáticos (G4, DT048: `crop.autoStraighten` y `geometry.upright` al bit sobre sus 24 escenas, la herramienta de enderezar con su doble clic «Auto» y ⌘); la marca de recorte y el mapa de lo no capturado sobre la foto recortada, girada o deformada (G5, DT050); las guías dibujadas a mano de la perspectiva (`Guided`, `geometry.guides`; T034, DT106: al bit, salvo que aquí giran con la foto) |
| Avisos de recorte (`J`) y vistas de recorte con `Alt` (`pipeline::visualize`) | hecho (T088, DT123) | la marca sobre la vista (`J`) y, con ⌥ al arrastrar, la vista de cada control; su regla (un canal en 255 o en 0) ya la usa el mapa de lo no capturado de I11, que añade lo que el original no capturó (DT024) |
| Deshacer de todo | hecho (0.1) | |
| Exportar: política de metadatos (todo, sin cámara, sólo copyright, nada; quitar la ubicación) y derechos por exportación | hecho (I13.4) | **la política y quitar la ubicación, hechas (I13.4, X3)**: las cuatro de `export_metadata`, campo a campo, releídas del fichero; **los derechos por exportación, hechos (I13.4, X4)**: los de la receta en lugar de los del original, antes de la política, como su `RightsOverride` |
| Exportar: recetas (sus *export presets*), cambio de tamaño, nombres, destino y conflictos | hecho (I13.4, DT037–DT042) | **el cambio de tamaño, hecho (I13.4, X1, DT037)**: sus 8 modos portados y juzgados con una tabla de Lightcraft (0 diferencias en 8.448 casos); **las recetas, hechas (I13.4, X4, DT038)**: sus parámetros de `app.export` leídos como en Lightcraft (0 diferencias en 444 casos de su oráculo fuera de las 4 aprobadas), 6 de sus 8 de fábrica y las propias en la biblioteca (esquema 4); **nombres y conflictos, hechos con los lotes (I13.4, X5, DT039)**: su `file_name_for` con `{name}` (0 diferencias en 52 casos de su oráculo fuera de los nombres de dispositivo de Windows) y su `Placer` (numerar, sobrescribir, omitir; nunca sobre un original). **Las plantillas de nombre, el destino y las subcarpetas, hechos (I13.4, X8, DT042)**: su crate `craft-naming` como dependencia (en el commit que fija Lightcraft) y su `file_name_for`, su `subfolder_for` y su `clean_subfolder` portados, con las fichas llenas con lo que CedarLabs sabe de cada foto y tres de carrete (`{carrete}`, `{fotograma}`, `{emulsion}`); 0 diferencias en 1.008 nombres y 693 subcarpetas de su oráculo fuera de las aprobadas (los nombres de dispositivo de Windows, y `{rating}`, `{album}`, `{hour}` en el nombre y las fichas que no existen, que aquí son un error de la receta). **La hoja de exportar, hecha (X6)**: elegir una receta, cambiar sus campos, guardarla como propia, renombrarla y borrarla, y exportar la activa o las elegidas con progreso y cancelación |
| Exportar: enfoque de salida (pantalla, papel mate o brillo) | hecho (I13.4, DT037) | **hecho (I13.4, X2, DT037)**: portado y juzgado con la tabla de Lightcraft (0 diferencias en 8 y 16 bits) |
| Exportar por lotes | hecho (I13.4, DT039) | **hecho en el motor (I13.4, X5, DT039)**: su `batch.rs` portado (revelar y codificar en paralelo hasta `export_parallelism`, colocar y escribir en orden), con dos cambios aprobados antes de comparar: un fallo no para el lote y el hilo que espera trabaja (medido: con 2 carriles, 219–275 ms frente a 270–381 de su cola en 8 fotos de 50 ms); sin sus ficheros de ajustes ni su puerta de memoria (DT039); **en la app, hecho (X6)**: la hoja de exportar y la barra de progreso con su cancelar |
| Exportar: marca de agua | 1.0 | con la impresión y la hoja de contactos |
| Exportar a PNG, WebP, AVIF, JPEG XL, PSD, DNG y HDR (PQ, HLG) | sin plan: §27.2 pide JPEG y TIFF de 8 y 16 bits; el resto, por decidir | |
| Hoja de contactos en PDF | hecho (T077, DT109) | adelantada de 1.0; propia y no portada: las fotos exportadas tal cual y el texto como texto, por filas; la suya pinta la página entera como un JPEG. Falta el ensayo en la ventana |
| Impresión | 1.0 | |
| Importar catálogos de Lightroom y Apple Photos | sin plan: la spec no lo pide; por decidir | |

## Órdenes, una a una

Las tablas de arriba van por secciones y por crates, y así se perdieron cosas: la curva de puntos no es un deslizador, y su fila decía «hecha» por las regiones. Aquí está **cada orden de Lightcraft**: las 486 de su motor
(`engine/fixtures/ordenes_lightcraft.json`, de su propio registro) y las 295 de su interfaz (leídas de su código). Una fila puede llevar varias; `familia.*` es «el resto de esa familia», y no vale en las del revelado. El test falla si falta una, si sobra o si está dos veces.

| orden | destino | nota |
|---|---|---|
| `develop.set` · `develop.merge` · `develop.reset` · `develop.resetControl` · `develop.beginInteraction` · `develop.endInteraction` · `develop.cancelInteraction` | hecho (0.1; I13.1, DT027) | mover, volver a cero y arrastrar en un paso de deshacer |
| `develop.adjust` · `develop.nudgeFocused` · `develop.increaseFocusedLarge` · `develop.decreaseFocused` · `develop.decreaseFocusedLarge` · `develop.focusNextControl` · `develop.focusPreviousControl` | hecho (T046) | las flechas y el paso fino, en cada control |
| `develop.treatment` · `develop.profile` | hecho (I13.2, DT028) |  |
| `develop.auto` · `develop.wb` · `develop.wbPick` · `develop.autoBwMix` | hecho (T079, DT111) | midiendo la foto entera, dentro del recorte, y nunca en un negativo |
| `develop.autoFix` | hecho (T100, DT133) | la luz y el balance en una orden, midiendo como T079 |
| `develop.wbSample` · `tool.wbOptions` | hecho (DT139) | cinco tamaños y el cuadro sobre la foto; sin lupa |
| `develop.copy` · `develop.paste` · `develop.sync` | hecho (I13.2, DT031; I13.3, DT034) |  |
| `develop.negative` · `develop.negativePick` | hecho (I10, DT022; I13.2, DT033) |  |
| `develop.negativeRoll` | sin plan: mide un carrete entero de una vez, y aquí cada foto lleva su medida: la común se midió y salía peor (T015, T042) |  |
| `develop.curve` · `curve.reset` · `curve.applyPreset` · `curve.presets` | hecho (T080, DT112) | la curva de puntos, y moverla desde la foto (la parte de la curva de `develop.targeted`) |
| `curve.savePreset` · `curve.deletePreset` · `curve.importPresets` · `curve.exportPresets` | sin plan: una receta con sólo el grupo «Curva» guarda y aplica una curva, y un preset `.xmp` la lleva a otro Mac | |
| `develop.targeted` · `pointColor.pick` · `pointColor.delete` | hecho (T081, DT114) | coger un color, quitarlo, y mover la mezcla arrastrando sobre la foto |
| `develop.sectionEnabled` · `develop.resetSection` | hecho (T083, DT115) | por secciones de este inspector, no por sus siete bloques |
| `develop.matchExposure` · `develop.pastePrevious` · `develop.quickAdjust` | hecho (T085, DT116) | la temperatura se suma en la escala del inspector, no en kelvin; lo que llega al límite se dice |
| `develop.autoSync` | sin plan: mover un deslizador en todas las elegidas a la vez sin verlas; «Sincronizar» y seguir al carrete hacen lo mismo diciéndolo |  |
| `develop.updateProcess` | hecho (T094, DT129) | «Actualizar al revelado nuevo», en la foto abierta; y «Pasar al revelado de 0.2» para las de 0.1 (I9) |
| `develop.mixerNeutralPick` · `develop.mixerSwapRB` · `tool.mixerPicker` · `develop.infrared` | sin plan: son para fotos infrarrojas, y nadie ha pedido revelarlas |  |
| `develop.hdr` · `view.visualizeHdr` | sin plan: la salida es JPEG y TIFF, sin HDR (§27.2) |  |
| `develop.get` · `develop.controls` | sin plan: son preguntas de su frontera; aquí las contesta el inspector (`cedar_develop_inspector_json`) |  |
| `crop.set` · `crop.drag` · `crop.box` · `crop.straighten` · `crop.aspect` · `crop.rotateAspect` · `crop.reset` · `crop.lockAspect` | hecho (I13.5, DT044 y DT046) |  |
| `crop.autoStraighten` · `geometry.upright` · `geometry.upright.auto` · `geometry.upright.full` · `geometry.upright.level` · `geometry.upright.off` · `geometry.upright.vertical` · `geometry.constrainCrop` | hecho (I13.5, DT048) |  |
| `crop.toFilmFrame` | hecho (T097, DT130) | con un buscador propio, para la foto abierta: el suyo no ve el fotograma si el portanegativos tapa los lados de la película |
| `crop.aspects` · `crop.customAspect.save` · `crop.customAspect.delete` | hecho (T099, DT132) | proporciones propias, en las preferencias de la app |
| `crop.customAspect.move` · `crop.builtinAspect.hide` | sin plan: dieciocho en tres grupos se leen sin ordenar ni esconder | |
| `crop.suggest` · `crop.applySuggestion` | sin plan: propone encuadres; aquí el recorte lo decide quien mira la foto |  |
| `geometry.guides` · `tool.guidedUpright` | hecho (T034, DT106) |  |
| `photo.rotateLeft` · `photo.rotateRight` · `photo.flipHorizontal` · `photo.flipVertical` | hecho (I13.5, DT044; T074, T076) |  |
| `view.cropOverlay` · `view.cropOverlayOrientation` | hecho (I13.5, DT045) |  |
| `mask.add` · `mask.addComponent` · `mask.brushStroke` · `mask.update` · `mask.sampleColor` · `mask.refine` · `mask.adjust` · `mask.select` · `mask.delete` · `mask.deleteAll` · `mask.rename` · `mask.invert` · `mask.visible` · `mask.duplicate` · `mask.component` | hecho (T069, DT094–DT100) |  |
| `tool.brush` · `tool.linear` · `tool.radial` · `brush.smaller` · `brush.larger` · `brush.featherLess` · `brush.featherMore` · `view.maskOverlay` · `view.maskPins` | hecho (T069, DT096 y DT097) |  |
| `mask.move` · `mask.applyEffect` · `mask.saveEffect` · `mask.updateEffect` · `mask.renameEffect` · `mask.deleteEffect` · `mask.effects` | hecho (DT141) | subir y bajar en el menú de cada máscara, y «Ajustes guardados» encima de sus deslizadores |
| `mask.duplicateEffect` · `mask.favoriteEffect` · `mask.setEffectGroup` · `mask.renameEffectGroup` | sin plan: una lista corta, por nombre, no pide carpetas, favoritas ni copias | |
| `mask.toolEffect` | sin plan: una máscara nueva con los ajustes de la última cambiaría la foto antes de tocar nada (DT141) | |
| `mask.importEffects` | hecho (DT144) | los ficheros de ajustes locales de Lightroom y de Camera Raw, por «Importar presets…» |
| `mask.exportEffects` | sin plan: su `.lceffect` sólo lo entiende Lightcraft; aquí los guardados van en la biblioteca, con su copia diaria | |
| `view.maskOverlayColor` · `view.maskEffects` | hecho (DT141) | los cinco colores, en «De color»; los ajustes guardados, en su menú |
| `view.maskOverlayAll` · `view.maskOverlayMode` · `view.toolOverlay` | sin plan: se ve la elegida, a la vista o sin ella (O); otras maneras de verla no aportan más | |
| `mask.objectPoint` · `mask.refineDetail` · `segment.prepare` · `segment.model.status` · `segment.settings` · `segment.model.download` · `segment.model.cancel` | 0.4 | sujeto, cielo y objetos: piden bajar un modelo, con su licencia: por decidir |
| `spot.findDust` · `spot.add` · `spot.delete` | hecho (0.5, T058–T061, DT085) |  |
| `spot.select` · `spot.update` · `spot.refreshSource` | T061 | cambiar una mota ya quitada: su tamaño y de dónde copia |
| `spot.findBlemishes` | 0.5 | buscar imperfecciones de la piel |
| `spot.findFilmDefects` | sin plan: medido (T096), nunca menos de 42 falsas por foto | «Buscar motas» es el nuestro (DT085) |
| `view.visualizeSpots` | hecho (T088, DT123) | A, con la herramienta de retocar abierta |
| `redeye.add` · `redeye.catchlight` · `redeye.delete` · `panel.redeye` | 0.5 |  |
| `denoise.photo.model` · `denoise.toggle` · `denoise.*` | 0.5 | su modelo, frente al grano (§10) |
| `lensBlur.brushStroke` · `lensBlur.findSubject` · `lensBlur.brushReset` | 0.4 | con las máscaras por modelo |
| `aiDefringe.toggle` · `aiDefringe.*` | 0.4 | es un modelo |
| `lens.downloadDatabase` · `lens.databaseStatus` · `lens.profiles` · `photo.chooseLensProfile` · `library.refreshLensProfiles` | 0.3 | `lensdb` |
| `preset.apply` · `preset.create` · `preset.delete` · `preset.favorite` · `preset.rename` | hecho (I13.2, DT032; I13.4, DT041 y DT043) |  |
| `preset.import` · `preset.export` · `presets.list` | hecho (T047, DT077) | los de Lightroom, en los dos sentidos |
| `preset.move` · `preset.update` | hecho (DT143) | la carpeta de una receta propia, y ponerla al día con la foto abierta |
| `preset.saveRecipe` | sin plan: guarda como preset la receta que se elige al importar, y aquí importar no aplica ninguna | |
| `preset.createGroup` · `preset.renameGroup` · `preset.deleteGroup` · `preset.favoriteGroup` | sin plan: la carpeta es un nombre que lleva cada receta; no hay vacías que crear ni borrar | |
| `profile.favorite` · `profile.import` · `profile.deleteImported` · `profile.deleteCamera` · `profiles.camera` · `profiles.list` · `profiles.menu` · `profile.renameImported` · `profile.moveImported` · `profile.renameGroup` · `profile.deleteGroup` · `file.importProfiles` | sin plan: los 22 perfiles suyos están; los DCP y LUT de terceros, cuando alguien traiga uno (I13.2) |  |
| `version.create` · `version.restore` · `version.delete` · `version.rename` · `photo.virtualCopy` | hecho (I8; I13.3, DT035) | sus versiones y sus copias virtuales son aquí lo mismo |
| `version.update` | sin plan: aquí una versión se edita y se guarda sola, no hay que ponerla al día |  |
| `history.restore` · `history.previous` · `history.next` · `history.list` | hecho (T084, DT120) | aquí, volver a un paso no borra los de después |
| `history.clear` · `panel.activity` | sin plan: borrar el historial a mano no libera casi nada (2 KB por paso) y sólo puede perder trabajo; los trabajos en marcha ya se ven al pie de la ventana |  |
| `beforeAfter.setBefore` · `beforeAfter.copyAfterToBefore` · `beforeAfter.copyBeforeToAfter` · `beforeAfter.swap` · `beforeAfter.resetBefore` | sin plan: el «antes» es la foto sin revelar (DT029); para comparar dos revelados están las versiones |  |
| `view.beforeAfter` · `view.showOriginal` · `view.clipping` | hecho (I13.2, DT029) |  |
| `view.beforeAfterSplit` | hecho (I13.2, DT029) | la foto partida en dos, con la división que se arrastra |
| `view.beforeAfterTopBottom` · `view.beforeAfterSplitTopBottom` | hecho (T088, DT123) | ⌥Y, siempre con la línea que se arrastra |
| `photo.rate` · `photo.increaseRating` · `photo.decreaseRating` · `photo.flag` · `photo.pick` · `photo.reject` · `photo.unflag` · `photo.cycleFlag` · `photo.increaseFlag` · `photo.decreaseFlag` · `library.selectBy` · `library.filter` · `library.clearFilter` · `library.toggleFilters` · `view.autoAdvance` · `view.filterBar` · `photo.rate0` · `photo.rate1` · `photo.rate2` · `photo.rate3` · `photo.rate4` · `photo.rate5` | hecho (T078, DT110) |  |
| `photo.label` · `photo.clearLabel` · `label.*` · `photo.labelRed` · `photo.labelYellow` · `photo.labelGreen` · `photo.labelBlue` | sin plan: etiquetas de color: con las marcas y las estrellas basta, y nadie las ha pedido (DT110) |  |
| `photo.delete` · `photo.restore` · `photo.relink` · `library.findMissing` · `library.missing` · `photo.locate` · `file.findMissing` | hecho (T082, DT113) | quitar de la biblioteca, nunca borrar un fichero |
| `library.findMissingOnOtherDrives` · `file.findMissingOnOtherDrives` | hecho (T101, DT135) | la misma ruta en los demás discos, y sólo el mismo contenido |
| `photo.deletePermanently` · `library.emptyRecentlyDeleted` · `photo.trashFiles` · `library.lastFailedTrashCommit` · `library.retryTrashRestores` | sin plan: la app no borra ficheros (DT113), y lo quitado son unos KB que no hay que vaciar |  |
| `photo.setMeta` · `photo.setCaptureTime` · `dialog.captureTime` | hecho (T018, DT145) | «Datos de la foto…»: siete campos, a todas las elegidas; palabras clave y lugar, con la búsqueda |
| `photo.pasteMetadata` · `photo.copyMetadata` | sin plan: la hoja ya vale para todas las elegidas a la vez | |
| `photo.saveMetadataToFile` · `photo.readMetadataFromFile` · `library.xmpPreferences` · `library.retrySidecars` · `library.toggleAutoWriteXmp` · `photo.reload` | sin plan: nada se escribe junto a un original (regla de CedarLabs); el revelado vive en la biblioteca |  |
| `photo.allMetadata` · `photo.inspect` · `dialog.allMetadata` · `panel.info` · `view.infoSelectedPhotos` | hecho (T086, DT117) | los datos de la toma, en «Fichero»; la ubicación se dice que está, no cuál es |
| `view.infoOverlay` | hecho (T088, DT123) | ⌘I |
| `photo.vectorscope` · `photo.waveform` · `view.vectorscope` · `view.waveform` · `view.scopeFront` · `view.pixelValues` | hecho (T086, DT117) | el valor bajo el puntero es el de la foto exportada; en un negativo, también su densidad |
| `photo.fujiRecipe` | hecho (T098, DT131) | los ajustes con los nombres de la cámara, y de qué receta de las de aquí son |
| `photo.labHistogram` | hecho (DT140) | el medidor «Lab» |
| `photo.convertNegative` · `tool.negBase` · `tool.negGray` · `tool.wbPicker` · `panel.negative` | hecho (I10, DT022; T079) |  |
| `photo.duplicate` · `photo.moveToFolder` · `photo.addToLibrary` · `photo.convertToDng` · `photo.rename` · `photo.renamePreview` · `photo.renameTokens` · `dialog.rename` | sin plan: mueven, copian, renombran o convierten ficheros, y aquí los originales no se tocan |  |
| `photo.editExternal` · `photo.editInPhotoCraft` · `photo.editInExternal` · `photo.openOriginalInExternal` | sin plan: exportar a TIFF y abrirlo es lo mismo; por decidir si alguien lo pide |  |
| `photo.analyze` · `photo.moveToBurst` · `photo.readFocusPoints` · `view.focusPoint` · `view.zoomToFocus` · `focus.pump` · `dialog.cull` · `panel.bursts` · `library.findSimilar` | sin plan: elegir con ayuda de un modelo: por decidir cuando se use mucho con la cámara |  |
| `photo.removeRegion` · `photo.setRegion` · `faces.*` · `view.people` · `view.person` · `view.faceBoxes` · `dialog.faceModel` | sin plan: caras: la spec no lo pide |  |
| `photo.autoTagTracklog` · `photo.setGps` · `photo.removeGps` · `photo.clearGps` · `photo.tagFromTracklog` · `photo.showInMap` · `map.*` · `view.map` · `view.toggleMapFilter` · `panel.map` · `metadata.reverseGeocode` · `metadata.downloadPlaceNames` · `metadata.placeNamesStatus` · `metadata.fillLocations` · `metadata.applyLocations` · `metadata.pumpLocations` | sin plan: el mapa: un escaneo no trae GPS y la spec no lo pide; al exportar se puede quitar la ubicación |  |
| `photo.smartPreview` · `library.smartPreviews` · `library.smartPreviewsLocation` · `library.buildPreviews` · `library.cancelPreviews` · `library.clearPreviews` · `library.previewProgress` · `library.recheckPreviewOnly` | sin plan: son de su caché de vistas; aquí la vista sale siempre del original (I13.6) |  |
| `compare.swap` · `compare.set` · `compare.makeSelect` · `view.compare` · `view.survey` · `view.reference` · `photo.setReference` | hecho (T087, DT118) | Compare y Reference son aquí una sola vista |
| `compare.topBottom` | hecho (T095, DT138) | se recuerda; en el menú y en la barra de las dos fotos |
| `view.compositionGrid` | hecho (DT140) | «Guía sobre la foto», con cualquiera de las del recorte |
| `view.photoGrid` · `view.gridToggle` · `view.detail` · `view.back` · `view.filmstrip` · `view.histogram` · `view.zoomFit` · `view.zoom100` · `view.navigate` · `view.enterFullScreen` | hecho (0.1; I13.3, DT034) |  |
| `view.zoomToggle` · `view.zoomIn` · `view.zoomOut` · `view.thumbSizeUp` · `view.thumbSizeDown` · `view.fullScreenPreview` · `library.up` · `library.down` | hecho (T088, DT123) | ⌘0 y ⌘1 en vez de una tecla que alterna; F |
| `view.clickZoom` · `view.navigator` | hecho (T092, DT127) | un clic, entera o 100 %; el navegador sólo sale con la foto ampliada |
| `view.leftPanel` · `view.rightPanel` · `view.allPanels` · `view.soloSections` · `view.colorMixer` · `view.sidebarSection` · `view.sidebarMoveSection` · `view.sidebarReset` · `view.appearance` · `view.theme` · `view.reduceMotion` · `view.gridInfo` · `view.photoCounts` · `view.squareGrid` · `view.viewOptions` · `view.importThumbSize` · `view.lightsOut` · `section.*` · `ui.*` · `view.scopePlace` · `view.setHistogram` · `view.syncMode` | sin plan: la forma de sus paneles; los de CedarLabs son los de macOS, con su aspecto y sus preferencias |  |
| `view.softProof` | 1.0 | ver cómo saldrá en papel, con la impresión |
| `view.chooseLayoutImage` · `view.layoutImage` · `view.layoutImageOpacity` · `view.layoutImageMatte` | sin plan: maquetar sobre la foto: la spec no lo pide |  |
| `view.secondWindow` | después de 1.0 |  |
| `view.slideshow` · `view.slideshowOptions` · `slideshow.*` · `dialog.slideshowExport` · `app.slideshowExport` | sin plan: pases de diapositivas: la spec no los pide |  |
| `view.focusSearch` · `library.sort` · `filter.*` · `library.dateHistogram` · `view.timeline` | 1.0 | búsqueda y orden |
| `view.frameRate` | sin plan: es para depurar; la fluidez la mide el guion de la ventana (I13.6) |  |
| `panel.edit` · `panel.crop` · `panel.remove` · `panel.masking` · `panel.presets` · `panel.profiles` · `panel.versions` · `panel.close` · `tool.done` · `tool.none` | hecho (I13.1; I13.5; T055; T069) | son las secciones, las herramientas y la galería |
| `panel.keywords` · `panel.addKeywords` · `panel.editKeywords` · `keyword.*` · `tool.keywordPainter` · `tool.enablePainting` · `dialog.keywordShortcut` | 1.0 | palabras clave, con la búsqueda |
| `library.browse` · `library.source` · `library.select` · `library.selectAll` · `library.selectNone` · `library.selectOnlyActive` · `library.next` · `library.previous` · `library.import` · `library.importPreview` · `library.info` · `library.state` · `library.groups` · `library.refresh` · `library.holdView` · `file.addPhotos` · `file.addFolder` · `file.addFromDevice` · `library.devices` | hecho (0.1; I13.3, DT034; T066) |  |
| `album.create` · `album.rename` · `album.delete` · `album.addPhotos` · `album.removePhotos` · `album.reorder` · `album.sort` · `album.move` · `album.setCover` · `dialog.newAlbum` | sin plan: el carrete hace de álbum (I13.3): se crea, se renombra, se le añaden y se le quitan fotos |  |
| `album.duplicate` · `album.moveEarlier` · `album.moveLater` · `album.orderPhotos` · `album.setPhotoOrder` | 1.0 | ordenar a mano, con la búsqueda y el orden |
| `album.*` · `albums.list` · `dialog.smartAlbum` · `dialog.newSmartAlbum` | 1.0 | los álbumes por reglas, con la búsqueda |
| `stack.*` · `dialog.autoStack` | sin plan: pilas de fotos: por decidir si alguien lo pide |  |
| `library.shuffle` · `library.preferences` · `library.compact` · `library.forgetLocal` · `library.folders` · `library.removeFolder` · `library.memory` · `library.autoImport` · `library.autoImportScan` · `folder.*` · `local.*` · `dialog.newFolder` | sin plan: su biblioteca son carpetas del disco; la de CedarLabs, carretes, sin mover ficheros |  |
| `library.importLightroom` · `library.inspectLightroom` · `file.importLightroom` | sin plan: importar catálogos: la spec no lo pide; por decidir |  |
| `file.backupLibrary` · `file.restoreLibrary` · `app.newLibrary` · `app.openLibrary` · `app.recentLibraries` · `app.clearRecentLibraries` | 1.0 | la copia de la biblioteca; hoy se copia sola antes de cambiar de esquema |
| `file.importPresets` · `file.exportPresets` · `dialog.createPreset` · `dialog.copySettings` · `dialog.pasteSettings` | hecho (I13.4, DT041; T047, DT077; I13.2, DT031) |  |
| `file.importCurvePresets` · `file.exportCurvePresets` | sin plan: lo mismo que `curve.importPresets`, más arriba | |
| `dialog.saveMaskEffect` · `dialog.manageMaskEffects` | hecho (T071, DT141) | guardar los ajustes de una máscara, y cambiarlos o borrarlos desde su menú |
| `file.exportMaskEffects` | sin plan: su `.lceffect` sólo lo entiende Lightcraft; van en la copia diaria de la biblioteca (DT144) | |
| `file.importKeywords` · `file.exportKeywords` · `metadata.savePreset` · `metadata.deletePreset` · `metadata.applyPreset` · `metadata.presets` · `dialog.saveMetadataPreset` | 1.0 |  |
| `dialog.labelNames` | sin plan: etiquetas de color: con las marcas y las estrellas basta, y nadie las ha pedido (DT110) |  |
| `export.presets` · `export.savePreset` · `export.deletePreset` · `export.checkTarget` · `dialog.export` · `app.export` · `app.exportPrevious` | hecho (I13.4, DT037–DT042) |  |
| `export.contactSheet` · `dialog.contactSheet` · `app.contactSheet` | hecho (T077, DT109) |  |
| `export.addToPhotos` · `export.photosImports` | sin plan: meter lo exportado en Fotos de Apple: la spec no lo pide; por decidir |  |
| `app.showInFinder` · `app.showInFolders` | hecho (T088, DT123) | ⌘R |
| `app.copyPhoto` | hecho (T095, DT138) | ⌥⌘C: PNG en sRGB, sin metadatos y con el lado mayor en 3.000 píxeles; el suyo, con los ajustes de su hoja de exportar |
| `dialog.print` · `app.print` · `print.*` | 1.0 | la impresión |
| `merge.*` · `dialog.mergeHdr` · `dialog.mergePanorama` · `dialog.mergeHdrPanorama` | después de 1.0 | unir un escaneo con cámara hecho por trozos |
| `edit.undo` · `edit.redo` | hecho (0.1, DT008) |  |
| `activity.*` · `prefs.*` · `journal.list` · `catalog.query` · `catalog.stats` · `app.gpu` · `app.memoryBudget` · `app.hotPixelLimit` | sin plan: es la gestión interna de su app (tareas, memoria, registro) |  |
| `app.*` | sin plan: idioma, ayuda, enlaces, actualizaciones y ventanas de su app |  |
