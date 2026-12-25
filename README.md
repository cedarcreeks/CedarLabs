<p align="center"><img src="brand/png/icono_128.png" width="128" alt="CedarLabs"></p>

<h1 align="center">CedarLabs</h1>
<p align="center"><b>A film lab for your Mac.</b> Scan, convert and develop colour negative, black-and-white negative and
slides, without ever touching the original.<br><sub>free and open source · beta · the app is in Spanish for now</sub></p>

<p align="center">
  <a href="https://github.com/cedarcreeks/CedarLabs/releases/latest/download/CedarLabs.dmg"><b>⬇ Download CedarLabs for Mac</b></a>
  &nbsp;·&nbsp; <a href="#install">How to install</a>
  &nbsp;·&nbsp; <a href="#en-español">En español</a>
</p>

<p align="center">
  <a href="https://github.com/cedarcreeks/CedarLabs/releases"><img src="https://img.shields.io/github/downloads/cedarcreeks/CedarLabs/total?label=downloads&color=2f81f7" alt="Downloads"></a>
</p>

![The Darkroom: a photo, its histogram and the controls](docs/img/darkroom.jpg)

## What it does

- **Scan** with an Epson scanner, in the window of [CedarScan](https://github.com/cedarcreeks/CedarScan): positive preview,
  frames found for you, 48 bits, straight into the roll.
- **Copy from a Fujifilm X camera** over the camera's own Wi-Fi, in the tab of
  [Fujilink](https://github.com/cedarcreeks/Fujilink): it only reads from the camera, and you can develop while the photos
  arrive. Tried with one real camera, an X-T30 II.
- **Organise** by rolls and frames, with several versions of a photo and settings copied across the roll, and a contact
  sheet of the roll in PDF. Removing a photo from the library never deletes its file, and if you move a folder, the app finds
  its photos again.
- **Choose** with one key: Z for the good ones, X for the rejects, 0 to 5 for stars, and see only the ones you want. Compare
  two photos side by side with the zoom linked, or see up to twelve at once. F leaves only the photo, on black.
- **Look closely**: click a spot to see it at 100 %, click again to go back, drag to move around, and a small map shows where
  you are. With a tool open, hold the space bar to do the same.
- **Convert** negatives by measuring the film base, once per frame or shared by the whole roll.
- **Judge** a colour negative the way a lab technician would: what is off in the light, the colour or the contrast, what is
  lost on the film itself, and a corrected print beside yours to accept or ignore. One frame or a whole roll.
- **Remove dust**: click a speck, draw over a scratch, or let it look for them and choose which ones go.
- **Develop** with the tools of [Lightcraft](https://github.com/storytold/lightcraft) on the GPU: light, curves, colour,
  grading, grain, detail, lens, crop and perspective, by itself or from lines you draw. One click sets the light of a digital
  photo, and another on something grey sets its white balance. The tone curve moves by its points, or by dragging on the photo.
  Pick a colour in the photo and change only that one, without film grain speckling it. Hold ⌥ while you drag to see what is
  being clipped. Everything also moves with the arrow keys, for fine work.
- **Masks**, to change only part of a photo: a brush, gradients, or a range of colour or light. Save a mask's settings with a
  name and use them on another photo.
- **Presets**: Lightcraft's 41 and six of our own. It opens Lightroom presets (`.xmp` and `.lrtemplate`), for the photo or for a mask,
  and saves `.xmp`. A gallery shows what each one does on sample photos. Save your own as recipes, keep them in folders and update them from any photo.
- **Recipes for a Fujifilm X-T30 II**: the same look as a preset, and what to set in the camera's menus.
- **Photo details**: write the title, the date (a year is enough), the camera and lens it was shot with, and the author, for one photo or a
  whole roll. They go into what you export; the original is never changed.
- **Export** to TIFF (8 or 16 bits) and JPEG, one by one or in batches, never over an original.

It opens TIFF, JPEG, PNG and camera RAW files (Fujifilm RAF, DNG, NEF, CR2, CR3, ARW and others).

![A Fujifilm recipe: before, after and the camera's menus](docs/img/recipe.jpg)

## Install

You need a Mac with **Apple Silicon** and **macOS 15** or later.

1. Download [**CedarLabs.dmg**](https://github.com/cedarcreeks/CedarLabs/releases/latest/download/CedarLabs.dmg), open it and
   drag **CedarLabs** onto **Applications**.
2. The first time, macOS stops it, because it is not registered with Apple. Click **Done** (not *Move to Bin*), open
   **System Settings → Privacy & Security**, scroll down to *"CedarLabs" was blocked* and click **Open Anyway**.
3. To scan, install Epson's free driver as well: [how, in CedarScan](https://github.com/cedarcreeks/CedarScan#install).
   Without a scanner, everything else works.

## How far along it is

A beta by one person. It has been tried with a Perfection V100, 35 mm colour and black-and-white strips, a Fujifilm X-T30 II
and one Mac. Slides have only been tried with test images, and other scanners and cameras not at all. If something fails,
[open an issue](https://github.com/cedarcreeks/CedarLabs/issues) with the kind of film, or the camera, and what you saw.

Next: comparable ways to invert a negative, one-click neutral and roll consistency.

## Build from source

With the Command Line Tools (`xcode-select --install`; no Xcode) and [Rust](https://rustup.rs):

```sh
git clone https://github.com/cedarcreeks/CedarLabs.git && cd CedarLabs
bash scripts/instalar_app.sh     # builds it and puts it in Applications
bash scripts/verificar.sh        # every check
```

The engine is Rust (`engine/`), the app SwiftUI (`app/`), with a C interface between them:
[architecture](docs/ARCHITECTURE.md), [C interface](docs/FFI_CONTRACT.md), [performance](docs/PERFORMANCE.md) and
[what comes from Lightcraft](docs/LIGHTCRAFT.md). Code comments and docs are in Spanish; the codes in them (`DT020`,
`T055`…) point to a working notebook that is not published.

## Licence

[MIT](LICENSE). The CedarLabs name and symbol are not included, and CedarLabs is not affiliated with Epson, Fujifilm, Kodak,
Noritsu, Adobe or anyone else it names ([NOTICE](NOTICE.md)). Third-party code and photos: [THIRD_PARTY](THIRD_PARTY.md).

---

## En español

**Un laboratorio de película para el Mac.** Escanea, convierte y revela negativo color, negativo en blanco y negro y
diapositiva, sin tocar nunca el original. Gratis, de código abierto y en beta. La app está en español.

- **Escanear** con un escáner Epson, con la ventana de [CedarScan](https://github.com/cedarcreeks/CedarScan), directo al carrete.
- **Copiar de una Fujifilm X** por la wifi de la propia cámara, en la pestaña de [Fujilink](https://github.com/cedarcreeks/Fujilink):
  de la cámara sólo lee, y se puede revelar mientras llegan las fotos. Probado con una cámara de verdad, una X-T30 II.
- **Organizar** por carretes y fotogramas, con versiones de cada foto, un historial de pasos que sigue ahí al cerrar la app, y
  ajustes copiados a todo el carrete. Quitar una foto de la biblioteca nunca borra su fichero, y si mueves una carpeta, la app
  vuelve a encontrar sus fotos. Cada día guarda una copia de la biblioteca, y si se daña te deja elegir cuál recuperar.
- **Convertir** el negativo midiendo la base de la película, por foto o para el carrete entero.
- **Juzgar** un negativo color como un técnico de laboratorio: qué falla en la luz, el color o el contraste, qué se perdió en la
  película, y al lado la copia corregida, para aceptarla o no. Una foto o el carrete entero.
- **Quitar el polvo**: un clic en la mota, un trazo sobre la raya, o que las busque y eliges cuáles se van.
- **Revelar** con las herramientas de [Lightcraft](https://github.com/storytold/lightcraft). Un clic pone la luz de una foto
  digital, y otro sobre algo gris, su balance de blancos. La curva se mueve por sus puntos o arrastrando sobre la foto. Coge un
  color de la foto y cambia sólo ese, sin que el grano de la película lo motee. Con ⌥ mientras arrastras se ve lo que se está
  quemando, y F deja sólo la foto, en negro. Todo se mueve también con las flechas, para afinar.
- **Máscaras**, para cambiar sólo una parte de la foto: un pincel, degradados, o un rango de color o de luz. Los ajustes de una
  se guardan con su nombre y valen para otra foto.
- **Presets**: los 41 de Lightcraft y seis propios. Abre los de Lightroom (`.xmp` y `.lrtemplate`), de la foto o de una máscara, y guarda
  en `.xmp`. En **Presets y recetas…**, en la
  biblioteca, se ve qué hace cada uno sin abrir ninguna foto. Los tuyos se guardan como recetas, van por carpetas y se ponen al
  día con cualquier foto.
- **Recetas para una Fujifilm X-T30 II**, con lo que hay que poner en los menús de la cámara.
- **Datos de la foto**: escribe el título, la fecha (vale con el año), la cámara y el objetivo con que se hizo y el autor, de una foto o
  de un carrete entero. Salen en lo que exportes; el original no se toca.
- **Exportar** a TIFF y JPEG, de una en una o por lotes.

Abre TIFF, JPEG, PNG y el RAW de una cámara (RAF de Fujifilm, DNG, NEF, CR2, CR3, ARW y otros).

**Instalarla** (Mac con Apple Silicon y macOS 15 o posterior): descarga
[**CedarLabs.dmg**](https://github.com/cedarcreeks/CedarLabs/releases/latest/download/CedarLabs.dmg), ábrelo y arrastra
**CedarLabs** a **Aplicaciones**. La primera vez macOS la para, porque no está registrada en Apple: pulsa **OK** (no *Trasladar
a la Papelera*), abre **Ajustes del Sistema → Privacidad y seguridad**, baja hasta *Se ha bloqueado «CedarLabs»* y pulsa **Abrir
igualmente**. Para escanear hace falta además el [driver gratuito de Epson](https://github.com/cedarcreeks/CedarScan#instalación).

**Cómo está**: probada con un Perfection V100, tiras de 35 mm en color y en blanco y negro, una Fujifilm X-T30 II y un solo Mac. Las diapositivas,
sólo con imágenes de prueba. Si algo falla, [abre una incidencia](https://github.com/cedarcreeks/CedarLabs/issues).
