#!/usr/bin/env python3
"""Enfrenta los píxeles de dos versiones del motor (T073, L1): el ejemplo `entre_versiones` de cada árbol revela los mismos
documentos, y aquí se comparan trama a trama. Sale con 1 si alguna difiere más de lo aprobado.

    python3 scripts/entre_versiones.py VIEJO NUEVO docs.jsonl cpu|cpu8|gpu LADO [--mayor 1.0] [--json f]
    python3 scripts/entre_versiones.py variar docs.jsonl SEMILLA > otros.jsonl
    python3 scripts/entre_versiones.py guardar VIEJO docs.jsonl CARPETA

VIEJO y NUEVO son los dos binarios. La diferencia va en niveles de 8 bits. Necesita numpy (`~/.venvs/thalos313`).

`variar` mueve en esos documentos lo que no es un deslizador (retoques, volteos, estilo de la viñeta, objetivo, tramado…): el
ejemplo no lo toca, y un «idéntico» sobre documentos que no lo llevan no dice nada de ello.

`guardar` escribe en CARPETA lo que revela VIEJO, con los documentos: las referencias de `tests/proceso_de_antes.rs`. Se hicieron
una vez, con el motor sobre `8bafed2`; no se rehacen con uno más nuevo, que es justo lo que juzgan. Necesita además Pillow.
"""
import argparse
import json
import pathlib
import random
import subprocess
import sys

import numpy as np


def leer(f, n):
    b = f.read(n)
    if len(b) != n:
        raise SystemExit(f"una trama se corta: {len(b)} de {n} bytes")
    return b


def retoque(a):
    x, y = a.random(), a.random()
    puntos = [{"x": x, "y": y}]
    if a.random() < 0.3:
        puntos += [{"x": min(x + 0.02 * k, 1.0), "y": min(y + 0.01 * k, 1.0)} for k in range(1, 5)]
    desde = None if a.random() < 0.5 else {"x": a.uniform(-0.2, 0.2), "y": a.uniform(-0.2, 0.2)}
    return {"mode": a.choice(["remove", "heal", "clone", "fill"]), "points": puntos, "size": a.uniform(0.004, 0.05),
            "feather": a.uniform(0, 100), "opacity": a.uniform(40, 100), "source_offset": desde}


def ojo(a):
    return {"center": {"x": a.random(), "y": a.random()}, "rx": a.uniform(0.01, 0.06), "ry": a.uniform(0.01, 0.06),
            "pupil_size": a.uniform(10, 100), "darken": a.uniform(0, 100), "pet": a.random() < 0.4}


def pon(d, ruta, v):
    *padres, k = ruta.split(".")
    for x in padres:
        d = d.setdefault(x, {})  # lo que está por defecto no se escribe en el documento
    d[k] = v


SUELTOS = {
    "retoques": lambda d, a: pon(d, "spots", [retoque(a) for _ in range(a.randint(1, 4))]),
    "ojos rojos": lambda d, a: pon(d, "red_eye", [ojo(a) for _ in range(a.randint(1, 2))]),
    "viñeta": lambda d, a: d["vignette"].update(style=a.choice(["colorPriority", "paintOverlay", "highlightPriority"]),
                                                amount=a.choice([-1, 1]) * a.uniform(20, 100), highlights=a.uniform(0, 100)),
    "orientación": lambda d, a: pon(d, "orientation", a.choice(
        ["FlipH", "Rotate180", "FlipV", "Transpose", "Rotate90", "Transverse", "Rotate270"])),
    "volteo": lambda d, a: d["crop"].update(flip_h=a.random() < 0.6, flip_v=a.random() < 0.6),
    "objetivo": lambda d, a: d["optics"].update(lens_profile=True, remove_ca=a.random() < 0.5),
    "aberración": lambda d, a: d["optics"].update(remove_ca=True),
    "ceñir al recorte": lambda d, a: (pon(d, "geometry.constrain_crop", True), pon(d, "geometry.rotate", a.uniform(-6, 6))),
    "perspectiva": lambda d, a: d["geometry"].update(upright="auto", upright_transform=[
        1 + a.uniform(-0.05, 0.05), a.uniform(-0.05, 0.05), a.uniform(-0.03, 0.03), a.uniform(-0.05, 0.05), 1 + a.uniform(-0.05, 0.05),
        a.uniform(-0.03, 0.03), a.uniform(-0.1, 0.1), a.uniform(-0.1, 0.1), 1.0]),
    "semilla del grano": lambda d, a: d["grain"].update(seed=a.randint(1, 9999), amount=a.uniform(20, 90)),
    "desenfoque": lambda d, a: d["lens_blur"].update(enabled=True, amount=a.uniform(10, 100), focal_distance=a.random(),
                                                     focal_range=a.uniform(0, 0.4)),
    "detalle del RAW": lambda d, a: pon(d, "enhance.raw_details", True),
    "HDR": lambda d, a: pon(d, "hdr.enabled", True),
    "secciones apagadas": lambda d, a: pon(d, "disabled_sections", a.sample(SECCIONES, a.randint(1, 3))),
    "color por puntos": lambda d, a: pon(d, "point_colors", [
        {"lum": a.uniform(0.2, 0.9), "chroma": a.uniform(0.02, 0.2), "hue": a.uniform(0, 360), "hue_shift": a.uniform(-100, 100),
         "sat_shift": a.uniform(-100, 100), "lum_shift": a.uniform(-100, 100), "variance": a.uniform(-100, 100),
         "range": a.uniform(10, 100), "hue_range": a.uniform(10, 100), "sat_range": a.uniform(10, 100),
         "lum_range": a.uniform(10, 100)} for _ in range(a.randint(1, 3))]),
    "máscaras": lambda d, a: [mascara(m, a) for m in d["masks"]],
}
SECCIONES = ["light", "color", "effects", "detail", "optics", "geometry", "masks", "curve", "mixer", "grading"]


def mascara(m, a):
    m["visible"] = a.random() < 0.85
    m["on_photo"] = a.random() < 0.5
    m["adjust"]["amount"] = a.uniform(20, 200)
    m["adjust"]["moire"] = a.choice([0.0, a.uniform(-100, 100)])
    for c in m["components"]:
        c["invert"] = a.random() < 0.4
        if c["shape"]["kind"] == "radial":
            c["shape"]["invert"] = a.random() < 0.5
        if c["shape"]["kind"] == "colorRange":
            c["shape"]["samples"] = c["shape"]["samples"] * 1 + [
                [a.uniform(0.2, 0.8), a.uniform(-0.1, 0.1), a.uniform(-0.1, 0.1)] for _ in range(a.randint(0, 4))]


def variar(docs, semilla):
    """De cada documento, uno con cada cosa suelta (de los que no son al azar) o con varias a la vez (de los que sí)."""
    a = random.Random(semilla)
    for linea in open(docs, encoding="utf-8"):
        l = json.loads(linea)
        entero = l["que"].endswith("al azar " + l["que"].rsplit(" ", 1)[-1])
        if entero:
            tandas = [a.sample(sorted(SUELTOS), a.randint(2, 6))]
        elif l["que"].endswith((": tal cual", ": todo movido")):
            tandas = [[k] for k in SUELTOS if k != "máscaras"]
        else:
            continue
        for t in tandas:
            doc = json.loads(l["doc"])
            for k in t:
                SUELTOS[k](doc["develop"], a)
            print(json.dumps({"foto": l["foto"], "que": f"{l['que']} + {', '.join(t)}", "doc": json.dumps(doc)}, ensure_ascii=False))


def tramas(binario, docs, motor, lado):
    q = subprocess.Popen([binario, "revelar", docs, motor, str(lado)], stdout=subprocess.PIPE)
    while l := q.stdout.readline():
        c = json.loads(l)
        yield c, np.frombuffer(leer(q.stdout, c["bytes"]), np.uint8 if motor != "cpu" else np.uint16)
    if q.wait():
        raise SystemExit(f"{binario} sale con {q.returncode}")


def guardar(binario, docs, carpeta):
    from PIL import Image

    carpeta = pathlib.Path(carpeta)
    carpeta.mkdir(parents=True, exist_ok=True)
    lineas = [json.loads(l) for l in open(docs, encoding="utf-8")]
    with open(carpeta / "casos.jsonl", "w", encoding="utf-8") as f:
        for l in lineas:
            f.write(json.dumps(l | {"foto": pathlib.Path(l["foto"]).name}, ensure_ascii=False) + "\n")
    for motor in ("cpu8", "gpu"):
        for i, (c, px) in enumerate(tramas(binario, docs, motor, 0)):
            rgb = px.reshape(c["alto"], c["ancho"], 4)[:, :, :3]
            Image.fromarray(rgb).save(carpeta / f"{i}_{motor}.tif", compression="tiff_adobe_deflate", tiffinfo={317: 2})


def main():
    if sys.argv[1:2] == ["variar"]:
        return variar(sys.argv[2], int(sys.argv[3]))
    if sys.argv[1:2] == ["guardar"]:
        return guardar(*sys.argv[2:5])
    p = argparse.ArgumentParser()
    p.add_argument("viejo")
    p.add_argument("nuevo")
    p.add_argument("docs")
    p.add_argument("motor", choices=["cpu", "cpu8", "gpu"])
    p.add_argument("lado")
    p.add_argument("--mayor", type=float, default=1.0)
    p.add_argument("--json")
    a = p.parse_args()
    esperadas = sum(1 for _ in open(a.docs, encoding="utf-8"))
    ps = [subprocess.Popen([b, "revelar", a.docs, a.motor, a.lado], stdout=subprocess.PIPE) for b in (a.viejo, a.nuevo)]
    filas = []
    while True:
        l = [q.stdout.readline() for q in ps]
        if not l[0] and not l[1]:
            break
        if not all(l):
            raise SystemExit(f"una versión acaba antes: {len(filas)} de {esperadas}")
        c = [json.loads(x) for x in l]
        px = [np.frombuffer(leer(q.stdout, x["bytes"]), np.uint8 if a.motor != "cpu" else np.uint16) for q, x in zip(ps, c)]
        assert c[0]["foto"] == c[1]["foto"] and c[0]["que"] == c[1]["que"]
        fila = {"foto": c[0]["foto"], "que": c[0]["que"], "cpu": [c[0]["cpu"], c[1]["cpu"]]}
        if (c[0]["ancho"], c[0]["alto"]) != (c[1]["ancho"], c[1]["alto"]):
            fila |= {"mayor": 255.0, "media": 255.0, "pasan": 1.0, "tamaño": [[x["ancho"], x["alto"]] for x in c]}
        elif px[0].tobytes() == px[1].tobytes():
            fila |= {"mayor": 0.0, "media": 0.0, "pasan": 0.0}
        else:
            d = np.abs(px[0].astype(np.int32) - px[1].astype(np.int32)) / (1 if a.motor != "cpu" else 257)
            fila |= {"mayor": float(d.max()), "media": float(d.mean()), "pasan": float((d > a.mayor).mean())}
        filas.append(fila)
    if any(q.wait() for q in ps) or len(filas) != esperadas:
        raise SystemExit(f"{len(filas)} tramas de {esperadas}; salidas {[q.returncode for q in ps]}")
    if a.json:
        json.dump(filas, open(a.json, "w", encoding="utf-8"), ensure_ascii=False)
    malas = [f for f in filas if f["mayor"] > a.mayor]
    iguales = sum(f["mayor"] == 0 for f in filas)
    print(f"{len(filas)} revelados por {a.motor} a {a.lado} px: {iguales} idénticos, {len(malas)} pasan de {a.mayor} niveles")
    for f in sorted(malas, key=lambda f: -f["mayor"])[:40]:
        print(f"  {f['mayor']:6.2f} (media {f['media']:.3f}, {f['pasan']:.1%} de los puntos)  {f['foto'].split('/')[-1]}  {f['que']}")
    return 1 if malas else 0


if __name__ == "__main__":
    sys.exit(main())
