# FFI_CONTRACT

La frontera entre el motor (Rust) y la app (Swift): una API C escrita a mano (DT003). La cabecera,
`engine/crates/cedar-bridge/include/cedar_bridge.h`, la genera cbindgen y un test falla si se desvía del código.

## Reglas

| | |
|---|---|
| Errores | Cada función devuelve un `int32_t`: `CEDAR_OK` (0) o un `CEDAR_ERR_*`. Si se pasa `err`, recibe un mensaje en español (o `NULL` con éxito). Los códigos no se renumeran ni se reutilizan |
| Pánicos | Ninguno cruza la frontera: se atrapan y salen como `CEDAR_ERR_INTERNAL` con el mensaje (`panic = "unwind"` en release, a propósito) |
| Cadenas que entran | UTF-8 terminadas en NUL; las rutas, bytes de macOS (no hace falta UTF-8). Prestadas: el motor no las guarda |
| Cadenas que salen | Las libera quien las recibe, con `cedar_string_free`. `cedar_engine_version` es estática y no se libera |
| Datos estructurados | JSON: información de la imagen, histograma, documento de edición, informe de exportación, fotos de la biblioteca |
| Punteros nulos | Un argumento nulo es `CEDAR_ERR_INVALID_ARGUMENT`, nunca un fallo de memoria. Liberar `NULL` no hace nada |
| Hilos | Una sesión y una biblioteca se pueden usar a la vez desde varios hilos (probado con 8 hilos sobre la misma sesión). Liberarlas mientras otra llamada las usa, no |
| Cancelación | `cedar_cancel_new` por petición; `cedar_cancel_request` la activa y la llamada en curso acaba con `CEDAR_ERR_CANCELLED` en la siguiente banda de 32 filas. Quien la crea la libera cuando ninguna llamada la usa |

## Propiedad de la memoria

| qué | lo crea | lo libera | vive |
|---|---|---|---|
| `CedarSession *` | `cedar_session_open` | `cedar_session_free` | hasta liberarla |
| `CedarLibrary *` | `cedar_library_open` | `cedar_library_free` | hasta liberarla |
| `CedarCancel *` | `cedar_cancel_new` | `cedar_cancel_free` | hasta liberarla |
| `CedarProgress *` (desde 0.2, X5) | `cedar_progress_new` | `cedar_progress_free` | hasta liberarlo; se lee con `cedar_progress_get` desde cualquier hilo mientras un lote lo escribe |
| `char *` de salida | cualquier función con `out_json`, `err`… | `cedar_string_free` | hasta liberarla |
| píxeles de un render (`CedarImageBuffer.data`) | `cedar_session_render` | `cedar_buffer_free(buffer.owner)` | hasta liberarlos; en Swift, el `CGDataProvider` lo hace al soltar el `CGImage` (sin copia) |
| perfil ICC (`cedar_session_icc`) | la sesión | nadie: es prestado | lo que viva la sesión |
| perfil ICC de un render (`CedarImageBuffer.icc`, desde 0.2) | la sesión (o el motor, el de Display P3) | nadie: es prestado | lo que viva la sesión |

## El render

`cedar_session_render(sesión, edición_json o NULL, lado_mayor, bits, marca_de_recorte, cancelación, &búfer, &err)`:

- `lado_mayor` 0 es la resolución completa; si no, la vista reducida cuyo lado mayor es como mucho ese valor (promediada
  en luz lineal).
- `bits` 8 o 16. RGB sale como RGBX (4 componentes, el cuarto sin uso, `kCGImageAlphaNoneSkipLast`); gris, 1 componente.
  Las muestras de 16 bits, en el orden de la máquina (`kCGBitmapByteOrder16Little` en Apple Silicon).
- El `CGImage` se etiqueta con el perfil que trae el búfer (`icc`, `icc_len`, desde 0.2): en el proceso 1 es el de la
  imagen (el de `cedar_session_icc`), y en el 2, el Display P3 del motor (DT021). ColorSync hace el paso a la pantalla.
- La edición es un documento de cualquier esquema: el 1 (0.1, nuestro motor) o el 2 (Lightcraft, DT020). `NULL` es el
  neutro del proceso 1.
- Con la marca de recorte (sólo 8 bits tiene sentido en pantalla): magenta, recorte del original; rojo, luces que
  recorta el revelado; azul, sombras que recorta el revelado. En el proceso 1, sólo RGB, con la regla de sus tablas (un
  canal del original en su máximo o los tres en 0; rojo y azul, frente al revelado neutro). En el proceso 2 (I13.2, D2),
  los códigos del mapa de lo no capturado (DT024), también en gris; a 16 bits, o con recorte, giro u óptica que mueva
  píxeles, `CEDAR_ERR_INVALID_EDIT`. El histograma es el de la vista sin marca.

## El revelado del proceso 2 (desde 0.2, DT020–DT022 y DT024)

- `cedar_develop_default_json(&out, &err)`: el documento neutro de esquema 2 (material digital, ajustes por defecto).
- `cedar_develop_controls_json(&out, &err)`: la lista de controles (`id`, `label`, `section`, `min`, `max`, `default`,
  `step`, `decimals`, `track`, `material`), en el orden del motor. La interfaz se construye con ella. `material` dice en
  qué documentos vale el control: `null`, en todos; `negative_bw`, sólo en un negativo B/N; `negative_colour`, en la
  conversión en color, que aún no existe (0.3), así que hoy no se acepta en ninguno (DT022).
- `cedar_edit_set(doc, control_id, valor, &out, &err)` y `cedar_edit_get(doc, control_id, &valor, &err)`: cambian o leen un
  control por su id (`light.exposure`…). Un id desconocido, un valor fuera de rango o un documento de esquema 1 dan
  `CEDAR_ERR_INVALID_EDIT` con el motivo, y el documento no cambia.
- `cedar_develop_with_material(doc, material, &out, &err)`: el documento con otro material (`digital`, `negative_bw`,
  `positive_colour`). La
  conversión vuelve a ser la de los autores, sin medir, el perfil asignado se conserva y el revelado no cambia. Un material
  desconocido da `CEDAR_ERR_INVALID_EDIT` (I10, DT022).
- `cedar_color_spaces_json(&json, &err)`: los cinco espacios estándar (`id`, `label`) en su orden: `srgb`, `display_p3`,
  `adobe_rgb`, `prophoto`, `rec2020` (I12, DT025).
- `cedar_develop_with_assigned_space(doc, espacio, &out, &err)`: **asigna** un perfil al original (sus números se leen como
  de ese espacio, sin cambiarlos); NULL o "" vuelve al del fichero. Quita las medidas del negativo y del velo. Un id
  desconocido da `CEDAR_ERR_INVALID_EDIT` con los válidos (I12, DT025).
- `cedar_session_measure_negative(s, doc, borde, &out, &err)`: mide el negativo de la sesión (base, negro y blanco, ignorando
  de cada lado la fracción `borde`; la de los autores es 0,08) y devuelve el documento con la medida guardada. Un documento
  digital, o una imagen sin rango, da `CEDAR_ERR_INVALID_EDIT`; un borde fuera de `[0, 0,5)` o NaN da
  `CEDAR_ERR_INVALID_ARGUMENT`.
- `cedar_session_measure_slide(s, doc, borde, &out, &err)`: mide el velo de una diapositiva (el negro de cada canal en la
  montura, la franja `borde` de cada lado; `CEDAR_SLIDE_BORDER` = 0,03) y devuelve el documento con la medida, que el
  revelado resta antes de Lightcraft (I11, DT024). Un documento que no es una diapositiva, o una franja que no es oscura y
  uniforme, da `CEDAR_ERR_INVALID_EDIT` con el motivo; un borde fuera de `(0, 0,5)` o NaN, `CEDAR_ERR_INVALID_ARGUMENT`.
- `cedar_session_capture_map(s, doc, lado_mayor, &buffer, &json, &err)`: el mapa de lo no capturado, al tamaño de un
  render de `lado_mayor`. El búfer (`CedarImageBuffer`, un canal de 8 bits, sin perfil) lleva un `CEDAR_CAPTURE_*` por
  píxel y se libera con `cedar_buffer_free`; el JSON dice `width`, `height` y `counts` (cuántos de cada código). Los
  códigos, en orden de prioridad: `OK` 0, `SOURCE_HIGH` 1 y `SOURCE_LOW` 2 (un canal del original en su máximo o en 0: no
  se recupera), `RENDER_HIGH` 3 y `RENDER_LOW` 4 (un canal de la vista de 8 bits en 255 o en 0: se recupera con los
  ajustes). El JSON también dice `outside_working_gamut`: los píxeles del original que, con la lectura del documento, caen
  fuera de Rec.2020 (no se conserva su color; I12), de la foto entera aunque esté recortada (T035). Con recorte, giro,
  perspectiva, orientación u óptica que deforma, el original pasa por la misma transformación que el revelado (I13.5, G5,
  DT050): fuera de la foto, `OK`. Un documento del proceso 1 da `CEDAR_ERR_INVALID_EDIT`.
- `cedar_develop_inspector_json(material, &out, &err)`: el inspector de la app para un material, en el orden de la tubería
  (I13.1, DT027): secciones `{id, titulo, interpretacion, controles}` y en cada control `id`, `nombre` (en español),
  `esencial` (si no, va en «Más»), `min`, `max`, `defecto`, `paso` y `decimales` **tal como se enseñan**, `escala`
  (`directa`, `temperatura_relativa`, `matiz_relativo`), `depende` (`null`, `{control, valor, motivo}`, `{avanzado: true,
  motivo}`, `{perfil: true, motivo}` o `{bn: true, motivo}`) y `soloColor` (I13.2: `null`, o el motivo por el que en blanco
  y negro no actúa mientras la mezcla B/N esté a cero). La sección `perfil` trae además `perfiles` (`{id, nombre, grupo}`,
  en el orden de Lightcraft; el primero, el de por defecto) y `tratamiento` (si se ofrece el blanco y negro: no en un
  negativo B/N). Lo que no viene no se enseña, y su motivo está en `cedar_develop::inspector`. Un material desconocido, o
  `negative_colour`, da `CEDAR_ERR_INVALID_EDIT`.
- `cedar_inspector_shown_value(control_id, valor, &enseñado, &err)` y `cedar_inspector_document_value(control_id, enseñado,
  &valor, &err)`: pasan un valor del documento a lo que enseña el deslizador y vuelta (la temperatura de una imagen no raw,
  −100…100 sobre el «tal cual», 6500 K, en mireds; el matiz, ±100; el resto, igual). Un id desconocido da
  `CEDAR_ERR_INVALID_EDIT`.
- `cedar_develop_with_negative_advanced(doc, avanzado, &out, &err)`: la conversión del negativo en «Avanzada» o «Simple». En
  Avanzada actúan el rango, luces, sombras, blancos, negros, desvanecido y brillo suave; en Simple, Lightcraft los ignora.
  Sin conversión (un digital, una diapositiva), `CEDAR_ERR_INVALID_EDIT`.
- `cedar_develop_with_neutral_develop(doc, &out, &err)`: el revelado por defecto con la misma interpretación (material,
  medidas, modo de la conversión, perfil asignado): «Restablecer» en 0.2. Pasa al proceso de las fotos nuevas.
- `cedar_develop_with_current_process(doc, &out, &err)` (T094, DT129): los mismos ajustes con el proceso de las fotos nuevas; uno que
  ya lo tiene sale igual. `cedar_develop_look_json` dice si es de antes (`procesoDeAntes`) y si con él el mezclador llega al blanco y
  negro (`mezcladorEnBn`); el inspector, qué controles no actúan ahí nunca con el nuevo (`nuncaEnBn`).
- `cedar_session_shot_json(s, info_json, &out, &err)` recibe desde T018 (DT145) lo que se ha escrito a mano de la foto (`title`, `caption`, `captured`, `camera`, `lens`, `artist` y
  `copyright`, los que haya; NULL, nada), que manda sobre lo del fichero. Un campo que no conoce, `CEDAR_ERR_INVALID_ARGUMENT`; una fecha que no existe o un texto que no cabe, un error que lo dice. La biblioteca
  los guarda con `{"op":"set_info","infos":[{"id","info"}]}`, todo o nada, y los devuelve en `info` de cada fotograma (`{}`, nada).
- `cedar_session_shot_json` lleva además (T098, DT131) `ajustes_camara` (`[{menu, nombre, valor}]`, vacío si no es una Fujifilm) y
  `receta` (`{id, nombre, cambia: [{nombre, valor, ficha}]}` o `null`).
- `cedar_session_crop_to_frame(s, doc, &out, &err)` (T097, DT130): el fotograma de 35 mm del escaneo de un negativo con margen:
  `{"doc", "reason"}`, con el recorte, el giro y el negativo medido dentro. Si no se ve con seguridad, el mismo documento y `sin_base`,
  `sin_borde` o `no_cuadra`. Otro material, `CEDAR_ERR_INVALID_EDIT`.
- `cedar_develop_with_profile(doc, perfil, &out, &err)`: otro perfil de Lightcraft, con la misma intensidad (I13.2, DT028).
  Uno que no está en la lista, `CEDAR_ERR_INVALID_EDIT`, y también al validar un documento que lo traiga: Lightcraft lo
  pintaría como el de por defecto sin decirlo.
- `cedar_develop_with_bw(doc, bn, &out, &err)`: el tratamiento en blanco y negro o en color. En un negativo B/N,
  `CEDAR_ERR_INVALID_EDIT`: su positivo ya es gris.
- `cedar_develop_look_json(doc, &out, &err)`: `{perfil, intensidad, tratamientoBn, bn, bnPorPerfil, mezclaBnNeutra}`: el
  interruptor, si se revela en blanco y negro (por él o por el perfil, con la regla de Lightcraft), si lo pone el perfil, y
  si la mezcla B/N que se revela (la del documento más la del perfil) está a cero.
- `cedar_develop_interpretation_json(doc, &out, &err)`: `{material, asignado, avanzado}` (`asignado` es `null` si el original se
  lee con el perfil del fichero). **Los documentos se leen una vez**: el puente recuerda los seis últimos por su texto exacto, y
  pasar el mismo en varias llamadas seguidas no lo vuelve a leer (T071).
- `cedar_develop_groups_json(&out, &err)`: los 23 grupos de copiar ajustes, en el orden de Lightcraft:
  `[{id, nombre, porDefecto}]` (`id` es el de `SettingsGroup` en su JSON, `nombre` en español; I13.2, DT031).
- `cedar_develop_paste(dst, src, grupos, &out, &conversion_sin_pegar, &err)`: pega en `dst` los grupos de `src` (una lista
  JSON de ids), los dos de 0.2. Lo de esos grupos sale como en `src`, campo a campo; lo demás, como estaba. Con
  `convertNegative` viaja la conversión del negativo y con `negativeMeasurement` lo medido en él (en una diapositiva, el velo), si los
  materiales son iguales, siempre con el perfil asignado de `dst`; si no, no viajan y `conversion_sin_pegar` es `true`. `negative`,
  el de las recetas de antes, es los dos (T095, DT136). Un id desconocido o un documento de 0.1, `CEDAR_ERR_INVALID_EDIT`.
- `cedar_develop_paste_at(dst, src, grupos, cantidad, &out, &conversion_sin_pegar, &err)` (I13.4, X9, DT043): como
  `cedar_develop_paste`, al `cantidad` por ciento (0–200), para una receta propia con cantidad. Al 100 %, lo mismo que pegar;
  al 0 %, `dst`; en medio, la composición de Lightcraft (`Preset::apply_on`) de lo que dejaría pegar, con las máscaras de
  `src` en lugar de las de `dst` (su intensidad por la cantidad) y la conversión del negativo desde el 50 %. Una cantidad
  fuera de 0–200 o un id desconocido, `CEDAR_ERR_INVALID_EDIT`.
- `cedar_develop_crop(edit, ancho, alto, orden, parametros, &out, &err)` (I13.5, G1, DT044): `edit` (de 0.2) con una orden
  de recorte de Lightcraft (`crop.set`, `crop.drag`, `crop.box`, `crop.straighten`, `crop.aspect`, `crop.rotateAspect`,
  `crop.reset`, `photo.rotateLeft/Right`, `photo.flipHorizontal/Vertical`) y sus parámetros en JSON, los de Lightcraft
  (coordenadas de 0 a 1 en el marco enderezado); `ancho` y `alto`, los del original sin orientar. Lo que Lightcraft
  rechazaría, `CEDAR_ERR_INVALID_EDIT`.
- `cedar_develop_mask(edit, ancho, alto, elegida, orden, parametros, &out, &out_elegida, &err)` (T069, DT094): `edit` (de 0.2)
  con una orden de máscaras de Lightcraft (`mask.add`, `mask.adjust`, `mask.brushStroke`…: `mascaras::ORDENES`) y sus
  parámetros en JSON. `elegida` es el número de la máscara elegida o −1, y `out_elegida`, la de después. Lo que Lightcraft
  rechazaría y las selecciones por modelo, `CEDAR_ERR_INVALID_EDIT`, sin cambiar ninguna de las dos salidas.
- `cedar_develop_mask_controls_json(material, &out, &err)`: los deslizadores de una máscara que mueven algo en ese material,
  con los campos de los controles del inspector; su `id` es `mascara.` y el campo de `values` en `mask.adjust`.
- `cedar_develop_masks_json(edit, &out, &err)`: las máscaras del documento para la lista de la app (nombre, visible, partes y
  el valor de cada deslizador), sin los trazos de los pinceles.
- `cedar_develop_masks_view_json(edit, w, h, &out, &err)`, `cedar_develop_mask_hit_json(edit, w, h, active, x, y, view_w,
  view_h, tolerance, &out, &err)` y `cedar_develop_mask_drag(edit, w, h, active, gesture, &out, &out_active, &err)` (T069, M3): lo
  que se dibuja de cada máscara sobre la foto (asas y líneas), lo que coge un clic y lo que deja un arrastre, con los puntos en
  la vista del revelado recortado (0–1 desde arriba a la izquierda). `edit` es el de antes del gesto en cada paso. Con `fino` en
  el gesto (las flechas), el arrastre sale del sitio exacto del asa y una elipse casi redonda no se hace un círculo.
- `cedar_develop_mask_paint(edit, w, h, active, stroke, &out, &out_active, &err)` y `cedar_develop_brush_radius(edit, w, h,
  &out, &err)` (T069, M4): un trazo del pincel por `points` de la vista, con lo demás de `mask.brushStroke`, `name` para la
  máscara nueva y `op` para pintar en otra parte de la elegida; y lo que mide en la vista, en anchos de ella, el radio de un
  pincel de tamaño 1. `edit` es el de antes del trazo en cada paso.
- `cedar_develop_mask_range(edit, mask, part, field, value, &out, &err)` y `cedar_session_pick_range(s, edit, active, x, y,
  params, &out, &out_active, &err)` (T069, M5): un deslizador de un rango (`desde`, `hasta`, `suavidad` o `amplitud`, de 0 a
  100), y el cuentagotas: el color del punto de la vista, en la `parte` de la elegida, en otra nueva (`op`) o en una máscara
  nueva (`name`), de `clase` `luminanceRange` o `colorRange`; `suma` añade a lo que hay. En la lista de máscaras, cada parte
  que es un rango trae sus valores en `rango`.
- `cedar_session_render_mask(s, edit, mask, colour, max_side, cancel, &out, &err)` (T069, M3; `colour`, T071: 0 rojo, 1 verde, 2 azul, 3 amarillo, 4 blanco): la vista de 8 bits con esa máscara pintada encima,
  con la cobertura que usa el revelado. No cambia el histograma de la sesión.
- `cedar_session_render_control(s, edit, control, max_side, cancel, &out, &err)` (T088): la vista de 8 bits que ayuda a mover ese
  control, la de Lightcraft al arrastrarlo con ⌥: en los de la luz, cada canal que llega a 255 sobre negro, o el que baja a 0 sobre
  blanco; en los de enfoque y ruido, lo que miran. Los que tienen una llevan `"vista": true` en el inspector; con otro,
  `CEDAR_ERR_INVALID_EDIT`. No toca el histograma.
- `cedar_session_render_spots(s, edit, sensitivity, max_side, cancel, &out, &err)` (T088): las motas en blanco sobre negro;
  `sensitivity`, de 0 a 100. No toca el histograma.
- `cedar_develop_crop_aspects_json(&out, &err)`: las proporciones con nombre, las 10 de su panel en su orden y
  detrás 8 de CedarLabs (T049), `[{id, nombre, grupo}]` (`id`, lo que se pasa como `aspect` a `crop.aspect`; `grupo`, el
  apartado del menú, vacío en las dos que van sueltas).
- `cedar_session_render_uncropped(s, edit, max_side, cancel, &out, &err)` (I13.5, G3, DT046): la vista de la herramienta
  de recorte: la foto entera, orientada y volteada, sin el recorte de `edit` (de 0.2) ni su ángulo, a 8 bits en el espacio
  de la vista. Un documento de 0.1, `CEDAR_ERR_INVALID_EDIT`.
- `cedar_develop_crop_view_json(edit, ancho, alto, &out, &err)` (I13.5, G3, DT046): lo que la herramienta de recorte dibuja
  sobre su vista, `{cuadro: [[x, y] ×4], angulo, tamano: [ancho, alto], recortado: [ancho, alto], rect: [x0, y0, x1, y1],
  proporcion: [a, b] | null, volteo: [h, v], restringir, perspectiva}`: las esquinas del recorte sobre la foto entera sin
  recortar (0–1 desde arriba a la izquierda, en el orden de las asas de Lightcraft), su ángulo, el tamaño de la vista y el
  del revelado recortado, y para los gestos el rect del recorte, su proporción bloqueada y sus volteos; y (G4) «Restringir al
  recorte» y el modo de la perspectiva automática (`off`, `auto`, `level`, `vertical`, `full`, `guided`).
- `cedar_develop_crop` acepta además (I13.5, G4, DT048) las órdenes de los deslizadores de «Geometría» y (T034, DT049)
  «Óptica»: `develop.set` (`{"control": "geometry.…" u "optics.…", "value": v}`, con el rango de `cedar_edit_set`; otro
  control, `CEDAR_ERR_INVALID_EDIT`) y
  `develop.merge` (sólo `{"settings": {"geometry": {"constrain_crop": b}}}`). Con «Restringir al recorte», las dos reencajan el
  recorte, como el `set_develop` de Lightcraft.
- La perspectiva guiada (T034, DT106): `cedar_develop_crop` acepta `geometry.guides`
  (`{"guides": [[x0, y0, x1, y1], …], "add": b}`, la orden de Lightcraft, en sus coordenadas). Para la app, en las de la vista
  del revelado recortado (0–1 desde arriba a la izquierda): `cedar_develop_guides_view_json(edit, ancho, alto, &out, &err)`,
  `[[[x, y], [x, y]], …]`, con un extremo a `null` si la perspectiva no lo coloca; `cedar_develop_guide_hit_json(edit, ancho,
  alto, x, y, lienzo_ancho, lienzo_alto, tolerancia, &out, &err)`, lo que coge un clic, `{"linea": i, "extremo": 0 | 1 | null}`
  o `null`; y `cedar_develop_guide(edit, ancho, alto, gesto, &out, &err)`, el documento tras `{"dibujar": [[x, y], [x, y]]}`
  (que pone a cero el ángulo del recorte, `geometry.vertical`, `geometry.horizontal` y `geometry.rotate`),
  `{"mover": {"linea": i, "extremo": e}, "a": [x, y]}` o `{"quitar": i}`; otro gesto, `CEDAR_ERR_INVALID_EDIT`.
- `cedar_session_auto_straighten(s, edit, &out, &err)` (I13.5, G4, DT048): el «Auto» del ángulo de Lightcraft
  (`crop.autoStraighten`) sobre la fuente de `edit` (de 0.2) reducida a 2560 px: `{doc, angle}`, el documento enderezado (como
  `crop.straighten`) y el ángulo, o `angle: null` y el documento igual si no hay líneas dominantes (nunca más de 5°).
- `cedar_session_upright(s, edit, params, &out, &err)` (I13.5, G4, DT048): la perspectiva automática de Lightcraft
  (`geometry.upright`) con `params` `{"mode": "off"|"auto"|"level"|"vertical"|"full"|"guided"}` (sin modo, `auto`):
  `{doc, mode, transform, note, nota}`, el documento con el modo y su corrección, y si no pudo hacerla entera, la nota de
  Lightcraft (`note`, en inglés) y en español (`nota`). Un modo desconocido o unos `params` que no son JSON,
  `CEDAR_ERR_INVALID_EDIT`.
- `cedar_develop_with_geometry_of(base, de, &out, &err)` (I13.5, G3, DT047): `base` (de 0.2) con el recorte, la orientación y
  la geometría de `de` (de 0.2): el «antes» de la comparación con el encuadre del «después».
- `cedar_develop_crop_point_json(edit, ancho, alto, x, y, angulo, &out, &err)`: un punto de esa vista en coordenadas del
  recorte (las de `crop.drag` y `crop.box`), `[u, v]`, con el ángulo `angulo`.
- `cedar_develop_crop_guides_json(&out, &err)` (I13.5, G2, DT045): las 7 guías de composición del recorte, en el orden del
  menú de Lightcraft, `[{id, nombre}]`.
- `cedar_develop_crop_guide_paths_json(guia, orientacion, ancho, alto, &out, &err)`: las polilíneas de la guía sobre un
  recorte de `ancho` × `alto`, `[[[u, v], …], …]` con `u` y `v` de 0 a 1 en el recorte; `orientacion` (0–3) refleja el
  triángulo y la espiral. Un id desconocido, `CEDAR_ERR_INVALID_EDIT`.
- `cedar_develop_camera_recipes_json(&out, &err)`: las recetas de cámara (T050, DT076): `[{id, nombre, preset, camara, resumen, probada, ajustes: [{menu, nombre, valor}], notas}]`. `preset` es el id que recibe `cedar_develop_with_preset`.
- `cedar_develop_lightroom_read(ruta, &out, &err)`: lee un preset de Lightroom o Camera Raw (T047, DT077): `{nombre, grupo, ajustes, perdido, deMascara}`. `ajustes` es un texto JSON, el que recibe `cedar_develop_with_settings`; `perdido`, lo que no se trae. Con `deMascara` (T071, DT144) son los de una máscara, `{ajuste: valor}` como los guarda la biblioteca.
- `cedar_develop_with_settings(doc, ajustes, cantidad, &out, &err)`: `doc` con esos ajustes, como un preset. Lo que es de la foto (negativo, recorte, máscaras) da `CEDAR_ERR_INVALID_EDIT`.
- `cedar_develop_lightroom_write(nombre, grupo, doc, preset, ajustes, &out, &err)`: escribe un `.xmp`: `{xmp, noCaben}`. Una fuente y sólo una de las tres; las otras, NULL.
- `cedar_develop_presets_json(&out, &err)`: los 41 presets de fábrica de Lightcraft, en su orden, y detrás los de CedarLabs:
  `{grupos: [{id, nombre}], presets: [{id, nombre, grupo}]}` (`id` es el de Lightcraft con su `lc.`, o `cl.…` en los
  propios; los nombres, en español; I13.2, DT032, DT072).
- `cedar_develop_with_preset(doc, preset, cantidad, &out, &err)`: `doc` (de 0.2) con el preset aplicado al `cantidad` por
  ciento (0–200), compuesto sobre su revelado con `Preset::apply_on` de Lightcraft; la interpretación no cambia. Un id
  desconocido, una cantidad fuera de 0–200 o un documento de 0.1, `CEDAR_ERR_INVALID_EDIT`.
- `cedar_negative_tones_json(&out, &err)`: los 13 tonos de la conversión del negativo (`lightcraft_film`), en su orden:
  `[{id, nombre}]`, con el nombre en español (I13.2, DT033).
- `cedar_develop_with_negative_tone(doc, tono, &out, &err)`: el documento con ese tono; el del preset de la película se
  guarda vacío. Sin conversión del negativo o con un tono desconocido, `CEDAR_ERR_INVALID_EDIT`.
- `cedar_develop_negative_choices_json(doc, &out, &err)`: `{tono, base}`: el tono con que convierte (el elegido o el del
  preset) y la base elegida (sRGB lineal); `null` sin conversión o sin elegir.
- `cedar_develop_without_negative_base(doc, &out, &err)`: sin la base elegida, que vuelve a ser la medida. Sin conversión,
  `CEDAR_ERR_INVALID_EDIT`.
- `cedar_session_pick_negative_base(s, doc, x, y, &out, &err)`: el cuentagotas. (`x`, `y`), de 0 a 1 en la vista con el
  recorte, la orientación, los volteos y el enderezado del documento; la base es la media del parche del escaneo alrededor
  (el de Lightcraft: radio max(ancho, alto)/200, entre 2 y 32 px). Pasa a «Avanzada» y, sin medida, mide antes. Sin conversión
  del negativo o con `x`, `y` no finitos, `CEDAR_ERR_INVALID_EDIT`.
- `cedar_edit_set` con `wb.temp` o `wb.tint` deja el balance en modo personalizado, partiendo del «tal cual» si estaba en
  él, como hace Lightcraft al mover el deslizador: hasta I13.1 el motor guardaba la cifra y la ignoraba (DT027).
- `cedar_edit_normalize` acepta los dos esquemas; un campo desconocido es un error que dice su ruta
  (`develop.light.exposre`).
- El histograma del proceso 2 va en Display P3. Si el documento es el de la última vista, es el de ese render; si no, el de
  un render de 1024 px. La exportación sale en el espacio asignado, o en el estándar del original, o en Display P3, y su
  informe dice el perfil (`profile`).

## Formatos de exportación

`CEDAR_EXPORT_TIFF8`, `CEDAR_EXPORT_TIFF16` y `CEDAR_EXPORT_JPEG` (con `quality` 1–100). Siempre con el perfil de la imagen.
Con los metadatos del original (I12, DT026): la resolución y la lista de exportación de Lightcraft, reescrita, con
`Software` CedarLabs y orientación 1. El informe JSON los cuenta: `metadata` (los campos conservados, con los nombres de
Lightcraft: `make`, `capture_time`, `gps`, `resolution`…) y `metadata_notes` (lo que no se pudo conservar y por qué, como un
EXIF truncado). Los dos son listas, vacías si no hay nada; Swift los lee como opcionales.
`cedar_session_export_in(…, espacio, …)` **convierte** a uno de los cinco espacios (los mismos colores con otros números);
NULL o "" no convierte, y `cedar_session_export` es eso. Un id desconocido da `CEDAR_ERR_INVALID_ARGUMENT`; pedir un espacio
con un documento de 0.1, `CEDAR_ERR_INVALID_EDIT`. Rec.2020 sale con γ 2,4 y un perfil que lo dice (DT025).
Escribe en un temporal y lo renombra; nunca sobre el original (`CEDAR_ERR_WOULD_OVERWRITE_ORIGINAL`, también por otra ruta
al mismo fichero), y comprueba después que el original no cambió.

**Por lotes** (desde 0.2, I13.4, X5, DT039): `cedar_export_batch(petición_json, cancelación, progreso, &informe_json, &err)`.
La petición: `items` (cada una con `source`, la ruta del original, y `document`, su documento de 0.1 o 0.2), `dir`, `recipe`
(los parámetros de una receta de exportación) y, opcionales, `conflict` (`unique`, por defecto; `overwrite`; `skip`),
`protect` (originales sobre los que no escribir además de los del lote), `lanes` (de 1 a 4; sin él, núcleos / 4) y, desde
X8, `now` (la hora local del lote en ISO 8601, para `{date}` y `{hour}` en la subcarpeta; sin él, la del reloj al empezar) y
`film` en cada foto (`roll`, `frame`, `emulsion`: su carrete, para `{carrete}`, `{fotograma}` y `{emulsion}`) e `info` (desde
T018, lo escrito a mano de ella, como en `cedar_session_shot_json`: va en su fichero y en su nombre). `dir` es
opcional si la receta exporta junto al original (`destinationMode: sameAsOriginal`); sin él y sin eso, `CEDAR_ERR_INVALID_EDIT`.
El nombre y la subcarpeta de cada fichero salen de la receta (`naming`, `startNumber`, `subfolder`). El
informe trae una entrada por foto y en su orden (`source` y una de `exported`, con el informe de una exportación suelta;
`skipped`, con `path`; `failed`, con `error` y `code`; `cancelled`), más `lanes`, `peak` (cuántas se revelaron a la vez como
mucho) y `cancelled`. **El fallo de una foto no es un error de la llamada**: va en su entrada y el lote sigue. Una petición
mal formada (o con una clave que no es suya) da `CEDAR_ERR_INVALID_ARGUMENT`; una receta o un documento que el motor no
admite, `CEDAR_ERR_INVALID_EDIT`, sin escribir nada. Cancelar no empieza ni escribe ninguna más; lo ya escrito queda entero.

**La forma completa de una receta** (desde 0.2, I13.4, X6): `cedar_export_recipe_complete(receta_json, &completa_json, &err)`
la lee como la lee una exportación y la devuelve con todas sus claves (`format`, `quality` o `bitDepth`, `colorSpace`,
`longEdge: 0` o `resize`, `dontEnlarge`, `sharpen`, `sharpenAmount`, `metadata`, `removeLocation`, y `rights` y
`grayIfNeutral` si los lleva: con ésta, una foto sin color sale en un canal, y el informe dice «Gris (…)» en `profile`). Es
la que escribe la biblioteca y la que edita la hoja de exportar: exportar con la mínima y con la completa da los mismos bytes,
y completar la completa la deja igual. Un JSON mal formado da `CEDAR_ERR_INVALID_ARGUMENT`; una receta que el motor no admite
(PNG, una clave desconocida), `CEDAR_ERR_INVALID_EDIT`.

## Cómo se prueba

| prueba | qué ve |
|---|---|
| `engine/crates/cedar-bridge/tests/ffi.rs` | la API usada como Swift: códigos, mensajes, nulos, cancelación, exportación, biblioteca, 8 hilos; y el proceso 2 (controles por id, errores, el perfil de cada búfer, exportar, el negativo B/N: cambiar el material, medir, sus controles sólo en B/N y un revelado gris; la gestión de color:
asignar, convertir, sus errores y el recuento de fuera de gama; el lote: su informe, el progreso y sus errores) |
| `engine/crates/cedar-bridge/tests/c/humo.c` | la cabecera y la biblioteca estática desde un programa en C, compilado con `-Wall -Wextra -Werror` (en `scripts/verificar.sh`) |
| `engine/crates/cedar-bridge/tests/cabecera.rs` | que la cabecera del repo es la que genera el código (control negativo hecho: cambiar un código la hace fallar) |
| `los_codigos_del_motor_coinciden_con_los_de_la_cabecera` | que `Error::code()` del motor y las constantes `CEDAR_ERR_*` no se separan |

## Enlazar

`engine/target/release/libcedar_bridge.a` más `-lc -lm -liconv` (lo que pide Rust según `--print native-static-libs`), con
`-mmacosx-version-min=15.0` (DT014).

## Biblioteca (desde 0.2, DT019)

- `cedar_library_open` / `cedar_library_free`: como en 0.1.
- `cedar_library_import(lib, session, roll_id, &out_frame_json, &err)`: importa el original de una sesión como fotograma;
  `roll_id <= 0` lo deja suelto. Devuelve el fotograma (JSON).
- `cedar_library_request(lib, request_json, &out_response_json, &err)`: el resto. La petición es `{"op": "...", …}` con los
  campos de `cedar_library::Request`; la respuesta, JSON (`null` si no devuelve nada). Un error de la petición es
  `CEDAR_ERR_LIBRARY` con el motivo.
- La interpretación del carrete (desde el esquema 3, DT023): `roll_shared` y `set_roll_shared` (`interpretation`, o `null`
  para dejar de compartir; devuelve cuántas versiones cambiaron), `follow_roll` (`id`, `follows`) e `initial_document`
  (`frame`). Cada versión trae `follows_roll`.
- Las favoritas (desde el esquema 6, I13.4, X9, DT043): `set_recipe_favorite` (`id`, `favorite`; devuelve la receta, que
  trae `favorite`), `favorite_presets` (los ids `lc.…` en el orden de la lista de fábrica) y `set_preset_favorite` (`id`,
  `favorite`; devuelve los favoritos; un id que no es de un preset de fábrica es un error).
- `cedar_library_open` revisa la biblioteca antes de escribir en ella (T090, DT121): una dañada, o que no es una biblioteca, da
  `CEDAR_ERR_LIBRARY_DAMAGED` (11) y se queda como estaba.
- `cedar_library_file_request(path, request_json, &out_response_json, &err)`: lo que se le pide sin abrirla. `copies` (las
  copias que se pueden recuperar), `copy_if_due` (la de hoy; su ruta, o `null`), `restore` (`copy`) y `start_over`; estas dos, con
  la biblioteca cerrada, y devuelven dónde ha quedado la apartada.
- Las funciones de 0.1 (`cedar_library_add`, `_photos_json`, `_save_edit`, `_load_edit`, `_verify`, `_remove`) ya no existen:
  la app y la frontera se cambiaron a la vez, y la cabecera vigilada (`la_cabecera_coincide_con_el_codigo`) lo refleja.
