# La marca

Un trofeo de pesca de pared, reducido a vectores planos (spec §4): un pez de perfil montado sobre una placa horizontal de
madera con los extremos biselados. Todo sale de **una sola geometría**, `generar.swift` (DT012):

```bash
swift brand/generar.swift brand                    # la de CedarLabs
swift brand/generar.swift brand --cedarscan DIR    # el icono de CedarScan, en DIR
swift brand/generar.swift brand --fujilink DIR     # el icono de Fujilink, en DIR
```

| fichero | qué es (§4.5) |
|---|---|
| `svg/simbolo.svg`, `pdf/simbolo.pdf`, `png/simbolo_1024.png` | símbolo principal; el SVG y el PDF son los maestros vectoriales |
| `svg/logotipo_horizontal.svg`, `png/logotipo_horizontal.png` | logotipo horizontal con el nombre |
| `svg/simbolo_mono.svg` | monocromo (un solo color; pez y placa separados por el hueco) |
| `svg/simbolo_invertido.svg` | invertido, sobre carbón |
| `svg/simbolo_reducido.svg` | reducido, para 32 px o menos: hueco y ojo mayores, sin agalla |
| `CedarLabs.icns`, `png/icono_*.png` | icono de macOS (cuadrado redondeado de 824 en 1024; hasta 64 px, la variante reducida) |

Los huecos (entre el pez y la placa, el ojo, la agalla) son **transparencias reales** (máscaras en SVG, capas en PDF y
PNG): el símbolo funciona sobre cualquier fondo.

## Paleta (§4.4), medida

| par | contraste WCAG | |
|---|---|---|
| carbón #222222 sobre marfil #F5EBDD | 13,49 | texto y símbolo sobre marfil: sobrado |
| cedro #92552F sobre marfil | 5,00 | pasa 4,5 (texto normal): sirve de acento y para «Labs» |
| marfil sobre cedro | 5,00 | el pez invertido sobre la placa |
| carbón sobre cedro | 2,70 | **por debajo de 3**: por eso el pez nunca toca la placa; los separa el hueco |

Los valores de la spec se quedan: la paleta pasa donde se usa para leer, y el único par flojo no se usa sin separación.

## En la interfaz (§4.6)

El cedro es el color de acento (selección, botón principal, marcas), con moderación. El área de la foto es neutra (gris)
siempre: nada de cedro ni marfil alrededor de la imagen, porque cambiaría cómo se ve su color. Sin madera como textura y sin
cámaras, objetivos ni carretes en la marca.

## Pendiente

- La tipografía del nombre es la del sistema (SF Pro), que no se puede usar libremente fuera de las interfaces de Apple:
  para un logotipo publicado hace falta una tipografía con licencia de marca, o dibujar las letras (`docs/PENDIENTES.md`).
- Los iconos de macOS 26 y posteriores se hacen por capas con Icon Composer (`.icon`, Liquid Glass), que viene con Xcode.
  Sin Xcode, `.icns` clásico, que el sistema sigue aceptando.
