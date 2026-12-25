# Código de terceros

Lo que CedarLabs enlaza y no es suyo, con su licencia. Los avisos y licencias de Lightcraft y craft-libs van tal cual en
`third_party/` (la Apache-2.0 pide redistribuir el `NOTICE`). La app lleva dentro el texto de cada licencia y cada aviso de lo
que enlaza (`Contents/Resources/LICENSES.txt`, lo junta `scripts/licencias.py --textos`).

## Lightcraft (el revelado, DT020)

- [storytold/lightcraft](https://github.com/storytold/lightcraft), fijado a `3fce8cc399e982319f362c7d819221fd1b379562` (su versión 0.24.0).
  Copyright (c) 2026 ArtCraft Team and the LightCraft contributors. MIT o Apache-2.0, a elección
  (`third_party/lightcraft/`).
- Crates que se enlazan: `lightcraft-color`, `-develop`, `-film`, `-geom`, `-inpaint`, `-meta`, `-pipeline`, `-raster` y `-raw`;
  desde I13.6 (DT051), `-gpu` (la tubería en wgpu sobre Metal), que trae `-faces` (sólo código: carga un `.onnx` de una ruta
  cuando se le pide, no lleva pesos, y CedarLabs no lo llama).
  **`lightcraft-gpu` va como copia modificada** (I13.6, T038, DT059) en `engine/vendor/lightcraft-gpu/`: su `src/` de la rev
  fijada más `CEDARLABS.patch` (el modelo de ruido calculado antes, la difusión de la reducción de ruido de color en un
  pase, lo pintado con el pincel guardado entre vistas, el rango de color y el color por punto sin el grano, y las fotos ya reveladas como salían: T073, DT128), con sus licencias y su `NOTICE`; los cambios llevan en el código «CedarLabs» y su tarea y están descritos en su
  `ORIGEN.md` (Apache-2.0 §4b). `scripts/comprobar_vendor.sh` comprueba que la copia sea eso y nada más.
  Igual, con sus licencias, su `ORIGEN.md` y su parche: **`lightcraft-pipeline`** (T072, DT101: un rango de color mide también
  la foto sin el grano; T073, DT128: las fotos ya reveladas, como salían) en `engine/vendor/lightcraft-pipeline/`.
  Sólo en las pruebas (no entra en la app): `lightcraft-scenes`, sus escenas sintéticas, como entrada idéntica al bit para
  juzgar el «Auto» y la perspectiva (I13.5, G4, DT048).
  Según su `NOTICE`, `lightcraft-raw` lleva matrices de color de cámara derivadas de
  [rawtoaces-data](https://github.com/AcademySoftwareFoundation/rawtoaces-data) (Apache-2.0) y de las funciones de
  igualación CIE 1931 (CC-BY-4.0), y `lightcraft-inpaint` porta código de [PhotoCraft](https://github.com/storytold/photocraft)
  (MIT o Apache-2.0).
- Portado como código y datos (T047): el lector de tablas de Lua de `crates/engine/src/preset_import.rs` y las equivalencias
  `crs:` de `crates/engine/src/crs.rs`, en `engine/crates/cedar-develop/src/lightroom/`.
- Portado como datos (no se enlaza su crate `engine`): los 41 presets de fábrica de `crates/engine/src/presets.rs`
  (`builtin()`), tal cual, en `engine/crates/cedar-develop/src/presets.rs` (I13.2, DT032); un test los compara con el código
  de la rev fijada.
- Portado como código (T067, DT091): el orden y las cuentas de `load_bytes_now` (`crates/engine/src/files/load.rs`) y su
  reconstrucción de las luces quemadas, en `engine/crates/cedar-develop/src/raw.rs`, sobre su `lightcraft-raw` y su
  `lightcraft-color`, que se enlazan.
- Portado como código (I13.4, DT037): `Resize` de `crates/engine/src/export/options.rs` y el enfoque de salida
  (`output_sharpen`, de `crates/engine/src/export/encoding.rs`), en `engine/crates/cedar-develop/src/salida.rs`, con su
  atribución; lo juzga una tabla escrita por el propio Lightcraft (`engine/herramientas/oraculo_lightcraft`, una herramienta de
  desarrollo que sí enlaza su crate `engine` y no va en la app).
- Portado como código (I13.4, X4, DT038): la lectura de los parámetros de `app.export` (`validate` y `resize_from_json` de
  `crates/engine/src/export/params.rs`, `RightsOverride` de `options.rs`) y los parámetros de 6 de sus 8 recetas de fábrica
  (`builtin_presets()`), en `engine/crates/cedar-develop/src/receta.rs`; los juzga otra tabla del mismo oráculo
  (`engine/fixtures/oraculo_recetas.json`).
- Portado como código (I13.4, X5, DT039): la cola de exportación por lotes (`crates/engine/src/export/batch.rs`), el
  `Placer` de `place.rs` (nombres únicos dentro del lote y en disco, nunca sobre un original) y `file_name_for` de
  `params.rs`, en `engine/crates/cedar-develop/src/lote.rs`, con su atribución; los nombres los juzga una tabla del mismo
  oráculo (`engine/fixtures/oraculo_nombres.json`), para la que el oráculo enlaza también `lightcraft-catalog` (MIT o
  Apache-2.0, como el resto; sólo en esa herramienta de desarrollo).
- Portado como código (I13.5, G1, DT044): las órdenes de recorte, giro y volteo de `crates/engine/src/cmd.rs` y lo que su
  `Session` hace al guardar (`fit_constrained_crop` y `develop_op`, de `crates/engine/src/lib.rs`), en
  `engine/crates/cedar-develop/src/recorte.rs`, con su atribución; los juzga una tabla del mismo oráculo
  (`engine/fixtures/oraculo_recorte.json`), para la que el oráculo enlaza también `lightcraft-develop`.
- Portado como código (I13.5, G2, DT045): las guías de composición de `crates/ui-egui/src/panels/crop_overlay.rs`, en
  `engine/crates/cedar-develop/src/guias.rs`, con su atribución; ese fichero va copiado tal cual en
  `engine/fixtures/lightcraft/crop_overlay.rs` para que los tests lo comparen (no entra en la app).
- Portado como código (I13.5, G3, DT046): la herramienta de recorte de `crates/ui-egui/src/panels/detail/crop.rs` en su
  estilo por defecto (`crop_overlay`, `CropView::begin` y `drag`, `to_straight`, `shortest_arc`, `display_angle`,
  `crop_overlay_centre`) y el nombre de la proporción de `crates/ui-egui/src/panels/right/crop.rs` (`aspect_label`): el
  cuadro y el puntero en `engine/crates/cedar-develop/src/recorte.rs`; las asas, la pulsación, el giro y el nombre en
  `app/Sources/CedarKit/Modelos.swift`; el gesto en `app/Sources/CedarLabs/ModeloRecorte.swift`; el dibujo en
  `app/Sources/CedarLabs/Visor.swift`. Con su atribución en cada sitio.
- No se enlaza `lightcraft-segment`, que es sólo Apache-2.0 y es el que usa el modelo SAM 3. Tampoco ningún peso de IA ni la
  marca ArtCraft, que no son de código abierto.

## craft-libs (dependencia de Lightcraft)

- [storytold/craft-libs](https://github.com/storytold/craft-libs), a `b2d2a1e948c43d95aa769d4f0a06fe6b869edc39`.
  Copyright (c) 2026 ArtCraft Team and the craft-libs contributors. MIT o Apache-2.0, a elección
  (`third_party/craft-libs/`).
- Su puente DWG opcional (`craft-dwg`, MPL-2.0) no entra en el árbol.
- `craft-naming` (las plantillas de nombre, I13.4, X8, DT042) se enlaza en la rev que fija Lightcraft para él,
  `5f82a8131760d1ba737aa519436e14e346518ec3`: las mismas licencias (`LICENSE-MIT` y `LICENSE-APACHE` iguales byte a byte a las
  de `third_party/craft-libs/`), sin más dependencia que `serde`, y su `NOTICE` no dice nada de él. Su `file_name_for` y su
  `subfolder_for` de Lightcraft (`crates/engine/src/export/params.rs` y `batch.rs`) van portados en
  `engine/crates/cedar-develop/src/nombres.rs`, con su atribución.

## El driver del V100 (T044)

La app lleva dentro el programa `cedar-v100`, de [CedarScan](https://github.com/cedarcreeks/CedarScan) (MIT, del mismo autor). Enlaza `objc2`, `objc2-encode` y `objc2-foundation` (MIT) y
`bitflags` (MIT o Apache-2.0). No lleva nada de Epson: el firmware del escáner sale de su driver, que tiene que estar instalado.

## La cámara (T059)

La ventana de las fotos de la cámara es [Fujilink](https://github.com/cedarcreeks/Fujilink) (MIT, del mismo autor). Cómo se habla
con la cámara se aprendió de [fujikit](https://github.com/maam00/fujikit), [libfuji](https://github.com/petabyt/libfuji),
[fuji-bridge](https://github.com/Th0rgal/fuji-bridge) y [FujiLink para Android](https://github.com/clearmingxi/FujiLink), todos MIT; no
lleva ningún fichero suyo.

## Las fotos de muestra (T055)

`app/Resources/muestras/`, dentro de la app. De [StockSnap](https://stocksnap.io/license), con licencia [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) (mirada en la página de cada una el 22-dic-2026), encontradas con Openverse y bajadas a 960 px de ancho, sin tocar. CC0 no pide citar al autor; se cita igual.
Cubre los derechos de autor, no la imagen de quien sale: son para enseñar un ajuste de color, no para anunciar nada.

| fichero | foto | autor |
|---|---|---|
| `retrato_sol.jpg` | [W6GFOSFAXA](https://stocksnap.io/photo/smiling-woman-W6GFOSFAXA) | Matt Moloney |
| `retrato_interior.jpg` | [IVZBYWKEFM](https://stocksnap.io/photo/business-man-IVZBYWKEFM) | Direct Media |
| `paisaje.jpg` | [3CWQIJYYGY](https://stocksnap.io/photo/mountain-lake-3CWQIJYYGY) | Bonnie Moreland |
| `mercado.jpg` | [AA39511B59](https://stocksnap.io/photo/fruits-vegetables-AA39511B59) | Leeroy |
| `fachada.jpg` | [RL53N62KXV](https://stocksnap.io/photo/house-home-RL53N62KXV) | Samuel Zeller |
| `noche.jpg` | [1ZJSU7ORAZ](https://stocksnap.io/photo/shibuyacrossing-tokyo-1ZJSU7ORAZ) | Negative Space |

## crates.io

Recuento del 15-dic-2026: 144 crates enlazados en la biblioteca de la app (`cedar-bridge`, sólo dependencias normales);
145 desde el 18-dic, con `craft-naming` (MIT o Apache-2.0); 231 desde el 20-dic, con `lightcraft-gpu` y wgpu (tabla
recontada ese día, con los de git). Todos tienen licencias permisivas:

| licencia | crates |
|---|---|
| MIT o Apache-2.0 (en sus distintas grafías) | 169 |
| MIT | 23 |
| BSD-3-Clause, o con MIT o Apache-2.0 como alternativa | 10 |
| con Zlib, Unlicense, 0BSD o BSD-2-Clause como alternativa | 20 |
| Zlib | 2 |
| (MIT o Apache-2.0) y además IJG, BSD-3-Clause o Unicode-3.0 | 4 |
| Apache-2.0 sola (`codespan-reporting` y `spirv`, de wgpu; sin `NOTICE`, mirado el 20-dic) | 2 |
| ISC (`libloading`, de wgpu) | 1 |

Se rehace con `python3 scripts/licencias.py`, que recorre las dependencias normales de `cedar-bridge` en `cargo metadata` y
avisa de cualquier licencia fuera de la lista permitida. Una dependencia nueva se justifica en su `Cargo.toml` (§33).
