#!/usr/bin/env bash
# Construye (tools/build_vst3.sh) e instala el VST3 y el CLAP en ~/Library/Audio/Plug-Ins/. El AU, con tools/build_au.sh --install.
# Para quitarlo: rm -rf ~/Library/Audio/Plug-Ins/{VST3,CLAP,Components}/"Toma".*
# VST3_HECHO=1: instala lo que hay en target/bundled/ sin reconstruirlo.
set -euo pipefail
cd "$(dirname "$0")/.."
NAME="Toma"
[[ -n "${VST3_HECHO:-}" ]] || tools/build_vst3.sh
tools/comprueba_bundles.sh "target/bundled/Toma.vst3" "target/bundled/Toma.clap"
for fmt in VST3 CLAP; do
  ext=$(tr '[:upper:]' '[:lower:]' <<<"$fmt")
  dst=~/Library/Audio/Plug-Ins/$fmt
  mkdir -p "$dst"
  rm -rf "$dst/$NAME.$ext"
  cp -R "target/bundled/$NAME.$ext" "$dst/"
  echo "instalado en $dst/$NAME.$ext"
done
