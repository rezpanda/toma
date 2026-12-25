#!/usr/bin/env bash
# Trae a target/sdk/ lo que necesitan tools/build_vst3.sh y tools/build_au.sh, en commits exactos. target/ no va al repo.
# Es lo único que descarga (unos 60 MB, de GitHub); lo que ya está en su commit y sin cambios no se toca.
#
#   clap-wrapper-src  v0.17.0             MIT         el envoltorio: CLAP → VST3 y AU (se parchea en una copia, no aquí)
#   vst3sdk           v3.8.0_build_66     MIT         sin doc, tutorials ni vstgui4: no se usan (hasta la 3.7, GPLv3 o contrato)
#   clap              1.2.10              MIT
#   AudioUnitSDK      AudioUnitSDK-1.1.0  Apache-2.0  solo para el AU
#
# uso: tools/trae_sdk.sh             trae lo que falte y comprueba
#      tools/trae_sdk.sh --comprueba solo comprueba, sin red
set -euo pipefail
cd "$(dirname "$0")/.."
solo=${1:-}
mkdir -p target/sdk
mal=0
trae() {
  local dir=target/sdk/$1 url=$2 commit=$3; shift 3
  if [[ ! -e $dir && $solo != --comprueba ]]; then
    git init -q "$dir"
    git -C "$dir" remote add origin "$url"
    git -C "$dir" fetch -q --depth 1 origin "$commit"
    git -C "$dir" -c advice.detachedHead=false checkout -q FETCH_HEAD
    # los submódulos quedan en el commit que fija el propio SDK
    if (($#)); then git -C "$dir" submodule update -q --init --depth 1 "$@"; fi
  fi
  local hay sub
  hay=$([[ -e $dir/.git ]] && git -C "$dir" rev-parse HEAD || echo "no está")
  if [[ $hay != "$commit" ]]; then
    echo "MAL: $dir: hace falta $commit y hay: $hay (quita esa carpeta y repite sin --comprueba)" >&2; mal=1; return
  fi
  for sub in "$@"; do
    [[ $(git -C "$dir" submodule status "$sub") == " "* ]] || { echo "MAL: $dir/$sub no está o es otro commit" >&2; mal=1; }
  done
  [[ -z $(git -C "$dir" status --porcelain) ]] || { echo "MAL: $dir tiene cambios" >&2; mal=1; }
  echo "$dir: $commit"
}
trae clap-wrapper-src https://github.com/free-audio/clap-wrapper.git 806bba0a5f792e3966b99c1561ab9952d3316d7c
trae vst3sdk https://github.com/steinbergmedia/vst3sdk.git 9fad9770f2ae8542ab1a548a68c1ad1ac690abe0 base cmake pluginterfaces public.sdk
trae clap https://github.com/free-audio/clap.git 195b42a004144fab0b3cf95e9c067187d15365b7
trae AudioUnitSDK https://github.com/apple/AudioUnitSDK.git 53a9a2008aae7fb1b0a9f093dd523b9b12f6c0d9
exit $mal
