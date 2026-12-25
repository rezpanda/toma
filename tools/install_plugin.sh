#!/usr/bin/env bash
# Empaqueta e instala el VST3 y el CLAP en ~/Library/Audio/Plug-Ins/. El AU, con tools/build_au.sh --install.
# Para quitarlo: rm -rf ~/Library/Audio/Plug-Ins/{VST3,CLAP,Components}/"Toma".*
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH=/opt/homebrew/opt/rustup/bin:$PATH
NAME="Toma"
cargo xtask bundle auto-sample --release
for fmt in VST3 CLAP; do
  ext=$(tr '[:upper:]' '[:lower:]' <<<"$fmt")
  dst=~/Library/Audio/Plug-Ins/$fmt
  mkdir -p "$dst"
  rm -rf "$dst/$NAME.$ext"
  cp -R "target/bundled/$NAME.$ext" "$dst/"
  echo "instalado en $dst/$NAME.$ext"
done
