#!/usr/bin/env bash
# Cada copia parcheada de Lightcraft (engine/vendor/lightcraft-gpu, T038; engine/vendor/lightcraft-film, B1) es la de
# Lightcraft en la rev que fija Cargo.lock más su CEDARLABS.patch, y nada más: su `src/`, su Cargo.toml original y sus licencias, contra el checkout de esa
# rev que cargo ya tiene (el de lightcraft-pipeline, del mismo repositorio). Sale distinto de 0, diciendo qué difiere, si
# alguien toca la copia sin pasar por el parche o si el parche ya no casa.
set -euo pipefail
cd "$(dirname "$0")/../engine"
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
M=$(cargo metadata -q --format-version 1 --offline | python3 -c 'import json, sys
d = json.load(sys.stdin)
print(next(p["manifest_path"] for p in d["packages"] if p["name"] == "lightcraft-pipeline"))')
RAIZ=$(dirname "$(dirname "$(dirname "$M")")")
# Cada copia y su crate en Lightcraft: la GPU (T038) y la conversión del negativo (B1).
for par in lightcraft-gpu:gpu lightcraft-film:film; do
    V=vendor/${par%%:*}
    ARRIBA="$RAIZ/crates/${par##*:}"
    [ -d "$ARRIBA/src" ] || { echo "comprobar_vendor: sin el checkout de Lightcraft en $ARRIBA"; exit 1; }
    T=$(mktemp -d)
    cp -R "$ARRIBA/src" "$T/src"
    (cd "$T" && patch -s -p1 --no-backup-if-mismatch < "$OLDPWD/$V/CEDARLABS.patch") || { echo "comprobar_vendor: el parche de $V no casa con Lightcraft"; rm -rf "$T"; exit 1; }
    diff -r "$T/src" "$V/src" || { echo "comprobar_vendor: $V no es Lightcraft más su CEDARLABS.patch"; rm -rf "$T"; exit 1; }
    rm -rf "$T"
    cmp -s "$ARRIBA/Cargo.toml" "$V/Cargo.toml.original" || { echo "comprobar_vendor: el Cargo.toml.original de $V no es el de Lightcraft"; exit 1; }
    for f in LICENSE-MIT LICENSE-APACHE NOTICE; do
        cmp -s "$RAIZ/$f" "$V/$f" || { echo "comprobar_vendor: el $f de $V no es el de Lightcraft"; exit 1; }
    done
    echo "comprobar_vendor: ${par%%:*} = Lightcraft $(basename "$RAIZ") + CEDARLABS.patch ($(command grep -c '^diff ' "$V/CEDARLABS.patch") ficheros)"
done
