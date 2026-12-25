//! UI de Toma. Una pantalla, plana y recta, con la estética «Regla + Fundido» de la familia (`DESIGN.md`):
//! - arriba, la toma: una fila por pieza, con lo que entra en el kit a plena tinta y lo demás apagado. Rueda = acercar,
//!   arrastrar = moverse, clic = oír ese golpe, esté o no en el kit; debajo, qué golpe es y los botones para quitarlo o meterlo;
//! - abajo, tres secciones: Kit (los pads, con su nota), el pad elegido (sus golpes por velocity, nivel, tono y micros) y
//!   Mezcla (las macros del Drum Rack);
//! - en la barra de estado, crear el Drum Rack y lo que está pasando.
//!
//! Sin toma, la ventana dice cómo empezar. Teclado: solo un campo de texto activo coge teclas; el resto va al host.

use crate::Shared;
use crate::loader::{Export, reveal};
use crate::params::TomaParams;
use crate::theme::{self, THEMES};
use crate::play;
use crate::views::{self, HitId, LaneCache, Span};
use crate::widgets::*;
use auto_sample_core::config::{Tuning, VelMode};
use auto_sample_core::detect::{SAME_S, Status, best_rise};
use auto_sample_core::engine::Sounding;
use auto_sample_core::fit::{self, Fit};
use auto_sample_core::kit::{Kit, Pad};
use auto_sample_core::notes;
use nih_plug::prelude::*;
use nih_plug_egui::egui::{self, Align2, Id, Pos2, Rect, Sense, Ui, pos2, vec2};
use nih_plug_egui::{EguiState, create_egui_editor};
use std::sync::atomic::Ordering;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Instant;

pub const WIDTH: u32 = 900;
pub const HEIGHT: u32 = 618;

/// Tamaños de toda la interfaz (%).
pub const ZOOMS: [u16; 4] = [100, 125, 150, 200];

pub(crate) fn read<T>(l: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    l.read().unwrap_or_else(|e| e.into_inner())
}
pub(crate) fn write<T>(l: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    l.write().unwrap_or_else(|e| e.into_inner())
}

pub fn zoom(params: &TomaParams) -> f32 {
    let v = params.zoom.load(Ordering::Relaxed);
    ZOOMS.iter().copied().min_by_key(|z| z.abs_diff(v)).unwrap_or(100) as f32 / 100.0
}

pub fn window_size_for(params: &TomaParams) -> (u32, u32) {
    let z = zoom(params);
    ((WIDTH as f32 * z).round() as u32, (HEIGHT as f32 * z).round() as u32)
}

pub fn default_state() -> Arc<EguiState> {
    EguiState::from_size(WIDTH, HEIGHT)
}

// --- Geometría (puntos, sin zoom): la retícula de Cota ------------------------------------------------------------------

pub(crate) const M: f32 = 16.0;
const TOP_H: f32 = 44.0;
pub(crate) const W: f32 = WIDTH as f32;
/// Columnas de abajo: Kit, el pad, Mezcla.
const COLS: [f32; 4] = [0.0, 208.0, 692.0, 900.0];
/// Donde empieza la parte de abajo y donde acaban sus tres columnas.
const MID_Y: f32 = 308.0;
const FOOT_Y: f32 = 576.0;
const STATUS_Y: f32 = FOOT_Y + 10.0;
const HEAD_Y: f32 = 62.0;
const COL_HEAD_Y: f32 = MID_Y + 18.0;
const COL_TOP: f32 = MID_Y + 36.0;
/// Lo que se oye al pinchar un golpe que no está en el kit.
const PEEK_MS: u16 = 700;
/// Columna de los nombres de las piezas y de las escalas.
const NAMES_W: f32 = 80.0;

/// Las filas de la toma (sin los nombres).
pub fn take_rect() -> Rect {
    Rect::from_min_max(pos2(M + NAMES_W, 80.0), pos2(W - M, 258.0))
}
const AXIS_Y: f32 = 267.0;
/// Línea de lectura: qué golpe es.
const READ_Y: f32 = 289.0;
pub fn toggle_hit_rect() -> Rect {
    Rect::from_min_max(pos2(W - M - 128.0, READ_Y - 11.0), pos2(W - M, READ_Y + 11.0))
}
pub fn detect_button_rect() -> Rect {
    Rect::from_min_max(pos2(W - M - 92.0, HEAD_Y - 11.0), pos2(W - M, HEAD_Y + 11.0))
}
/// En «tocar» no está «Ajustes», y el botón ocupa la punta.
pub fn folder_button_rect(playing: bool) -> Rect {
    let right = W - M - if playing { 0.0 } else { 102.0 };
    Rect::from_min_max(pos2(right - 110.0, HEAD_Y - 11.0), pos2(right, HEAD_Y + 11.0))
}
/// «Ampliar»: la pieza elegida, sola y a todo el alto.
pub fn solo_button_rect() -> Rect {
    let r = folder_button_rect(false);
    Rect::from_min_max(pos2(r.left() - 100.0, r.top()), pos2(r.left() - 10.0, r.bottom()))
}
/// Alejar (0) y acercar (1) el tiempo.
pub fn span_button_rect(k: usize) -> Rect {
    Rect::from_min_size(pos2(M + k as f32 * 28.0, AXIS_Y - 6.5), vec2(24.0, 16.0))
}
/// Con un golpe de fuera elegido: 0 «Usar este y parecidos», 1 «Usar solo este».
pub fn bring_rect(k: usize) -> Rect {
    let (right, w) = [(W - M, 164.0), (W - M - 174.0, 120.0)][k];
    Rect::from_min_max(pos2(right - w, READ_Y - 11.0), pos2(right, READ_Y + 11.0))
}
/// Los golpes del pad elegido.
pub fn hits_rect() -> Rect {
    Rect::from_min_max(pos2(COLS[1] + M + 32.0, COL_TOP + 4.0), pos2(COLS[2] - M, 456.0))
}
const MICS_Y: f32 = 486.0;
const MIX_ROW: f32 = (FOOT_Y - COL_TOP) / 11.0;
pub fn mix_rect(i: usize) -> Rect {
    Rect::from_min_size(pos2(COLS[2] + M, COL_TOP + i as f32 * MIX_ROW), vec2(COLS[3] - COLS[2] - 2.0 * M, MIX_ROW))
}
/// Fila del pad `i` de `n` en Kit.
pub fn pad_rect(i: usize, n: usize) -> Rect {
    let h = ((FOOT_Y - COL_TOP) / n.max(1) as f32).min(26.0);
    Rect::from_min_size(pos2(M, COL_TOP + i as f32 * h), vec2(COLS[1] - 2.0 * M, h))
}
/// Micro `i` de `n`: en una columna o, si son más de cuatro, en dos.
pub fn mic_rect(i: usize, n: usize) -> Rect {
    let (x0, x1) = (COLS[1] + M, COLS[2] - M);
    let cols = if n > 4 { 2 } else { 1 };
    let rows = n.div_ceil(cols).max(4);
    let gap = 24.0;
    let w = (x1 - x0 - gap * (cols - 1) as f32) / cols as f32;
    let h = (FOOT_Y - MICS_Y) / rows as f32;
    Rect::from_min_size(pos2(x0 + (i / rows) as f32 * (w + gap), MICS_Y + (i % rows) as f32 * h), vec2(w, h))
}
pub fn export_rect() -> Rect {
    Rect::from_min_max(pos2(M, STATUS_Y + 3.0), pos2(M + 132.0, STATUS_Y + 25.0))
}
/// El botón de la ventana vacía.
pub fn choose_rect() -> Rect {
    Rect::from_min_size(pos2(M, 190.0), vec2(150.0, 28.0))
}

// --- Estado de la ventana -----------------------------------------------------------------------------------------------

#[derive(Default)]
pub struct UiState {
    pub pad: usize,
    /// Golpe elegido en la toma.
    pub hit: Option<HitId>,
    /// Sitio elegido en el que no se ha encontrado golpe: pad, muestra y nivel (dB).
    pub spot: Option<(usize, usize, f32)>,
    /// La pieza elegida, sola y a todo el alto.
    pub solo: bool,
    /// Pieza y muestra de lo elegido, para volver a encontrarlo en el kit nuevo. `true`: si sigue fuera, volver a ajustar.
    follow: Option<(String, usize, bool)>,
    folder: String,
    /// Con qué ajustes entra lo elegido, y para qué kit y qué sitio se calculó.
    fit: Option<((u32, usize, usize), Option<Fit>)>,
    pub span: Option<Span>,
    lanes: Option<LaneCache>,
    revision: u32,
    pub detect_open: bool,
    /// En Ajustes, la tabla de por qué hay golpes sin usar.
    pub details: bool,
    pub stage: play::Stage,
    pub about_open: bool,
    pub zoom_open: bool,
    /// Ajustes de detección sin aplicar, y de qué pieza partían.
    draft: Option<(String, Tuning)>,
    /// Coste de un frame de la UI (ms, suavizado) y el último.
    pub frame_ms: f32,
    pub last_frame_ms: f32,
}

pub fn create(params: Arc<TomaParams>, shared: Arc<Shared>) -> Option<Box<dyn Editor>> {
    let open_params = params.clone();
    create_egui_editor(
        params.editor_state.clone(),
        UiState::default(),
        move |ctx, st| {
            setup(ctx);
            st.stage = Default::default(); // lleva una textura del contexto anterior
            ctx.set_zoom_factor(zoom(&open_params));
            let want = window_size_for(&open_params);
            if open_params.editor_state.size() != want {
                open_params.editor_state.set_requested_size(want);
            }
        },
        move |ctx, setter, st| draw(ctx, setter, &params, &shared, st),
    )
}

/// Letras y estilo (al abrir cada ventana: cada apertura trae un contexto nuevo).
pub fn setup(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

/// Pone el tema de esta ventana para lo que se dibuje en el frame (otra instancia puede tener otro).
fn use_theme(ctx: &egui::Context, params: &TomaParams) {
    theme::set(params.theme.load(Ordering::Relaxed) as usize);
    let id = Id::new("tema");
    if ctx.data(|d| d.get_temp::<usize>(id)) == Some(theme::index()) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(id, theme::index()));
    let mut style = (*ctx.style()).clone();
    let v = &mut style.visuals;
    *v = egui::Visuals::dark();
    v.override_text_color = Some(th().ink);
    v.panel_fill = th().base;
    v.extreme_bg_color = th().popup;
    v.selection.bg_fill = th().select;
    v.selection.stroke.color = th().ink;
    v.text_cursor.stroke = stroke(1.5, th().ink);
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    ctx.set_style(style);
}

fn set_zoom(ctx: &egui::Context, params: &TomaParams, z: u16) {
    params.zoom.store(z, Ordering::Relaxed);
    ctx.set_zoom_factor(z as f32 / 100.0);
    params.editor_state.set_requested_size(window_size_for(params));
}

/// Número con coma decimal.
pub(crate) fn num(v: f32, decimals: usize) -> String {
    format!("{v:.decimals$}").replace('.', ",").replace('-', "−")
}

/// Con un decimal solo si lo tiene.
fn short(v: f32) -> String {
    num(v, usize::from(v.fract() != 0.0))
}

/// «1 golpe», «3 golpes».
pub(crate) fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Ha llegado otro kit. Si es de la misma toma, se sigue mirando el mismo sitio y el mismo golpe.
fn find_again(st: &mut UiState, params: &TomaParams, shared: &Shared, kit: Option<&Kit>) {
    (st.hit, st.spot) = (None, None);
    let follow = st.follow.take();
    let folder = kit.map_or(String::new(), |k| k.config.folder.clone());
    if folder != st.folder {
        (st.folder, st.span) = (folder, None);
        return;
    }
    let (Some(kit), Some((name, onset, chase))) = (kit, follow) else { return };
    let Some(pad) = kit.pads.iter().position(|p| p.name == name) else { return };
    let near = (SAME_S * kit.sample_rate as f64) as usize;
    let hits = &kit.pads[pad].hits;
    st.hit = (0..hits.len()).filter(|&i| hits[i].onset.abs_diff(onset) <= near).min_by_key(|&i| hits[i].onset.abs_diff(onset)).map(|h| (pad, h));
    // con más sensibilidad ya es un golpe, pero puede haberse quedado fuera por otra cosa
    if chase
        && let Some((_, h)) = st.hit
        && let Some(f) = fit::for_hit(kit, pad, h)
    {
        tune(st, params, shared, &name, hits[h].onset, kit, f.tuning, false);
    }
}

/// Aplica a una pieza los ajustes con los que entra un golpe.
#[allow(clippy::too_many_arguments)]
fn tune(st: &mut UiState, params: &TomaParams, shared: &Shared, name: &str, onset: usize, kit: &Kit, t: Tuning, chase: bool) {
    let take = {
        let mut k = write(&params.take);
        k.forget(name, onset, kit.sample_rate as f64);
        k.tune_piece(name, t);
        k.clone()
    };
    st.draft = None;
    st.follow = Some((name.to_owned(), onset, chase));
    shared.loader.ensure(&take, &params.pads);
}

// --- Frame -------------------------------------------------------------------------------------------------------------

/// Un frame de la UI (también lo usan `examples/render_ui.rs` y los tests).
pub fn draw(ctx: &egui::Context, setter: &ParamSetter, params: &TomaParams, shared: &Shared, st: &mut UiState) {
    let t0 = Instant::now();
    let z = zoom(params);
    if ctx.zoom_factor() != z {
        ctx.set_zoom_factor(z);
    }
    use_theme(ctx, params);
    // el host puede haber cargado otro estado con la ventana abierta
    shared.loader.ensure(&read(&params.take), &params.pads);
    let dropped = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone()));
    if let Some(path) = dropped {
        shared.loader.open(&path, &params.take, &params.pads);
    }
    let dragging = ctx.input(|i| !i.raw.hovered_files.is_empty());
    let kit = shared.loader.kit();
    if st.revision != shared.loader.revision() {
        st.revision = shared.loader.revision();
        find_again(st, params, shared, kit.as_deref());
    }
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(th().base)).show(ctx, |ui| {
        let sheet_open = st.detect_open || st.about_open || st.zoom_open;
        mute_tips(ui.ctx(), sheet_open || dragging);
        top_bar(ui, params, st);
        match &kit {
            Some(kit) => {
                st.pad = st.pad.min(kit.pads.len() - 1);
                let sounding: Vec<Sounding> = shared.monitor.sounding().filter(|s| s.pad < kit.pads.len()).collect();
                if params.view.load(Ordering::Relaxed) == 1 {
                    header(ui, params, shared, kit);
                    play::page(ui, setter, params, shared, st, kit, &sounding);
                } else {
                    take_zone(ui, params, shared, st, kit, &sounding);
                    kit_column(ui, params, shared, st, kit, &sounding);
                    pad_column(ui, params, shared, st, kit, &sounding);
                    mix_column(ui, setter, params);
                }
                status_bar(ui, params, shared, kit);
            }
            None => start_page(ui, params, shared),
        }
        mute_tips(ui.ctx(), st.about_open || st.zoom_open);
        if st.detect_open {
            detect_sheet(ui, params, shared, st, kit.as_deref());
        }
        mute_tips(ui.ctx(), st.zoom_open);
        if st.about_open {
            about_box(ui, st);
        }
        zoom_menu(ui, params, st);
        if dragging {
            drop_veil(ui);
        }
    });
    ctx.request_repaint();
    st.last_frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
    st.frame_ms += 0.05 * (st.last_frame_ms - st.frame_ms);
}

// --- Barra de arriba ---------------------------------------------------------------------------------------------------

/// Los tres botones de la barra: 0 tamaño, 1 tema, 2 «Acerca de».
fn bar_button_rect(k: usize) -> Rect {
    Rect::from_min_size(pos2(W - M - 24.0 - (2 - k) as f32 * 26.0, 12.0), vec2(24.0, 20.0))
}
pub fn zoom_button_rect() -> Rect {
    bar_button_rect(0)
}
pub fn theme_button_rect() -> Rect {
    bar_button_rect(1)
}
pub fn about_button_rect() -> Rect {
    bar_button_rect(2)
}

/// Tocar o editar.
pub fn view_rect() -> Rect {
    Rect::from_min_size(pos2(W - M - 92.0 - 160.0, 12.0), vec2(140.0, 18.0))
}

/// Línea base del nombre.
const NAME_Y: f32 = 31.0;

fn top_bar(ui: &mut Ui, params: &TomaParams, st: &mut UiState) {
    let p = ui.painter().clone();
    let name = on_baseline(&p, M, NAME_Y, "Toma", display(27.0), th().ink);
    on_baseline(&p, name.right() + 7.0, NAME_Y, "sampler de batería", display(17.0), th().soft);

    let view = params.view.load(Ordering::Relaxed) as usize;
    if let Some(v) = segmented(ui, "view", view_rect(), &["tocar", "editar"], usize::from(view == 0), true) {
        params.view.store(u8::from(v == 0), Ordering::Relaxed);
    }
    tip(ui, view_rect(), "Tocar: el kit, listo para probarlo con el ratón. Editar: la toma, los golpes y los micros.");

    let (resp, col) = button_shape(ui, "zoom", zoom_button_rect(), st.zoom_open);
    let c = zoom_button_rect().center().round();
    p.rect_filled(Rect::from_center_size(c, vec2(10.0, 2.0)), 0.0, col);
    for side in [-1.0, 1.0] {
        let head = [vec2(8.0 * side, 0.0), vec2(3.0 * side, -5.0), vec2(3.0 * side, 5.0)];
        p.add(egui::Shape::convex_polygon(head.map(|v| c + v).to_vec(), col, egui::Stroke::NONE));
    }
    if resp.clicked() {
        st.zoom_open = !st.zoom_open;
    }
    tip(ui, zoom_button_rect(), "Tamaño de la ventana.");

    let (resp, col) = button_shape(ui, "theme", theme_button_rect(), false);
    let r = Rect::from_center_size(theme_button_rect().center().round(), vec2(12.0, 12.0));
    outline(&p, r, col);
    p.rect_filled(Rect::from_min_max(r.min, r.center_bottom()), 0.0, col);
    if resp.clicked() {
        params.theme.store(theme::other() as u8, Ordering::Relaxed);
    }
    let names: Vec<String> = THEMES.iter().map(|t| t.name.to_lowercase()).collect();
    tip(ui, theme_button_rect(), &format!("Color: {}.", names.join(", ")));

    let (resp, col) = button_shape(ui, "help", about_button_rect(), st.about_open);
    p.text(about_button_rect().center(), Align2::CENTER_CENTER, "?", bold(TXT), col);
    if resp.clicked() {
        st.about_open = !st.about_open;
    }
    tip(ui, about_button_rect(), "Acerca de Toma.");
    hline(&p, M, W - M, TOP_H, th().ink);
}

const LIST_ROW: f32 = 22.0;

pub fn zoom_item_rect(k: usize) -> Rect {
    let b = zoom_button_rect();
    let list = Rect::from_min_size(pos2(W - M - 150.0, b.bottom() + 3.0), vec2(150.0, LIST_ROW * ZOOMS.len() as f32 + 4.0));
    Rect::from_min_size(list.min + vec2(2.0, 2.0 + k as f32 * LIST_ROW), vec2(146.0, LIST_ROW))
}

/// La lista del tamaño: la fila elegida, invertida; con el ratón encima de otra, esa. Un clic fuera la cierra.
fn zoom_menu(ui: &mut Ui, params: &TomaParams, st: &mut UiState) {
    if !st.zoom_open {
        return;
    }
    let p = ui.painter().clone();
    let list = zoom_item_rect(0).union(zoom_item_rect(ZOOMS.len() - 1)).expand(2.0);
    sheet(&p, list);
    let now = (zoom(params) * 100.0).round() as u16;
    let cells: Vec<egui::Response> = (0..ZOOMS.len())
        .map(|k| ui.interact(zoom_item_rect(k), Id::new(("zoom-item", k)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand))
        .collect();
    let lit = cells.iter().position(|r| r.hovered()).or(ZOOMS.iter().position(|&z| z == now));
    let mut picked = None;
    for (k, &z) in ZOOMS.iter().enumerate() {
        let r = zoom_item_rect(k);
        if lit == Some(k) {
            p.rect_filled(r, 0.0, th().ink);
        }
        let (a, b) = if lit == Some(k) { (th().popup, th().popup) } else { (th().ink, th().soft) };
        label(&p, pos2(r.left() + 7.0, r.center().y), Align2::LEFT_CENTER, &format!("{z} %"), TXT, a);
        label(&p, pos2(r.right() - 7.0, r.center().y), Align2::RIGHT_CENTER, &format!("{} × {}", WIDTH * z as u32 / 100, HEIGHT * z as u32 / 100), SMALL, b);
        if cells[k].clicked() {
            picked = Some(z);
        }
    }
    let outside = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !list.contains(q) && !zoom_button_rect().contains(q)));
    if picked.is_some() || outside {
        st.zoom_open = false;
    }
    if let Some(z) = picked
        && z != now
    {
        set_zoom(ui.ctx(), params, z);
    }
}

// --- Sin toma ------------------------------------------------------------------------------------------------------------

/// Lo primero que se ve: qué hay que darle y cómo se tienen que llamar los archivos.
fn start_page(ui: &mut Ui, params: &TomaParams, shared: &Shared) {
    let p = ui.painter().clone();
    let loading = shared.loader.loading();
    let error = shared.loader.error();
    let missing = !read(&params.take).folder.is_empty() && error.is_some();
    let title = match (&loading, missing) {
        (Some((stage, _)), _) => stage,
        (None, true) => "Esta toma no se puede abrir",
        _ => "Suelta aquí la carpeta de la toma",
    };
    p.text(pos2(M, 104.0), Align2::LEFT_CENTER, title, display(36.0), th().ink);
    if let Some((_, at)) = loading {
        progress_line(&p, M, W - M, TOP_H, at);
        return;
    }
    let lines: Vec<String> = if let (true, Some(e)) = (missing, &error) {
        vec![format!("Motivo: {e}."), "Si la has movido, elígela otra vez: lo que hayas ajustado se conserva.".into()]
    } else {
        vec!["Las pistas de una batería tocada en directo, todas exportadas desde el mismo punto.".into(), "Toma encuentra cada golpe y monta un kit que puedes tocar, de flojo a fuerte.".into()]
    };
    for (i, l) in lines.iter().enumerate() {
        label(&p, pos2(M, 142.0 + i as f32 * 19.0), Align2::LEFT_CENTER, l, TXT, th().ink);
    }
    if shared.loader.choosing() {
        button_off(ui, choose_rect(), "Elegir carpeta…");
    } else if button(ui, "choose", choose_rect(), "Elegir carpeta…").clicked() {
        shared.loader.choose_folder(&params.take, &params.pads);
    }

    // cómo se llaman los archivos
    let (x0, xa, xb) = (M, 250.0, W - M);
    hline(&p, x0, xb, 260.0, th().ink);
    title_at(&p, x0, 278.0, "Cómo se llaman las pistas");
    let rows = [
        ("KICK IN.wav · KICK OUT.wav", "Dos micros cercanos de la misma pieza. La primera palabra es la pieza; el resto, el micro."),
        ("CABRA.wav", "Una pieza con un solo micro. Cada pieza es un pad."),
        ("TOM 1.wav · TOM 2.wav", "Dos piezas. El número o el nombre del proyecto delante («01 KICK», «TEMA_KICK») no cuentan."),
        ("OVERHEAD.wav · ROOM.wav", "Micros que lo oyen todo: se cortan para todas las piezas. También valen OH, AMB y SALA."),
        ("KICK ROOM.wav", "Un room solo de esa pieza, si lo separaste a mano."),
    ];
    for (i, (file, what)) in rows.iter().enumerate() {
        let y = 312.0 + i as f32 * 28.0;
        label(&p, pos2(x0, y), Align2::LEFT_CENTER, file, TXT, th().ink);
        label(&p, pos2(xa, y), Align2::LEFT_CENTER, what, TXT, th().soft);
        hline(&p, x0, xb, y + 14.0, th().rule);
    }
    title_at(&p, x0, 480.0, "Al grabar");
    for (i, t) in [
        "Un golpe cada vez: si dos piezas suenan a la vez, ese golpe no vale.",
        "Uno o dos segundos entre golpes, para que la cola del room quede entera.",
        "De muy flojo a muy fuerte: cuanta más variedad, mejor responde el kit.",
    ]
    .iter()
    .enumerate()
    {
        label(&p, pos2(x0, 506.0 + i as f32 * 20.0), Align2::LEFT_CENTER, t, TXT, th().soft);
    }
}

fn title_at(p: &egui::Painter, x: f32, y: f32, text: &str) -> Rect {
    title(p, x, y, text)
}

/// La regla de una sección llenándose: cuánto lleva.
fn progress_line(p: &egui::Painter, x0: f32, x1: f32, y: f32, at: f32) {
    let y = grid(y);
    p.rect_filled(Rect::from_min_max(pos2(x0, y), pos2(x0 + (x1 - x0) * at.clamp(0.0, 1.0), y + 4.0)), 0.0, th().ink);
}

fn drop_veil(ui: &Ui) {
    let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("drop")));
    let full = Rect::from_min_size(Pos2::ZERO, vec2(W, HEIGHT as f32));
    p.rect_filled(full, 0.0, th().ink);
    p.text(full.center(), Align2::CENTER_CENTER, "Suéltala", display(48.0), th().base);
}

// --- La toma -------------------------------------------------------------------------------------------------------------

/// De quién es la toma y qué trae, con el botón para cambiarla.
fn header(ui: &mut Ui, params: &TomaParams, shared: &Shared, kit: &Kit) {
    let p = ui.painter().clone();
    let loading = shared.loader.loading();
    if let Some((_, at)) = loading {
        progress_line(&p, M, W - M, TOP_H, at);
    }
    // de quién es y qué trae
    let sr = kit.sample_rate as f64;
    let name = title(&p, M, HEAD_Y, &kit.name);
    let facts = [
        plural(kit.pads.len(), "pieza", "piezas"),
        plural(kit.tracks, "pista", "pistas"),
        views::clock(kit.frames as f64 / sr, 0),
        format!("{} kHz", num(kit.sample_rate as f32 / 1000.0, if kit.sample_rate % 1000 == 0 { 0 } else { 1 })),
    ]
    .join(" · ");
    let facts = match loading {
        Some((stage, _)) => format!("{stage}…"),
        None => facts,
    };
    label(&p, pos2(name.right() + 12.0, HEAD_Y + 1.0), Align2::LEFT_CENTER, &facts, TXT, th().soft);
    let folder = folder_button_rect(params.view.load(Ordering::Relaxed) == 1);
    if button(ui, "folder", folder, "Otra toma…").clicked() && !shared.loader.choosing() {
        shared.loader.choose_folder(&params.take, &params.pads);
    }
    tip(ui, folder, "Elige la carpeta con las pistas. También puedes soltarla encima de la ventana.");
}

fn take_zone(ui: &mut Ui, params: &TomaParams, shared: &Shared, st: &mut UiState, kit: &Arc<Kit>, sounding: &[Sounding]) {
    header(ui, params, shared, kit);
    let p = ui.painter().clone();
    let (resp, col) = button_shape(ui, "detect", detect_button_rect(), st.detect_open);
    p.text(detect_button_rect().center(), Align2::CENTER_CENTER, "Ajustes", bold(TXT), col);
    if resp.clicked() {
        st.detect_open = true;
    }
    tip(ui, detect_button_rect(), "Qué cuenta como golpe y cómo responde cada pieza a la velocity.");

    let solo = st.solo.then_some(st.pad);
    if button(ui, "solo", solo_button_rect(), if st.solo { "Ver todas" } else { "Ampliar" }).clicked() {
        st.solo = !st.solo;
    }
    tip(ui, solo_button_rect(), "Una sola pieza a todo el alto, para ver los golpes flojos. Cambia de pieza en la lista del kit.");

    // las filas
    let plot = take_rect();
    let n = kit.pads.len();
    let mut span = st.span.unwrap_or_else(|| Span::whole(kit));
    let resp = ui.interact(plot, Id::new("take"), Sense::click_and_drag());
    if resp.dragged() {
        span.pan(kit, -(resp.drag_delta().x as f64) * span.len / plot.width() as f64);
    }
    if let Some(q) = resp.hover_pos() {
        let d = ui.input(|i| i.smooth_scroll_delta);
        if d.y != 0.0 {
            span.zoom(kit, span.sample(plot, q.x), (-d.y as f64 / 160.0).exp());
        }
        if d.x != 0.0 {
            span.pan(kit, -(d.x as f64) * span.len / plot.width() as f64);
        }
    }
    for (k, (id, text, by)) in [("span-out", "−", 2.0), ("span-in", "+", 0.5)].into_iter().enumerate() {
        if button(ui, id, span_button_rect(k), text).clicked() {
            // alrededor de lo elegido, si se ve; si no, del centro
            let middle = span.start + span.len / 2.0;
            let chosen = st.hit.and_then(|(p, h)| Some(kit.pads.get(p)?.hits.get(h)?.onset)).or(st.spot.map(|s| s.1)).map(|s| s as f64);
            span.zoom(kit, chosen.filter(|s| (span.start..span.start + span.len).contains(s)).unwrap_or(middle), by);
        }
        tip(ui, span_button_rect(k), ["Aleja el tiempo. También con la rueda.", "Acerca el tiempo. También con la rueda."][k]);
    }
    let over = resp.hover_pos().filter(|_| !resp.dragged()).and_then(|q| views::hit_at(plot, kit, span, solo, q));
    if over.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.double_clicked() && over.is_none() {
        span = Span::whole(kit);
        st.spot = None;
    } else if resp.clicked() {
        st.hit = over;
        st.spot = None;
        let sr = kit.sample_rate as f64;
        let listen = |at: usize| shared.monitor.peek(at.saturating_sub((0.003 * sr) as usize), PEEK_MS);
        if let Some((pad, h)) = over {
            st.pad = pad;
            if let Some(l) = kit.pads[pad].layers.iter().position(|l| l.hit == h) {
                shared.monitor.audition(pad, l);
            } else {
                listen(kit.pads[pad].hits[h].onset);
            }
        } else if let Some((pad, q)) = resp.interact_pointer_pos().and_then(|q| Some((views::lane_at(plot, n, solo, q)?, q))) {
            // donde no hay golpe, el sitio de al lado en el que más sube el sonido
            let (a, b) = (span.sample(plot, q.x - 5.0).max(0.0) as usize, span.sample(plot, q.x + 5.0).max(0.0) as usize);
            st.pad = pad;
            st.spot = best_rise(&kit.pads[pad].env, sr, a, b).map(|(at, db)| (pad, at, db));
            if let Some((_, at, _)) = st.spot {
                listen(at);
            }
        }
    }
    st.span = Some(span);
    for (i, pad) in kit.pads.iter().enumerate() {
        let Some(lane) = views::lane_of(plot, i, n, solo) else { continue };
        let r = Rect::from_min_max(pos2(M, lane.top()), pos2(plot.left() - 8.0, lane.bottom() - 1.0));
        let resp = ui.interact(r, Id::new(("lane", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let sel = i == st.pad;
        let size = (lane.height() - 4.0).min(TXT);
        let t = clipped(&p, r, pos2(M, lane.bottom() - 2.5 - size * 0.6), &pad.name, size, if sel || resp.hovered() { th().ink } else { th().soft });
        if sel {
            p.rect_filled(Rect::from_min_max(pos2(M, grid(lane.bottom()) - 1.0), pos2(t.right(), grid(lane.bottom()) + 1.0)), 0.0, th().ink);
        }
        if resp.clicked() {
            st.pad = i;
            (st.hit, st.spot) = (None, None);
        }
    }
    if st.solo {
        for db in [12.0, 24.0, 36.0, 48.0] {
            let y = plot.bottom() - 1.0 - (1.0 - db / views::SOLO_DB) * (plot.height() - 5.0);
            tnum(&p, pos2(plot.left() - 8.0, y), Align2::RIGHT_CENTER, &format!("−{db:.0}"), font(SCALE), th().soft);
        }
    }
    let cache = LaneCache::get(&mut st.lanes, kit, st.revision, span, plot.width(), solo);
    let chosen = st.hit.and_then(|(p, h)| Some((p, kit.pads.get(p)?.hits.get(h)?.onset))).or(st.spot.map(|s| (s.0, s.1)));
    let peek = shared.monitor.peeking().zip(chosen).map(|(at, (pad, from))| (pad, from, at));
    views::take(ui, plot, kit, cache, span, st.hit, over, sounding, peek);
    if let Some((pad, at, _)) = st.spot
        && let Some(lane) = views::lane_of(plot, pad, n, solo)
    {
        let x = span.x(plot, at as f64);
        if plot.x_range().contains(x) {
            vline(&p, x - 2.0, lane.top() + 2.0, lane.bottom() - 1.0, th().ink);
        }
    }
    if let Some((pad, at)) = chosen {
        let name = &kit.pads[pad].name;
        if st.follow.as_ref().is_none_or(|f| f.0 != *name || f.1 != at) {
            st.follow = Some((name.clone(), at, false));
        }
    } else if shared.loader.loading().is_none() {
        st.follow = None;
    }
    views::time_axis(ui, plot, AXIS_Y, kit, span);
    reading(ui, params, shared, st, kit, over);
}

/// Un texto que no se sale de `r` por la derecha: si no cabe, acaba en puntos suspensivos.
pub(crate) fn clipped(p: &egui::Painter, r: Rect, pos: Pos2, text: &str, size: f32, col: egui::Color32) -> Rect {
    let width = |t: &str| p.layout_no_wrap(t.to_owned(), font(size), col).size().x;
    let mut shown = text.to_owned();
    if pos.x + width(text) > r.right() {
        let mut cut: String = text.to_owned();
        while cut.pop().is_some() {
            shown = format!("{}…", cut.trim_end());
            if pos.x + width(&shown) <= r.right() {
                break;
            }
        }
    }
    label(p, pos, Align2::LEFT_CENTER, &shown, size, col)
}

/// Bajo la toma: el golpe de debajo del ratón o el elegido; si no, las cuentas del kit.
fn reading(ui: &mut Ui, params: &TomaParams, shared: &Shared, st: &mut UiState, kit: &Arc<Kit>, over: Option<HitId>) {
    let p = ui.painter().clone();
    if let Some(e) = shared.loader.error() {
        label(&p, pos2(M, READ_Y), Align2::LEFT_CENTER, &format!("No se ha podido abrir: {e}. Sigues con el kit anterior."), TXT, th().ink);
        return;
    }
    if let (None, Some((pad, at, db))) = (over, st.spot) {
        let col = |x: f32, t: &str, c| tnum(&p, pos2(x, READ_Y), Align2::LEFT_CENTER, t, font(TXT), c);
        clipped(&p, Rect::from_min_max(pos2(M, READ_Y - 9.0), pos2(M + NAMES_W - 6.0, READ_Y + 9.0)), pos2(M, READ_Y), &kit.pads[pad].name, TXT, th().ink);
        col(M + NAMES_W, &views::clock(at as f64 / kit.sample_rate as f64, 2), th().ink);
        col(M + NAMES_W + 70.0, &format!("{} dB", fmt_db(db, 1)), th().ink);
        col(M + NAMES_W + 146.0, "aquí no se ha encontrado ningún golpe", th().soft);
        bring(ui, params, shared, st, kit, pad, None, at);
        return;
    }
    let Some((pad, h)) = over.or(st.hit) else {
        let used: usize = kit.pads.iter().map(|p| p.layers.len()).sum();
        let all: usize = kit.pads.iter().map(|p| p.hits.len() - p.count(Status::Bleed)).sum();
        let mut text = format!("{} en el kit", plural(used, "golpe", "golpes"));
        if all > used {
            text += &format!(" · {} sin usar", all - used);
        }
        if !kit.foreign.is_empty() {
            text += &format!(" · {} de piezas sin micro", plural(kit.foreign.len(), "golpe", "golpes"));
        }
        label(&p, pos2(M, READ_Y), Align2::LEFT_CENTER, &text, TXT, th().ink);
        let hint = kit.warnings.first().map_or("Haz clic en un golpe para oírlo.", |w| w.as_str());
        label(&p, pos2(W - M, READ_Y), Align2::RIGHT_CENTER, hint, TXT, th().soft);
        return;
    };
    let Some(hit) = kit.pads.get(pad).and_then(|p| p.hits.get(h)) else { return };
    // en huecos fijos: las cifras no empujan a lo de al lado
    let col = |x: f32, t: &str, c| tnum(&p, pos2(x, READ_Y), Align2::LEFT_CENTER, t, font(TXT), c);
    col(M, &kit.pads[pad].name, th().ink);
    col(M + NAMES_W, &views::clock(hit.onset as f64 / kit.sample_rate as f64, 2), th().ink);
    col(M + NAMES_W + 70.0, &format!("{} dB", fmt_db(hit.level_db as f32, 1)), th().ink);
    match hit.velocity {
        Some(v) => col(M + NAMES_W + 146.0, &format!("velocity {v}"), th().ink),
        None => col(M + NAMES_W + 146.0, &format!("sin usar: {}", hit.status.reason()), th().soft),
    };
    // quitar o devolver: solo el elegido (el de debajo del ratón cambia al ir hacia el botón)
    let Some((pad, h)) = st.hit else { return };
    let hit = &kit.pads[pad].hits[h];
    let (text, help) = match hit.status {
        Status::Used => ("Quitar del kit", "El kit deja de usar este golpe. Puedes devolverlo cuando quieras."),
        Status::Excluded => ("Devolver al kit", "El kit vuelve a usar este golpe."),
        _ => return bring(ui, params, shared, st, kit, pad, Some(h), hit.onset),
    };
    if button(ui, "toggle-hit", toggle_hit_rect(), text).clicked() {
        let take = {
            let mut t = write(&params.take);
            let (name, sr) = (&kit.pads[pad].name, kit.sample_rate as f64);
            if hit.status == Status::Excluded {
                t.forget(name, hit.onset, sr);
            } else {
                t.force(name, hit.onset, false, sr);
            }
            t.clone()
        };
        shared.loader.ensure(&take, &params.pads);
    }
    tip(ui, toggle_hit_rect(), help);
}

/// Lo que cambia entre dos ajustes, para decirlo antes de hacerlo.
fn changes(a: &Tuning, b: &Tuning) -> String {
    let mut out = Vec::new();
    let mut add = |name: &str, x: f32, y: f32, d: usize, unit: &str| {
        if x != y {
            out.push(format!("{name}, de {} a {}{unit}", num(x, d), num(y, d)));
        }
    };
    add("sensibilidad", 27.0 - a.rise_db, 27.0 - b.rise_db, 1, "");
    add("separación", a.sep_db, b.sep_db, 1, " dB");
    if !b.auto {
        add("golpe más flojo", a.floor_db, b.floor_db, usize::from(a.floor_db.fract() != 0.0), " dB");
        add("máximo de golpes", a.max_layers as f32, b.max_layers as f32, 0, "");
    }
    add("silencio alrededor", 100.0 * a.clean, 100.0 * b.clean, 0, " %");
    if a.vel_mode != b.vel_mode && !b.auto {
        out.push("entran todos los golpes".into());
    }
    if a.auto && !b.auto {
        out.push("la dinámica pasa a mano".into());
    }
    out.join("; ")
}

/// Los dos botones que meten en el kit un golpe de fuera: cambiando el criterio de la pieza, o solo ese.
#[allow(clippy::too_many_arguments)]
fn bring(ui: &mut Ui, params: &TomaParams, shared: &Shared, st: &mut UiState, kit: &Kit, pad: usize, hit: Option<usize>, at: usize) {
    let key = (st.revision, pad, at);
    if st.fit.as_ref().is_none_or(|f| f.0 != key) {
        st.fit = Some((key, hit.map_or_else(|| fit::for_place(kit, pad, at), |h| fit::for_hit(kit, pad, h))));
    }
    let name = kit.pads[pad].name.clone();
    if button(ui, "bring-one", bring_rect(1), "Usar solo este").clicked() {
        let take = {
            let mut t = write(&params.take);
            t.force(&name, at, true, kit.sample_rate as f64);
            t.clone()
        };
        st.follow = Some((name.clone(), at, false));
        shared.loader.ensure(&take, &params.pads);
    }
    tip(ui, bring_rect(1), "Añade este golpe sin cambiar los ajustes. Si la pieza ya tiene el máximo de golpes, sustituye al más parecido.");
    let Some(f) = st.fit.as_ref().and_then(|f| f.1.clone()) else {
        button_off(ui, bring_rect(0), "Usar este y parecidos");
        tip(ui, bring_rect(0), "No se puede: entrarían también golpes de otras piezas. Prueba con «Usar solo este».");
        return;
    };
    let mut help = format!("Cambia los ajustes de {name}: {}.", changes(&kit.pads[pad].tuning, &f.tuning));
    match f.layers {
        Some(n) => help += &format!(" La pieza pasa de {} a {}.", kit.pads[pad].layers.len(), plural(n, "golpe", "golpes")),
        None => help += " Pueden entrar otros golpes parecidos.",
    }
    tip(ui, bring_rect(0), &help);
    if button(ui, "bring-all", bring_rect(0), "Usar este y parecidos").clicked() {
        tune(st, params, shared, &name, at, kit, f.tuning, hit.is_none());
    }
}

// --- Kit -----------------------------------------------------------------------------------------------------------------

/// Guarda con el proyecto lo que se acaba de cambiar en los pads.
pub(crate) fn save_pads(params: &TomaParams, kit: &Kit) {
    *write(&params.pads) = kit.pad_configs();
}

/// Toca un pad como si llegara una nota con velocity 100.
fn tap(shared: &Shared, kit: &Kit, pad: usize) {
    if let Some(l) = kit.pads[pad].layer_for(100) {
        shared.monitor.audition(pad, l);
    }
}

/// «C1», «F#1», «f#1» o «36».
pub fn parse_note(text: &str) -> Option<u8> {
    let t = text.trim().to_uppercase().replace('-', "−");
    if let Ok(n) = t.parse::<u8>() {
        return (n < 128).then_some(n);
    }
    (0..128).find(|&n| notes::name(n) == t)
}

fn kit_column(ui: &mut Ui, params: &TomaParams, shared: &Shared, st: &mut UiState, kit: &Arc<Kit>, sounding: &[Sounding]) {
    let p = ui.painter().clone();
    let (x0, x1) = (COLS[0] + M, COLS[1] - M);
    hline(&p, x0, x1, MID_Y, th().ink);
    title(&p, x0, COL_HEAD_Y, "Kit");
    label(&p, pos2(x1, COL_HEAD_Y + 1.0), Align2::RIGHT_CENTER, "golpes", SMALL, th().soft);
    let n = kit.pads.len();
    for (i, pad) in kit.pads.iter().enumerate() {
        let r = pad_rect(i, n);
        let size = (r.height() - 5.0).min(TXT);
        let note = Rect::from_min_max(pos2(r.left() + 4.0, r.top() + 1.0), pos2(r.left() + 40.0, r.bottom() - 2.0));
        let body = Rect::from_min_max(pos2(note.right() + 2.0, r.top()), r.max);
        let resp = ui.interact(body, Id::new(("pad", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let sel = i == st.pad;
        let live = sounding.iter().any(|s| s.pad == i);
        if sel {
            p.rect_filled(Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - 1.0)), 0.0, th().ink);
        }
        let (a, b) = if sel { (th().base, th().base) } else { (th().ink, th().soft) };
        if live {
            p.rect_filled(Rect::from_min_max(pos2(r.right() - 34.0, r.top()), pos2(r.right(), r.bottom() - 1.0)), 0.0, th().live);
        }
        clipped(&p, Rect::from_min_max(body.min, pos2(r.right() - 38.0, r.bottom())), pos2(body.left() + 4.0, r.center().y - 0.5), &pad.name, size, a);
        let count = if pad.layers.is_empty() { "—".to_owned() } else { pad.layers.len().to_string() };
        // sobre el color de lo que suena, la tinta que más se lee
        let on_live = if theme::index() == 2 { th().base } else { egui::Color32::from_rgb(0x11, 0x11, 0x11) };
        tnum(&p, pos2(r.right() - 6.0, r.center().y - 0.5), Align2::RIGHT_CENTER, &count, font(size), if live { on_live } else { b });
        if !sel {
            hline(&p, r.left(), r.right(), r.bottom() - 1.0, th().rule);
        }
        if resp.clicked() {
            st.pad = i;
            st.hit = None;
            tap(shared, kit, i);
        }
        let now = notes::name(pad.note.load(Ordering::Relaxed));
        if let Some(v) = text_field(ui, &format!("note-{i}"), note, &now, b, size, Align2::LEFT_CENTER, false).and_then(|s| parse_note(&s)) {
            // si la nota ya es de otro pad, se la cambian
            let old = pad.note.swap(v, Ordering::Relaxed);
            for (j, other) in kit.pads.iter().enumerate() {
                if j != i && other.note.load(Ordering::Relaxed) == v {
                    other.note.store(old, Ordering::Relaxed);
                }
            }
            save_pads(params, kit);
        }
        tip(ui, note, "Nota MIDI. Clic para escribir otra: «C1» o «36». Si ya la tiene otro pad, se las cambian.");
        let out = pad.hits.len() - pad.count(Status::Bleed) - pad.layers.len();
        tip(
            ui,
            body,
            &if pad.layers.is_empty() {
                "Ningún golpe de esta pieza se puede usar. Pasa el ratón por los golpes claros de arriba para ver por qué.".to_owned()
            } else {
                format!("{} en el kit y {out} sin usar. Haz clic para oírla.", plural(pad.layers.len(), "golpe", "golpes"))
            },
        );
    }
}

// --- El pad elegido --------------------------------------------------------------------------------------------------------

/// Nivel de un micro o de un pad: de 0 a 1 en la fila, de −60 a +12 dB con el 0 a tres cuartos.
const ROW_MIN_DB: f32 = -60.0;
const ROW_MAX_DB: f32 = 12.0;
const ROW_ZERO: f32 = 0.75;

pub fn db_to_row(db: f32) -> f32 {
    if db >= 0.0 { ROW_ZERO + db / ROW_MAX_DB * (1.0 - ROW_ZERO) } else { (1.0 - db / ROW_MIN_DB).max(0.0).powi(2) * ROW_ZERO }
}
pub fn row_to_db(v: f32) -> f32 {
    if v >= ROW_ZERO {
        (v - ROW_ZERO) / (1.0 - ROW_ZERO) * ROW_MAX_DB
    } else if v <= 0.0 {
        -120.0
    } else {
        ROW_MIN_DB * (1.0 - (v / ROW_ZERO).sqrt())
    }
}
/// El 0 engancha: se acierta sin mirar.
pub(crate) fn snap_db(db: f32) -> f32 {
    if db.abs() < 0.25 { 0.0 } else { (db * 10.0).round() / 10.0 }
}
pub(crate) fn level_text(db: f32) -> String {
    if db <= ROW_MIN_DB { "−∞ dB".into() } else { format!("{} dB", fmt_db(db, 1)) }
}

fn pad_column(ui: &mut Ui, params: &TomaParams, shared: &Shared, st: &mut UiState, kit: &Arc<Kit>, sounding: &[Sounding]) {
    let p = ui.painter().clone();
    let (x0, x1) = (COLS[1] + M, COLS[2] - M);
    hline(&p, x0, x1, MID_Y, th().ink);
    let i = st.pad;
    let pad: &Pad = &kit.pads[i];
    let mut dirty = false;

    let head = Rect::from_min_max(pos2(x0, MID_Y), pos2(x1 - 276.0, COL_TOP));
    p.with_clip_rect(head).text(pos2(x0, COL_HEAD_Y), Align2::LEFT_CENTER, &pad.name, display(TITLE), th().ink);
    // nivel y tono de la pieza
    let level = Rect::from_min_max(pos2(x1 - 268.0, COL_HEAD_Y - 11.0), pos2(x1 - 144.0, COL_HEAD_Y + 8.0));
    let db = pad.level_db.get();
    let (resp, ev) = row(ui, &Row { id: "pad-level", rect: level, name: "Nivel", text: &level_text(db), at: db_to_row(db), default: ROW_ZERO, from: ROW_ZERO, field: 62.0 });
    if let Some(v) = row_value(&resp, ev, 0.0, |v| snap_db(row_to_db(v))) {
        pad.level_db.set(v.clamp(-120.0, ROW_MAX_DB));
        dirty = true;
    }
    tip(ui, level, "Nivel de esta pieza entera.");
    let tune = Rect::from_min_max(pos2(x1 - 124.0, COL_HEAD_Y - 11.0), pos2(x1, COL_HEAD_Y + 8.0));
    let t = pad.tune.get();
    let (resp, ev) = row(ui, &Row { id: "pad-tune", rect: tune, name: "Tono", text: &format!("{} st", fmt_db(t, 2)), at: (t + 12.0) / 24.0, default: 0.5, from: 0.5, field: 70.0 });
    if let Some(v) = row_value(&resp, ev, 0.0, |v| if (v - 0.5).abs() < 0.006 { 0.0 } else { ((v * 24.0 - 12.0) * 20.0).round() / 20.0 }) {
        pad.tune.set(v.clamp(-12.0, 12.0));
        dirty = true;
    }
    tip(ui, tune, "Tono de esta pieza, en semitonos. Se suma al de todo el kit.");

    // los golpes
    let plot = hits_rect();
    if pad.layers.is_empty() {
        label(&p, plot.center(), Align2::CENTER_CENTER, "Ningún golpe de esta pieza se puede usar", TXT, th().soft);
    } else {
        let live: Vec<usize> = sounding.iter().filter(|s| s.pad == i && s.layer < pad.layers.len()).map(|s| pad.slot_of(s.layer)).collect();
        let chosen = st.hit.filter(|h| h.0 == i).and_then(|(_, h)| pad.layers.iter().position(|l| l.hit == h));
        let selected = chosen.map(|l| pad.slot_of(l));
        let out = views::hits(ui, plot, pad, selected, &live);
        if let Some(s) = out.over {
            // si se turnan varios, cada clic enseña el siguiente
            let turns = &pad.slots[s].turns;
            let now = turns.iter().position(|t| Some(t.layer) == chosen);
            let l = turns[now.map_or(0, |k| (k + usize::from(out.resp.clicked())) % turns.len())].layer;
            if out.resp.clicked() {
                st.hit = Some((i, pad.layers[l].hit));
                shared.monitor.audition(i, l);
            }
            let (a, b) = pad.slots[s].zone;
            let zone = if a == b { format!("Velocity {a}") } else { format!("Velocity de {a} a {b}") };
            let h = &pad.hits[pad.layers[l].hit];
            let at = views::clock(h.onset as f64 / kit.sample_rate as f64, 1);
            let below = loudest(pad) - h.level_db as f32;
            let level = if below < 0.05 { "el más fuerte".to_owned() } else { format!("{} dB por debajo del más fuerte", num(below, 1)) };
            let wide = if b - a >= 12 && !pad.tuning.interpolate { " Cubre muchas velocities: en Ajustes puedes suavizar el nivel." } else { "" };
            let more = if turns.len() > 1 { format!(" Se turna con {}: otro clic, el siguiente.", turns.len() - 1) } else { String::new() };
            let text = format!("{zone}: el golpe de {at}, {level}. Clic para oírlo.{more}{wide}");
            tip_below(ui, plot, plot.bottom() + 22.0, &text);
        }
    }

    // los micros
    let n = pad.mics.len();
    for (k, mic) in pad.mics.iter().enumerate() {
        let r = mic_rect(k, n);
        let rect = Rect::from_min_max(pos2(r.left(), r.bottom() - 19.0), pos2(r.right() - 30.0, r.bottom()));
        let muted = mic.muted.load(Ordering::Relaxed);
        let db = mic.gain_db.get();
        let text = if muted { "callado".to_owned() } else { level_text(db) };
        let (resp, ev) = row(ui, &Row { id: &format!("mic-{i}-{k}"), rect, name: &mic.name, text: &text, at: db_to_row(db), default: ROW_ZERO, from: ROW_ZERO, field: 66.0 });
        if let Some(v) = row_value(&resp, ev, 0.0, |v| snap_db(row_to_db(v))) {
            mic.gain_db.set(v.clamp(-120.0, ROW_MAX_DB));
            dirty = true;
        }
        let channels = if mic.channels == 1 { "mono" } else { "estéreo" };
        tip(ui, rect, &format!("{} · {channels} · {}", mic.file, mic.depth.label()));
        let b = Rect::from_min_max(pos2(r.right() - 22.0, r.bottom() - 18.0), pos2(r.right(), r.bottom()));
        let (resp, col) = button_shape(ui, &format!("mute-{i}-{k}"), b, muted);
        p.text(b.center(), Align2::CENTER_CENTER, "M", bold(SMALL), col);
        if resp.clicked() {
            mic.muted.store(!muted, Ordering::Relaxed);
            dirty = true;
        }
        tip(ui, b, "Calla este micro en esta pieza.");
    }
    if dirty {
        save_pads(params, kit);
    }
}

fn loudest(pad: &Pad) -> f32 {
    pad.layers.last().map_or(0.0, |l| pad.hits[l.hit].level_db as f32)
}

/// Lo que pide una fila que no es un parámetro del host: arrastre, número escrito o doble clic (`default`).
fn row_value(resp: &egui::Response, ev: RowEvent, default: f32, plain: impl Fn(f32) -> f32) -> Option<f32> {
    if resp.double_clicked() {
        return Some(default);
    }
    match ev {
        RowEvent::Moved(v) => Some(plain(v)),
        RowEvent::Typed(s) if s.contains('∞') => Some(-120.0),
        RowEvent::Typed(s) => parse_number(&s),
        RowEvent::None => None,
    }
}

// --- Mezcla ----------------------------------------------------------------------------------------------------------------

fn mix_column(ui: &mut Ui, setter: &ParamSetter, params: &TomaParams) {
    let p = ui.painter().clone();
    let (x0, x1) = (COLS[2] + M, COLS[3] - M);
    hline(&p, x0, x1, MID_Y, th().ink);
    title(&p, x0, COL_HEAD_Y, "Mezcla");
    for (i, (param, help)) in params.rows().into_iter().enumerate() {
        let r = mix_rect(i);
        let rect = Rect::from_min_max(pos2(r.left(), r.bottom() - 19.0), r.max);
        let at = param.unmodulated_normalized_value();
        // los que van a los dos lados se llenan desde el centro
        let default = param.default_normalized_value();
        let (resp, ev) = row(ui, &Row { id: param.name(), rect, name: param.name(), text: &param.to_string(), at, default, from: if default == 0.5 { 0.5 } else { 0.0 }, field: 70.0 });
        let new = match ev {
            RowEvent::Moved(v) => Some(param.preview_plain(if default == 0.5 && (v - 0.5).abs() < 0.008 { 0.5 } else { v })),
            RowEvent::Typed(s) => {
                if let Some(v) = param.string_to_normalized_value(&s) {
                    set_plain(setter, param, param.preview_plain(v));
                }
                None
            }
            RowEvent::None => None,
        };
        apply(setter, param, &resp, new, Some(param.default_plain_value()));
        tip(ui, rect, help);
    }
}

// --- Barra de estado -------------------------------------------------------------------------------------------------------

fn status_bar(ui: &mut Ui, params: &TomaParams, shared: &Shared, kit: &Kit) {
    let p = ui.painter().clone();
    let y = export_rect().center().y;
    let (export, at) = shared.loader.export();
    if export == Export::Running || shared.loader.loading().is_some() {
        button_off(ui, export_rect(), "Crear Drum Rack");
    } else if button(ui, "export", export_rect(), "Crear Drum Rack").clicked() {
        shared.loader.export_rack(params.macros(), None);
    }
    tip(
        ui,
        export_rect(),
        &format!("Crea «{}» en la User Library de Ableton Live 12, en Drum Racks, con los samples, las notas, los micros y las macros como están aquí. Si ya hay uno, el nuevo lleva un número y el de antes no se toca.", kit.name),
    );
    let x = export_rect().right() + 14.0;
    match export {
        Export::Idle => {}
        Export::Running => {
            progress_line(&p, export_rect().left(), export_rect().right(), export_rect().bottom(), at);
            label(&p, pos2(x, y), Align2::LEFT_CENTER, "Creando el Drum Rack…", TXT, th().soft);
        }
        Export::Done(path) => {
            let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let t = label(&p, pos2(x, y), Align2::LEFT_CENTER, &format!("«{name}» está en tus Drum Racks de Live."), TXT, th().ink);
            if link(ui, "reveal", pos2(t.right() + 10.0, y), "Ver en el Finder").0.clicked() {
                reveal(&path);
            }
        }
        Export::Failed(e) => {
            label(&p.with_clip_rect(Rect::from_min_max(pos2(x, y - 12.0), pos2(W - M - 250.0, y + 12.0))), pos2(x, y), Align2::LEFT_CENTER, &format!("No se ha podido crear: {e}"), TXT, th().ink);
        }
    }
    // a la derecha, en huecos fijos
    let peak = crate::output_peak_db(shared);
    let peak = if peak < -90.0 { "−∞".to_owned() } else { fmt_db(peak, 1) };
    let voices = shared.monitor.count.load(Ordering::Relaxed);
    let cells = [("Pico", format!("{peak} dB"), 92.0), ("Voces", voices.to_string(), 66.0), ("Memoria", format!("{:.0} MB", kit.bytes as f64 / 1e6), 114.0)];
    let mut right = W - M;
    for (name, value, w) in cells {
        tnum(&p, pos2(right, y), Align2::RIGHT_CENTER, &value, font(SMALL), th().ink);
        label(&p, pos2(right - w, y), Align2::LEFT_CENTER, name, SMALL, th().soft);
        right -= w + 16.0;
    }
}

// --- Hojas -----------------------------------------------------------------------------------------------------------------

fn veil(p: &egui::Painter) {
    let c = th().base;
    p.rect_filled(Rect::from_min_size(Pos2::ZERO, vec2(W, HEIGHT as f32)), 0.0, c.gamma_multiply(0.72));
}

/// Una hoja centrada sobre un velo: su título y la equis. Devuelve su zona y si hay que cerrarla (la equis o un clic fuera).
fn open_sheet(ui: &mut Ui, id: &str, r: Rect, text: &str) -> (Rect, bool) {
    let full = Rect::from_min_size(Pos2::ZERO, vec2(W, HEIGHT as f32));
    let p = ui.painter().clone();
    let behind = ui.interact(full, Id::new((id, "veil")), Sense::click_and_drag());
    veil(&p);
    let _ = ui.interact(r, Id::new((id, "box")), Sense::click_and_drag());
    sheet(&p, r);
    title(&p, r.left() + 20.0, r.top() + 24.0, text);
    hline(&p, r.left() + 20.0, r.right() - 20.0, r.top() + 42.0, th().ink);
    let x = Rect::from_center_size(pos2(r.right() - 30.0, r.top() + 22.0), vec2(22.0, 22.0));
    let shut = ui.interact(x, Id::new((id, "close")), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    cross(&p, x.center(), if shut.hovered() { 12.0 } else { 10.0 }, th().ink);
    let outside = behind.clicked() && !ui.input(|i| i.pointer.interact_pos().is_some_and(|q| r.contains(q)));
    (r, shut.clicked() || outside)
}

const SHEET: egui::Vec2 = vec2(560.0, 482.0);

/// La hoja de ajustes. En automático (`short`) no están las filas de ajustar a mano y acaba antes; lo de arriba no se mueve.
fn sheet_rect(short: bool) -> Rect {
    let r = Rect::from_center_size(pos2(W / 2.0, HEIGHT as f32 / 2.0).round(), SHEET);
    Rect::from_min_max(r.min, r.max - vec2(0.0, if short { 86.0 } else { 0.0 }))
}
/// Fila `i` de la hoja de ajustes.
pub fn detect_row_rect(i: usize) -> Rect {
    let r = sheet_rect(false);
    Rect::from_min_size(pos2(r.left() + 20.0, r.top() + 50.0 + i as f32 * 28.5), vec2(SHEET.x - 40.0, 24.0))
}
/// La fila de «Dinámica»; debajo, lo que se ajusta a mano.
pub const AUTO_ROW: usize = 5;
/// Columna de los rótulos de la hoja.
const LABEL_W: f32 = 140.0;
/// Los botones de abajo, de derecha a izquierda: 0 a todas, 1 a esta pieza, 2 restablecer.
pub fn detect_apply_rect(k: usize, short: bool) -> Rect {
    let (r, w) = (sheet_rect(short), [120.0, 154.0, 100.0]);
    let right = r.right() - 20.0 - w[..k].iter().map(|w| w + 10.0).sum::<f32>();
    Rect::from_min_max(pos2(right - w[k], r.bottom() - 42.0), pos2(right, r.bottom() - 18.0))
}
/// «Por qué hay golpes sin usar».
fn details_link_pos(short: bool) -> Pos2 {
    sheet_rect(short).left_bottom() + vec2(20.0, -70.0)
}

/// Qué cuenta como golpe, para todo el kit o solo para una pieza. Nada cambia hasta aplicarlo; la hoja se queda abierta para
/// ver qué sale.
fn detect_sheet(ui: &mut Ui, params: &TomaParams, shared: &Shared, st: &mut UiState, kit: Option<&Kit>) {
    let Some(kit) = kit else {
        st.detect_open = false;
        return;
    };
    let n = kit.pads.len();
    let name = kit.pads[st.pad].name.clone();
    let take = read(&params.take).clone();
    let saved = take.tuning_for(&name).clone();
    let own = take.pieces.contains_key(&name);
    let mut t = st.draft.take().filter(|d| d.0 == name).map_or_else(|| saved.clone(), |d| d.1);
    let short = t.auto && !st.details;
    let (r, shut) = open_sheet(ui, "detect", sheet_rect(short), "Ajustes");
    let p = ui.painter().clone();

    // de qué pieza se habla
    let y = r.top() + 23.0;
    if step_button(ui, "prev", pos2(r.left() + 150.0, y), false).clicked() {
        st.pad = (st.pad + n - 1) % n;
    }
    let shown = clipped(&p, Rect::from_min_max(pos2(r.left() + 166.0, y - 10.0), pos2(r.left() + 300.0, y + 10.0)), pos2(r.left() + 166.0, y), &name, TXT, th().ink);
    if step_button(ui, "next", pos2(shown.right() + 16.0, y), true).clicked() {
        st.pad = (st.pad + 1) % n;
    }
    label(&p, pos2(shown.right() + 34.0, y), Align2::LEFT_CENTER, if own { "con ajustes propios" } else { "como todo el kit" }, SMALL, th().soft);

    if st.details {
        details_table(ui, r, kit);
    } else {
        detect_controls(ui, &mut t, &kit.pads[st.pad]);
    }

    // qué sale con lo aplicado
    let line = details_link_pos(short);
    hline(&p, r.left() + 20.0, r.right() - 20.0, line.y - 40.0, th().rule);
    let text = match (shared.loader.loading(), shared.loader.error()) {
        (Some((stage, _)), _) => format!("{stage}…"),
        (None, Some(e)) => format!("No se ha podido: {e}."),
        (None, None) => {
            let count = |pads: &[Pad]| pads.iter().map(|p| (p.layers.len(), p.hits.len() - p.count(Status::Bleed) - p.layers.len())).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
            let (all, one) = (count(&kit.pads), count(std::slice::from_ref(&kit.pads[st.pad.min(n - 1)])));
            format!("{}: {} en el kit y {} sin usar. Todo el kit: {} y {}.", kit.pads[st.pad].name, one.0, one.1, all.0, all.1)
        }
    };
    let room = Rect::from_min_max(pos2(r.left() + 20.0, line.y - 32.0), pos2(r.right() - 20.0, line.y - 8.0));
    clipped(&p, room, pos2(room.left(), line.y - 21.0), &text, TXT, th().ink);
    if link(ui, "details", line, if st.details { "Volver a los ajustes" } else { "Por qué hay golpes sin usar" }).0.clicked() {
        st.details = !st.details;
    }

    let d = Tuning::factory();
    if t != d {
        if button(ui, "detect-reset", detect_apply_rect(2, short), "Restablecer").clicked() {
            t = d;
        }
    } else {
        button_off(ui, detect_apply_rect(2, short), "Restablecer");
    }
    let mut apply = None;
    if t != saved {
        if button(ui, "detect-one", detect_apply_rect(1, short), "Aplicar a esta pieza").clicked() {
            apply = Some(false);
        }
        tip(ui, detect_apply_rect(1, short), &format!("Cambia solo {name}. Las demás piezas se quedan como están."));
    } else {
        button_off(ui, detect_apply_rect(1, short), "Aplicar a esta pieza");
    }
    if t != take.tuning || !take.pieces.is_empty() {
        if button(ui, "detect-all", detect_apply_rect(0, short), "Aplicar a todas").clicked() {
            apply = Some(true);
        }
        tip(ui, detect_apply_rect(0, short), "Pone estos ajustes en todas las piezas, también en las que tenían los suyos.");
    } else {
        button_off(ui, detect_apply_rect(0, short), "Aplicar a todas");
    }
    if let Some(all) = apply {
        let new = {
            let mut k = write(&params.take);
            if all {
                k.tune_all(t.clone())
            } else {
                k.tune_piece(&name, t.clone())
            }
            k.clone()
        };
        shared.loader.ensure(&new, &params.pads);
    } else if t != saved {
        st.draft = Some((name, t));
    }
    if shut {
        (st.detect_open, st.details, st.draft) = (false, false, None);
    }
}

fn detect_controls(ui: &mut Ui, t: &mut Tuning, pad: &Pad) {
    let p = ui.painter().clone();
    let d = Tuning::default();
    // rótulo, deslizador y cifra; a la derecha es siempre más de lo que dice el rótulo
    let slider = |ui: &mut Ui, i: usize, name: &str, v: f32, (lo, hi): (f32, f32), def: f32, text: String, help: &str| -> f32 {
        let line = detect_row_rect(i);
        label(ui.painter(), pos2(line.left(), line.center().y), Align2::LEFT_CENTER, name, TXT, th().ink);
        let track = Rect::from_min_max(pos2(line.left() + LABEL_W, line.top()), pos2(line.right() - 110.0, line.bottom()));
        let (resp, new) = hslider(ui, name, track, v, lo, hi, true);
        tip(ui, Rect::from_min_max(line.min, track.max), help);
        let field = Rect::from_min_max(pos2(line.right() - 94.0, line.top() + 1.0), line.max);
        if resp.double_clicked() {
            return def;
        }
        new.or(value_field(ui, name, field, &text, th().ink, TXT)).map_or(v, |x| x.clamp(lo, hi))
    };
    let choice = |ui: &mut Ui, i: usize, id: &str, name: &str, options: &[&str], now: usize, help: &str| {
        let line = detect_row_rect(i);
        label(ui.painter(), pos2(line.left(), line.center().y), Align2::LEFT_CENTER, name, TXT, th().ink);
        let seg = Rect::from_min_max(pos2(line.left() + LABEL_W, line.top()), line.max);
        let new = segmented(ui, id, seg, options, now, true);
        tip(ui, seg, help);
        new
    };
    let check = |i: usize| Rect::from_min_size(detect_row_rect(i).min, vec2(400.0, 24.0));
    let tenth = |v: f32| (v * 10.0).round() / 10.0;

    // qué golpes valen
    // la sensibilidad va al revés que el salto que se pide
    let sens = 27.0 - t.rise_db;
    t.rise_db = tenth(27.0 - slider(ui, 0, "Sensibilidad", sens, (3.0, 24.0), 27.0 - d.rise_db, num(sens, 1), "Súbela si faltan golpes flojos. Bájala si aparecen golpes que no lo son."));
    t.sep_db = tenth(slider(ui, 1, "Separación", t.sep_db, (0.0, 30.0), d.sep_db, format!("{} dB", num(t.sep_db, 1)), "Cuánto más fuerte debe oírse un golpe en sus micros que en los de las demás piezas. Bájala si los micros se cuelan mucho unos en otros y faltan golpes."));
    let clean = (t.clean * 100.0).round();
    t.clean = (slider(ui, 2, "Silencio alrededor", clean, (0.0, 100.0), 100.0 * d.clean, format!("{} %", num(clean, 0)), "Cuánto silencio se pide antes y después de un golpe. Bájalo si faltan golpes tocados muy seguidos; a cambio, se oirá algo de la cola del anterior.") / 5.0).round() / 20.0;
    if checkbox(ui, "foreign", check(3), t.foreign, "Evitar que se cuelen platos y otros golpes").clicked() {
        t.foreign = !t.foreign;
    }
    tip(ui, check(3), "Busca en los overheads y el room golpes de piezas sin micro propio, y corta antes la cola de los de alrededor. Vale para toda la toma.");
    if checkbox(ui, "alternate", check(4), t.alternate, "Alternar golpes parecidos al repetir una nota").clicked() {
        t.alternate = !t.alternate;
    }
    tip(ui, check(4), "Así una nota repetida no suena siempre igual: se turnan hasta cuatro golpes de la misma velocity, igualados en nivel. Solo hay turnos si varios golpes caen en la misma velocity.");

    // cómo responde a la velocity
    if let Some(k) = choice(ui, AUTO_ROW, "auto", "Dinámica", &["automática", "a mano"], usize::from(!t.auto), "Automática: cada pieza va de su golpe más flojo, en la velocity 1, al más fuerte, en la 127. Si hay alguno suelto mucho más flojo que el resto, no se usa. A mano: lo decides tú.") {
        *t = if k == 0 {
            t.clone().automatic()
        } else if t.auto {
            // se parte de lo que había calculado
            Tuning { rise_db: t.rise_db, sep_db: t.sep_db, clean: t.clean, foreign: t.foreign, alternate: t.alternate, auto: false, ..pad.tuning.clone() }
        } else {
            t.clone()
        };
    }
    if t.auto {
        let x = detect_row_rect(0).left() + LABEL_W;
        let y = detect_row_rect(AUTO_ROW + 1).center().y;
        label(&p, pos2(x, y), Align2::LEFT_CENTER, "Cada pieza va de su golpe más flojo a su golpe más fuerte.", TXT, th().soft);
        if pad.tuning.auto && pad.layers.len() > 2 {
            label(&p, pos2(x, y + 20.0), Align2::LEFT_CENTER, &format!("{}: {} dB entre uno y otro.", pad.name, num(pad.tuning.vel_range_db, 1)), TXT, th().soft);
        }
        return;
    }
    t.floor_db = tenth(slider(ui, 6, "Golpe más flojo", t.floor_db, (-60.0, -1.0), d.floor_db, format!("{} dB", short(t.floor_db)), "No se usan los golpes más flojos que esto, respecto al más fuerte de la pieza."));
    t.vel_range_db = tenth(slider(ui, 7, "Rango de velocity", t.vel_range_db, (1.0, 60.0), d.vel_range_db, format!("{} dB", short(t.vel_range_db)), "Diferencia de nivel entre la velocity 127 y la 1. Si es mucho mayor que la de los golpes grabados, casi todas las velocities bajas tocan el mismo golpe."));
    t.max_layers = slider(ui, 8, "Máximo de golpes", t.max_layers as f32, (1.0, 127.0), d.max_layers as f32, t.max_layers.to_string(), "Cuántos golpes usa la pieza como mucho. Si hay más, se eligen de flojo a fuerte.").round() as usize;
    let modes = [VelMode::Spread, VelMode::Strict, VelMode::Rank];
    let now = modes.iter().position(|m| *m == t.vel_mode).unwrap_or(0);
    if let Some(k) = choice(ui, 9, "vel-mode", "Colocar golpes", &["todos", "por nivel exacto", "por orden"], now, "Todos: cada golpe, lo más cerca posible de su nivel. Por nivel exacto: si dos suenan igual de fuerte, se usa uno. Por orden: de flojo a fuerte, a distancias iguales.") {
        t.vel_mode = modes[k];
    }
    if checkbox(ui, "interpolate", check(10), t.interpolate, "Suavizar el nivel entre golpes").clicked() {
        t.interpolate = !t.interpolate;
    }
    tip(ui, check(10), "Entre un golpe y el siguiente, el nivel sube poco a poco con la velocity en vez de a saltos. Cambia el nivel, no el timbre.");
}

/// Por pieza: cuántos golpes están en el kit y por qué no están los demás.
fn details_table(ui: &mut Ui, r: Rect, kit: &Kit) {
    let p = ui.painter().clone();
    let (x0, x1, y0) = (r.left() + 20.0, r.right() - 20.0, r.top() + 60.0);
    let cols: [(&str, &[Status]); 6] = [
        ("en el kit", &[Status::Used]),
        ("parecidos", &[Status::Spare]),
        ("muy juntos", &[Status::Crowded, Status::TooShort]),
        ("a la vez", &[Status::Overlap]),
        ("flojos", &[Status::TooSoft]),
        ("quitados", &[Status::Excluded]),
    ];
    let x = |k: usize| x1 - (cols.len() - 1 - k) as f32 * 72.0;
    for (k, (name, _)) in cols.iter().enumerate() {
        label(&p, pos2(x(k), y0), Align2::RIGHT_CENTER, name, SMALL, th().soft);
    }
    hline(&p, x0, x1, y0 + 12.0, th().rule);
    let h = (254.0 / (kit.pads.len() + 1) as f32).min(24.0);
    let size = (h - 3.0).min(TXT);
    let mut total = [0; 6];
    let row = |y: f32, name: &str, n: &[usize; 6]| {
        clipped(&p, Rect::from_min_max(pos2(x0, y - h / 2.0), pos2(x(0) - 30.0, y + h / 2.0)), pos2(x0, y), name, size, th().ink);
        for (k, n) in n.iter().enumerate() {
            tnum(&p, pos2(x(k), y), Align2::RIGHT_CENTER, &if *n == 0 { "–".to_owned() } else { n.to_string() }, font(size), if k == 0 { th().ink } else { th().soft });
        }
    };
    for (i, pad) in kit.pads.iter().enumerate() {
        let n = cols.map(|(_, s)| s.iter().map(|s| pad.count(*s)).sum::<usize>());
        total.iter_mut().zip(n).for_each(|(t, n)| *t += n);
        row(y0 + 14.0 + (i as f32 + 0.5) * h, &pad.name, &n);
    }
    let y = y0 + 14.0 + kit.pads.len() as f32 * h;
    hline(&p, x0, x1, y, th().rule);
    row(y + 0.5 * h, "Todo el kit", &total);
}

/// «Acerca de»: el nombre, qué hace y una ficha.
fn about_box(ui: &mut Ui, st: &mut UiState) {
    let (r, mut shut) = open_sheet(ui, "about", Rect::from_center_size(pos2(W / 2.0, HEIGHT as f32 / 2.0).round(), vec2(480.0, 336.0)), "Acerca de");
    let p = ui.painter().clone();
    let (x0, x1) = (r.left() + 20.0, r.right() - 20.0);
    let name = p.text(pos2(x0, r.top() + 104.0), Align2::LEFT_BOTTOM, "Toma", display(48.0), th().ink);
    p.text(pos2(name.right() + 12.0, r.top() + 98.0), Align2::LEFT_BOTTOM, "sampler de batería", display(TITLE), th().soft);
    let mut y = r.top() + 124.0;
    for t in ["Convierte una toma de batería en directo en un kit por velocity, con", "todos los micros de cada golpe en fase, o en un Drum Rack de Live."] {
        label(&p, pos2(x0, y), Align2::LEFT_CENTER, t, TXT, th().ink);
        y += 18.0;
    }
    y += 12.0;
    for (name, value) in [
        ("Versión", env!("CARGO_PKG_VERSION")),
        ("Formatos", "VST3 · CLAP · AU"),
        ("Lee", "WAV, AIFF y FLAC"),
        ("Letra", "Schibsted Grotesk y Newsreader (OFL)"),
    ] {
        label(&p, pos2(x0, y), Align2::LEFT_CENTER, name, TXT, th().soft);
        label(&p, pos2(x1, y), Align2::RIGHT_CENTER, value, TXT, th().ink);
        hline(&p, x0, x1, y + 12.0, th().rule);
        y += 26.0;
    }
    label(&p, pos2(x0, r.bottom() - 32.0), Align2::LEFT_CENTER, "© 2026 La Noche Audio", TXT, th().soft);
    let ok = Rect::from_min_size(pos2(x1 - 84.0, r.bottom() - 44.0), vec2(84.0, 24.0));
    shut |= button(ui, "about-ok", ok, "Aceptar").clicked();
    if shut {
        st.about_open = false;
    }
}

/// Nivel de una fila en dB a ganancia y vuelta, para los tests.
pub fn row_round_trip(db: f32) -> f32 {
    row_to_db(db_to_row(db))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_notes() {
        for db in [-48.0, -12.0, -0.5, 0.0, 6.0, 12.0] {
            assert!((row_round_trip(db) - db).abs() < 0.01, "{db}");
        }
        assert_eq!([parse_note("36"), parse_note("c1"), parse_note("F#1"), parse_note("C-2"), parse_note("200"), parse_note("caja")], [Some(36), Some(36), Some(42), Some(0), None, None]);
    }
}
