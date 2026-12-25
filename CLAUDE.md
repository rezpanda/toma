# Toma (crates `auto-sample*`) — contexto para Claude

De una toma de batería en directo a un kit tocable. Producto y supuestos: `PRODUCT.md`. Sistema visual: `DESIGN.md`.
Uso y formato de las pistas: `README.md`. El usuario habla español.

## Partes

- `core/` — la librería, sin nada de plugins: leer pistas, detectar, cortar (`kit::build`), tocar (`engine::Engine`) y
  exportar el Drum Rack (`export`, `ableton/`). `fit` busca los ajustes con los que entra un golpe.
- `plugin/` — CLAP con nih-plug + egui. El VST3 (`vst3/`, `tools/build_vst3.sh`) y el AU (`au/`, `tools/build_au.sh`) salen
  de ese CLAP con clap-wrapper, para no llevar `vst3-sys` (GPLv3). `loader.rs` hace en hilos propios todo lo que tarda.
- `harness/` — pruebas con tomas sintéticas y el binario `toma` (`analiza`, `rack`, `toca`).
- `src/auto_sample/` — la versión de Python: **la referencia** de la detección y del Drum Rack. También `maxforlive/`.
- `vendor/` — copias parcheadas de nih-plug y egui-baseview (las de Cota más arrastrar y soltar).
- Hermanos con la misma infraestructura: `~/CODE/MUSICA/clipper` (Cota), `~/CODE/MUSICA/vst_codec` (Coda). Antes de
  escribir algo común, mira cómo está hecho allí.

## Reglas

1. Los ids no cambian nunca: parámetros, CLAP, clase VST3, códigos AU, claves `#[persist]`.
2. Todos los micros de un golpe se cortan y se tocan en las mismas muestras.
3. `process` no reserva, no libera ni espera. Los kits entran y salen con un intercambio; los libera otro hilo.
   Un `Mutex` que toque el audio va dentro de `Handoff` (`loader.rs`): en macOS reserva memoria la primera vez que se
   bloquea. Lo comprueban `plugin/src/audio_test.rs` y `DEBUG=1 tools/validate_plugin.sh`.
4. La salida no depende del tamaño de bloque, y la latencia declarada (3 ms) es la medida.
5. Cambiar la detección o el rack en Rust exige `tools/compara_python.sh CARPETA` en verde, o cambiar también Python.
6. Nada que abra una ventana o un panel del sistema dentro de `editor::draw`: el cambio de foco vuelve a entrar en la ventana
   y aborta el DAW. Va a la cola principal (`Loader::choose_folder`, `panel.rs`), suelto y por encima de la ventana del plugin. Tras tocar
   eso, `tools/clap_host.mm` (`SOLO_PANEL=1`: sin enseñar nada ni quitar el foco).
7. `sessions/` son grabaciones del usuario: solo leer.

## Órdenes

```sh
export PATH=/opt/homebrew/opt/rustup/bin:$PATH
cargo test --release --workspace
tools/compara_python.sh sessions/drum_yy/pre_samples
plugin-ui capturas --matriz completa        # skill plugin-ui
tools/trae_sdk.sh                           # una vez: clap-wrapper y los SDK, en target/sdk/ (commits exactos)
tools/build_vst3.sh                         # target/bundled/Toma.{clap,vst3}, universales (JOBS=n)
CLAP_HECHO=1 tools/build_au.sh              # target/bundled/Toma.component, con ese mismo CLAP (--install: instala y auval)
VST3_HECHO=1 tools/install_plugin.sh        # sin VST3_HECHO, los tres scripts reconstruyen el CLAP y el VST3
VST3_HECHO=1 tools/validate_plugin.sh       # pluginval 10 y clap-validator (VALIDATORS=carpeta: los de ahí)
VST3_HECHO=1 tools/package_plugin.sh        # dist/Toma-<versión>-macOS.zip; necesita el AU ya hecho
tools/compara_vst3.sh ANTIGUO.vst3          # misma clase, parámetros, proyectos y sonido (tomas sintéticas)
```

`cargo xtask bundle auto-sample --release` hace **solo el CLAP**, y de una arquitectura. `tools/comprueba_bundles.sh` corta si un
bundle lleva `vst3-sys` o un CLAP distinto; `tools/licencias.sh`, si algo obliga a abrir el código.

`tools/clap_host.mm` y `tools/au_play.swift` (su uso, en la cabecera) prueban lo que los validadores no miran: soltar una
carpeta en la ventana de verdad, guardar el proyecto y tocar.
