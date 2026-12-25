# PERFORMANCE

Benchmarks, perfiles y decisiones de optimización (spec §28). Ninguna optimización sin medida (regla 33); cada cifra, con
sus condiciones (§28.2). Los objetivos de §28.3 son objetivos, no resultados.

## Condiciones de la medida del 15-dic-2026

| | |
|---|---|
| Máquina | Apple M5, 4 núcleos de rendimiento + 6 de eficiencia, 16 GB, **enchufado** (`pmset`: «AC Power») |
| Sistema | macOS 27.0.1 (26A434) |
| Compilador | rustc 1.100.1, perfil `bench` de cargo (opt-level 3, sin LTO, sin `target-cpu`) |
| Herramienta | Criterion 0.8.2, 10 muestras, 4–5 s de medida, 3 s de calentamiento |
| Datos | sintéticos: degradado con ruido, RGB 16 bits; 12 MP = 4.000 × 3.000; 1 MP = 1.000 × 1.000 |
| Estado | caché del grafo sin intervenir (se mide la función, no la sesión) |
| Orden | `cargo bench --bench motor` en `engine/` |

## Resultados (mediana de Criterion)

| qué | tamaño | tiempo | rendimiento |
|---|---|---|---|
| referencia `f64` por píxel (decodificar → operar → codificar) | 1 MP | 82,8 ms | 12 M muestras/s |
| tabla de tono, secuencial | 1 MP | 1,77 ms | 566 M/s |
| tabla de tono, secuencial, salida 16 bits | 12 MP | 15,5 ms | 776 M/s |
| tabla de tono, paralela (Rayon), salida 16 bits | 12 MP | 3,64 ms | 3,30 G/s |
| tabla de tono, paralela, salida 8 bits | 12 MP | 3,46 ms | 3,47 G/s |
| ídem con la marca de recorte | 12 MP | 5,86 ms | 2,05 G/s |
| tabla de tono, paralela, 8 bits, vista de 2.000 × 1.500 | 3 MP | 1,02 ms | |
| construir la tabla 16 → 16 bits (3 × 65.536 entradas) | — | 2,53 ms | |
| construir la tabla 16 → 8 bits | — | 1,01 ms | |
| vista reducida 12 MP → 2.000 × 1.500 (promedio en lineal) | 12 MP | 45,5 ms | una vez por sesión y tamaño |
| cuenta de origen del histograma | 12 MP | 12,4 ms | una vez por sesión |

## Decisiones que salen de aquí

- **La tabla (DT006) queda**: 47 veces más rápida que la referencia en un núcleo, y exacta (los tests la comparan con una
  inversa analítica independiente).
- **Paralelizar la aplicación de la tabla paga 4,3×** con 10 núcleos (15,5 → 3,6 ms): está limitada por memoria, no por
  cálculo. No se toca más: SIMD o Metal no tienen margen que justifique su complejidad (reglas 27 y 33). Se reconsidera
  si aparecen operaciones que no son punto a punto (0.4+).
- **Un cambio de deslizador cuesta en el motor ~5 ms** (tabla 2,5 + aplicación sobre la vista 1 + histograma ~1–2): cabe en
  un fotograma de 60 Hz (16,7 ms). Lo que falta medir es el resto de la cadena en la app (crear el `CGImage`, subirlo a la
  GPU, pintar): pendiente de I6/I7.

## La app (release, 15-dic-2026)

`scripts/verificar_app.sh` sobre un TIFF de 16 bits y 12 MP (4240 × 2832) y un JPEG de 4096 × 2160:

| medida | valor |
|---|---|
| abrir el TIFF de 12 MP hasta verlo | 0,19–0,22 s |
| deslizar la exposición (20 pasos), deslizador → `CGImage` nuevo en el modelo | p50 20 ms · p95 22 ms (vista de 2120 px) |
| hueco máximo del hilo principal mientras se desliza (latido de 5 ms) | 21 ms |
| 100 %: llega la resolución completa | 31–34 ms |
| exportar TIFF 16 de 12 MP | 1,5 s |
| huella de memoria con el TIFF abierto (`leaks`) | 702 MB, pico 806 MB |

Los ~20 ms del deslizador son 4 veces lo que cuesta el motor (~5 ms). Lo demás es la cola del actor, el salto entre hilos y
SwiftUI, sin perfilar. Caben en 60 Hz, pero no en 120 Hz (8,3 ms). La memoria se explica sobre todo por el presupuesto de
caché de la sesión (512 MB), aunque el desglose no está medido (T008).

## El revelado del proceso 2 (motor, release, 15-dic-2026)

`cargo run --release -p cedar-develop --example banco [lado]`: TIFF RGB sintético de 16 bits y 4240 × 2832 (12 MP), por la
sesión de CedarLabs (entrada, Lightcraft, Display P3 y RGBX), 20 pasos por deslizador.

| medida | vista de 2560 px (la de la app) | vista de 1600 px |
|---|---|---|
| al espacio de trabajo, una vez por sesión | 10 ms | 9 ms |
| primera vista | 84 ms | 51 ms |
| exposición, p95 | 44,7 ms | 17,6 ms |
| contraste, p95 | 43,9 ms | 18,6 ms |
| sombras, p95 | 49,9 ms | 19,3 ms |
| altas luces, p95 | 51,3 ms | 20,4 ms |
| saturación, p95 | 62,5 ms | 25,5 ms |
| claridad, p95 | 53,9 ms | 21,9 ms |
| histograma tras cada render | 0,00 ms (el de la vista) | 0,00 ms |
| histograma de un documento sin vista | 15 ms | 16 ms |
| exportar TIFF 16 completo | 1,06 s | 1,06 s |

**A8 no cabe a 2560 px** (33 ms): la vista de la app tendrá que revelar a ≤ 1600 px mientras se arrastra y a su tamaño al
soltar (I13). La calidad «borrador» de Lightcraft no ayuda (medido: saturación a 2120 px, 37,6 ms frente a 39,1). Lo que
manda es el número de píxeles. En la app falta medirlo con el guion (T012).

**Con la marca de recorte (I13.2, D2, 17-dic)**, `banco [lado] marca`, misma imagen, p95 sin marca → con marca:

| | 2560 px | 1600 px |
|---|---|---|
| exposición | 41,7 → 50,4 ms | 17,0 → 23,9 ms |
| contraste | 39,7 → 47,6 ms | 16,1 → 23,0 ms |
| saturación | 60,7 → 70,7 ms | 24,8 → 31,7 ms |
| claridad | 50,9 → 59,7 ms | 20,6 → 28,8 ms |

La marca cuesta 7–10 ms por paso; a 1600 px el peor (saturación) queda en 31,7 ms, dentro de A8 sin margen. No está
perfilado qué parte es: lo previsible es el recorrido del original a tamaño completo (12 MP) para los códigos del origen,
que no dependen del revelado y se podrían guardar por tamaño de vista (T019).

**Con la foto girada (I13.5, G5, 20-dic)**, `banco 2120 [marca] giro` (3°, que lleva la marca por el camino con geometría),
una pasada cada uno, p50 (p95):

| | sin girar, con marca | girada, sin marca | girada, con marca |
|---|---|---|---|
| exposición | 57,6 (76,7) ms | 39,2 (41,3) ms | 107,5 (200,9) ms |
| contraste | 48,0 (52,3) ms | 36,9 (38,8) ms | 63,9 (124,4) ms |
| saturación | 78,4 (93,0) ms | 57,7 (60,6) ms | 83,8 (90,0) ms |

Girada, la marca cuesta de 26 a 68 ms de mediana por paso: cada vista lleva los 12 MP del original por el `Frame`. Lo del
original sólo depende de la geometría y del tamaño de la vista, y se puede guardar (T035, para I13.6). Las de esta tabla no
se comparan con las del 17-dic (otro tamaño de vista y otra sesión), sólo entre sí.

## La fluidez con 12 MP, en la app (I13.6, 20-dic-2026)

Condiciones: la misma máquina, enchufada, macOS 27.0.1; la foto sintética de 12 MP del banco (`banco escribir`, 4.240 ×
2.832, RGB 16 bits); la vista de 2.560 px de lado mayor (`ladoVista`); release. La app, por el guion (`fluidez_a8`): cada
deslizador del inspector (120), 10 pasos hasta medio camino de su extremo; la latencia, de que el deslizador cambia el
documento a que la imagen está en el modelo; «p95» de 10 pasos es el peor de los 10. Las del banco, con
`cargo run --release -p cedar-develop --example banco_gpu -- 2560 [control=ID:DESDE:PASO]` (20 pasos).

**El motor, la CPU contra la GPU de Lightcraft** (mediana y p95 por paso; la diferencia, de la imagen de 8 bits):

| control | CPU | GPU | diferencia media / máxima |
|---|---|---|---|
| exposición | 31,5 (33,4) ms | 8,9 (9,5) ms | 0,000 / 1 |
| contraste | 30,9 ms | 8,7 ms | 0,000 / 1 |
| saturación | 51,6 ms | 9,7 ms | 0,000 / 1 |
| claridad | 42,4 ms | 8,7 ms | 0,000 / 1 |
| mezcla, rojo, saturación | 84,2 ms | 12,9 ms | 0,000 / 1 |
| curva, sombras | 93,3 ms | 12,2 ms | 0,000 / 1 |
| ruido de color | 99,3 (123,5) ms | 55,1 (59,6) ms | 0,000 / 1 |
| grano | 450,5 ms | 12,9 (14,7) ms | 0,000 / 1 |
| distorsión | 51,6 ms | 19,6 ms | 0,000 / 1 |
| perfil, cantidad | 30,9 ms | 7,1 ms | 0,000 / 1 |

La primera vista por la GPU crea el dispositivo (408 ms la primera vez en el proceso, 59 ms después). Por la sesión entera
(`banco … gpu maraton`: los 120 deslizadores × 11 vistas con su histograma), 1.320 vistas en 16,8 s, sin frenarse (el
testigo, 10 pasos de exposición, 11,3 ms al empezar y 11,4 al acabar).

**La app, paso a paso** (mediana de las 120 medianas, y cuántos deslizadores pasan de 33 ms en su peor paso):

| | latencia p50 | motor p50 | espera antes del motor | fuera de A8 |
|---|---|---|---|---|
| F1, por la CPU | 71,3 ms | — | — | 120 de 120 |
| F2, por la GPU (el histograma después de la vista) | 30,4 ms | 16,8 ms | 13,7 ms | 80 de 120 |
| F3, la petición en el acto | 17,3 ms | 17,0 ms | 0,0 ms | 5 de 120 |
| F4, `EscalaArrastre` y la GPU preparada al arrancar | 17,7 ms | 17,4 ms | 0,0 ms | 6 de 120 |
| el histograma de la vista por tablas (T036, DT054) | 17,2 ms | 10,9 ms | 0,0 ms | 3 de 120 |
| los histogramas de las 4 últimas vistas (T036, DT054) | 16,4 ms | 10,3 ms | 0,0 ms | 1 de 120 |

Con el histograma por tablas, el motor de la app baja de 17,4 a 10,9 ms de mediana, pero la latencia no: ahora manda el hilo
principal, que redibuja el inspector tras cada cambio, y la vista lo espera al llegar (6,1 ms de mediana después del motor,
hasta 11). Los tres de fuera en esa corrida: el primer paso de la distorsión (41 ms, en el motor), el ruido de color, y el
grano con dos pasos de 71 ms dentro del motor que en las corridas anteriores no salieron. Esos pasos sueltos eran otro
revelado a la vez: el histograma de una vista que ya había pasado, que la sesión revelaba otra vez por la CPU. Guardando los
de las 4 últimas vistas, ningún paso lo tiene y queda fuera sólo el ruido de color (su primer arrastre, por el núcleo).

Lo que queda fuera tras F4 (T036): el ruido de color por su primer arrastre (cinco pasos a tamaño completo, 50–88 ms, antes de
que `EscalaArrastre` baje a 0,6: 33 → 21 ms), y cinco deslizadores con un solo paso justo por encima de 33 ms (33,5–41,5;
tres en el primer paso, que reconstruye las cachés de etapa). De F3 a F4 la mediana no cambia: los 114 restantes ya iban a
tamaño completo y siguen así.

**La foto, compuesta por la GPU (22-dic, DT066).** A8 sola, el Mac en el mismo estado; cada variante, dos corridas salvo las últimas:

| cómo llega la foto a la pantalla | fuera de A8 | peor p95 | peor espera del hilo principal |
|---|---|---|---|
| pintada con CoreGraphics (lo de antes) | 40 y 39 | 66,6 y 64,2 ms | 54,5 ms |
| la capa recibe el `CGImage` | 94 y 93 | 51,7 y 52,9 ms | — |
| la capa recibe un `IOSurface` (una corrida) | 0 | 29,0 ms | 18,1 ms |

Con eso quedaba un parón cada ~20 s, en el paso que tocara: 1 de 120 fuera en una corrida entera (35,9 ms) y 2 en otra de A8 sola
(40,8 ms). Era AppKit guardando el estado de las ventanas (21 muestras en una corrida; 0 en las dos medidas sin él, con la peor
espera en 15,9 y 16,4 ms). Con las dos cosas arregladas, tres corridas enteras seguidas del guion: **0 fuera en las tres**, peor p95
29,2, 26,9 y 30,2 ms, mediana 14,2–14,3 ms. Durante los 1.200 borradores hay 10–12 superficies vivas (24–35 MB), sin crecer.

**Las vistas con ⌥ (24-dic, T088, DT123).** 12 MP, vista de 2.120 px, GPU, mediana de un paso frente a la foto: exposición −26 %, negros −24 %, enfoque −22 %, ruido de −5 a −10 %, radio +22 %, detalle +24 % y enmascarar +29 % (3,7 → 4,7 ms). Con el bucle de Lightcraft en un solo núcleo, enmascarar tardaba 7,0 ms.

**Mover un deslizador rehacía los menús y el inspector (24-dic, T093, DT124).** A8 sola, el Mac quieto. La de ayer (`f85f952`) y la de hoy por turnos; el motor solo, sin la app, da 0,1–0,4 ms más que ayer:

| | pasadas | mediana de un paso | deslizadores de 120 fuera de A8 | peor p95 de cada pasada |
|---|---|---|---|---|
| ayer | 5 | 14,0–14,1 ms | 0 en las cinco | 25,9–27,2 ms |
| hoy, antes del arreglo | 4 | 16,7 ms | 4, 8, 4 y 6 | 34,4–38,4 ms |
| hoy, arreglada | 3 | 14,8–14,9 ms | 0, 0 y 1 | 29,2 · 28,9 · 37,9 ms |

**Lo que queda, sin causa conocida**: ese «1» es un solo paso de 1.200 (`geometry.scale`) en que la GPU tardó 36,7 ms, con 9 los de al lado y sin espera en la ventana. **Y el primer paso de un arrastre** espera 16,6 ms donde ayer 13,1: aparecen los dos botones de la cabecera de la sección (T083). Dejarlos siempre puestos lo baja unos 2 ms y sube los demás pasos 0,4: no compensa. Dibujarlos sin AppKit no lo baja.

**La vista no espera a su histograma (23-dic, T043, DT084).** A8 sola, la app de antes (`3673fb3`) y la nueva por turnos, el Mac quieto:

| | pasadas | con algún deslizador fuera de A8 | peor p95 de cada pasada | cuenta más larga dentro de la vista | motor p50 |
|---|---|---|---|---|---|
| el histograma, dentro de la vista | 4 | 1 (3 de 120) | 39,1 · 28,0 · 32,4 · 27,9 ms | 31,5 ms | 9,4–9,8 ms |
| después, cuando se pide | 5 | 0 | 27,7 · 26,7 · 31,2 · 27,3 · 27,8 ms | — | 8,3–8,4 ms |

La mediana de la latencia baja de 13,8–13,9 a 13,6–13,7 ms.

Lo que se aprendió por el camino, cada cosa medida:

- **El histograma pedido a la vez que la vista la frenaba**: llegaba antes, revelaba el suyo por la CPU y competía por los
  hilos (el grano por la GPU, de 13,5 a 76,9 ms por paso en el banco con `paralelo`). Pedido después, sale de la vista.
- **La espera de 13,7 ms antes del motor era del hilo principal**: la petición salía de una tarea suya, y tras cambiar el
  documento SwiftUI redibuja el inspector antes de atenderla. Con la petición en el acto, el motor trabaja mientras SwiftUI
  redibuja (DT052).
- **Con la sesión bloqueada y nadie delante, macOS frena la app (App Nap)**: el testigo pasó de 12,8 a 93,6 ms y de 17 a
  77 ms en dos corridas, a partir de ~1.000 vistas, y el hilo principal se paró 362–494 ms. Confirmado con cuatro corridas
  alternas, todas con la pantalla bloqueada: con el guion declarado trabajo de usuario (`beginActivity`), el testigo
  16,4 → 15,6 y 16,0 → 16,1 ms; sin declararlo, 16,9 → 74,9 y 16,9 → 83,4 ms. Desde entonces el guion lo declara (T036):
  quien arrastra un deslizador tiene la ventana delante, y App Nap no le toca.
- **`preparar_gpu` (el `warm_up` de Lightcraft)**: en el motor, el dispositivo queda listo en 18–39 ms en otro hilo y la
  primera vista después tarda 4,0–6,0 ms (12 corridas de `tests/gpu_preparada.rs`).
- **Crear los hilos de rayon con QoS «user-initiated»** (sospecha: que naciesen de una miniatura, con «utility»): en el banco,
  igual con un grupo nacido en un hilo «utility» (12,0 frente a 12,9 ms por la GPU; 40,0 frente a 39,7 por la CPU); no entró.

### El ruido de color con `lightcraft-gpu` parcheado (T038, DT059, 20-dic-2026)

`banco 2048 gpu sinhist control=detail.nrColor:5:5` (20 pasos del 5 al 100, sólo el motor, por la GPU, en Metal; macOS
27.3), dos corridas de cada configuración. `dospases` vuelve a la difusión de Lightcraft; `precalentar` calcula el modelo
de ruido tras la primera vista, como la app.

| borrador | configuración | primer paso | p50 | p95 |
|---|---|---|---|---|
| 2048 px | Lightcraft tal cual (`dospases`) | 64,5 / 64,6 ms | 30,7 ms | 33,9–34,1 ms |
| 2048 px | + modelo precalentado (`dospases precalentar`) | 32,6–32,7 ms | 30,6–31,8 ms | 34,1–34,4 ms |
| 2048 px | + difusión fusionada | 60,4–63,3 ms | 25,1–25,4 ms | 27,9–28,1 ms |
| 2048 px | las dos (`precalentar`) | 28,5–29,1 ms | 24,7–24,8 ms | 27,4–27,7 ms |
| 2560 px | Lightcraft tal cual | 81,1–82,0 ms | 53,7–54,0 ms | 55,3–56,1 ms |
| 2560 px | las dos | 41,4 ms | 42,9–43,3 ms | 43,8–44,2 ms |

El precalentado tarda 29–33 ms en el pool de fondo. Cada cambio ataca lo suyo: el modelo, el primer paso (−32 ms); la
fusión, todos (−5,5 ms de p50 a 2048, −11 a 2560). Contado a Lightcraft en storytold/lightcraft#6366 (DT057).

### Lo pintado con el pincel, guardado entre vistas (T071, DT099, 23-dic-2026)

`banco_gpu 2560 pincel` (12 MP, vista de 2.560 px, sólo el motor, por la GPU): los pasos de un trazo de lado a lado sobre los que
ya hay, y después 12 de la exposición de toda la foto. «Antes» es el commit `1867110`. Medianas, con ajustes en la
máscara (la fila de 30 trazos de 0,04, en rojo); la vista sin máscara, 4,9–5,4 ms.

| ya puestos | tamaño | exposición, antes | ahora | pintar, antes | ahora |
|---|---|---|---|---|---|
| 10 trazos | 0,04 | 46,5 ms | 7,3 ms | 47,5 ms | 10,1 ms |
| 10 trazos | 0,15 | 28,4 ms | 8,2 ms | 28,8 ms | 9,9 ms |
| 30 trazos | 0,04 | 488,8 ms (la CPU) | 7,5 ms | 490,4 ms (la CPU) | 10,3 ms |
| 30 trazos | 0,01 | sin medir | 7,4 ms | sin medir | 8,7 ms |

**En la app** (`mascaras_a8`, 12 MP, a pantalla completa, con los documentos leídos una vez: DT100), p95 por paso:

| ya puestos | gesto | antes de DT100 | ahora |
|---|---|---|---|
| 10 trazos | pintar, con ajustes | 25,6 ms | 17,7 ms |
| 10 trazos | exposición de la máscara | 31,7 ms | 23,4 ms |
| 30 trazos | pintar, en rojo | 38,9 ms | 18,1 ms |
| 30 trazos | exposición de la máscara | 45,9 ms | 22,6 ms |

Lo que cuesta la primera vez (abrir la foto, o un tamaño nuevo), con trazos de 4.000 toques: 64.000 toques de tamaño 0,03, 0,39 s
por la GPU y 3,4 s por la CPU; de tamaño 0,004, 80 y 122 ms.

### Un rango de color, también sin el grano (T072, DT101, 23-dic-2026)

`rango_grano FOTO 0 solo tiempo` (un negativo de 16 MP, vista de 2.560 px, sólo el motor, por la GPU; dos pasadas alternas de
cada uno), un paso de la exposición de toda la foto:

| | antes | ahora |
|---|---|---|
| con un rango de color | 4,6–4,8 ms (p95 5,0) | 11,2–11,3 ms (p95 11,5) |
| sin máscara | 2,7 ms | 2,7 ms |

## Subir de Lightcraft (T073, 25-dic-2026, DT128)

Los dos motores por turnos, diez vueltas, mediana; el M5 enchufado y sin nada más en marcha. El límite, puesto antes: no más de un 5 % peor.

| | `8bafed2` | 0.24.0 | |
|---|---|---|---|
| mover un deslizador, los 120, 2.120 px: mediana, p95 y el peor paso | 4,00 · 9,11 · 53,2 ms | 4,12 · 9,23 · 47,5 ms | +2,7 % · +1,3 % · −10,7 % |
| la primera vista | 76,7 ms | 80,1 ms | +4,5 % |
| exportar 12 Mpx | 1.074 ms | 1.062 ms | −1,1 % |
| abrir y exportar un RAW de 26 Mpx; con todo movido | 1,17 s; 4,79 s | 1,11 s; 4,77 s | −5,7 %; −0,5 % |
| memoria de pico: los 120 deslizadores; ese RAW con todo movido | 1.339 MB; 3.928 MB | 1.280 MB; 3.928 MB | −4,4 %; 0 % |

Pintar una máscara, con 0 a 30 trazos ya hechos (diez casos, ocho vueltas): +1,5 % por paso; mover la exposición con ella puesta, +2,1 %, y en uno de los diez casos +5,5 % (0,4 ms).

## El proceso de las fotos nuevas (T094, 25-dic-2026, DT129)

El mismo motor con el proceso 19 y con el 28, por turnos, seis vueltas (doce al exportar), mediana. Mover un deslizador, los 120, 2.120 px: p50 4,11 → 4,08 ms, p95 9,20 → 9,15, la peor 48,0 → 47,5. La primera vista, 83,9 → 81,7 ms. Exportar 12 Mpx sin nada movido, 1.034 → 1.100 ms (+6,4 %, y no es ruido: los dos rangos no se tocan).

## Quitar el polvo (DT085, 23-dic-2026)

Fotograma de C-41 a 3200 ppi, release, en el M5: buscar, 0,44–0,46 s la primera vez (mover la sensibilidad no la repite); quitar entre 34 y 51 motas, 0,15–0,18 s;
revelar a tamaño completo con ellas, 1,7 s, frente a 1,1 s si las fuentes las elige Lightcraft. Sin retoques, el revelado es el de antes.

## Pendiente de medir

- Latencia hasta los píxeles en pantalla (no sólo hasta el modelo).
- Coste de la frontera FFI por llamada (I4).
- Pico de memoria de una sesión de 12 MP (decodificación + vista + cachés).
- Consumo energético: sólo si la medida es posible sin herramientas de Xcode (Instruments).
