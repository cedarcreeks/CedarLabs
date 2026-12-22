#!/usr/bin/env python3
"""Qué hace el hilo principal en un parón de A8 (T036). Uso: paron.py INFORME/muestreo.json [cuántos parones]

Compara las muestras de los pasos más parados con las del resto: por símbolo, en qué parte de sus muestras aparece."""
import collections
import json
import sys

d = json.load(open(sys.argv[1]))
cuantos = int(sys.argv[2]) if len(sys.argv) > 2 else 1
sim, inst, marcos = d["simbolos"], d["instantes"], d["marcos"]
pasos = sorted(d["pasos"], key=lambda p: -p["espera_ms"])
parados, normales = pasos[:cuantos], pasos[cuantos:]


def muestras(ps):
    v = sorted((p["fin"] - p["espera_ms"] / 1000, p["fin"]) for p in ps)
    out, k = [], 0
    for i, t in enumerate(inst):
        while k < len(v) and v[k][1] < t:
            k += 1
        if k < len(v) and v[k][0] <= t:
            out.append(i)
    return out


def cuenta(ms):
    c = collections.Counter()
    for i in ms:
        c.update({sim[j] for j in marcos[i]})
    return c


for p in parados:
    print(f"parón: {p['espera_ms']:.1f} ms · {p['quien']}")
a, b = muestras(parados), muestras(normales)
ca, cb = cuenta(a), cuenta(b)
print(f"muestras: {len(a)} en los parones, {len(b)} en los {len(normales)} pasos normales")
filas = sorted(((ca[s] / len(a) - cb[s] / max(len(b), 1), ca[s], cb[s], s) for s in ca), reverse=True)
for dif, x, y, s in filas[:45]:
    print(f"{100 * x / len(a):5.0f} %  {100 * y / max(len(b), 1):5.1f} %  {s[:170]}")
print("\npilas del parón, seguidas:")
previa, n = None, 0
for i in a:
    p = " < ".join(sim[j].split(" ", 1)[-1][:60] for j in marcos[i][:7])
    if p == previa:
        n += 1
        continue
    if previa:
        print(f"  ×{n}  {previa}")
    previa, n = p, 1
if previa:
    print(f"  ×{n}  {previa}")
