# Toma (crates `auto-sample*`) — contexto para Claude

De una toma de batería en directo a un kit tocable. Producto y supuestos: `PRODUCT.md`. Sistema visual: `DESIGN.md`.
Uso y formato de las pistas: `README.md`. El usuario habla español.

## Partes

- `core/` — la librería, sin nada de plugins: leer pistas, detectar, cortar (`kit::build`), tocar (`engine::Engine`) y
  exportar el Drum Rack (`export`, `ableton/`). `fit` busca los ajustes con los que entra un golpe.
- `plugin/` — VST3 y CLAP con nih-plug + egui; el AU sale del CLAP (`au/`, `tools/build_au.sh`). `loader.rs` hace en hilos
  propios todo lo que tarda.
- `harness/` — pruebas con tomas sintéticas y el binario `toma` (`analiza`, `rack`, `toca`).
- `src/auto_sample/` — la versión de Python: **la referencia** de la detección y del Drum Rack. También `maxforlive/`.
- `vendor/` — copias parcheadas de nih-plug y egui-baseview (las de Cota más arrastrar y soltar).
- Hermanos con la misma infraestructura: `~/CODE/MUSICA/clipper` (Cota), `~/CODE/MUSICA/vst_codec` (Coda). Antes de
  escribir algo común, mira cómo está hecho allí.

## Reglas

1. Los ids no cambian nunca: parámetros, CLAP, clase VST3, códigos AU, claves `#[persist]`.
2. Todos los micros de un golpe se cortan y se tocan en las mismas muestras.
3. `process` no reserva, no libera ni espera. Los kits entran y salen con un intercambio; los libera otro hilo.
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
tools/install_plugin.sh && tools/build_au.sh --install
tools/validate_plugin.sh                    # pluginval 10 y clap-validator
tools/package_plugin.sh                     # dist/Toma-<versión>-macOS.zip
```

`tools/clap_host.mm` y `tools/au_play.swift` (su uso, en la cabecera) prueban lo que los validadores no miran: soltar una
carpeta en la ventana de verdad, guardar el proyecto y tocar.
