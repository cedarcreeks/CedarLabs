#!/usr/bin/env bash
# Construye build/app.noindex/CedarLabs.app (release): motor Rust, app Swift, Info.plist, icono, símbolo y firma ad hoc.
# Uso: bash scripts/empaquetar.sh   → imprime la ruta del .app
# La carpeta acaba en «.noindex» para que Spotlight no la ofrezca junto a la de /Applications (22-dic: un `.metadata_never_index`
# no la esconde; medido con mdfind).
set -euo pipefail
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
APP="$RAIZ/build/app.noindex/CedarLabs.app"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$RAIZ/engine/Cargo.toml" | head -1)"
[ -n "$VERSION" ] || { echo "empaquetar: no encuentro la versión del motor" >&2; exit 1; }
# «0.2.0-beta.1» se enseña «0.2 beta 1»; la compilación es el número de commits, y el commit va entero en CedarCommit.
VISIBLE="$(printf '%s' "$VERSION" | sed -E 's/^([0-9]+\.[0-9]+)\.0-beta\.([0-9]+)$/\1 beta \2/')"
COMPILACION="$(git -C "$RAIZ" rev-list --count HEAD)"
COMMIT="$(git -C "$RAIZ" rev-parse HEAD)"
[ -z "$(git -C "$RAIZ" status --porcelain -- app engine brand scripts)" ] || COMMIT="$COMMIT con cambios sin subir"

# La que conduce un guion lleva otro identificador, y con él sus propios ajustes: con el de siempre, una prueba escondió la barra lateral
# de la app instalada (T102). `CEDAR_PRUEBAS=1` lo pide quien la conduce; nunca quien instala o publica.
IDENTIFICADOR=com.cedarcreeks.CedarLabs
[ "${CEDAR_PRUEBAS:-0}" != 1 ] || IDENTIFICADOR=com.cedarcreeks.CedarLabs.pruebas

export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
bash "$RAIZ/scripts/compilar_motor.sh" >&2
# `#filePath` y los mensajes de Swift, sin la ruta de este Mac (como el motor, en compilar_motor.sh).
SIN_RUTA=(-Xswiftc -file-prefix-map -Xswiftc "$RAIZ=/cedarlabs")
# Los defectos plantados se ensayan con la compilación de depuración, que tarda 3 s y no 35 (23-dic). Sólo vale junto a CEDAR_DEPURABLE,
# que nunca pone quien instala o publica: lo que sale de aquí para usarse va siempre optimizado.
CONFIG=release
if [ "${CEDAR_DEPURABLE:-0}" = 1 ] && [ "${CEDAR_CONFIG:-release}" = debug ]; then CONFIG=debug; SIN_RUTA=(); fi
swift build -q -c "$CONFIG" --package-path "$RAIZ/app" --product CedarLabs ${SIN_RUTA[@]+"${SIN_RUTA[@]}"} >&2
BIN="$(swift build -c "$CONFIG" --package-path "$RAIZ/app" --show-bin-path ${SIN_RUTA[@]+"${SIN_RUTA[@]}"})/CedarLabs"
[ -x "$BIN" ] || { echo "empaquetar: no está el ejecutable $BIN" >&2; exit 1; }

# El driver propio del V100 (T044): el programa de la misma versión de CedarScan que pone la ventana. Ésta lo ofrece si lo
# encuentra junto al ejecutable.
CEDARSCAN="$RAIZ/app/.build/checkouts/CedarScan"
# Al cambiar de versión, el gestor de paquetes de Swift deja su copia entera en sólo lectura, también lo ya compilado dentro
# de ella, y cargo no puede ni abrir su cerrojo («Permission denied», 23-dic-2026). Sólo lo compilado: el código se queda así.
[ ! -d "$CEDARSCAN/.build" ] || chmod -R u+w "$CEDARSCAN/.build"
V100="$(bash "$CEDARSCAN/scripts/driver.sh")"
[ -x "$V100" ] || { echo "empaquetar: no está el driver del V100: $V100" >&2; exit 1; }

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m 0755 "$BIN" "$APP/Contents/MacOS/CedarLabs"
install -m 0755 "$V100" "$APP/Contents/MacOS/cedar-v100"
strip -S "$APP/Contents/MacOS/CedarLabs"  # la tabla de depuración guarda la ruta de cada .o de este Mac (60, 22-dic)
install -m 0644 "$RAIZ/brand/CedarLabs.icns" "$APP/Contents/Resources/CedarLabs.icns"
install -m 0644 "$RAIZ/brand/pdf/simbolo.pdf" "$APP/Contents/Resources/simbolo.pdf"
install -m 0644 "$RAIZ/brand/pdf/simbolo_invertido.pdf" "$APP/Contents/Resources/simbolo_invertido.pdf"
# Las fotos de muestra (T055), con su huella comprobada dentro del paquete.
mkdir -p "$APP/Contents/Resources/muestras"
install -m 0644 "$RAIZ"/app/Resources/muestras/* "$APP/Contents/Resources/muestras/"
(cd "$APP/Contents/Resources/muestras" && shasum -a 256 -s -c SHA256SUMS) || { echo "empaquetar: las fotos de muestra no son las del repo" >&2; exit 1; }
# Las licencias y los avisos de todo lo que lleva dentro: quien recibe la app los recibe con ella.
python3 "$RAIZ/scripts/licencias.py" --textos "$APP/Contents/Resources/LICENSES.txt" >&2
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>$IDENTIFICADOR</string>
  <key>CFBundleName</key><string>CedarLabs</string>
  <key>CFBundleDisplayName</key><string>CedarLabs</string>
  <key>CFBundleExecutable</key><string>CedarLabs</string>
  <key>CFBundleIconFile</key><string>CedarLabs</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VISIBLE</string>
  <key>CFBundleVersion</key><string>$COMPILACION</string>
  <key>CedarCommit</key><string>$COMMIT</string>
  <key>CFBundleDevelopmentRegion</key><string>es</string>
  <key>LSMinimumSystemVersion</key><string>15.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.photography</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>NSLocalNetworkUsageDescription</key><string>Para copiar fotos de una cámara Fujifilm por la wifi de la propia cámara.</string>
</dict>
</plist>
PLIST
plutil -lint "$APP/Contents/Info.plist" >&2
# Lo de dentro se firma antes que la app.
codesign --force --sign - --timestamp=none "$APP/Contents/MacOS/cedar-v100" >&2
# CEDAR_DEPURABLE=1 (lo usa verificar_app.sh): firma con get-task-allow para que `leaks` pueda leer el proceso entero.
if [ "${CEDAR_DEPURABLE:-0}" = 1 ]; then
    DER="$RAIZ/build/depurable.entitlements"
    printf '%s\n' '<?xml version="1.0" encoding="UTF-8"?>' \
        '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">' \
        '<plist version="1.0"><dict><key>com.apple.security.get-task-allow</key><true/></dict></plist>' > "$DER"
    codesign --force --sign - --timestamp=none --entitlements "$DER" "$APP" >&2
else
    codesign --force --sign - --timestamp=none "$APP" >&2
fi
codesign --verify --strict --deep "$APP" >&2
# Arranca dentro del paquete: sin nada que hacer, dice su uso y no toca el USB.
# Nada de quien la compila: ni su carpeta ni su nombre de usuario. En los bytes de todo lo que lleva: `strings -a` no mira la
# tabla de símbolos y daba por limpia una app con 60 rutas.
if [ "$CONFIG" = release ] && CON_RUTA="$(LC_ALL=C grep -rlaF "$HOME/" "$APP")"; then
    echo "empaquetar: hay rutas de este Mac dentro de: $CON_RUTA" >&2; exit 1
fi
DICE="$("$APP/Contents/MacOS/cedar-v100" 2>&1 || true)"
case "$DICE" in *"usage: cedar-v100"*) ;; *) echo "empaquetar: el driver del V100 no arranca: $DICE" >&2; exit 1 ;; esac
echo "$APP"
