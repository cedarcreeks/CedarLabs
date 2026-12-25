#!/usr/bin/env bash
# B2 de la beta de punta a punta con el escáner de verdad (unos 5 minutos; el escáner se mueve): el Epson V100 conectado,
# con el driver ICA de Epson y una tira de 35 mm de negativo color en el portanegativos. La app, con una biblioteca propia
# en build/escanear, crea un carrete, abre «Escanear…», escanea el fotograma 2 en bruto a 600 ppp y 48 bits, comprueba que
# entra en el carrete con su escaneo apuntado, lo revela como negativo color y lo exporta (Guion.swift, CEDAR_GUION_SOLO=b2).
# Lo hace dos veces, con el driver de Epson y con el propio (T044), y compara los dos ficheros: el tamaño (±2 %) y, por canal,
# los cuantiles 10, 50 y 90 en lineal (±5 %; los dos drivers guardan con gamma 1,8). Necesita uv para eso.
# No va en verificar.sh: allí no hay escáner.
#   bash scripts/escanear_de_punta_a_punta.sh
set -euo pipefail
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
APP="$(CEDAR_PRUEBAS=1 bash "$RAIZ/scripts/empaquetar.sh")"
SALIDA="$RAIZ/build/escanear"
rm -rf "$SALIDA"
mkdir -p "$SALIDA/originales"
for f in srgb_q90.jpg p3_16.tif negativo_bn_16.tif; do cp -p "$RAIZ/engine/fixtures/$f" "$SALIDA/originales/$f"; done
printf '%s\n' "$SALIDA/originales/srgb_q90.jpg" "$SALIDA/originales/p3_16.tif" "$SALIDA/originales/negativo_bn_16.tif" \
    > "$SALIDA/lista.txt"
RC=0
CEDAR_GUION_SOLO=b2 timeout 600 "$APP/Contents/MacOS/CedarLabs" --guion "$SALIDA" --lista "$SALIDA/lista.txt" \
    > "$SALIDA/guion.log" 2>&1 || RC=$?
python3 - "$SALIDA/informe.json" "$RC" <<'PY'
import json, sys
ruta, rc = sys.argv[1], int(sys.argv[2])
try:
    inf = json.load(open(ruta))
except OSError:
    sys.exit(f"escanear: FALLA, sin informe (salida {rc}); mira el guion.log junto a {ruta}")
for p in inf["pasos"]:
    if p["paso"].startswith("b2"):
        print("  " + ", ".join(f"{k}={v}" for k, v in sorted(p.items()) if k != "paso"))
if not inf["ok"] or rc != 0:
    sys.exit(f"escanear: FALLA (salida {rc}): {inf['fallos']}")
print(f"escanear: ok en {inf['segundos']:.0f} s")
PY
uv run -q --no-project --with numpy --with tifffile --with imagecodecs python - "$SALIDA/informe.json" <<'PY'
import json, sys
import numpy as np, tifffile
p = {x["paso"]: x for x in json.load(open(sys.argv[1]))["pasos"]}
rutas = [p[k]["original"]["fichero"] for k in ("b2_escanear", "b2p_escanear")]
a, b = (tifffile.imread(r) for r in rutas)
if not (a.dtype == b.dtype == np.uint16 and a.ndim == b.ndim == 3):
    sys.exit(f"escanear: FALLA, los ficheros no son de 48 bits: {a.dtype} {a.shape}, {b.dtype} {b.shape}")
lado = [b.shape[i] / a.shape[i] - 1 for i in (0, 1)]
# sin el 5 % de cada borde: cada driver encuadra unas décimas de milímetro aparte
def q(x):
    h, w = x.shape[:2]
    return np.quantile((x[h // 20:-(h // 20), w // 20:-(w // 20), :3] / 65535.0) ** 1.8, (0.1, 0.5, 0.9), axis=(0, 1))
dif = q(b) / q(a) - 1
print("  epson", a.shape, "propio", b.shape, "; cuantiles 10, 50 y 90 (R G B), el propio frente al de Epson:",
      " | ".join(" ".join(f"{v:+.1%}" for v in f) for f in dif))
if max(map(abs, lado)) > 0.02 or np.abs(dif).max() > 0.05:
    sys.exit("escanear: FALLA, los dos drivers no dan la misma imagen")
print("escanear: los dos drivers dan la misma imagen")
PY
