# vendor

Copiado de `~/CODE/MUSICA/shallow_water/vendor` (Bajíos), donde se hicieron estos arreglos. Se enlaza
con `[patch]` a partir de la Fase 4 (crate `plugin`).

- `nih_plug/`: copia de `nih_plug` (el crate raíz de nih-plug, rev `de42101`, licencia ISC,
  Robbert van der Helm; solo `src/`, `nih_plug_derive/` y el manifiesto sin `[workspace]`)
  con arreglos en el wrapper CLAP, que es la base del AU (clap-wrapper):
  - Cargar estado desde el host avisa con `params.rescan(VALUES)`; antes no, y el host (y el
    AU) se quedaba con los valores viejos.
  - Un estado con longitud absurda (> 64 MB) se rechaza en vez de abortar al reservar.
  - `ParamPtr::set_normalized_value` es público (Brackish), para los hosts de mentira de los
    tests de la UI y de `plugin/examples/render_ui.rs`. El plugin no lo usa.
  - La latencia solo se anuncia (`clap_host_latency::changed`) dentro de `activate()`, como
    pide CLAP: si cambia con el plugin activo (modo Live) se pide `request_restart` y se
    avisa en el `activate()` siguiente.
  - VST3 (Clipper, 2026-12-01): `setup_processing` guarda el modo de proceso antes de copiarlo a la
    `BufferConfig`. El original copiaba el de la llamada anterior y `initialize` veía el render
    offline con una llamada de retraso: en Ableton Live 12 el export llegaba como `Realtime` y la
    reproducción siguiente como `Offline` (registro de la sonda).

- `nih_plug_egui/`: copia de `nih_plug_egui` de nih-plug (rev `de42101`, licencia ISC,
  Robbert van der Helm) con estos cambios:
  - `EguiState::set_requested_size` es público, para que el editor pueda ensanchar la
    ventana al abrir el visor.
  - Al redimensionar, `queue.resize` recibe píxeles físicos (lógicos × escala); el
    original le pasaba los lógicos y en Retina se quedaba media ventana sin pintar.
  - Al redimensionar, el tamaño nuevo se guarda antes de llamar a `request_resize`: en macOS
    el host lee `Editor::size()` dentro de esa llamada, y con el orden original recibía el
    tamaño viejo (el host iba un paso por detrás: franja blanca o visor cortado).
  - Un `1.0_f32` en `param_slider.rs` para quitar un aviso del compilador.

- `egui-baseview/`: copia de `egui-baseview` (BillyDM, rev `ec70c3f`, licencia MIT; solo `src/` y
  el manifiesto). Cambio: si ningún campo de texto tiene el foco, las teclas no se le pasan a
  egui y se devuelve `EventStatus::Ignored`, para que baseview las mande al host. Así el
  espacio (parar/reproducir) y los atajos del DAW funcionan con la ventana del plugin delante;
  el original lo capturaba todo.
  - `src/keyfocus.rs` (Vivaz, macOS): mientras un campo de texto tiene el foco, la ventana del
    plugin se hace clave (`makeKeyWindow` + `makeFirstResponder`) y al acabar se devuelve la clave
    a la ventana que la tenía. Ableton abre el editor en un panel que no se vuelve clave al hacer
    clic, así que lo que se escribía en los campos iba al DAW. Dependencia nueva: `objc` (macOS).
  - Zoom (Vivaz): respeta `Context::zoom_factor` de egui. La pantalla en puntos, las posiciones del
    ratón y la rueda se dividen por el zoom, y se pinta con los píxeles por punto del frame
    (nativos × zoom). En `nih_plug_egui`, el redimensionado usa la escala nativa (sin zoom),
    porque el tamaño pedido ya viene en píxeles del host con el zoom incluido.
  - Cambio de tamaño en el mismo frame (Vivaz): `nih_plug_egui` atiende el tamaño pedido después
    de dibujar, y si la ventana cambia durante un pase, `egui-baseview` la redimensiona y repite el
    pase con el tamaño (y el zoom) nuevos, juntando las texturas de los dos pases. Antes se veía
    un frame con la ventana nueva y el dibujo viejo (franja negra).
  - Fondo de la ventana (Vivaz): `nih_plug_egui` usa el `panel_fill` del estilo del editor como color
    de borrado, en vez de negro.

  Las tres copias se enlazan con `[patch]` en el `Cargo.toml` del workspace (`egui-baseview` con su propio `[patch]` de git; el `nih_plug`
  por git de `nih_plug_egui` también acaba en `vendor/nih_plug`).
  - Arrastrar y soltar (Toma, 2026-12-20): los archivos y carpetas que baseview recibe del sistema se pasan a egui
    (`hovered_files`, `dropped_files`) y se aceptan. El original los ignoraba.
