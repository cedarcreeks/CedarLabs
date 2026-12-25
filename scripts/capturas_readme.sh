#!/usr/bin/env bash
# Las capturas del README, en docs/img/, hechas por el guion de la app con las fotos de muestra (CC0).
# Uso: bash scripts/capturas_readme.sh   (abre CedarLabs unos segundos; usa una biblioteca aparte)
set -euo pipefail
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
SALIDA="$RAIZ/build/capturas_readme"
APP="$(CEDAR_PRUEBAS=1 bash "$RAIZ/scripts/empaquetar.sh")"
rm -rf "$SALIDA"
mkdir -p "$SALIDA" "$RAIZ/docs/img"
echo "$RAIZ/engine/fixtures/srgb_q90.jpg" > "$SALIDA/lista.txt"  # el guion pide una lista; aquí no se usa
CEDAR_GUION_SOLO=readme "$APP/Contents/MacOS/CedarLabs" --guion "$SALIDA" --lista "$SALIDA/lista.txt" > "$SALIDA/guion.log" 2>&1 \
    || { tail -5 "$SALIDA/guion.log" >&2; exit 1; }
for par in readme_darkroom:darkroom readme_receta:recipe; do
    [ -s "$SALIDA/${par%%:*}.png" ] || { echo "capturas_readme: falta ${par%%:*}.png" >&2; exit 1; }
    sips -s format jpeg -s formatOptions 82 -Z 1600 "$SALIDA/${par%%:*}.png" --out "$RAIZ/docs/img/${par##*:}.jpg" > /dev/null
done
ls -l "$RAIZ/docs/img" | awk 'NR > 1 {print $5, $9}'
