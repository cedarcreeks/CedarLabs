#!/usr/bin/env bash
# La app de punta a punta (§36): empaqueta el .app y lo conduce con su guion (importar, revelar, medir, comparar,
# deshacer, 100 %, exportar, Studio). Abre una ventana unos segundos: por eso no va en el pre-commit (allí, CedarChecks).
# Uso: bash scripts/verificar_app.sh [IMAGEN_REAL…]   (la última imagen es la que se edita; por defecto, un fixture)
# Deja el informe y las capturas en build/verificar_app/ y sale 0 sólo si el guion dice ok.
set -euo pipefail
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
# Con la pantalla bloqueada ninguna app se pone delante, y los pasos de clic y de menú caen con errores que parecen de la app
# (22-dic-2026): se dice antes de empezar.
if ioreg -n Root -d1 | grep '"IOConsoleLocked" = Yes' > /dev/null; then
    echo "verificar_app: la pantalla está bloqueada y la app no puede ponerse delante; desbloquéala y no toques el Mac mientras corre" >&2
    exit 2
fi
APP="$(CEDAR_DEPURABLE=1 bash "$RAIZ/scripts/empaquetar.sh")"
SALIDA="$RAIZ/build/verificar_app"
rm -rf "$SALIDA"
mkdir -p "$SALIDA"
LISTA="$SALIDA/lista.txt"
# Los originales, copiados: el guion exporta «junto al original» (X8) y nunca debe escribir junto a un fichero del repo ni
# a una imagen real. Cada imagen real, en su carpeta, por si dos se llaman igual.
ORIG="$SALIDA/originales"
mkdir -p "$ORIG"
# El negativo color (B1) va junto a los originales y fuera de la lista: el guion lo importa al final, como la persona.
for f in srgb_q90.jpg p3_16.tif negativo_bn_16.tif negativo_color_16.tif; do cp -p "$RAIZ/engine/fixtures/$f" "$ORIG/$f"; done
printf '%s\n' "$ORIG/srgb_q90.jpg" "$ORIG/p3_16.tif" "$ORIG/negativo_bn_16.tif" > "$LISTA"
N=0
for f in "$@"; do
    N=$((N + 1))
    mkdir -p "$ORIG/real-$N"
    cp -p "$f" "$ORIG/real-$N/"
    printf '%s\n' "$ORIG/real-$N/$(basename "$f")" >> "$LISTA"
done

# La foto de 12 MP de A8 (I13.6, F1): la misma del banco del motor (4240 × 2832, 16 bits), para que las cifras de la app y
# las del motor se puedan poner lado a lado.
GRANDE="$ORIG/grande/banco_12mp.tif"
mkdir -p "$ORIG/grande"
(cd "$RAIZ/engine" && PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH" \
    cargo run -q --release -p cedar-develop --example banco -- escribir "$GRANDE")

# Sólo pares --clave valor: un argumento suelto, AppKit lo abre como documento y SwiftUI no abre la ventana (DT017).
# Con --pausa, al acabar el guion espera a que exista DIR/seguir: así `leaks` mira el proceso que hizo todo el trabajo.
"$APP/Contents/MacOS/CedarLabs" --guion "$SALIDA" --lista "$LISTA" --grande "$GRANDE" --pausa 1 > "$SALIDA/guion.log" 2>&1 &
PID=$!
TOPE=300
# Cuánto llevaba quieto el teclado y el ratón, lo mínimo de la corrida: el guion conduce menús y teclas de la app, y con
# alguien usando otra app delante esos pasos fallan por el foco (20-dic: 15 fallos de AppKit con Safari delante).
QUIETO=999999
for i in $(seq 1 $((TOPE * 5))); do
    kill -0 "$PID" 2>/dev/null || break
    if [ $((i % 5)) -eq 0 ]; then
        # Sin `exit` en awk: cortaría el tubo, `ioreg` moriría por SIGPIPE y `pipefail` pararía el guion (20-dic, salida 141).
        Q=$(ioreg -c IOHIDSystem | awk '/HIDIdleTime/ && !h {print int($NF/1000000000); h=1}')
        [ -n "$Q" ] && [ "$Q" -lt "$QUIETO" ] && QUIETO=$Q
    fi
    if [ -f "$SALIDA/en_pausa" ] && [ ! -f "$SALIDA/seguir" ]; then
        # Criterio fijado antes de medir (15-dic): ninguna fuga de 64 KB o más. Un búfer de render, aun de un fixture
        # de 240×160, pasa de 150 KB; lo que pierden los frameworks del sistema son bloques de bytes.
        LRC=0
        leaks "$PID" > "$SALIDA/leaks.txt" 2>&1 || LRC=$?
        touch "$SALIDA/seguir"
    fi
    sleep 0.2
done
if kill -0 "$PID" 2>/dev/null; then
    kill "$PID"
    echo "verificar_app: FALLA, el guion no acabó en ${TOPE} s; última línea: $(tail -1 "$SALIDA/guion.log")" >&2
    exit 1
fi
RC=0
wait "$PID" || RC=$?
python3 - "$SALIDA/informe.json" "$RC" "$SALIDA/leaks.txt" "$QUIETO" <<'PY'
import json, re, sys
ruta, rc, ruta_leaks, quieto = sys.argv[1], int(sys.argv[2]), sys.argv[3], int(sys.argv[4])
try:
    texto = open(ruta_leaks).read()
except OSError:
    sys.exit("verificar_app: FALLA, no se pasó leaks (el guion no llegó a la pausa)")
if "is not debuggable" in texto or not re.search(r"^Process \d+: \d+ leaks? for \d+ total leaked bytes", texto, re.M):
    sys.exit(f"verificar_app: FALLA, leaks no pudo leer el proceso: {texto[:300]}")
resumen = re.search(r"^Process \d+: (\d+) leaks? for (\d+) total leaked bytes", texto, re.M)
# Cada bloque perdido sale en el árbol como «N (tamaño) [ROOT LEAK: ]0x… [bytes]». El lector se comprueba a sí mismo:
# los bloques leídos tienen que ser tantos como las fugas que declara leaks, o no se fía (un patrón que no casa daba 0
# grandes con 6 MB perdidos, 15-dic).
bloques = [int(t) for t in re.findall(
    r"^\s*\d+ \((?:[\d.]+[KMG]?|\d+ bytes?)\) (?!<< TOTAL >>).*?0x[0-9a-f]+>? \[(\d+)\]", texto, re.M)]
if len(bloques) != int(resumen.group(1)) or sum(bloques) != int(resumen.group(2)):
    sys.exit(f"verificar_app: FALLA, leí {len(bloques)} bloques ({sum(bloques)} bytes) y leaks declara "
             f"{resumen.group(1)} ({resumen.group(2)} bytes): revisa el lector")
grandes = [b for b in bloques if b >= 65536]
print(f"  leaks: {resumen.group(1)} fugas, {int(resumen.group(2)) / 1024:.1f} KB en total; de 64 KB o más: {len(grandes)}")
try:
    inf = json.load(open(ruta))
except OSError:
    sys.exit(f"verificar_app: FALLA, sin informe (salida {rc}); mira el guion.log junto a {ruta}")
for p in inf["pasos"]:
    datos = ", ".join(f"{k}={v:.4g}" if isinstance(v, float) else f"{k}={v}" for k, v in sorted(p.items()) if k != "paso")
    print(f"  {p['paso']}: {datos}")
if grandes:
    sys.exit(f"verificar_app: FALLA, fugas de 64 KB o más: {sorted(grandes, reverse=True)[:5]} (mira leaks.txt)")
if not inf["ok"] or rc != 0:
    uso = (f" — alguien usó el teclado o el ratón durante la corrida (quieto como mínimo {quieto} s): los pasos de menús y"
           " teclas fallan sin la app delante; repetirla sin tocar el Mac") if quieto < 5 else ""
    sys.exit(f"verificar_app: FALLA (salida {rc}): {inf['fallos']}{uso}")
print(f"verificar_app: ok en {inf['segundos']:.1f} s, motor {inf['motor']}")
PY
