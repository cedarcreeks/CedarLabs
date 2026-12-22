#!/usr/bin/env python3
"""Las fotos de prueba de G4 (I13.5): escenas sintéticas con una inclinación conocida, en PNG de 8 bits sRGB, que leen
igual el motor de CedarLabs y Lightcraft (sin pérdidas y sin perfil que interpretar). Sólo biblioteca estándar.

    python3 engine/herramientas/fixtures_geometria.py engine/fixtures/geometria

Cada escena es una escena derecha girada como gira una cámara ladeada: la horizontal (1, 0) pasa a (cos θ, sin θ) con
la y hacia abajo, así que con θ = 6° el horizonte baja hacia la derecha y Lightcraft pide un ángulo de recorte de −6°
(su test `level_degrees_sign_matches_crop_angle`). Los bordes van suavizados (cobertura por la distancia al borde) para
que el ángulo se pueda leer con décimas de grado. Determinista: mismo guion, mismos bytes.
"""
import math
import pathlib
import struct
import sys
import zlib

CIELO, OSCURO, CLARO = (180, 200, 235), (25, 40, 60), (55, 75, 100)


def png(ruta: pathlib.Path, ancho: int, alto: int, pixel) -> None:
    filas = bytearray()
    for y in range(alto):
        filas.append(0)
        for x in range(ancho):
            filas.extend(pixel(x + 0.5, y + 0.5))

    def trozo(tipo: bytes, datos: bytes) -> bytes:
        return struct.pack(">I", len(datos)) + tipo + datos + struct.pack(">I", zlib.crc32(tipo + datos))

    cab = struct.pack(">IIBBBBB", ancho, alto, 8, 2, 0, 0, 0)
    ruta.write_bytes(b"\x89PNG\r\n\x1a\n" + trozo(b"IHDR", cab) + trozo(b"sRGB", b"\x00")
                     + trozo(b"IDAT", zlib.compress(bytes(filas), 9)) + trozo(b"IEND", b""))


def mezcla(a, b, t: float):
    return bytes(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def cobertura(d: float) -> float:
    """La parte del píxel al lado positivo de un borde a distancia `d` (en píxeles)."""
    return min(1.0, max(0.0, d + 0.5))


def horizonte(grados: float, ancho: int, alto: int, banda: float = 40.0):
    """Cielo arriba y franjas debajo de un horizonte girado `grados` alrededor del centro."""
    c, s = math.cos(math.radians(grados)), math.sin(math.radians(grados))
    cx, cy = ancho / 2, alto / 2

    def color(k: int):
        return CIELO if k < 0 else OSCURO if k % 2 == 0 else CLARO

    def pixel(x, y):
        # la coordenada vertical de la escena derecha (hacia abajo), deshaciendo el giro: el horizonte es v = 0 y las
        # fronteras de las franjas, v = k · banda
        v = -(x - cx) * s + (y - cy) * c
        k = max(0, round(v / banda))
        return mezcla(color(k - 1), color(k), cobertura(v - k * banda))
    return pixel


def verticales(grados: float, ancho: int, alto: int, paso: float = 90.0, grosor: float = 14.0):
    """Columnas oscuras sobre fondo claro (sin horizonte), giradas `grados`: sólo hay verticales que nivelar."""
    c, s = math.cos(math.radians(grados)), math.sin(math.radians(grados))
    cx, cy = ancho / 2, alto / 2

    def pixel(x, y):
        u = (x - cx) * c + (y - cy) * s  # la coordenada horizontal de la escena derecha
        r = (u % paso) - paso / 2
        d = grosor / 2 - abs(r)  # > 0 dentro de la columna
        return mezcla(CIELO, OSCURO, cobertura(d))
    return pixel


def perspectiva(ancho: int, alto: int, fuga: float = -2.2):
    """Aristas de un edificio visto desde abajo: rectas que convergen hacia un punto de fuga encima de la foto (`fuga`,
    en medios lados largos desde el centro), más un borde de tejado horizontal. Para la corrección vertical."""
    mitad = max(ancho, alto) / 2
    cx, cy = ancho / 2, alto / 2
    bases = [-0.9, -0.6, -0.3, 0.0, 0.3, 0.6, 0.9]
    grosor = 6.0

    def pixel(x, y):
        px, py = (x - cx) / mitad, (y - cy) / mitad
        d = -1e9
        for b in bases:
            # recta del punto (b, 1) al punto de fuga (0, fuga)
            ax, ay, bx, by = b, 1.0, 0.0, fuga
            nx, ny = by - ay, ax - bx
            n = math.hypot(nx, ny)
            dist = abs((px - ax) * nx + (py - ay) * ny) / n * mitad
            d = max(d, grosor / 2 - dist)
        techo = -0.55
        d = max(d, grosor / 2 - abs(py - techo) * mitad)
        return mezcla(CIELO, OSCURO, cobertura(d))
    return pixel


def manchas(ancho: int, alto: int):
    """Sin rectas: manchas suaves, para «no hay líneas dominantes»."""
    centros = [(0.2, 0.3, 0.12), (0.7, 0.25, 0.18), (0.45, 0.7, 0.2), (0.85, 0.8, 0.1)]

    def pixel(x, y):
        u, v = x / ancho, y / alto
        t = sum(math.exp(-((u - a) ** 2 + (v - b) ** 2) / (2 * r * r)) for a, b, r in centros)
        return mezcla(CIELO, OSCURO, min(1.0, t))
    return pixel


ESCENAS = {
    # fuera del tope de Lightcraft (`straighten::MAX_DEGREES`, 5°): «sin líneas dominantes», no se endereza
    "horizonte_m6.png": (1800, 1200, lambda w, h: horizonte(6.0, w, h)),
    "horizonte_m45.png": (1800, 1200, lambda w, h: horizonte(4.5, w, h)),
    "horizonte_p3.png": (1200, 1800, lambda w, h: horizonte(-3.0, w, h)),
    "verticales_m4.png": (1200, 800, lambda w, h: verticales(4.0, w, h)),
    "perspectiva.png": (1200, 1600, lambda w, h: perspectiva(w, h)),
    "manchas.png": (900, 600, lambda w, h: manchas(w, h)),
    # mayor que la vista previa de Lightcraft (2560): se analiza reducida con Lanczos3, como la suya
    "horizonte_grande_m45.png": (3600, 2400, lambda w, h: horizonte(4.5, w, h)),
}

if __name__ == "__main__":
    destino = pathlib.Path(sys.argv[1])
    destino.mkdir(parents=True, exist_ok=True)
    for nombre, (w, h, f) in ESCENAS.items():
        png(destino / nombre, w, h, f(w, h))
        print(nombre, w, h, (destino / nombre).stat().st_size)
