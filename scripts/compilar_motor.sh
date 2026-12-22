#!/usr/bin/env bash
# Compila la biblioteca estática del motor que enlaza la app (engine/target/release/libcedar_bridge.a).
set -euo pipefail
cd "$(dirname "$0")/../engine"
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
# Sin esto, cada mensaje de pánico lleva dentro la ruta de este Mac, con el nombre de quien compila (463 en la app, 22-dic).
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/home"
cargo build -q --release -p cedar-bridge
ls -l target/release/libcedar_bridge.a | awk '{print "motor: libcedar_bridge.a, " $5 " bytes"}'
