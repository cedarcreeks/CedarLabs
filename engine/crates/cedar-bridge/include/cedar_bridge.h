/*
 * cedar_bridge.h — la frontera C del motor de CedarLabs.
 * GENERADO por cbindgen desde engine/crates/cedar-bridge/src/lib.rs: no se edita a mano.
 * Regenerar: CEDAR_REGENERAR_CABECERA=1 cargo test -p cedar-bridge --test cabecera
 * Contrato (propiedad, hilos, errores): docs/FFI_CONTRACT.md
 */

#ifndef CEDAR_BRIDGE_H
#define CEDAR_BRIDGE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// Éxito.
#define CEDAR_OK 0

// No se pudo leer o escribir un fichero.
#define CEDAR_ERR_IO 1

// Formato de imagen no admitido.
#define CEDAR_ERR_UNSUPPORTED_FORMAT 2

// El fichero está dañado o no se pudo decodificar.
#define CEDAR_ERR_DECODE 3

// Perfil de color no admitido.
#define CEDAR_ERR_UNSUPPORTED_PROFILE 4

// Documento de edición no válido.
#define CEDAR_ERR_INVALID_EDIT 5

// Operación cancelada.
#define CEDAR_ERR_CANCELLED 6

// La exportación habría sobrescrito el original.
#define CEDAR_ERR_WOULD_OVERWRITE_ORIGINAL 7

// No se pudo codificar la exportación.
#define CEDAR_ERR_ENCODE 8

// Error de la biblioteca (SQLite).
#define CEDAR_ERR_LIBRARY 9

// Argumento no válido en la llamada (puntero nulo, texto que no es UTF-8, valor fuera de rango).
#define CEDAR_ERR_INVALID_ARGUMENT 10

// La biblioteca está dañada, o no es una biblioteca: no se ha tocado, y puede haber copias (`cedar_library_file_request`).
#define CEDAR_ERR_LIBRARY_DAMAGED 11

// Error interno (incluido un pánico atrapado).
#define CEDAR_ERR_INTERNAL 99

// Formatos de exportación.
#define CEDAR_EXPORT_TIFF8 0

#define CEDAR_EXPORT_TIFF16 1

#define CEDAR_EXPORT_JPEG 2

// Los códigos del mapa de lo no capturado (I11): uno por píxel en el búfer de `cedar_session_capture_map`. Un píxel
// lleva el primero que cumple, en este orden; un canal basta, como en los avisos de recorte de Lightcraft.
// Hay información y el revelado no la recorta.
#define CEDAR_CAPTURE_OK 0

// Un canal del original en su código máximo: no se capturó y no se recupera.
#define CEDAR_CAPTURE_SOURCE_HIGH 1

// Un canal del original en 0: no se capturó y no se recupera.
#define CEDAR_CAPTURE_SOURCE_LOW 2

// Un canal de la vista de 8 bits en 255: se recupera bajando la exposición o las altas luces.
#define CEDAR_CAPTURE_RENDER_HIGH 3

// Un canal de la vista de 8 bits en 0: se recupera subiendo las sombras o los negros.
#define CEDAR_CAPTURE_RENDER_LOW 4

// La franja de cada lado que mide el velo de una diapositiva si no se dice otra (I11).
#define CEDAR_SLIDE_BORDER 0.03

// Los medidores de [`cedar_session_scope`].
#define CEDAR_SCOPE_WAVEFORM 0

#define CEDAR_SCOPE_VECTORSCOPE 1

// Una señal de cancelación (opaca): la app la crea por petición y la activa cuando la petición queda vieja.
typedef struct CedarCancel CedarCancel;

// El tamaño del borrador de los arrastres de deslizador: `EscalaArrastre`, el `DragScale` de Lightcraft. Uno por visor.
typedef struct CedarDragScale CedarDragScale;

// Una biblioteca abierta (opaca).
typedef struct CedarLibrary CedarLibrary;

// Cuántas fotos de un lote van hechas y cuántas son: el lote las escribe y la app las lee mientras corre (desde otro
// hilo).
typedef struct CedarProgress CedarProgress;

// Una imagen abierta (opaca). Revela documentos del proceso 1 (0.1) y del 2 (Lightcraft, DT020).
typedef struct CedarSession CedarSession;

// Un render entregado a la app. `data` es de sólo lectura y vive hasta `cedar_buffer_free(owner)`; en Swift, el
// `CGDataProvider` lo libera al soltar el `CGImage`. Las muestras de 16 bits van en el orden de bytes de la máquina.
typedef struct {
  uint32_t width;
  uint32_t height;
  // 4 (RGBX: el cuarto byte o palabra no se usa) o 1 (gris).
  uint32_t channels;
  // 8 o 16.
  uint32_t bits_per_component;
  size_t bytes_per_row;
  const uint8_t *data;
  size_t len;
  // El perfil ICC de los píxeles: el de la imagen en el proceso 1, Display P3 en el 2 (DT021). Prestado: vive lo que
  // viva la sesión, no se libera, y es con el que hay que etiquetar el `CGImage`.
  const uint8_t *icc;
  size_t icc_len;
  // Lo que hay que pasar a `cedar_buffer_free`.
  void *owner;
} CedarImageBuffer;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

// Versión del motor, cadena estática (no se libera).
const char *cedar_engine_version(void);

// Libera una cadena entregada por el motor. `NULL` no hace nada.
void cedar_string_free(char *s);

// Libera un render (`CedarImageBuffer.owner`). `NULL` no hace nada.
void cedar_buffer_free(void *owner);

// Documento de edición neutro del proceso 1 (esquema 1, el de 0.1), en JSON. Liberar con `cedar_string_free`.
int32_t cedar_edit_default_json(char **out_json,
                                char **err);

// Valida un documento de edición (esquema 1 o 2) y lo devuelve normalizado (el mismo JSON que escribe el motor).
int32_t cedar_edit_normalize(const char *edit_json,
                             char **out_json,
                             char **err);

// El documento neutro del proceso 2 (esquema 2: material digital, revelado de Lightcraft por defecto).
int32_t cedar_develop_default_json(char **out_json,
                                   char **err);

// La lista de controles del revelado (id, nombre, grupo, mínimo, máximo, neutro, paso…), en JSON: la interfaz se
// construye a partir de ella, y cada control mueve un parámetro que el motor usa (§36.14).
int32_t cedar_develop_controls_json(char **out_json,
                                    char **err);

// Los cinco espacios de color estándar (`id`, `label`), en su orden: los que se pueden asignar al original y a los que
// se puede convertir la exportación (I12, DT025).
int32_t cedar_color_spaces_json(char **out_json,
                                char **err);

// Cambia un control del revelado (`control_id`, p. ej. `light.exposure`) en un documento de esquema 2 y devuelve el
// documento nuevo. Un id desconocido o un valor fuera de su rango es un error y no cambia nada.
int32_t cedar_edit_set(const char *edit_json,
                       const char *control_id,
                       double value,
                       char **out_json,
                       char **err);

// Lee un control del revelado de un documento de esquema 2.
int32_t cedar_edit_get(const char *edit_json,
                       const char *control_id,
                       double *out_value,
                       char **err);

// Los valores de varios controles de un documento de esquema 2 con una sola lectura del documento (B4): en
// `out_values`, el del documento, y en `out_shown`, el que enseña el inspector, en el orden de `ids_json` (un array JSON
// de identificadores, `count` de ellos). Lo mismo que `cedar_edit_get` y `cedar_inspector_shown_value` uno a uno; la app
// pone así al día sus deslizadores en cada paso de un arrastre. Un control que no es del inspector, una cuenta que no
// casa o una lista que no lo es dan `CEDAR_ERR_INVALID_EDIT`; con `count` 0 no se escribe nada.
int32_t cedar_edit_get_many(const char *edit_json,
                            const char *ids_json,
                            double *out_values,
                            double *out_shown,
                            size_t count,
                            char **err);

// Cambia el material de un documento de esquema 2 (`digital`, `negative_bw` o `positive_colour`) y devuelve el documento
// nuevo: la conversión del negativo vuelve a la de los autores, sin medir, el perfil asignado se conserva (es del
// escaneo, no del material) y el revelado no cambia (DT022, DT025).
int32_t cedar_develop_with_material(const char *edit_json,
                                    const char *material,
                                    char **out_json,
                                    char **err);

// El inspector del revelado para un material (`digital`, `negative_bw`, `positive_colour`), en JSON: las secciones en el
// orden de la tubería (`id`, `titulo`, `interpretacion`, `controles`), y en cada control `id`, `nombre`, `esencial`,
// `min`, `max`, `defecto`, `paso`, `decimales` (tal como se enseñan, ver `escala`), `escala`, `depende` (I13.1) y
// `soloColor` (I13.2); la sección `perfil` trae además `perfiles` y `tratamiento`. Lo que no viene, no se enseña: el
// motivo está en `cedar_develop::inspector`. Un material desconocido da `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_develop_inspector_json(const char *material,
                                     char **out_json,
                                     char **err);

// La conversión del negativo del documento en «Avanzado» (`advanced` true) o «Simple»: en Avanzado actúan el rango, las
// luces y sombras, los blancos y negros, el desvanecido y el brillo suave. Sin conversión (un digital, una diapositiva),
// `CEDAR_ERR_INVALID_EDIT` (I13.1).
int32_t cedar_develop_with_negative_advanced(const char *edit_json,
                                             bool advanced,
                                             char **out_json,
                                             char **err);

// El documento con el revelado por defecto y la misma interpretación (material, medidas, modo de la conversión, perfil
// asignado): lo que hace «Restablecer» en 0.2 (I13.1).
int32_t cedar_develop_with_neutral_develop(const char *edit_json,
                                           char **out_json,
                                           char **err);

// El documento con el proceso de revelado de las fotos nuevas (T094): los controles se quedan donde están y la foto puede cambiar. Uno
// que ya lo tiene sale igual.
int32_t cedar_develop_with_current_process(const char *edit_json,
                                           char **out_json,
                                           char **err);

// El documento con otro perfil (`lc.vivid`…, la lista de `cedar_develop_inspector_json`), con la misma intensidad. Uno
// que no está en la lista da `CEDAR_ERR_INVALID_EDIT` (I13.2).
int32_t cedar_develop_with_profile(const char *edit_json,
                                   const char *profile_id,
                                   char **out_json,
                                   char **err);

// El tratamiento en blanco y negro (`bw` true) o en color. En un negativo B/N, `CEDAR_ERR_INVALID_EDIT`: su positivo ya
// es gris (I13.2).
int32_t cedar_develop_with_bw(const char *edit_json,
                              bool bw,
                              char **out_json,
                              char **err);

// Los grupos de «Elegir ajustes para copiar», los de Lightcraft en su orden, en JSON: `[{"id", "nombre", "porDefecto"}]`
// (`porDefecto`: los que se marcan al abrir la lista; sin recorte, máscaras, eliminar, ojos rojos ni desenfoque de lente).
// I13.2, D3.
int32_t cedar_develop_groups_json(char **out_json,
                                  char **err);

// Pega en `dst_json` los grupos `groups_json` (una lista de ids de `cedar_develop_groups_json`) de `src_json`, los dos de
// 0.2: lo de esos grupos, como en `src_json`; lo demás, como estaba. Con `negative`, la interpretación viaja si los
// materiales son iguales (con el perfil asignado de `dst_json`); si no, no viaja y `out_conversion_skipped` lo dice.
// Devuelve el documento nuevo. Un id desconocido, `CEDAR_ERR_INVALID_EDIT` (I13.2, D3, DT031).
int32_t cedar_develop_paste(const char *dst_json,
                            const char *src_json,
                            const char *groups_json,
                            char **out_json,
                            bool *out_conversion_skipped,
                            char **err);

// Como `cedar_develop_paste`, al `amount` por ciento (0–200): la receta de revelado propia con su cantidad (I13.4, X9,
// DT043). Al 100 %, lo mismo que pegar; al 0 %, `dst_json` sin cambios; en medio, la composición de Lightcraft de lo que
// dejaría pegar, con las máscaras de `src_json` en lugar de las de `dst_json` y la conversión del negativo desde el 50 %.
// Una cantidad fuera de 0–200 o un id de grupo desconocido, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_develop_paste_at(const char *dst_json,
                               const char *src_json,
                               const char *groups_json,
                               double amount,
                               char **out_json,
                               bool *out_conversion_skipped,
                               char **err);

// `edit_json` (de 0.2) con una orden de recorte de Lightcraft aplicada (I13.5, G1, DT044): `command` es una de
// `crop.set`, `crop.drag`, `crop.box`, `crop.straighten`, `crop.aspect`, `crop.rotateAspect`, `crop.reset`,
// `photo.rotateLeft`, `photo.rotateRight`, `photo.flipHorizontal` y `photo.flipVertical`, y `params_json`, sus
// parámetros, los de Lightcraft (coordenadas de 0 a 1 en el marco enderezado). `width` y `height` son los del original,
// sin orientar. Una orden desconocida o unos parámetros que Lightcraft rechazaría, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_develop_crop(const char *edit_json,
                           uint32_t width,
                           uint32_t height,
                           const char *command,
                           const char *params_json,
                           char **out_json,
                           char **err);

// `edit_json` (de 0.2) con una sección del inspector apagada, encendida o por defecto (T083, DT115): `command` es `section.off`,
// `section.on` o `section.reset` (que también la enciende), y `section`, su id de `cedar_develop_inspector_json`. Apagada, conserva
// sus valores y no cuenta. `width` y `height`, los del original sin orientar. Una sección que no se apaga, o que no está con ese
// material, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_develop_section(const char *edit_json,
                              uint32_t width,
                              uint32_t height,
                              const char *command,
                              const char *section,
                              char **out_json,
                              char **err);

// Las secciones de `edit_json` (de 0.2) que se pueden apagar, en JSON (T083): `{"luz": {"tocada": b, "apagada": b}, …}`. `tocada`:
// lleva algo distinto de lo de por defecto, esté apagada o no.
int32_t cedar_develop_sections_json(const char *edit_json,
                                    char **out_json,
                                    char **err);

// Los controles que se suman a varias fotos, en JSON (T085): `[{"id", "nombre", "paso", "grande"}, …]`, con los pasos en la escala
// que enseña el inspector.
int32_t cedar_develop_addable_json(char **out_json,
                                   char **err);

// `edit_json` (de 0.2) con `amount` sumado a un control de `cedar_develop_addable_json`, desde lo que se ve y en la escala del
// inspector (T085, DT116). Si no cabe entero en su rango, se queda en el límite y `out_clamped` lo dice. Un control que no se suma,
// o que no se enseña con ese material, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_develop_add(const char *edit_json,
                          const char *control_id,
                          double amount,
                          char **out_json,
                          bool *out_clamped,
                          char **err);

// `edit_json` (de 0.2) con la exposición que iguala su luz total a la de `ref_json` (T085): la de la toma (`light` y `ref_light`,
// el `luz` de `cedar_shot_json`) más su deslizador. `out_clamped`, como en `cedar_develop_add`. Con un negativo, o sin los datos,
// `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_develop_match_exposure(const char *edit_json,
                                     double light,
                                     const char *ref_json,
                                     double ref_light,
                                     char **out_json,
                                     bool *out_clamped,
                                     char **err);

// Con qué ajustes se hizo la foto de `path`, en JSON y sin revelarla (T085): `{"exposicion": segundos, "f", "iso", "luz"}`, con
// `null` en lo que el fichero no dice. `luz`, los pasos de luz que recogió, sólo si están los tres.
int32_t cedar_shot_json(const char *path,
                        char **out_json,
                        char **err);

// `edit_json` (de 0.2) con una orden de máscaras de Lightcraft aplicada (T069, DT094): `command` es una de
// `cedar_develop::mascaras::ORDENES` (`mask.add`, `mask.adjust`, `mask.brushStroke`…) y `params_json`, sus parámetros, los de
// Lightcraft. `active` es el número de la máscara elegida, o −1 si no hay ninguna, y `out_active`, la elegida después.
// `width` y `height` son los del original, sin orientar. Una orden desconocida, unos parámetros que Lightcraft rechazaría o
// una selección por modelo (sujeto, cielo…), `CEDAR_ERR_INVALID_EDIT`, y no cambia nada.
int32_t cedar_develop_mask(const char *edit_json,
                           uint32_t width,
                           uint32_t height,
                           int64_t active,
                           const char *command,
                           const char *params_json,
                           char **out_json,
                           int64_t *out_active,
                           char **err);

// Los deslizadores de una máscara para un material (T069), en JSON y con los campos de los controles de
// `cedar_develop_inspector_json`; su `id`, sin el `mascara.` de delante, es el campo de `values` en la orden `mask.adjust`.
// Sólo vienen los que mueven algo en ese material. Uno desconocido da `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_develop_mask_controls_json(const char *material,
                                         char **out_json,
                                         char **err);

// Las máscaras de `edit_json` (de 0.2) para la lista de la app (T069), en JSON y en su orden: `id`, `nombre`, `visible`,
// `invertida`, `partes` (`clase`, el `kind` de `mask.add` o `modelo`; `operacion`; `invertida`; `nombre`) y `ajustes`, el
// valor de cada deslizador por el `id` de `cedar_develop_mask_controls_json`. Sin los trazos de los pinceles.
int32_t cedar_develop_masks_json(const char *edit_json,
                                 char **out_json,
                                 char **err);

// Lo que la herramienta de recorte dibuja sobre su vista (I13.5, G3, DT046), en JSON:
// `{"cuadro": [[x, y] ×4], "angulo": a, "tamano": [ancho, alto]}`: las esquinas del recorte de `edit_json` (de 0.2) sobre la
// foto entera sin recortar, de 0 a 1 desde arriba a la izquierda y en el orden de las asas de Lightcraft (0 arriba a la
// izquierda, 1 arriba a la derecha, 2 abajo a la derecha, 3 abajo a la izquierda del recorte); su ángulo, en grados; el
// tamaño de la vista en píxeles (la foto orientada) y el del revelado recortado (`recortado`, el de
// `native_output_size`); y, para los gestos, el `rect` del recorte, su `proporcion` bloqueada (`null` si va libre) y su
// `volteo` (a lo ancho, a lo alto). `width` y `height`, los del original sin orientar.
int32_t cedar_develop_crop_view_json(const char *edit_json,
                                     uint32_t width,
                                     uint32_t height,
                                     char **out_json,
                                     char **err);

// Las líneas de la perspectiva guiada de `edit_json` (de 0.2; T034), en la vista del revelado recortado (0–1 desde arriba a la
// izquierda): `[[[x, y], [x, y]], …]`, con un extremo a `null` si la perspectiva no lo coloca.
int32_t cedar_develop_guides_view_json(const char *edit_json,
                                       uint32_t width,
                                       uint32_t height,
                                       char **out_json,
                                       char **err);

// Lo que coge un clic en (`x`, `y`) de la vista (0–1), que mide `view_width` × `view_height` puntos de pantalla, con
// `tolerance` puntos de margen: `{"linea": 0, "extremo": 1}`, con `extremo` a `null` en medio de una, o `null` si nada.
int32_t cedar_develop_guide_hit_json(const char *edit_json,
                                     uint32_t width,
                                     uint32_t height,
                                     double x,
                                     double y,
                                     double view_width,
                                     double view_height,
                                     double tolerance,
                                     char **out_json,
                                     char **err);

// `edit_json` (de 0.2) después de un gesto con esas líneas: `{"dibujar": [[x, y], [x, y]]}`, `{"mover": {"linea": 0, "extremo": 1},
// "a": [x, y]}` o `{"quitar": 0}`, con los puntos en la vista. `edit_json` es el de antes del gesto. La foto queda enderezada con
// ellas; una línea que no llega al 2 % de la foto no cambia nada.
int32_t cedar_develop_guide(const char *edit_json,
                            uint32_t width,
                            uint32_t height,
                            const char *gesture_json,
                            char **out_json,
                            char **err);

// Lo que se dibuja sobre la foto de las máscaras de `edit_json` (de 0.2; T069, M3), en JSON:
// `[{"id": 1, "partes": [{"asas": [{"asa": 1, "en": [x, y]}, …], "lineas": [{"puntos": [[x, y], …], "final": false}, …]}]}]`,
// con los puntos en la vista del revelado recortado (0–1 desde arriba a la izquierda) y `en` a `null` si la perspectiva no lo
// coloca. El asa 0 es el centro; en un degradado lineal, 1 y 2, su principio y su final; en uno radial, 1 a 4, los lados
// derecho, inferior, izquierdo y superior, y 5, el giro. `final`, la línea del final de uno lineal.
int32_t cedar_develop_masks_view_json(const char *edit_json,
                                      uint32_t width,
                                      uint32_t height,
                                      char **out_json,
                                      char **err);

// Lo que coge un clic en (`x`, `y`) de la vista (0–1), que mide `view_width` × `view_height` puntos de pantalla, con
// `tolerance` puntos de margen: `{"mascara": 1, "parte": 0, "asa": 2}` (`cedar_develop_masks_view_json`), o `null` si nada.
// `active`, la máscara elegida o −1: de las demás sólo se coge el centro.
int32_t cedar_develop_mask_hit_json(const char *edit_json,
                                    uint32_t width,
                                    uint32_t height,
                                    int64_t active,
                                    double x,
                                    double y,
                                    double view_width,
                                    double view_height,
                                    double tolerance,
                                    char **out_json,
                                    char **err);

// `edit_json` (de 0.2) después de un arrastre sobre la foto (T069, M3). `gesture_json` lleva `desde` y `hasta` (puntos de la
// vista, 0–1), `alt` y `mayusculas` (⌥ y ⇧, como en Lightcraft), y o bien `agarre` (lo que dio
// `cedar_develop_mask_hit_json`: mueve, estira o gira), o bien `dibujar`, los parámetros de `mask.add` (con `kind` `linear` o
// `radial`) o, con `op`, los de `mask.addComponent`. `edit_json` es el de antes del gesto: cada paso se calcula desde él.
// `active` y `out_active`, como en `cedar_develop_mask`.
int32_t cedar_develop_mask_drag(const char *edit_json,
                                uint32_t width,
                                uint32_t height,
                                int64_t active,
                                const char *gesture_json,
                                char **out_json,
                                int64_t *out_active,
                                char **err);

// `edit_json` (de 0.2) con un trazo del pincel (T069, M4). `stroke_json` lleva `points` (puntos de la vista, 0–1) y lo demás
// de `mask.brushStroke` (`size`, en lados largos de la foto; `feather`, `flow` y `density`, de 0 a 100; `erase`; `connect`, el
// ⇧), y además `name`, el de la máscara si hace falta una nueva, u `op` (`add`, `subtract` o `intersect`), que pinta en otra
// parte de la elegida. `edit_json` es el de antes del trazo: mientras se pinta, cada paso lleva todos sus puntos. `active` y
// `out_active`, como en `cedar_develop_mask`.
int32_t cedar_develop_mask_paint(const char *edit_json,
                                 uint32_t width,
                                 uint32_t height,
                                 int64_t active,
                                 const char *stroke_json,
                                 char **out_json,
                                 int64_t *out_active,
                                 char **err);

// El radio de un pincel de tamaño 1 en la vista de `edit_json` (de 0.2), en anchos de ella: el del círculo del cursor.
int32_t cedar_develop_brush_radius(const char *edit_json,
                                   uint32_t width,
                                   uint32_t height,
                                   double *out_radius,
                                   char **err);

// `edit_json` (de 0.2) con un deslizador de un rango en `value`, de 0 a 100 (T069, M5): `field` es `desde`, `hasta` o
// `suavidad` en uno de luminancia, y `amplitud` en uno de color; `mask` y `part`, la máscara y cuál de sus partes. Un extremo
// se para en el otro. Lo que no exista, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_develop_mask_range(const char *edit_json,
                                 int64_t mask,
                                 uint32_t part,
                                 const char *field,
                                 double value,
                                 char **out_json,
                                 char **err);

// El cuentagotas de los rangos (T069, M5): `edit_json` (de 0.2) con el color del punto (`x`, `y`) de la vista recortada, de 0
// a 1, en un rango. `params_json` dice en cuál: `parte`, el de esa parte de la máscara elegida; `op` (`add`, `subtract` o
// `intersect`), uno nuevo que se junta con ella; ninguno, una máscara nueva que se llama `name`. Uno nuevo es de `clase`,
// `luminanceRange` o `colorRange`. Con `suma` (⇧) se añade a lo que hay: hasta cinco colores, o la luminancia ensanchada hasta
// ese tono. `active` y `out_active`, como en `cedar_develop_mask`.
int32_t cedar_session_pick_range(const CedarSession *s,
                                 const char *edit_json,
                                 int64_t active,
                                 double x,
                                 double y,
                                 const char *params_json,
                                 char **out_json,
                                 int64_t *out_active,
                                 char **err);

// `base_json` (de 0.2) con el recorte, la orientación y la geometría de `from_json` (de 0.2): el «antes» de una
// comparación con el encuadre del revelado actual (I13.5, G3, DT047).
int32_t cedar_develop_with_geometry_of(const char *base_json,
                                       const char *from_json,
                                       char **out_json,
                                       char **err);

// Un punto de la vista de la herramienta de recorte (`x`, `y` de 0 a 1 desde arriba a la izquierda) en coordenadas del
// recorte (las de `crop.drag` y `crop.box`) con el ángulo `angle`, en JSON `[u, v]` (I13.5, G3, DT046).
int32_t cedar_develop_crop_point_json(const char *edit_json,
                                      uint32_t width,
                                      uint32_t height,
                                      double x,
                                      double y,
                                      double angle,
                                      char **out_json,
                                      char **err);

// Las proporciones de recorte con nombre (las del panel de Lightcraft, en su orden, y detrás las de CedarLabs, T049), en
// JSON: `[{"id": "2x3", "nombre": "2 × 3 / 4 × 6", "grupo": "Foto, papel y pantalla"}, …]`; el id es lo que se pasa como
// `aspect` a `crop.aspect` (I13.5, G1), y el grupo, «» en las que van sueltas.
int32_t cedar_develop_crop_aspects_json(char **out_json,
                                        char **err);

// Las guías de composición del recorte (las de Lightcraft, en el orden de su menú), en JSON: `[{"id", "nombre"}]`
// (I13.5, G2, DT045).
int32_t cedar_develop_crop_guides_json(char **out_json,
                                       char **err);

// Las polilíneas de la guía `guide_id` (un id de `cedar_develop_crop_guides_json`) sobre un recorte de `width` × `height`
// (en cualquier unidad), con la `orientation` de las asimétricas (0..4: el bit 0 refleja a lo ancho y el 1 a lo alto), en
// JSON: `[[[u, v], …], …]`, con `u` y `v` de 0 a 1 en el recorte (I13.5, G2, DT045). Un id desconocido,
// `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_develop_crop_guide_paths_json(const char *guide_id,
                                            uint8_t orientation,
                                            double width,
                                            double height,
                                            char **out_json,
                                            char **err);

// Los presets de fábrica de Lightcraft, en su orden y con nombre en español, en JSON:
// `{"grupos": [{"id", "nombre"}], "presets": [{"id", "nombre", "grupo"}]}` (I13.2, D4, DT032).
int32_t cedar_develop_presets_json(char **out_json, char **err);

// Las recetas de cámara (T050), en JSON: `[{"id", "nombre", "preset", "camara", "resumen", "probada", "ajustes": [{"menu",
// "nombre", "valor"}], "notas": […]}]`. `preset` es el id del preset de fábrica que la aplica a una foto
// (`cedar_develop_with_preset`); `ajustes`, lo que se pone en la cámara, y `probada`, si se comparó con un JPEG suyo.
int32_t cedar_develop_camera_recipes_json(char **out_json,
                                          char **err);

// `edit_json` (de 0.2) con el preset de fábrica `preset_id` (un id de `cedar_develop_presets_json`) aplicado al `amount`
// por ciento (0–200), compuesto sobre su revelado como en Lightcraft; la interpretación no cambia. Un id desconocido o una
// cantidad fuera de 0–200, `CEDAR_ERR_INVALID_EDIT` (I13.2, D4, DT032).
int32_t cedar_develop_with_preset(const char *edit_json,
                                  const char *preset_id,
                                  double amount,
                                  char **out_json,
                                  char **err);

// Lee un preset de Lightroom o de Camera Raw (`.xmp`, `.lrtemplate`, o una foto con sus ajustes dentro) del fichero `path`
// (T047, DT077): `{"nombre", "grupo", "ajustes", "perdido", "deMascara"}`. `grupo` puede ser null; `ajustes` es un texto JSON,
// el que recibe `cedar_develop_with_settings` o, si `deMascara` (T071, DT144), los valores de `mask.applyEffect`; `perdido`, lo
// que el preset lleva y CedarLabs no trae. Un fichero sin ajustes que se entiendan es un error.
int32_t cedar_develop_lightroom_read(const char *path,
                                     char **out_json,
                                     char **err);

// `edit_json` (de 0.2) con los ajustes parciales `settings_json` (los de `cedar_develop_lightroom_read`) al `amount` por
// ciento (0–200), compuestos como un preset de fábrica. Lo que es de la foto (conversión del negativo, recorte, máscaras) no
// se acepta: `CEDAR_ERR_INVALID_EDIT` (T047, DT077).
int32_t cedar_develop_with_settings(const char *edit_json,
                                    const char *settings_json,
                                    double amount,
                                    char **out_json,
                                    char **err);

// Escribe un preset `.xmp` para Lightroom y Camera Raw (T047, DT077): `{"xmp", "noCaben"}`, con el texto del fichero y lo que
// allí no existe. Sale de una sola fuente, y las otras dos van a NULL: `edit_json`, lo que un revelado de 0.2 cambia;
// `preset_id`, un preset de fábrica; `settings_json`, unos ajustes parciales. Sin nada que exportar es un error.
int32_t cedar_develop_lightroom_write(const char *name,
                                      const char *group,
                                      const char *edit_json,
                                      const char *preset_id,
                                      const char *settings_json,
                                      char **out_json,
                                      char **err);

// El perfil y el tratamiento de un documento de 0.2, en JSON: `perfil`, `intensidad`, `tratamientoBn` (el interruptor),
// `bn` (si se revela en blanco y negro), `bnPorPerfil` (lo pone el perfil: el interruptor no lo quita) y `mezclaBnNeutra`
// (la mezcla B/N que se revela está a cero: los controles «sólo en color» no se ven). I13.2.
int32_t cedar_develop_look_json(const char *edit_json,
                                char **out_json,
                                char **err);

// La interpretación de un documento de 0.2, en JSON: `material`, `asignado` (el perfil asignado al original, o nada) y
// `avanzado` (la conversión del negativo). La app la pregunta varias veces por paso, y el documento entero puede llevar
// cientos de kilobytes de trazos (T071).
int32_t cedar_develop_interpretation_json(const char *edit_json,
                                          char **out_json,
                                          char **err);

// El valor que enseña el inspector para el valor `value` del documento (la temperatura de una imagen no raw va de −100
// a 100 sobre el «tal cual»; el resto, igual). Un control desconocido da `CEDAR_ERR_INVALID_EDIT` (I13.1).
int32_t cedar_inspector_shown_value(const char *control_id,
                                    double value,
                                    double *out_value,
                                    char **err);

// El valor del documento para lo que enseña el inspector (`shown`); el inverso de `cedar_inspector_shown_value`.
int32_t cedar_inspector_document_value(const char *control_id,
                                       double shown,
                                       double *out_value,
                                       char **err);

// **Asigna** un perfil al original del documento (I12, DT025): sus números se leen como si fueran de ese espacio, sin
// cambiarlos. `space`: el id de uno de los cinco espacios (`cedar_color_spaces_json`), o NULL o "" para volver al del
// fichero. Las medidas del negativo y del velo se quitan, porque se hicieron con la lectura anterior. Un id desconocido
// da `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_develop_with_assigned_space(const char *edit_json,
                                          const char *space,
                                          char **out_json,
                                          char **err);

// Mide el negativo de la sesión (base, negro y blanco) dentro del recorte del documento, en el marco que deja `border`, la
// fracción de cada lado que se ignora (la de los autores es 0,08), y devuelve el documento con la medida. Un documento
// digital, o un recorte sin píxeles que medir, es un error.
int32_t cedar_session_measure_negative(const CedarSession *s,
                                       const char *edit_json,
                                       double border,
                                       char **out_json,
                                       char **err);

// Los tonos de la conversión del negativo (de `lightcraft_film`), en el orden de su menú y con nombre en español, en
// JSON: `[{"id", "nombre"}]` (I13.2, D7, DT033).
int32_t cedar_negative_tones_json(char **out_json,
                                  char **err);

// `edit_json` (de 0.2) con el tono `tone` en la conversión del negativo (un id de `cedar_negative_tones_json`; actúa en
// «Avanzada»). El del preset se guarda vacío. Sin conversión o un tono desconocido, `CEDAR_ERR_INVALID_EDIT` (D7).
int32_t cedar_develop_with_negative_tone(const char *edit_json,
                                         const char *tone,
                                         char **out_json,
                                         char **err);

// Las listas de la conversión del negativo color (B1), en el orden de los menús de Lightcraft y con nombre en español,
// en JSON: `{"presets": [{"id", "nombre"}], "aspectos": […], "balances": […]}`. El `id` es el que reciben
// `cedar_develop_with_negative_choice` y `cedar_develop_negative_choices_json`.
int32_t cedar_negative_colour_lists_json(char **out_json,
                                         char **err);

// `edit_json` (de 0.2) con una elección de la conversión de un negativo color (B1): `key` `preset`, `look` o `wb`, y
// `value` un id de `cedar_negative_colour_lists_json`. El aspecto del preset y el balance «como se escaneó» se guardan
// vacíos. Sin conversión, en un negativo B/N o con un id desconocido, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_develop_with_negative_choice(const char *edit_json,
                                           const char *key,
                                           const char *value,
                                           char **out_json,
                                           char **err);

// `edit_json` (de 0.2) sin el punto gris elegido con el cuentagotas (B1). Sin conversión, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_develop_without_negative_gray(const char *edit_json,
                                            char **out_json,
                                            char **err);

// El cuentagotas del punto gris (B1): como `cedar_session_pick_negative_base`, y el color leído es lo que debe salir
// gris. Sólo en un negativo color; si no, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_session_pick_negative_gray(const CedarSession *s,
                                         const char *edit_json,
                                         double x,
                                         double y,
                                         char **out_json,
                                         char **err);

// Lo que la foto se pone sola (T079): `edit_json` (de 0.2) con lo que pide lo que hay dentro del recorte. `what`: `light` («Auto»:
// la exposición y los tonos), `balance` (el balance de blancos), `fix` (los dos; el balance, sólo si hay una dominante clara; T100) o
// `bw_mix` (la mezcla del blanco y negro, y la foto pasa a blanco y negro). Donde no se ofrece (los tres primeros, en un negativo),
// `CEDAR_ERR_INVALID_EDIT` con el motivo.
int32_t cedar_session_auto(const CedarSession *s,
                           const char *edit_json,
                           const char *what,
                           char **out_json,
                           char **err);

// El cuentagotas del balance de blancos (T079): lo que hay alrededor del punto (`x`, `y`) de la vista, de 0 a 1, sale gris.
// `out_rest`, cuánto color le queda (de 0 a 1) si la dominante no cabía en los topes, o -1 si cabía. Quemado, casi negro o sin
// un color que domine, `CEDAR_ERR_INVALID_EDIT` con el motivo. `part` (T095), el lado del cuadro que mide, en lados largos de la
// foto (de 0,002 a 0,04), o 0, el de siempre.
int32_t cedar_session_pick_balance(const CedarSession *s,
                                   const char *edit_json,
                                   double x,
                                   double y,
                                   double part,
                                   char **out_json,
                                   double *out_rest,
                                   char **err);

// Los píxeles que tiene de lado el cuadro que mide el cuentagotas del balance con ese `part` (T095).
int32_t cedar_session_balance_side(const CedarSession *s,
                                   double part,
                                   uint32_t *out_side,
                                   char **err);

// `edit_json` (de 0.2) con una orden de Lightcraft sobre la curva de tonos (T080): `develop.curve` (`{channel, points}`),
// `curve.reset` (`{channel}`) o `curve.applyPreset` (`{name}`). Una curva recta se guarda sin puntos.
int32_t cedar_develop_curve(const char *edit_json,
                            const char *command,
                            const char *params_json,
                            char **out_json,
                            char **err);

// La curva de tonos de `edit_json` (de 0.2) para dibujarla (T080), en JSON: `canales` (los que se ofrecen: `id`, `puntos` y
// `linea`, pares de 0 a 1 que se unen por rectas y son lo que aplica el revelado), `zonas` (la de los cuatro deslizadores, o
// `null` si están a cero) y `hecha` (el nombre de la curva hecha que lleva, o `null`).
int32_t cedar_develop_curve_json(const char *edit_json,
                                 char **out_json,
                                 char **err);

// Cuántos píxeles de la foto (a 256 de lado, dentro del recorte) entran en cada uno de los 256 niveles de la curva `channel`
// (T080). `out_counts`, 256 números.
int32_t cedar_session_curve_histogram(const CedarSession *s,
                                      const char *edit_json,
                                      const char *channel,
                                      uint32_t *out_counts,
                                      char **err);

// Por qué sitio de la curva `channel`, de 0 a 1, entra lo que hay en el punto (`x`, `y`) de la vista, de 0 a 1 (T080).
int32_t cedar_session_curve_input(const CedarSession *s,
                                  const char *edit_json,
                                  const char *channel,
                                  double x,
                                  double y,
                                  double *out_input,
                                  char **err);

// `edit_json` (de 0.2) con una orden de Lightcraft sobre el color (T081): `pointColor.pick` (`{lum, chroma, hue}`, lo que da
// `cedar_session_color_at`), `pointColor.delete` (`{index}`) o `develop.targeted` (`{target, lum, chroma, hue, delta}`, con `target`
// `hue`, `sat` o `lum`). Lo que no se puede, `CEDAR_ERR_INVALID_EDIT` con el motivo para enseñarlo.
int32_t cedar_develop_color(const char *edit_json,
                            const char *command,
                            const char *params_json,
                            char **out_json,
                            char **err);

// Los colores cogidos de `edit_json` (de 0.2) para dibujarlos (T081), en JSON: `puntos` (`color`, el cogido, y `queda`, en qué se
// convierte, en sRGB de 0 a 1; `neutro`; y `controles`, como los de `cedar_develop_inspector_json`), `maximo`, y `motivo` (por qué
// ahora no actúan, o `null`).
int32_t cedar_develop_point_colors_json(const char *edit_json,
                                        char **out_json,
                                        char **err);

// El color que hay en el punto (`x`, `y`) de la vista, de 0 a 1, donde actúa la herramienta (T081): `target` `point`, el que
// recibiría un color por punto nuevo; `hue`, `sat` o `lum`, el que recibe la mezcla de color. En JSON: `lum`, `chroma`, `hue` (OkLCh,
// en grados) y `bandas` (`id` y `peso`, de 0 a 1: los deslizadores que mueve arrastrar ahí; vacía con `point`). Arrastrar sobre un
// gris, `CEDAR_ERR_INVALID_EDIT` con el motivo.
int32_t cedar_session_color_at(const CedarSession *s,
                               const char *edit_json,
                               const char *target,
                               double x,
                               double y,
                               char **out_json,
                               char **err);

// `edit_json` (de 0.2) con el balance de blancos de la cámara, o del escaneo (T079).
int32_t cedar_develop_balance_as_shot(const char *edit_json, char **out_json, char **err);

// `to_json` (de 0.2) con sólo una parte, `amount` de 0 a 1, de lo que su balance de blancos cambia desde el de `from_json` (T079).
int32_t cedar_develop_balance_partial(const char *from_json,
                                      const char *to_json,
                                      double amount,
                                      char **out_json,
                                      char **err);

// El juicio de un técnico de laboratorio sobre un negativo color (0.6, DT086): `{"lectura", "hallazgos": [{"id", "titulo",
// "detalle", "arregla"}], "propone", "preset"}`. `propone`, si `cedar_session_lab_print` la mejora; `preset`, si además
// pondría el preset «Noritsu». No cambia nada. En otro material, o si no se ve la base de la película,
// `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_session_judge_negative(const CedarSession *s,
                                     const char *edit_json,
                                     char **out_json,
                                     char **err);

// `edit_json` con la copia que haría un laboratorio (0.6, DT086): la conversión con su medida y los controles del negativo a
// cero y, si la foto no tenía un aspecto, el preset «Noritsu». Lo demás se queda. Los errores, los de
// `cedar_session_judge_negative`.
int32_t cedar_session_lab_print(const CedarSession *s,
                                const char *edit_json,
                                char **out_json,
                                char **err);

// Las motas y pelusas que se ven dentro del recorte de `edit_json` (0.5, DT085), de la que más lo parece a la que menos:
// `[{"puntos", "radio", "vista", "radio_vista", "pico", "nota"}]`. `vista` son los puntos del trazo de 0 a 1 desde arriba a
// la izquierda de la vista, y `radio_vista` va en anchos de la vista; `puntos` y `radio` son los que recibe
// `cedar_session_remove_dust`. `sensitivity`, de 0 a 100. No cambia nada. En una foto digital, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_session_find_dust(const CedarSession *s,
                                const char *edit_json,
                                double sensitivity,
                                char **out_json,
                                char **err);

// `edit_json` con las motas de `dust_json` (todas o parte de las de `cedar_session_find_dust`) quitadas: cada una, un
// retoque con su origen (0.5, DT085).
int32_t cedar_session_remove_dust(const CedarSession *s,
                                  const char *edit_json,
                                  const char *dust_json,
                                  char **out_json,
                                  char **err);

// Un clic o un arrastre de la herramienta de retocar (0.5, DT085). `points_json`, `[[x, y], …]` de 0 a 1 desde arriba a la
// izquierda de la vista; `radius`, en anchos de la vista. Con un solo punto sobre una mota de una película, se quita la mota
// entera, con su trazo; si no, lo marcado.
int32_t cedar_session_retouch(const CedarSession *s,
                              const char *edit_json,
                              const char *points_json,
                              double radius,
                              char **out_json,
                              char **err);

// Los retoques de `edit_json` donde se ven, en su orden, con la forma de `cedar_session_find_dust` (0.5, DT085).
int32_t cedar_session_retouches_json(const CedarSession *s,
                                     const char *edit_json,
                                     char **out_json,
                                     char **err);

// `edit_json` sin el retoque `index` (el de `cedar_session_retouches_json`), o sin ninguno si es negativo (0.5, DT085). Un
// índice que no existe, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_develop_without_retouch(const char *edit_json,
                                      int32_t index,
                                      char **out_json,
                                      char **err);

// «Medir» de la conversión de un negativo color (B1): `neutral` distinto de 0, la media de la escena gris; 0, la escena
// con su color. Cambiarlo vuelve a medir el escaneo, como en Lightcraft. Sin un negativo color, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_session_negative_balance(const CedarSession *s,
                                       const char *edit_json,
                                       int32_t neutral,
                                       char **out_json,
                                       char **err);

// Las elecciones de la conversión avanzada de un documento de 0.2, en JSON: `tono` (el que convierte: el elegido o el
// del preset), `base` y `gris` (los elegidos con el cuentagotas, `[r, g, b]` en sRGB lineal), y en un negativo color
// (B1) `preset`, `aspecto`, `balance` (los ids que convierten: los elegidos o los del preset) y `neutro` («Medir»);
// `null` sin conversión o sin elegir. `opaco` (siempre, `true` o `false`): la medida cogió algo que no es película, como el
// portanegativos, y hay que recortar y volver a medir (T041).
int32_t cedar_develop_negative_choices_json(const char *edit_json,
                                            char **out_json,
                                            char **err);

// `edit_json` (de 0.2) sin la base elegida con el cuentagotas: vuelve a la medida. Sin conversión,
// `CEDAR_ERR_INVALID_EDIT` (D7).
int32_t cedar_develop_without_negative_base(const char *edit_json, char **out_json, char **err);

// El cuentagotas de la base (I13.2, D7, DT033): el color del escaneo alrededor del punto (`x`, `y`) de la vista (de 0 a
// 1, con el recorte y la orientación del documento) es la base de la película; la conversión pasa a «Avanzada» y, sin
// medida, se mide antes. Un documento sin conversión o un punto que no es un número, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_session_pick_negative_base(const CedarSession *s,
                                         const char *edit_json,
                                         double x,
                                         double y,
                                         char **out_json,
                                         char **err);

// Mide el velo de una diapositiva (el negro de cada canal, en la montura: la franja de `border` de cada lado) y devuelve
// el documento con la medida, que el revelado resta antes de Lightcraft (DT024). Si la franja no es oscura y uniforme, o
// el documento no es una diapositiva, es un error que lo dice.
int32_t cedar_session_measure_slide(const CedarSession *s,
                                    const char *edit_json,
                                    double border,
                                    char **out_json,
                                    char **err);

// El «Auto» del ángulo (I13.5, G4, DT048; `crop.autoStraighten` de Lightcraft): analiza la foto de la sesión con
// `edit_json` (de 0.2) y devuelve `{"doc": …, "angle": a}`, el documento con el ángulo de recorte que nivela el horizonte
// o las verticales (acotado a ±45° y redondeado a centésimas en el recorte) y ese ángulo en grados; sin líneas en que
// fiarse, `"angle": null` y el mismo documento.
int32_t cedar_session_auto_straighten(const CedarSession *s,
                                      const char *edit_json,
                                      char **out_json,
                                      char **err);

// «Recortar al fotograma» (T097): busca el fotograma de 35 mm en el escaneo de un negativo con margen y devuelve
// `{"doc": …, "reason": null}`, el documento con el recorte y el giro que lo dejan solo y el negativo vuelto a medir dentro. Si no se
// ve con seguridad, el mismo documento y por qué: `sin_base` (no hay película sin exponer a la vista), `sin_borde` (nada que quitar)
// o `no_cuadra` (lo que queda dentro no mide lo que un fotograma de 35 mm). Otro material, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_session_crop_to_frame(const CedarSession *s,
                                    const char *edit_json,
                                    char **out_json,
                                    char **err);

// La corrección de perspectiva (I13.5, G4, DT048; `geometry.upright` de Lightcraft): `params_json` es
// `{"mode": "off"|"auto"|"level"|"vertical"|"full"|"guided"}` (sin modo, `auto`). Devuelve `{"doc": …, "mode", "transform",
// "note", "nota"}`: el documento con la corrección guardada (con «Restringir al recorte», el recorte reencajado), la
// transformación hallada (`null` sin corrección), y si el modo corrigió menos de lo que dice, por qué, en inglés
// (`note`, la de Lightcraft) y en español (`nota`, la que enseña la app). Un modo desconocido, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_session_upright(const CedarSession *s,
                              const char *edit_json,
                              const char *params_json,
                              char **out_json,
                              char **err);

// El mapa de lo no capturado de un documento del proceso 2, al tamaño de un render de `max_side` (0, el original): un
// byte por píxel con un `CEDAR_CAPTURE_*` (un canal de 8 bits, sin perfil: no es una imagen de color), y en JSON el
// tamaño y cuántos píxeles hay de cada código. El búfer se libera con `cedar_buffer_free`. Con recorte, giro,
// perspectiva, orientación u óptica que deforma, el original pasa por la misma transformación que el revelado (I13.5, G5).
int32_t cedar_session_capture_map(const CedarSession *s,
                                  const char *edit_json,
                                  uint32_t max_side,
                                  CedarImageBuffer *out_buffer,
                                  char **out_json,
                                  char **err);

CedarCancel *cedar_cancel_new(void);

// Pide cancelar: las llamadas que la usan acaban con `CEDAR_ERR_CANCELLED` en la siguiente banda de filas.
void cedar_cancel_request(const CedarCancel *c);

void cedar_cancel_free(CedarCancel *c);

CedarDragScale *cedar_drag_scale_new(void);

void cedar_drag_scale_free(CedarDragScale *d);

// La escala del borrador de este paso de un arrastre (`*out_scale`): 1 (tamaño completo) o 0,6; con `control` NULL no hay
// arrastre (acaba el que hubiera) y sale 0. `gpu` ≠ 0 si la GPU dibuja la vista; `shown`, la clave del revelado en
// pantalla, o negativa si no hay; `now`, un reloj en segundos.
int32_t cedar_drag_scale_scale(const CedarDragScale *d,
                               uint64_t photo,
                               const char *control,
                               int32_t gpu,
                               int64_t shown,
                               double now,
                               float *out_scale,
                               char **err);

// Un borrador que llegó a la pantalla: `key` lo identifica y `render_ms` es lo que tardó; `frame_ms`, el fotograma que lo
// enseñó (no finito = sin esa medida, que para la cuenta es lo mismo).
int32_t cedar_drag_scale_observe(const CedarDragScale *d,
                                 uint64_t key,
                                 double render_ms,
                                 double frame_ms,
                                 char **err);

// El lado mayor (px) del borrador de un paso de arrastre (T038, la regla de Lightcraft, `arrastre::lado_borrador`): con la
// foto dibujada a `drawn` px en un lienzo de `canvas` px (lados mayores, en píxeles físicos), `native` el lado mayor de la
// foto y `scale` la de `cedar_drag_scale_scale` (1 o 0,6). Al tamaño dibujado, sin pasar del lienzo, en pasos de 64, sin
// pasar del nativo ni de 2560; cualquier número sirve (no finitos y negativos incluidos).
uint32_t cedar_draft_edge(float drawn,
                          float canvas,
                          uint32_t native,
                          float scale);

// Crea el dispositivo de la GPU y compila sus núcleos en otro hilo (el `warm_up` de Lightcraft); vuelve al momento. La
// app lo llama al arrancar, para que la primera vista no espere a crearlo.
void cedar_gpu_prepare(void);

// El proceso va a acabar: nada nuevo a la GPU, y espera hasta `timeout_ms` a lo que está dentro del driver (y a un
// `cedar_gpu_prepare` en curso, hasta 30 s). 1 si no queda nada dentro; 0 si venció el plazo. La app lo llama al salir
// (Lightcraft #620: salir con trabajo dentro del driver revienta allí). Sin vuelta atrás: después, todo va por la CPU.
int32_t cedar_gpu_shutdown(uint64_t timeout_ms);

CedarProgress *cedar_progress_new(void);

// Lee las hechas y el total (0 y 0 antes de empezar). Cualquier puntero de salida puede ser NULL.
void cedar_progress_get(const CedarProgress *p, uint64_t *out_done, uint64_t *out_total);

void cedar_progress_free(CedarProgress *p);

// Exporta por lotes (I13.4, X5, DT039; X8, DT042): `request_json` es `{"items": [{"source": ruta del original,
// "document": su documento, "film": {"roll", "frame", "emulsion"} si está en un carrete, "info": lo escrito a mano de ella
// (T018: `title`, `caption`, `artist`, `copyright`, `captured`, `camera` y `lens`, los que haya)}], "dir": carpeta, "recipe":
// parámetros de una receta de exportación, "conflict": "unique" | "overwrite" | "skip", "protect": [originales sobre los
// que no escribir además de los del lote], "lanes": null o un número, "now": la hora local del lote en ISO 8601}` (`film`,
// `conflict`, `protect`, `lanes` y `now`, opcionales; sin `now`, la del reloj; `dir`, opcional si la receta exporta junto
// al original). Devuelve en `out_report_json` el informe del lote: `{"entries": [{"source", y "exported": informe
// | "skipped": {"path"} | "failed": {"error", "code"} | "cancelled": {}}], "lanes", "peak", "cancelled"}`, uno por foto y
// en orden; un fallo de una foto no es un error de la llamada. `cancel` y `progress` pueden ser NULL. Una petición mal
// formada da `CEDAR_ERR_INVALID_ARGUMENT`; una receta o un documento que el motor no admite, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_export_batch(const char *request_json,
                           const CedarCancel *cancel,
                           const CedarProgress *progress,
                           char **out_report_json,
                           char **err);

// Abre una imagen (TIFF, JPEG, PNG o el RAW de una cámara). El original sólo se lee.
int32_t cedar_session_open(const char *path, CedarSession **out_session, char **err);

void cedar_session_free(CedarSession *s);

// Información de la imagen en JSON: dimensiones, formato, huella, perfil, origen del color y avisos.
int32_t cedar_session_info_json(const CedarSession *s,
                                char **out_json,
                                char **err);

// Perfil ICC de la imagen (el incrustado o el asignado). Prestado: vive lo que viva la sesión; no se libera.
int32_t cedar_session_icc(const CedarSession *s,
                          const uint8_t **out_data,
                          size_t *out_len,
                          char **err);

// Contadores de la caché del grafo, en JSON (para las pruebas y el diagnóstico).
int32_t cedar_session_stats_json(const CedarSession *s, char **out_json, char **err);

// La vista de 8 bits del revelado de 0.2 por la GPU (`on` ≠ 0) o por la CPU (I13.6, F2, DT051). Apagado al abrir; la
// exportación va siempre por la CPU. Si la GPU no puede con una vista, la hace la CPU y `cedar_session_stats_json` dice por
// qué (`gpu_fallback`) y cuántas hizo la GPU (`gpu_renders`).
int32_t cedar_session_set_gpu(const CedarSession *s,
                              int32_t on,
                              char **err);

// Revela la imagen con el documento de edición (esquema 1 o 2; `NULL` = neutro del proceso 1). `max_side` 0 =
// resolución completa; `bits` 8 o 16. El búfer trae el perfil ICC de sus píxeles.
int32_t cedar_session_render(const CedarSession *s,
                             const char *edit_json,
                             uint32_t max_side,
                             uint32_t bits,
                             bool clip_overlay,
                             const CedarCancel *cancel,
                             CedarImageBuffer *out_buffer,
                             char **err);

// La vista de la herramienta de recorte (I13.5, G3, DT046): la foto entera, orientada y volteada, sin el recorte de
// `edit_json` (de 0.2) ni su ángulo, a 8 bits en el espacio de la vista; `max_side` 0 = resolución completa. Un documento
// de 0.1, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_session_render_uncropped(const CedarSession *s,
                                       const char *edit_json,
                                       uint32_t max_side,
                                       const CedarCancel *cancel,
                                       CedarImageBuffer *out_buffer,
                                       char **err);

// La vista de 8 bits con la máscara `mask` de `edit_json` (de 0.2) pintada encima, con la cobertura que usa el revelado (T069, M3).
// `colour`: 0 rojo, 1 verde, 2 azul, 3 amarillo, 4 blanco. `max_side` 0 = resolución completa. No cambia el histograma de la sesión.
// Sin esa máscara o ese color, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_session_render_mask(const CedarSession *s,
                                  const char *edit_json,
                                  uint32_t mask,
                                  uint32_t colour,
                                  uint32_t max_side,
                                  const CedarCancel *cancel,
                                  CedarImageBuffer *out_buffer,
                                  char **err);

// La vista de 8 bits con lo que alcanza el color cogido `index` de `edit_json` (de 0.2) como es y lo demás en gris y más oscuro
// (T081), con lo que pesa en el revelado; `max_side` 0 = resolución completa. No cambia el histograma de la sesión. Sin ese color, o
// en blanco y negro, `CEDAR_ERR_INVALID_EDIT`.
int32_t cedar_session_render_point_range(const CedarSession *s,
                                         const char *edit_json,
                                         uint32_t index,
                                         uint32_t max_side,
                                         const CedarCancel *cancel,
                                         CedarImageBuffer *out_buffer,
                                         char **err);

// La vista de 8 bits de `edit_json` (de 0.2) que ayuda a mover el control `control` (T088, la de Lightcraft al arrastrarlo con ⌥): lo
// que se quema o se pierde en los de la luz, y lo que miran los de enfoque y ruido. Los que tienen una llevan `vista` en
// `cedar_inspector_json`; con otro, `CEDAR_ERR_INVALID_EDIT`. `max_side` 0 = resolución completa. No cambia el histograma.
int32_t cedar_session_render_control(const CedarSession *s,
                                     const char *edit_json,
                                     const char *control,
                                     uint32_t max_side,
                                     const CedarCancel *cancel,
                                     CedarImageBuffer *out_buffer,
                                     char **err);

// Las motas en negativo (T088): blanco donde algo pequeño destaca de lo de alrededor, negro lo demás. `sensitivity`, de 0 a 100: con
// más, las más tenues; fuera, `CEDAR_ERR_INVALID_EDIT`. `max_side` 0 = resolución completa. No cambia el histograma.
int32_t cedar_session_render_spots(const CedarSession *s,
                                   const char *edit_json,
                                   uint32_t sensitivity,
                                   uint32_t max_side,
                                   const CedarCancel *cancel,
                                   CedarImageBuffer *out_buffer,
                                   char **err);

// T038: calcula ya (en el pool de fondo de QoS `utility`, y vuelve al acabar) los modelos de ruido que necesitará el primer
// borrador de un arrastre del ruido de color a `max_side` px, y los deja donde ese revelado los toma
// (`Session::precalentar_ruido`); `crop` 0, el de la vista sin recortar (la herramienta de recorte abierta).
// `*out_computed` = 1 si calculó algo; 0 si ya estaban, la sesión no usa la GPU o el documento no es de 0.2.
int32_t cedar_session_prewarm_noise(const CedarSession *s,
                                    const char *edit_json,
                                    uint32_t max_side,
                                    int32_t crop,
                                    int32_t *out_computed,
                                    char **err);

// Histograma del revelado, en JSON. Proceso 1: RGB exacto a resolución completa y L* sobre la vista reducida. Proceso
// 2: el de la última vista de ese documento, o el de un render de 1024 px, en Display P3 (DT021).
int32_t cedar_session_histogram_json(const CedarSession *s,
                                     const char *edit_json,
                                     char **out_json,
                                     char **err);

// Lo que hay en el punto (`x`, `y`) de la vista de `edit_json` (de 0.2), de 0 a 1, en JSON (T086): `{"punto": {"srgb": [R, G, B] de 0
// a 255, "lab": [L*, a*, b*], "vector": [x, y] en el dibujo del vectorscopio}, "densidad": …}`. `densidad` es `null` si no es un
// negativo o no se sabe cuál es la base de su película; si no, `{"sobre_base": [R, G, B], "sin_imagen", "elegida"}`. Si la vista de ese
// documento no se está enseñando, o lleva marcas pintadas encima, `CEDAR_ERR_INVALID_EDIT` y el motivo.
int32_t cedar_session_read_point_json(const CedarSession *s,
                                      const char *edit_json,
                                      double x,
                                      double y,
                                      char **out_json,
                                      char **err);

// El dibujo de un medidor de `edit_json` (de 0.2), a 8 bits en sRGB (T086): la forma de onda de los tres canales, uno al lado de
// otro, o el vectorscopio (`kind`: `CEDAR_SCOPE_*`). Sale de la última vista de ese documento, o de un render de 1024 px. Sin
// marcas: dónde van lo dice [`cedar_scope_guides_json`].
int32_t cedar_session_scope(const CedarSession *s,
                            const char *edit_json,
                            uint32_t kind,
                            CedarImageBuffer *out_buffer,
                            char **err);

// El histograma de `edit_json` (de 0.2) en L*a*b* (T095), en JSON: `{"l": [101], "a": [256], "b": [256], "total"}`, una casilla por
// unidad, y el 0 de a* y b* en la 128. De la misma vista que los medidores de [`cedar_session_scope`].
int32_t cedar_session_lab_histogram_json(const CedarSession *s,
                                         const char *edit_json,
                                         char **out_json,
                                         char **err);

// Las marcas de los dibujos de [`cedar_session_scope`], en JSON (T086): `{"colores": [{"nombre", "en": [x, y]}], "piel", "canales"}`, en
// partes del dibujo desde arriba a la izquierda. `colores` son las seis barras en el vectorscopio; `piel`, la línea de la piel; y
// `canales`, dónde empieza y acaba cada canal de la forma de onda.
int32_t cedar_scope_guides_json(char **out_json,
                                char **err);

// Con qué y cómo se hizo la foto, en JSON (T086): cámara, objetivo, focal, exposición, f, ISO, fecha, autor… con `null` en lo que el
// fichero no dice. `ubicacion` sólo dice si el fichero la lleva, no dónde es. En una película son los de la copia, salvo lo que se
// haya escrito a mano: `info_json` son esos datos (los de `info` en `cedar_export_batch`), o NULL.
int32_t cedar_session_shot_json(const CedarSession *s,
                                const char *info_json,
                                char **out_json,
                                char **err);

// Exporta a resolución completa sin convertir: el proceso 1, con el perfil de la imagen; el 2, en el espacio asignado
// al original, o en su espacio estándar si lo es, o en Display P3, con su perfil (DT021, DT025). `format`:
// `CEDAR_EXPORT_*`; `quality` sólo para JPEG (1–100). Nunca escribe sobre el original. El informe (ruta, bytes, huella,
// dimensiones, perfil, y los metadatos del original que lleva y los que no, `metadata` y `metadata_notes`; DT026) sale en
// JSON. Es `cedar_session_export_in` sin espacio.
int32_t cedar_session_export(const CedarSession *s,
                             const char *edit_json,
                             const char *dest_path,
                             uint32_t format,
                             uint32_t quality,
                             const CedarCancel *cancel,
                             char **out_report_json,
                             char **err);

// Exporta como `cedar_session_export_in` con las opciones de salida de `options_json` (I13.4): `{"resize": {"mode":
// "longEdge", "value": 2048, "height": 2048, "dontEnlarge": true}, "sharpen": "none|screen|matte|glossy",
// "sharpenAmount": "low|standard|high", "metadata": "all|allExceptCamera|copyright|none", "removeLocation": false}`, los
// nombres de Lightcraft; lo que falte, por defecto (a resolución completa, sin enfocar y con todos los metadatos). NULL es
// `cedar_session_export_in`. Unas opciones que no se entienden dan `CEDAR_ERR_INVALID_ARGUMENT`; tamaño o enfoque con un
// documento de 0.1, `CEDAR_ERR_INVALID_EDIT` (la política de metadatos sí vale con él).
int32_t cedar_session_export_with(const CedarSession *s,
                                  const char *edit_json,
                                  const char *dest_path,
                                  uint32_t format,
                                  uint32_t quality,
                                  const char *space,
                                  const char *options_json,
                                  const CedarCancel *cancel,
                                  char **out_report_json,
                                  char **err);

// Exporta como `cedar_session_export` y, si `space` es el id de un espacio (`cedar_color_spaces_json`), **convierte** a
// él: los mismos colores con otros números (I12, DT025). NULL o "" no convierte. Un id desconocido da
// `CEDAR_ERR_INVALID_ARGUMENT`; pedir un espacio con un documento de 0.1, `CEDAR_ERR_INVALID_EDIT` (el proceso 1 no
// convierte).
int32_t cedar_session_export_in(const CedarSession *s,
                                const char *edit_json,
                                const char *dest_path,
                                uint32_t format,
                                uint32_t quality,
                                const char *space,
                                const CedarCancel *cancel,
                                char **out_report_json,
                                char **err);

// Exporta con una receta de exportación (I13.4, X4, DT038): `recipe_json` son sus parámetros, con los nombres de
// `app.export` de Lightcraft (los de una receta de `{"op":"builtin_export_recipes"}` o de `{"op":"export_recipes"}` de la
// biblioteca), y de ahí salen el formato, el espacio y las opciones. Una receta que no es JSON da
// `CEDAR_ERR_INVALID_ARGUMENT`; una que el motor no admite, `CEDAR_ERR_INVALID_EDIT` con el motivo.
int32_t cedar_session_export_recipe(const CedarSession *s,
                                    const char *edit_json,
                                    const char *dest_path,
                                    const char *recipe_json,
                                    const CedarCancel *cancel,
                                    char **out_report_json,
                                    char **err);

// Los parámetros de una receta de exportación en su forma completa (I13.4, X6): leídos como los lee el motor (DT038) y
// escritos con todo explícito, como los guarda la biblioteca. Es la forma que edita la hoja de exportar de la app: las de
// fábrica vienen con lo mínimo (`{"format": "jpeg", "quality": 85, …}`). Una receta que no es JSON da
// `CEDAR_ERR_INVALID_ARGUMENT`; una que el motor no admite, `CEDAR_ERR_INVALID_EDIT` con el motivo.
int32_t cedar_export_recipe_complete(const char *recipe_json,
                                     char **out_json,
                                     char **err);

// Abre (o crea y migra) una biblioteca SQLite.
int32_t cedar_library_open(const char *path, CedarLibrary **out_library, char **err);

// Lo que se le pide a una biblioteca **sin abrirla** (`cedar_library::copias`, T090): sus copias, la de hoy, recuperar una o
// empezar de nuevo. Recuperar y empezar de nuevo, con la biblioteca cerrada. La respuesta, en JSON.
int32_t cedar_library_file_request(const char *path,
                                   const char *request_json,
                                   char **out_response_json,
                                   char **err);

void cedar_library_free(CedarLibrary *l);

// Importa la imagen de una sesión como fotograma (por referencia: ruta, tamaño y huella), en el carrete `roll_id` o
// suelto si `roll_id <= 0`. Devuelve el fotograma en JSON. Si la ruta ya estaba, devuelve su fotograma.
int32_t cedar_library_import(const CedarLibrary *l,
                             const CedarSession *s,
                             int64_t roll_id,
                             char **out_frame_json,
                             char **err);

// Cualquier otra operación de la biblioteca, pedida en JSON (`cedar_library::Request`, DT019): carretes, fotogramas,
// versiones, recetas. La respuesta, en JSON (`null` si la operación no devuelve nada).
int32_t cedar_library_request(const CedarLibrary *l,
                              const char *request_json,
                              char **out_response_json,
                              char **err);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus

#endif  /* CEDAR_BRIDGE_H */
