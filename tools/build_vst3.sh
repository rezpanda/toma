#!/usr/bin/env bash
# VST3 universal con clap-wrapper, sin vst3-sys (GPL). Deja target/bundled/Toma.vst3. No instala ni descarga nada:
# clap-wrapper y los SDK de VST3 y CLAP se esperan en target/sdk/{clap-wrapper-src,vst3sdk,clap}: los baja, una vez,
# tools/trae_sdk.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH=/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH
for d in clap-wrapper-src vst3sdk clap; do
  [[ -d target/sdk/$d ]] || { echo "falta target/sdk/$d: tools/trae_sdk.sh" >&2; exit 1; }
done
cargo xtask bundle-universal auto-sample --release
# clap-wrapper se parchea en una copia limpia (vst3/clap_wrapper.patch); CMake guarda su ruta en caché
rm -rf target/vst3-build target/vst3-wrapper-src target/bundled/Toma.vst3
cp -R target/sdk/clap-wrapper-src target/vst3-wrapper-src
patch -s -d target/vst3-wrapper-src -p1 < vst3/clap_wrapper.patch
cmake -S vst3 -B target/vst3-build -DCMAKE_BUILD_TYPE=Release -DV3_CLAP="$PWD/target/bundled/Toma.clap" \
  -DVST3_SDK_ROOT="$PWD/target/sdk/vst3sdk" -DCLAP_SDK_ROOT="$PWD/target/sdk/clap" \
  -DFETCHCONTENT_SOURCE_DIR_CLAP-WRAPPER="$PWD/target/vst3-wrapper-src"
cmake --build target/vst3-build --config Release -j "${JOBS:-8}"
out=target/bundled/Toma.vst3
cp -R "$(find target/vst3-build -maxdepth 2 -name Toma.vst3 -type d | head -1)" "$out"
codesign --force --deep --sign - "$out"
codesign --verify --deep --strict "$out"
echo "VST3: $out"
