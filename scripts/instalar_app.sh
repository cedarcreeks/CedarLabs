#!/usr/bin/env bash
# Instala CedarLabs en /Applications desde este repo (B5: la beta, sólo para este Mac, sin firma de Apple).
# Uso: bash scripts/instalar_app.sh             construye e instala
#      bash scripts/instalar_app.sh --revert    vuelve a la que había antes (o la quita si no había)
# Sólo instala lo que está en un commit subido: así se sabe qué código corre (CedarCommit, en su Info.plist). No toca la
# biblioteca: el motor guarda una copia antes de migrarla. Idempotente. CEDAR_DESTINO cambia la carpeta (para probarlo).
set -euo pipefail
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
DESTINO="${CEDAR_DESTINO:-/Applications}"
FINAL="$DESTINO/CedarLabs.app"
ANTES="$RAIZ/build/anterior.noindex/CedarLabs.app"
BIBLIOTECAS="${CEDAR_BIBLIOTECAS:-$HOME/Library/Application Support/CedarLabs}"
decir() { echo "instalar_app: $*"; }
fallo() { echo "instalar_app: $*" >&2; exit 1; }
commit_de() { plutil -extract CedarCommit raw "$1/Contents/Info.plist" 2>/dev/null || echo "sin commit"; }

# Cambiarle el programa a una app abierta la rompe a medias: se cierra antes (la cierra la persona, por si está trabajando).
if ps -axo comm= | grep -qxF "$FINAL/Contents/MacOS/CedarLabs"; then fallo "CedarLabs está abierta: ciérrala y repite"; fi

if [ "${1:-}" = "--revert" ]; then
    [ -d "$FINAL" ] || fallo "no hay ninguna en $DESTINO"
    if [ -d "$ANTES" ]; then
        rm -rf "$FINAL"
        ditto "$ANTES" "$FINAL"
        rm -rf "$ANTES"
        decir "vuelve la de antes ($(commit_de "$FINAL"))"
        # Una app anterior no abre una biblioteca que la nueva ya cambió de esquema, y lo dice; la copia es de antes del cambio.
        COPIA="$(find "$BIBLIOTECAS" -maxdepth 1 -name '*.esquema-*.sqlite' -print 2>/dev/null | sort -V | tail -1 || true)"
        [ -z "$COPIA" ] || decir "si dice que la biblioteca es más nueva, la de antes del cambio está en $COPIA"
    else
        rm -rf "$FINAL"
        decir "quitada de $DESTINO (no había otra antes)"
    fi
    exit 0
fi
[ $# -eq 0 ] || fallo "no conozco «$1»"

cd "$RAIZ"
[ -z "$(git status --porcelain -- app engine brand scripts)" ] || fallo "hay cambios sin commit en app, engine, brand o scripts"
git fetch -q origin
git merge-base --is-ancestor HEAD origin/main || fallo "el commit $(git rev-parse --short HEAD) no está subido"

APP="$(bash scripts/empaquetar.sh)"
[ "$(commit_de "$APP")" = "$(git rev-parse HEAD)" ] || fallo "el paquete no es de este commit: $(commit_de "$APP")"
# La de las pruebas lleva get-task-allow (`leaks` la lee entera); la que se instala, no.
if codesign -d --entitlements - "$APP" 2>/dev/null | grep -q get-task-allow; then fallo "el paquete es el de las pruebas"; fi

NUEVA="$DESTINO/.CedarLabs.nueva.app"
rm -rf "$NUEVA"
ditto "$APP" "$NUEVA"
codesign --verify --strict "$NUEVA" || fallo "la copia no pasa la firma"
if [ -d "$FINAL" ] && [ "$(commit_de "$FINAL")" != "$(commit_de "$NUEVA")" ]; then
    rm -rf "$ANTES"
    mkdir -p "$(dirname "$ANTES")"
    ditto "$FINAL" "$ANTES"
fi
rm -rf "$FINAL"
mv "$NUEVA" "$FINAL"
cmp "$APP/Contents/MacOS/CedarLabs" "$FINAL/Contents/MacOS/CedarLabs" || fallo "lo instalado no es lo construido"
decir "CedarLabs $(plutil -extract CFBundleShortVersionString raw "$FINAL/Contents/Info.plist") ($(git rev-parse --short HEAD)) en $FINAL"
