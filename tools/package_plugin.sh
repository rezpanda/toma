#!/usr/bin/env bash
# Empaqueta Toma para instalarlo en otro Mac: VST3 (Ableton, Reaper, Cubase…), AU (Logic, GarageBand) y CLAP
# (Bitwig, Reaper), universales (Apple Silicon + Intel), con firma ad hoc, un instalador de doble clic y un LEEME.
# Resultado: dist/Toma-<versión>-macOS.zip.
#
# Sin Developer ID de Apple el plugin no está notarizado: el instalador quita la marca de cuarentena para que el DAW lo
# cargue (ver el LEEME que se genera). Mismo esquema que tools/package_plugin.sh de Vivaz (~/CODE/MUSICA/long_life).
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH=/opt/homebrew/opt/rustup/bin:$PATH

# El CLAP y el VST3 universales (VST3_HECHO=1: los que ya hay en target/bundled/). El AU no se construye aquí: se coge el de
# target/bundled/, y tiene que llevar dentro ese mismo CLAP.
[[ -n "${VST3_HECHO:-}" ]] || tools/build_vst3.sh
if [[ ! -d "target/bundled/Toma.component" ]]; then
  echo "falta el AU (target/bundled/Toma.component): constrúyelo con «CLAP_HECHO=1 tools/build_au.sh» y repite con VST3_HECHO=1" >&2
  exit 1
fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name="Toma-$version-macOS"
out="dist/$name"

tools/comprueba_bundles.sh "target/bundled/Toma.vst3" "target/bundled/Toma.component" "target/bundled/Toma.clap"

rm -rf "$out" "dist/$name.zip"
mkdir -p "$out"
tools/licencias.sh "$out/LICENCIAS.txt"
for b in Toma.vst3 Toma.component Toma.clap; do
  cp -R "target/bundled/$b" "$out/"
  codesign --force --deep --sign - "$out/$b"
  codesign --verify --deep --strict "$out/$b"
done

cat > "$out/Instalar.command" <<'INSTALL'
#!/bin/bash
# Instala Toma (VST3, AU y CLAP) para este usuario y quita la marca de cuarentena.
set -e
cd "$(dirname "$0")"
install_one() {
  local dst="$HOME/Library/Audio/Plug-Ins/$1"
  mkdir -p "$dst"
  rm -rf "$dst/$2"
  cp -R "$2" "$dst/"
  xattr -dr com.apple.quarantine "$dst/$2" 2>/dev/null || true
  echo "  $dst/$2"
}
echo
echo "Instalando Toma:"
install_one VST3 Toma.vst3
install_one Components Toma.component
install_one CLAP Toma.clap
# Para que Logic / GarageBand vean el AU nuevo sin reiniciar el Mac.
killall -9 AudioComponentRegistrar 2>/dev/null || true
echo
echo "Listo. Cierra y vuelve a abrir el DAW."
echo "En Logic está en Instrumento > La Noche Audio > Toma."
echo
INSTALL
chmod +x "$out/Instalar.command"

cat > "$out/Desinstalar.command" <<'UNINSTALL'
#!/bin/bash
# Quita Toma de este usuario.
rm -rf "$HOME/Library/Audio/Plug-Ins/VST3/Toma.vst3" \
       "$HOME/Library/Audio/Plug-Ins/Components/Toma.component" \
       "$HOME/Library/Audio/Plug-Ins/CLAP/Toma.clap"
killall -9 AudioComponentRegistrar 2>/dev/null || true
echo "Toma desinstalado."
UNINSTALL
chmod +x "$out/Desinstalar.command"

cat > "$out/LEEME.txt" <<EOF2
Toma $version — macOS 11 o posterior (Apple Silicon e Intel)
Sampler de batería: le das la carpeta con las pistas de una toma en directo (micros cercanos,
overheads y room), encuentra los golpes, los corta con todos sus micros en fase y los reparte
por velocity. Se toca por MIDI y también crea el Drum Rack de Ableton Live.

  - Toma.component  → Audio Unit: Logic Pro, GarageBand, MainStage
  - Toma.vst3       → VST3: Ableton Live, Reaper, Cubase, Studio One…
  - Toma.clap       → CLAP: Bitwig, Reaper

INSTALAR
  1. Descomprime el zip.
  2. Haz doble clic en "Instalar.command".
     Si macOS no deja abrirlo ("desarrollador no identificado"):
       - Clic derecho > Abrir > Abrir, o
       - Ajustes del Sistema > Privacidad y seguridad > "Abrir igualmente", o
       - Abre Terminal, escribe "bash " (con espacio), arrastra Instalar.command
         a la ventana y pulsa Intro.
  3. Cierra y vuelve a abrir el DAW. En Ableton: Ajustes > Plug-Ins > Volver a escanear.
     En Logic está en Instrumento > La Noche Audio > Toma; si no sale, abre Logic Pro >
     Ajustes > Plug-in Manager, busca Toma y pulsa "Restablecer y volver a analizar la selección".

USARLO
  - Ponlo en una pista de instrumento y suelta la carpeta de la toma encima de la ventana.
    Todas las pistas tienen que empezar en el mismo punto.
  - Los nombres de las pistas dicen qué es cada una: KICK IN.wav y KICK OUT.wav son dos micros de la pieza KICK. OVERHEAD.wav
    y ROOM.wav se cortan para todas las piezas.
  - Se abre en «tocar»: cada pieza es una diana. En el borde suena fuerte y en el centro, flojo;
    arrastrando arriba o abajo se cambia su nivel. Cada pieza responde de su golpe más flojo a su
    golpe más fuerte, sin ajustar nada.
  - «Alternar golpes» turna los parecidos, para que una nota repetida no suene siempre igual.
  - En «editar», arriba a la derecha, se ve la toma: lo oscuro está en el kit; lo claro, no. Clic en
    un golpe para oírlo. «Usar este y parecidos» cambia los ajustes de la pieza para que entre;
    «Usar solo este» no los toca. «Ampliar» pone una pieza a todo el alto, para ver los flojos.
  - En «Ajustes» se elige qué cuenta como golpe, para todas las piezas o solo para una, y se puede
    poner la dinámica a mano. «Por qué hay golpes sin usar» da los motivos.
  - Cada pieza es un pad con su nota. Clic en la nota para cambiarla.
  - «Crear Drum Rack» lo deja en la User Library de Live 12, en Drum Racks (necesita Live 12
    Suite instalado).
  - El proyecto guarda dónde está la carpeta, no los audios: si la mueves, hay que volver a elegirla.
  - Deja el ratón quieto sobre cualquier cosa y sale una ayuda.

INSTALAR A MANO (alternativa)
  Copia Toma.component a ~/Library/Audio/Plug-Ins/Components/, Toma.vst3 a
  ~/Library/Audio/Plug-Ins/VST3/ y Toma.clap a ~/Library/Audio/Plug-Ins/CLAP/; luego en Terminal:
    xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/Components/Toma.component
    xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/VST3/Toma.vst3
    xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/CLAP/Toma.clap
    killall -9 AudioComponentRegistrar
  Sin quitar la cuarentena, macOS bloquea el plugin y el DAW no lo carga o no lo muestra.

DESINSTALAR
  Doble clic en "Desinstalar.command".

LICENCIAS
  LICENCIAS.txt: el software y las letras de otros que lleva Toma, con sus licencias.
EOF2

ditto -c -k --norsrc --noextattr --noacl --keepParent "$out" "dist/$name.zip"
echo "listo: dist/$name.zip"
