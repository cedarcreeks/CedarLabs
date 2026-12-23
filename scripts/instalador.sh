#!/usr/bin/env bash
# Hace build/dist/CedarLabs.dmg, lo que se baja de Releases: la app y un enlace a Aplicaciones. Sólo Apple Silicon.
# Comprueba lo que recibe quien lo abre: la firma, que es el commit de este clon y que lleva las licencias.
# Uso: bash scripts/instalador.sh
set -euo pipefail
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
DIST="$RAIZ/build/dist"
TMP="$(mktemp -d)"
limpiar() { hdiutil detach "$TMP/mnt" -quiet 2>/dev/null || true; rm -rf "$TMP"; }
trap limpiar EXIT
fallo() { echo "instalador: $*" >&2; exit 1; }
[ -z "$(git -C "$RAIZ" status --porcelain)" ] || fallo "hay cambios sin commit"
APP="$(bash "$RAIZ/scripts/empaquetar.sh")"
mkdir -p "$DIST" "$TMP/dmg" "$TMP/mnt"
ditto "$APP" "$TMP/dmg/CedarLabs.app"
ln -s /Applications "$TMP/dmg/Applications"
rm -f "$DIST/CedarLabs.dmg"
hdiutil create -volname CedarLabs -srcfolder "$TMP/dmg" -fs HFS+ -format UDZO -quiet "$DIST/CedarLabs.dmg"

hdiutil attach "$DIST/CedarLabs.dmg" -readonly -nobrowse -quiet -mountpoint "$TMP/mnt"
DENTRO="$TMP/mnt/CedarLabs.app"
[ "$(readlink "$TMP/mnt/Applications")" = /Applications ] || fallo "el .dmg no lleva el enlace a Aplicaciones"
codesign --verify --strict --deep "$DENTRO" || fallo "la firma de la app del .dmg no vale"
if codesign -d --entitlements - "$DENTRO" 2>/dev/null | grep -q get-task-allow; then fallo "es la app de las pruebas"; fi
[ "$(plutil -extract CedarCommit raw "$DENTRO/Contents/Info.plist")" = "$(git -C "$RAIZ" rev-parse HEAD)" ] || fallo "no es de este commit"
plutil -extract NSLocalNetworkUsageDescription raw "$DENTRO/Contents/Info.plist" >/dev/null || fallo "no dice para qué quiere la red local: macOS no la dejaría llegar a la cámara"
grep -q "Lightcraft" "$DENTRO/Contents/Resources/LICENSES.txt" || fallo "no lleva las licencias"
echo "instalador: CedarLabs $(plutil -extract CFBundleShortVersionString raw "$DENTRO/Contents/Info.plist"), $(lipo -archs "$DENTRO/Contents/MacOS/CedarLabs")"
shasum -a 256 "$DIST/CedarLabs.dmg"
