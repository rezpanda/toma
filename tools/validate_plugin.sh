#!/usr/bin/env bash
# Empaqueta y pasa los validadores sobre el plugin:
#   - pluginval (Tracktion) sobre el VST3: 44,1/48/96 kHz y bloques de 1 a 4096;
#   - clap-validator (free-audio) sobre el CLAP (la base del AU de tools/build_au.sh).
# Los validadores se descargan una vez en target/validators/ (no van al repo).
# uso: tools/validate_plugin.sh (STRICTNESS=1..10, por defecto 10; DEBUG=1 valida el bundle debug)
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH=/opt/homebrew/opt/rustup/bin:$PATH
CRATE=auto-sample NAME="Toma"
if [[ -n "${DEBUG:-}" ]]; then cargo xtask bundle "$CRATE"; else cargo xtask bundle "$CRATE" --release; fi
V=target/validators
VST3="target/bundled/$NAME.vst3"
CLAP="target/bundled/$NAME.clap"

PV=$V/pv/pluginval.app/Contents/MacOS/pluginval
if [[ ! -x $PV ]]; then
  mkdir -p $V/pv
  curl -sL -o $V/pv/pv.zip https://github.com/Tracktion/pluginval/releases/download/v1.0.4/pluginval_macOS.zip
  (cd $V/pv && unzip -oq pv.zip)
fi
CV=$(find $V/cv -name clap-validator -type f -perm -u+x 2>/dev/null | head -1 || true)
if [[ -z $CV ]]; then
  mkdir -p $V/cv
  curl -sL -o $V/cv/cv.zip https://github.com/free-audio/clap-validator/releases/download/0.4.1/clap-validator-0.4.1-127-g152b982-macos-universal.zip
  (cd $V/cv && unzip -oq cv.zip && for t in *.tar.gz; do tar xzf "$t"; done)
  CV=$(find $V/cv -name clap-validator -type f -perm -u+x | head -1)
fi

echo "== pluginval (VST3) =="
# En debug, sin las pruebas de interfaz: baseview (la ventana) dispara una comprobación de depuración de Rust al
# abrirla; lo que interesa del bundle debug es `assert_process_allocs` en `process`. La UI se valida en release.
GUI=(); [[ -n "${DEBUG:-}" ]] && GUI=(--skip-gui-tests)
$PV --strictness-level "${STRICTNESS:-10}" --sample-rates 44100,48000,96000 ${GUI[@]+"${GUI[@]}"} \
  --block-sizes 1,16,64,256,512,1024,4096 --timeout-ms 600000 --validate "$VST3"
echo "== clap-validator (CLAP) =="
$CV validate "$CLAP"
