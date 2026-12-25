#!/usr/bin/env bash
# Construye un Audio Unit (aumu, un instrumento) con clap-wrapper: .clap universal → .component en target/bundled/.
# Con --install lo copia a ~/Library/Audio/Plug-Ins/Components/ y pasa auval. Códigos: aumu AtSm Rzpd.
# Necesita CMake; no descarga nada: ver «fuentes» más abajo. uso: tools/build_au.sh [--install]
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH=/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH
command -v cmake >/dev/null || { echo "falta CMake: brew install cmake" >&2; exit 1; }

CRATE=auto-sample NAME="Toma" BUNDLE_ID=com.rezpanda.auto-sample SUBTYPE=AtSm

# CLAP_HECHO=1: usa el .clap que ya está en target/bundled/ (el mismo del VST3) sin recompilarlo.
if [[ -z "${CLAP_HECHO:-}" ]]; then
  for t in aarch64-apple-darwin x86_64-apple-darwin; do
    rustup target list --installed | grep -qx "$t" || rustup target add "$t"
  done
  cargo xtask bundle-universal "$CRATE" --release
fi

# fuentes: las mismas que el VST3, más el AudioUnitSDK 1.1.0 de Apple (Apache 2.0). El parche de vst3/ no hace falta:
# solo toca los archivos del VST3.
sdk=$PWD/target/sdk
for d in clap-wrapper-src clap AudioUnitSDK; do
  [[ -d "$sdk/$d" ]] || { echo "falta $sdk/$d: tools/trae_sdk.sh" >&2; exit 1; }
done

build=target/au-build
cmake -S au -B "$build" -DCMAKE_BUILD_TYPE=Release -DFETCHCONTENT_FULLY_DISCONNECTED=ON \
  -DFETCHCONTENT_SOURCE_DIR_CLAP-WRAPPER="$sdk/clap-wrapper-src" -DCLAP_SDK_ROOT="$sdk/clap" \
  -DAUDIOUNIT_SDK_ROOT="$sdk/AudioUnitSDK" -DAU_CLAP="$PWD/target/bundled/$NAME.clap" \
  -DAU_NAME="$NAME" -DAU_BUNDLE_ID="$BUNDLE_ID" -DAU_SUBTYPE="$SUBTYPE" >/dev/null
# --clean-first: el .clap y el Info.plist se copian al construir; sin limpiar, un .clap nuevo no entraría.
cmake --build "$build" --config Release --clean-first -j "${JOBS:-8}" >/dev/null

comp="target/bundled/$NAME.component"
rm -rf "$comp"
cp -R "$build/$NAME.component" "$comp"
codesign --force --deep --sign - "$comp"
codesign --verify --deep --strict "$comp"
echo "AU: $comp"

if [[ "${1:-}" == "--install" ]]; then
  dst=~/Library/Audio/Plug-Ins/Components
  mkdir -p "$dst"
  rm -rf "$dst/$NAME.component"
  cp -R "$comp" "$dst/"
  echo "instalado en $dst/$NAME.component"
  # macOS se entera solo de que hay un AU nuevo, pero puede tardar unos segundos
  for _ in 1 2 3 4 5 6; do auval -a 2>/dev/null | grep -q "aumu $SUBTYPE Rzpd" && break; sleep 2; done
  if ! auval -strict -v aumu "$SUBTYPE" Rzpd >target/auval.log 2>&1; then tail -30 target/auval.log; fi
  grep -E "AU VALIDATION (SUCCEEDED|FAILED)" target/auval.log
fi
