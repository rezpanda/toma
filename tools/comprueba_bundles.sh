#!/usr/bin/env bash
# Comprueba los bundles que se van a instalar o repartir: universales, bien firmados, sin rastro de vst3-sys (GPLv3) y, los
# que llevan un .clap dentro (VST3 y AU de clap-wrapper), con el mismo que hay en target/bundled/.
# uso: tools/comprueba_bundles.sh BUNDLE...
set -euo pipefail
raiz=$(cd "$(dirname "$0")/.." && pwd)
w=$(mktemp -d); trap 'rm -rf "$w"' EXIT
mal() { echo "ERROR: $*" >&2; exit 1; }
# sin la firma, que cambia de una copia a otra
sin_firma() { cp "$1" "$2"; codesign --remove-signature "$2"; }

for b in "$@"; do
  [[ -d "$b" ]] || mal "falta $b"
  n=$(basename "$b"); n=${n%.*}
  bins=("$b/Contents/MacOS/$n")
  dentro="$b/Contents/PlugIns/$n.clap/Contents/MacOS/$n"
  case $b in
    *.clap) ;;
    *) [[ -f "$dentro" ]] || mal "$b no lleva el .clap dentro: es el antiguo, no el de clap-wrapper"
       bins+=("$dentro") ;;
  esac
  for bin in "${bins[@]}"; do
    [[ -f "$bin" ]] || mal "falta $bin"
    arq=$(lipo -archs "$bin")
    [[ " $arq " == *" arm64 "* && " $arq " == *" x86_64 "* ]] || mal "no es universal ($arq): $bin"
    nm -arch all "$bin" > "$w/nm" 2>/dev/null || mal "nm no puede leer $bin"
    # sin símbolos no se podría saber: el resultado «no hay» solo vale si están
    (($(wc -l < "$w/nm") > 500)) || mal "$bin no tiene símbolos: no se puede comprobar que no lleve vst3-sys"
    # el 8 es la longitud del nombre del crate en el símbolo (clap-wrapper tiene un get_vst3_compatibility)
    ! grep -Eq '8vst3_(sys|com)' "$w/nm" || mal "$bin lleva vst3-sys (GPLv3): es el antiguo"
    if [[ "$bin" == *.clap/* ]]; then
      ! grep -q ' _GetPluginFactory$' "$w/nm" || mal "$bin exporta también un VST3: es el antiguo"
    fi
  done
  if ((${#bins[@]} == 2)); then
    sin_firma "$dentro" "$w/a"; sin_firma "$raiz/target/bundled/$n.clap/Contents/MacOS/$n" "$w/b"
    cmp -s "$w/a" "$w/b" || mal "el .clap de $b no es el de target/bundled/$n.clap: hay que reconstruirlo"
  fi
  codesign --verify --deep --strict "$b" || mal "firma: $b"
  echo "bien: $b"
done
