#!/usr/bin/env python3
"""Los tests del motor, con sus programas a la vez.

`cargo test` corre uno detrás de otro los ~60 programas de test: el 23-dic, 147 s, casi todos esperando con medio procesador
parado. Aquí cargo sólo los compila y se corren de cuatro en cuatro, cada uno en la carpeta de su paquete, como hace él. Los
que miden tiempo (`SOLOS`) van al final y sin nadie al lado. Los tests de documentación siguen siendo cosa de cargo.

Falla si no compila, si un programa sale con error o si no dice cuántos pasaron. La última línea: `motor: N tests`.
"""
import json
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

A_LA_VEZ = 4
SOLOS = {"ffi", "gpu_preparada"}


def programas(salida: str) -> list[tuple[str, str, str]]:
    """Nombre, ejecutable y carpeta del paquete de cada programa de test que cargo dice haber compilado."""
    v = []
    for linea in salida.splitlines():
        d = json.loads(linea) if linea.startswith("{") else {}
        if d.get("reason") == "compiler-artifact" and d.get("executable") and d["profile"]["test"]:
            v.append((d["target"]["name"], d["executable"], os.path.dirname(d["manifest_path"])))
    return v


def juzga(codigo: int, salida: str) -> int | None:
    """Los tests que pasaron, o `None` si el programa falló, se cortó o no dijo su resultado."""
    m = re.findall(r"^test result: ok\. (\d+) passed", salida, re.M)
    return sum(map(int, m)) if codigo == 0 and m else None


def corre(p: tuple[str, str, str]) -> tuple[str, float, int | None, str]:
    nombre, ejecutable, carpeta = p
    t = time.time()
    r = subprocess.run([ejecutable, "-q"], cwd=carpeta, env=os.environ | {"CARGO_MANIFEST_DIR": carpeta},
                       stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
    return nombre, time.time() - t, juzga(r.returncode, r.stdout), r.stdout


def main() -> int:
    motor = Path(__file__).resolve().parent.parent / "engine"
    c = subprocess.run(["cargo", "test", "--no-run", "--message-format=json-render-diagnostics"], cwd=motor,
                       stdout=subprocess.PIPE, text=True)
    lista = programas(c.stdout)
    if c.returncode or not lista:
        print("motor: los tests no compilan" if c.returncode else "motor: cargo no dio ningún programa de test")
        return 1
    with ThreadPoolExecutor(A_LA_VEZ) as e:
        hechos = list(e.map(corre, [p for p in lista if p[0] not in SOLOS]))
    hechos += [corre(p) for p in lista if p[0] in SOLOS]
    for nombre, _, pasan, salida in hechos:
        if pasan is None:
            print(f"motor: falla {nombre}\n{salida}")
    if any(h[2] is None for h in hechos):
        return 1
    doc = subprocess.run(["cargo", "test", "--doc", "-q"], cwd=motor, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    if doc.returncode:
        print(doc.stdout)
        return 1
    lento = max(hechos, key=lambda h: h[1])
    total = sum(h[2] for h in hechos) + sum(map(int, re.findall(r"^test result: ok\. (\d+) passed", doc.stdout, re.M)))
    print(f"motor: {len(hechos)} programas; el más lento, {lento[0]}, {lento[1]:.0f} s")
    print(f"motor: {total} tests")
    return 0


if __name__ == "__main__":
    sys.exit(main())
