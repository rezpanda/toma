#!/usr/bin/env bash
# Construye (tools/build_vst3.sh) y pasa los validadores sobre el plugin:
#   - pluginval (Tracktion) sobre el VST3: 44,1/48/96 kHz y bloques de 1 a 4096;
#   - clap-validator (free-audio) sobre el CLAP (la base del AU de tools/build_au.sh).
# Los validadores se descargan una vez en target/validators/ (no van al repo); con VALIDATORS=carpeta se usan los de ahí.
# uso: tools/validate_plugin.sh (STRICTNESS=1..10, por defecto 10; VST3_HECHO=1 no reconstruye;
#      DEBUG=1 valida solo el CLAP, en debug: assert_process_allocs. Después hay que reconstruir target/bundled/)
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH=/opt/homebrew/opt/rustup/bin:$PATH
CRATE=auto-sample NAME="Toma"
if [[ -n "${DEBUG:-}" ]]; then
  cargo xtask bundle "$CRATE"
else
  [[ -n "${VST3_HECHO:-}" ]] || tools/build_vst3.sh
  tools/comprueba_bundles.sh "target/bundled/Toma.vst3" "target/bundled/Toma.clap"
fi
V=${VALIDATORS:-target/validators}
VST3="target/bundled/$NAME.vst3"
CLAP="target/bundled/$NAME.clap"

PV="$V/pv/pluginval.app/Contents/MacOS/pluginval"
if [[ ! -x $PV ]]; then
  [[ -z "${VALIDATORS:-}" ]] || { echo "falta $PV" >&2; exit 1; }
  mkdir -p $V/pv
  curl -sL -o $V/pv/pv.zip https://github.com/Tracktion/pluginval/releases/download/v1.0.4/pluginval_macOS.zip
  (cd $V/pv && unzip -oq pv.zip)
fi
CV=$(find "$V/cv" -name clap-validator -type f -perm -u+x 2>/dev/null | head -1 || true)
if [[ -z $CV ]]; then
  [[ -z "${VALIDATORS:-}" ]] || { echo "falta clap-validator en $V/cv" >&2; exit 1; }
  mkdir -p $V/cv
  curl -sL -o $V/cv/cv.zip https://github.com/free-audio/clap-validator/releases/download/0.4.1/clap-validator-0.4.1-127-g152b982-macos-universal.zip
  (cd $V/cv && unzip -oq cv.zip && for t in *.tar.gz; do tar xzf "$t"; done)
  CV=$(find "$V/cv" -name clap-validator -type f -perm -u+x | head -1)
fi

if [[ -z "${DEBUG:-}" ]]; then
  echo "== pluginval (VST3) =="
  "$PV" --strictness-level "${STRICTNESS:-10}" --sample-rates 44100,48000,96000 \
    --block-sizes 1,16,64,256,512,1024,4096 --timeout-ms 600000 --validate "$VST3"
fi
echo "== clap-validator (CLAP) =="
"$CV" validate "$CLAP"
