#!/usr/bin/env bash
# Compila el host de compara_vst3.cpp y compara un VST3 antiguo con el nuevo, por partes y a la vez. No instala nada.
# DATOS: tomas SINTÉTICAS (tomaA, tomaB, tomaC) y proyectos.tsv; si faltan, las hace harness/examples/compara_tomas.rs.
# Nunca sessions/.
# uso: tools/compara_vst3.sh ANTIGUO.vst3 [NUEVO.vst3] [DATOS]
set -euo pipefail
cd "$(dirname "$0")/.."
K=target/sdk/vst3sdk
H=$K/public.sdk/source/vst/hosting
C=$K/public.sdk/source/common
OLD=$1 NEW=${2:-target/bundled/Toma.vst3} DATA=${3:-$PWD/target/compara_datos}
export PATH=/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH
[[ -f $DATA/proyectos.tsv ]] || cargo run --release -p auto-sample-harness --example compara_tomas -- "$DATA"
mkdir -p target/compara
rm -f target/compara/*.log
clang++ -std=c++17 -O1 -fobjc-arc -DRELEASE=1 -I$K -ObjC++ tools/compara_vst3.cpp $H/module_mac.mm -x c++ $H/{module,hostclasses,parameterchanges,pluginterfacesupport,eventlist}.cpp \
  $C/{memorystream,commonstringconvert}.cpp $K/public.sdk/source/vst/utility/stringconvert.cpp $K/public.sdk/source/vst/vstinitiids.cpp $K/pluginterfaces/base/{funknown,coreiids,ustring}.cpp \
  -framework Foundation -framework CoreFoundation -o target/compara_vst3
bin=target/compara_vst3
pids=()
rc=0
run() { local log=$1; shift; $bin "$@" > "target/compara/$log.log" 2>&1 & pids+=($!); }
wait_all() { for p in "${pids[@]}"; do wait "$p" || rc=1; done; pids=(); }
run 1_ficha "$OLD" "$NEW" "$DATA" ficha
for s in 0 8 16 24; do run 2_proyectos_$s "$OLD" "$NEW" "$DATA" proyectos $s 8; done
run 2_control "$OLD" "$OLD" "$DATA" proyectos 0 8
wait_all
run 3_offline "$OLD" "$NEW" "$DATA" offline
run 4_vivo "$OLD" "$NEW" "$DATA" vivo 0
run 5_auto "$OLD" "$NEW" "$DATA" auto 0 8
run 5_control "$OLD" "$OLD" "$DATA" auto 0 8
wait_all
for f in target/compara/*.log; do echo "## $(basename "$f" .log)"; grep -v 'AUDIO in' "$f" || echo "(sin salida)"; done
exit $rc
