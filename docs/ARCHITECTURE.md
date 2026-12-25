# ARCHITECTURE

Cómo está hecho CedarLabs. El porqué de cada pieza, en `docs/DECISIONS.md` (DTnnn); la frontera Swift/Rust, en
`docs/FFI_CONTRACT.md`.

## Capas

```
app/ (Swift)          CedarLabs (la app: Studio, Darkroom, visor, inspector)   CedarDesignSystem   CedarChecks
                        │ CedarKit: envoltorio seguro y asíncrono (actor por imagen, generación, cancelación)
                        │ CCedarBridge: la cabecera C
──────────── C ABI ─────┼────────────────────────────────────────────────────────────────────────────────────────
engine/ (Rust)        cedar-bridge (staticlib: punteros opacos, códigos de error, sin pánicos)
                        ├── cedar-engine   imagen · icc · edit · tone · proxy · histogram · codec · metadata · pipeline
                        ├── cedar-library  SQLite: fotos, huellas, documentos de edición
                        └── cedar-scanner  las pruebas del driver del V100 (`cedar-v100`, público, en CedarScan) contra las capturas
```

El motor no sabe nada de la interfaz (§15.5): se prueba entero con `cargo test`.

## La tubería (§8.3, §17)

Orden de 0.1, de los trece pasos de §8.3 los que existen ya:

| paso de §8.3 | nodo | qué hace |
|---|---|---|
| 1 decodificación | `decode` | TIFF 8/16, JPEG, PNG por la firma; alfa descartado y dicho. El RAW de una cámara lo lee antes `cedar_develop::raw` (DT091) |
| 2 validación de metadatos | `decode` | dimensiones, canales, búfer; orientación TIFF avisada |
| 3 espacio de color | `decode` (`icc`) | perfil incrustado (matriz/TRC o gris/TRC) o sRGB **asignado** y dicho (DT004) |
| 5 linealización | `tone_lut` | con la curva del propio perfil, nunca suponiendo lineal |
| 9 ajustes tonales | `tone_lut` | exposición y contraste en lineal (DT005) |
| 12 transformación de visualización | ColorSync | el `CGImage` va etiquetado con el perfil de la imagen |
| 13 exportación | `codec` (`metadata`) | TIFF 8/16 o JPEG con el mismo perfil incrustado; desde I12, la resolución del original y el EXIF y el XMP que prepara `cedar-develop` con el `meta` de Lightcraft (DT026) |

Los pasos 4 (normalización instrumental), 6 (base), 7 (interpretación), 8 (conversión cromática), 10 (locales) y 11
(restauración) llegan en 0.2–0.5. **Por qué este orden**: la interpretación (6–8) trabaja sobre la luz que pasó por la
película, así que va tras linealizar y antes de cualquier ajuste creativo; los ajustes tonales globales van antes que los
locales porque las máscaras se definen sobre la imagen ya interpretada; la restauración va al final de lo creativo porque
corrige defectos de la imagen que se ve, y la transformación de visualización es lo último porque no forma parte del
resultado.

Grafo y caché: cada nodo declara entradas, versión, parámetros, coste, memoria, dispositivo, paralelismo y caché
(`pipeline::GRAPH`). La clave de un resultado es el hash de su tipo, su versión, sus parámetros y las claves de sus entradas:
cambiar el contraste rehace sólo la tabla (~2,5 ms); la decodificación, la vista reducida y la cuenta del histograma siguen
en caché. La caché tiene presupuesto (512 MB por sesión) y expulsa lo menos usado; lo que no cabe no se guarda.

Vista previa y final (§17.5): la misma tabla sobre la vista reducida (promediada en luz lineal) o sobre el original; sólo
difieren por el remuestreo. Procesamiento por bandas de 32 filas en paralelo (Rayon), con la cancelación comprobada entre
bandas. Las operaciones punto a punto no necesitan teselas con solape; llegarán con los filtros locales (0.4).
Exportar por lotes (I13.4, X5, DT039): hasta núcleos / 4 fotos (de 1 a 4) se revelan y codifican a la vez, cada una con
sus bandas en Rayon, y un solo hilo les da nombre y las escribe en el orden del lote (`cedar-develop::lote`).

## Color (§25)

- Sin conversión de primarios en 0.1: cada imagen se procesa en **su** codificación y sale etiquetada con **su** perfil.
- Sin perfil: sRGB asignado (o curva sRGB para gris), con aviso visible en la interfaz y en `ImageInfo.notes`.
- Perfiles de tablas (A2B0 sin matriz/TRC), curvas decrecientes y perfiles de otro número de canales: error explícito.
- El perfil sRGB que se asigna lo genera el motor (ICC v4.3, determinista byte a byte).

## Memoria (§21)

| qué | quién lo crea | quién lo libera | vida |
|---|---|---|---|
| imagen decodificada | `Session::open` | la sesión | la de la sesión |
| vista reducida, tablas, cuentas | la caché de la sesión | expulsión LRU o fin de sesión | según presupuesto |
| búfer de un render | el motor | quien lo recibe (en Swift, el `CGDataProvider` al soltar el `CGImage`) | la del `CGImage` |

Una imagen de 12 MP en 16 bits ocupa 72 MB decodificada; su vista de 2.000 px, 18 MB; una tabla 16 → 16, 590 KB.

## Concurrencia (§22, DT009)

Rust: Rayon para el cálculo, sin runtime asíncrono; la sesión es `Sync` (la caché va con `Mutex` y se calcula fuera del
candado). Swift: un actor por imagen abierta, número de generación por petición (lo viejo no pisa lo nuevo) y cancelación
cooperativa.

## Persistencia (§26, DT007)

SQLite en Rust (`cedar-library`), con migraciones por `PRAGMA user_version`. Guarda la ruta, el tamaño y la huella SHA-256
de cada original y su documento de edición actual. Carretes, fotogramas, escaneos, versiones y recetas (§26.2–26.7) llegan
en 0.2.

## La app (I6)

- **CedarKit** envuelve la frontera C:
  - `SesionMotor` crea cada `CGImage` **sobre los píxeles del motor, sin copiarlos**. El `CGDataProvider` libera el búfer
    al soltar la imagen, y un contador lo vigila.
  - El espacio de color es el perfil del fichero, y ColorSync hace la conversión a la pantalla.
  - `Revelador` es un actor por imagen: cada petición lleva una generación y cancela la anterior en el motor, y un
    resultado viejo no se entrega.
  - `BibliotecaMotor` es la biblioteca SQLite.
- **Modelo**: un `@Observable` del hilo principal. Deslizar previsualiza sin registrar; soltar registra un paso de deshacer
  y guarda en la biblioteca. La vista se revela a 2.560 px como mucho y, al acercarse más allá, a resolución completa.
- **Visor**: `NSScrollView` con aumento, donde el 100 % es un píxel de la imagen por píxel de la pantalla. La comparación son
  dos imágenes en el mismo documento, así que zoom y desplazamiento van juntos por construcción.
- **Guion** (`--guion`): la app conducida de punta a punta para verificarla (DT017).

## Escáner (§14, DT013)

El driver propio del V100 (T040, DT068) es el crate público `cedar-v100`, en `driver/` de CedarScan (DT071). Por capas: `mac` (el USB, con
`IOUSBHost`), `v100` (la conversación), y lo que decide sin tocar el aparato: `area`, `electrical`, `exposure`, `glass`, `calibration` e
`image`; encima, `request` (ppp y milímetros, DT069), `tiff` y el programa `cedar-v100` (DT070). `cedar-scanner`, aquí, lee las capturas del
driver de Epson (`captura`) y las reproduce (`grabacion`) para juzgarlo. La app lleva el programa junto a su
ejecutable (`scripts/empaquetar.sh`) y la ventana de CedarScan lo ofrece; por defecto, el de Epson (DT063, DT073).
