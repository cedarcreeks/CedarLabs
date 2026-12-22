#!/usr/bin/env bash
# La verificación del proyecto, la que corre el pre-commit. Cada paso dice qué pasó y para la cadena si falla:
#   1. motor Rust: la copia de lightcraft-gpu (scripts/comprobar_vendor.sh), formato, clippy sin avisos y tests
#      (unitarios, de propiedades y de integración);
#   1b. la frontera C usada desde C (engine/crates/cedar-bridge/tests/c/humo.c);
#   2. app Swift (cuando exista app/): compilación y las comprobaciones de CedarChecks (DT001);
#   3. los tests de la semilla (hooks y plantillas).
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
# Todo lo temporal, en una carpeta que se borra al acabar: los tests dejaban ~100 por corrida (6.400, 1,1 GB; 22-dic).
TMPDIR=$(mktemp -d "${TMPDIR:-/tmp}/cedar-verificar.XXXXXX")
export TMPDIR
trap 'rm -rf "$TMPDIR"' EXIT

echo "== motor: la copia parcheada de lightcraft-gpu es Lightcraft más su parche (T038)"
bash scripts/comprobar_vendor.sh
echo "== motor: formato"
(cd engine && cargo fmt --all --check)
echo "== motor: clippy"
(cd engine && cargo clippy -q --all-targets -- -D warnings)
echo "== motor: tests"
MOTOR=$(cd engine && cargo test -q 2>&1) || { echo "$MOTOR"; exit 1; }
N_MOTOR=$(echo "$MOTOR" | awk '/^test result: ok\./ {s += $4} END {print s+0}')
echo "motor: $N_MOTOR tests"

echo "== frontera C: la cabecera y la biblioteca estática, desde un programa en C"
bash scripts/compilar_motor.sh > /dev/null  # con las mismas opciones que la app: con otras, cargo recompila todo cada vez
TMP_HUMO=$(mktemp -d "$TMPDIR/humo.XXXXXX")
# Los frameworks, por la GPU de Lightcraft (wgpu sobre Metal, I13.6, DT051): Swift los enlaza solo; un programa en C, no.
cc -std=c11 -Wall -Wextra -Werror -O1 -mmacosx-version-min=15.0 -I engine/crates/cedar-bridge/include \
  engine/crates/cedar-bridge/tests/c/humo.c engine/target/release/libcedar_bridge.a -lc -lm -liconv \
  -framework Metal -framework QuartzCore -framework Foundation -framework CoreGraphics -lobjc -o "$TMP_HUMO/humo"
# Sin tubería: un `| head` puede cortar al programa y su código de salida dejaría de ser el suyo.
"$TMP_HUMO/humo" engine/fixtures/p3_16.tif "$TMP_HUMO/salida.tif" > "$TMP_HUMO/humo.log" 2>&1 || { cat "$TMP_HUMO/humo.log"; exit 1; }
head -1 "$TMP_HUMO/humo.log"

echo "== licencias de lo que se enlaza (observando desde el 15-dic; bloquea desde el 29-dic-2026)"
# Un control nuevo entra observando (regla 9 de ~/.claude/CLAUDE.md): primero dice lo que habría parado.
if ! python3 scripts/licencias.py > "$TMP_HUMO/licencias.log" 2>&1; then
  cat "$TMP_HUMO/licencias.log"
  if [ "$(date +%Y%m%d)" -ge 20261229 ]; then exit 1; fi
  echo "AVISO: licencia fuera de la lista (aún observando); mirarla y, si vale, añadirla a scripts/licencias.py y THIRD_PARTY.md"
else
  head -1 "$TMP_HUMO/licencias.log"
fi

N_APP="sin app"
if [ -f app/Package.swift ]; then
  echo "== app: compilación y comprobaciones"
  bash scripts/compilar_motor.sh > /dev/null
  # Todo el paquete, no sólo CedarChecks: el 15-dic un cambio del modelo rompió la app (Studio) y la suite pasó, porque
  # `swift run CedarChecks` sólo compila lo que CedarChecks importa.
  swift build --package-path app -q > /dev/null 2>&1 || { swift build --package-path app 2>&1 | grep -E 'error' | head -20; exit 1; }
  APP=$(swift run --package-path app -q CedarChecks 2>&1) || { echo "$APP"; exit 1; }
  N_APP=$(echo "$APP" | tail -1)
  echo "app: $N_APP"
fi

echo "== semilla"
# La copia pública no lleva tests/ (juzgan los hooks y las notas del repositorio de trabajo).
if [ ! -d tests ]; then echo "verificar: motor $N_MOTOR passed; app: $N_APP"; exit 0; fi
SEMILLA=$(uv run --no-project --quiet --with pytest pytest -q -p no:cacheprovider -ra tests 2>&1) || { echo "$SEMILLA"; exit 1; }
echo "$SEMILLA" | tail -1
echo "verificar: motor $N_MOTOR passed; app: $N_APP; semilla $(echo "$SEMILLA" | tail -1)"
