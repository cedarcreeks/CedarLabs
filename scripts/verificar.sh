#!/usr/bin/env bash
# La verificación del proyecto, la que corre el pre-commit. Cada parte dice qué pasó, y una que falle para lo que sigue:
#   1. lo que tarda segundos, a la vez: la copia de lightcraft-gpu (scripts/comprobar_vendor.sh), el formato, las licencias
#      y los tests de la semilla (hooks y plantillas);
#   2. clippy sin avisos;
#   3. a la vez: los tests del motor (scripts/tests_motor.py) y, por otro lado, la frontera C usada desde C
#      (engine/crates/cedar-bridge/tests/c/humo.c) y la app Swift, compilada y con las comprobaciones de CedarChecks (DT001).
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
# Todo lo temporal, en una carpeta que se borra al acabar: los tests dejaban ~100 por corrida (6.400, 1,1 GB; 22-dic).
TMPDIR=$(mktemp -d "${TMPDIR:-/tmp}/cedar-verificar.XXXXXX")
export TMPDIR
trap 'rm -rf "$TMPDIR"' EXIT

# Corre varias partes a la vez y espera a todas. De la que va bien se ven sus últimas líneas; la que falla sale entera y al
# final, que es lo que enseña el pre-commit.
a_la_vez() {
  local p pids=() mal=() i=0
  for p in "$@"; do "$p" > "$TMPDIR/$p.log" 2>&1 & pids+=($!); done
  for p in "$@"; do
    if wait "${pids[$i]}"; then tail -4 "$TMPDIR/$p.log"; else mal+=("$p"); fi
    i=$((i + 1))
  done
  [ ${#mal[@]} = 0 ] && return 0
  for p in "${mal[@]}"; do cat "$TMPDIR/$p.log"; echo "FALLA: $p"; done
  return 1
}

vendor() { bash scripts/comprobar_vendor.sh; }

formato() { cd engine && cargo fmt --all --check && echo "motor: formato bien"; }

licencias() {
  # Observa desde el 15-dic y bloquea desde el 29-dic-2026: un control nuevo entra observando (regla 9 de ~/.claude/CLAUDE.md).
  local rc=0
  python3 scripts/licencias.py > "$TMPDIR/licencias.txt" 2>&1 || rc=1
  if [ $rc = 0 ]; then head -1 "$TMPDIR/licencias.txt"; return 0; fi
  cat "$TMPDIR/licencias.txt"
  if [ "$(date +%Y%m%d)" -ge 20261229 ]; then return 1; fi
  echo "AVISO: licencia fuera de la lista (aún observando); mirarla y, si vale, añadirla a scripts/licencias.py y THIRD_PARTY.md"
}

semilla() {
  # La copia pública no lleva tests/ (juzgan los hooks y las notas del repositorio de trabajo).
  if [ ! -d tests ]; then echo "semilla: no está en esta copia"; return 0; fi
  uv run --no-project --quiet --with pytest pytest -q -p no:cacheprovider -ra tests
}

# Que los dos PowerGrade de Resolve llevan lo que dicen (T070). Que Resolve los dibuja igual se mide en Resolve, no aquí.
powergrade() {
  python3 -c 'import compression.zstd' 2> /dev/null || { echo "powergrade: SIN COMPROBAR, pide Python 3.14"; return 0; }
  python3 scripts/powergrade.py --probar
}

motor() { python3 scripts/tests_motor.py; }

# Dentro de `a_la_vez`, bash no para solo al primer error (`wait … ||` apaga el `set -e`): cada paso lleva su `|| return 1`.
frontera_y_app() {
  bash scripts/compilar_motor.sh || return 1  # con las mismas opciones que la app: con otras, cargo recompila todo cada vez
  # Los frameworks, por la GPU de Lightcraft (wgpu sobre Metal, I13.6, DT051): Swift los enlaza solo; un programa en C, no.
  cc -std=c11 -Wall -Wextra -Werror -O1 -mmacosx-version-min=15.0 -I engine/crates/cedar-bridge/include \
    engine/crates/cedar-bridge/tests/c/humo.c engine/target/release/libcedar_bridge.a -lc -lm -liconv \
    -framework Metal -framework QuartzCore -framework Foundation -framework CoreGraphics -lobjc -o "$TMPDIR/humo" || return 1
  "$TMPDIR/humo" engine/fixtures/p3_16.tif "$TMPDIR/salida.tif" || return 1
  [ -f app/Package.swift ] || { echo "app: no está"; return 0; }
  # Todo el paquete, no sólo CedarChecks: el 15-dic un cambio del modelo rompió la app (Studio) y la suite pasó, porque
  # `swift run CedarChecks` sólo compila lo que CedarChecks importa.
  swift build --package-path app -q || return 1
  swift run --package-path app -q CedarChecks || return 1
}

echo "== lo rápido: lightcraft-gpu es Lightcraft más su parche (T038), formato, licencias y semilla"
a_la_vez vendor formato licencias semilla powergrade
echo "== motor: clippy"
(cd engine && cargo clippy -q --all-targets -- -D warnings)
echo "== motor, y frontera C con la app"
a_la_vez motor frontera_y_app
echo "verificar: $(tail -1 "$TMPDIR/motor.log"); app: $(tail -1 "$TMPDIR/frontera_y_app.log"); semilla: $(tail -1 "$TMPDIR/semilla.log")"
