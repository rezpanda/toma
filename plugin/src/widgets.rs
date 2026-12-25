//! Piezas de la UI: letra, reglas, deslizadores, pestañas, casillas, campos de valor y ayudas.
//!
//! Todos los controles: arrastrar (Mayúsculas = fino), rueda, doble clic = valor por defecto y clic en el número para
//! escribirlo (acepta coma o punto). Cada cambio va dentro de un gesto begin/end del host.
//!
//! Estética «Regla + Fundido» (`DESIGN.md`), la misma que Coda: plano y recto, reglas de 1 pt, títulos con remate, lo
//! elegido subrayado y los pulgares como una raya. Los colores salen del tema (`theme.rs`).

use nih_plug::prelude::*;
use nih_plug_egui::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Id, Pos2, Rect, Response, Sense, Stroke, Ui, pos2, vec2,
};
pub use crate::theme::th;
use std::sync::Arc;

pub fn stroke(w: f32, c: Color32) -> Stroke {
    Stroke::new(w, c)
}

// --- Formas -------------------------------------------------------------------------------------------------------------

/// Grueso de la línea de tinta (puntos).
pub const PX: f32 = 1.0;

pub fn grid(v: f32) -> f32 {
    (v / PX).round() * PX
}

pub fn hline(p: &egui::Painter, x0: f32, x1: f32, y: f32, col: Color32) {
    let y = grid(y);
    p.rect_filled(Rect::from_min_max(pos2(x0, y), pos2(x1, y + PX)), 0.0, col);
}

pub fn vline(p: &egui::Painter, x: f32, y0: f32, y1: f32, col: Color32) {
    let x = grid(x);
    p.rect_filled(Rect::from_min_max(pos2(x, y0.min(y1)), pos2(x + PX, y0.max(y1))), 0.0, col);
}

/// Contorno de 1 pt por dentro de `r`.
pub fn outline(p: &egui::Painter, r: Rect, col: Color32) {
    p.rect_stroke(r, 0.0, stroke(PX, col), egui::StrokeKind::Inside);
}

/// Panel flotante (hojas, listas): fondo opaco y contorno de tinta.
pub fn sheet(p: &egui::Painter, r: Rect) {
    p.rect_filled(r, 0.0, th().popup);
    outline(p, r, th().ink);
}

/// Equis de cerrar, en dos trazos de 1,5 pt.
pub fn cross(p: &egui::Painter, c: Pos2, size: f32, col: Color32) {
    let h = size / 2.0;
    let s = stroke(1.5, col);
    p.line_segment([c + vec2(-h, -h), c + vec2(h, h)], s);
    p.line_segment([c + vec2(-h, h), c + vec2(h, -h)], s);
}

// --- Letras -----------------------------------------------------------------------------------------------------------

/// Cuerpos de letra: nombres, valores y opciones; lo apretado (máximos, lecturas); las escalas; los títulos.
pub const TXT: f32 = 13.5;
pub const SMALL: f32 = 12.0;
pub const SCALE: f32 = 11.0;
pub const TITLE: f32 = 19.0;

/// Schibsted Grotesk: todo el texto.
pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
/// Schibsted Grotesk 600: botones.
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semi".into()))
}
/// Newsreader, con remate: el nombre, los títulos y la cifra grande.
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("titulo".into()))
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        ("texto", include_bytes!("../assets/SchibstedGrotesk-400.ttf").as_slice()),
        ("semi", include_bytes!("../assets/SchibstedGrotesk-600.ttf")),
        ("titulo", include_bytes!("../assets/Newsreader-400.ttf")),
    ] {
        fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
    }
    // las de egui quedan detrás, para algún signo suelto
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let fam = |first: &[&str]| first.iter().map(|s| s.to_string()).chain(fallback.clone()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, fam(&["texto"]));
    fonts.families.insert(FontFamily::Monospace, fam(&["texto"]));
    fonts.families.insert(FontFamily::Name("semi".into()), fam(&["semi", "texto"]));
    fonts.families.insert(FontFamily::Name("titulo".into()), fam(&["titulo", "texto"]));
    ctx.set_fonts(fonts);
}

/// Texto de una línea; devuelve lo que ocupa.
pub fn label(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32) -> Rect {
    p.text(pos, align, text, font(size), color)
}

/// Ancho de un texto de una línea (sin pintarlo).
pub fn text_width(p: &egui::Painter, text: &str, size: f32) -> f32 {
    p.layout_no_wrap(text.to_owned(), font(size), th().ink).size().x
}

/// Texto con la línea base en `y` (cuerpos distintos en la misma línea).
pub fn on_baseline(p: &egui::Painter, x: f32, y: f32, text: &str, f: FontId, color: Color32) -> Rect {
    let g = p.layout_no_wrap(text.to_owned(), f, color);
    let ascent = g.rows.first().and_then(|r| r.glyphs.first()).map_or(0.0, |c| c.pos.y);
    let r = Rect::from_min_size(pos2(x, y - ascent), g.size());
    p.galley(r.min, g, color);
    r
}

/// Título con remate, centrado en `y`.
pub fn title(p: &egui::Painter, x: f32, y: f32, text: &str) -> Rect {
    p.text(pos2(x, y), Align2::LEFT_CENTER, text, display(TITLE), th().ink)
}

/// Ancho de un texto con cifras fijas (sin pintarlo).
pub fn tnum_width(p: &egui::Painter, text: &str, f: FontId) -> f32 {
    let adv = p.layout_no_wrap("0".into(), f.clone(), th().ink).size().x;
    text.chars().map(|c| if c.is_ascii_digit() { adv } else { p.layout_no_wrap(c.to_string(), f.clone(), th().ink).size().x }).sum()
}

/// Texto con las cifras a ancho fijo (el de «0»): los números que cambian no bailan. El resto de signos, con su ancho.
pub fn tnum(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, f: FontId, color: Color32) -> Rect {
    let adv = p.layout_no_wrap("0".into(), f.clone(), color).size().x;
    let parts: Vec<(Arc<egui::Galley>, f32)> = text
        .chars()
        .map(|c| {
            let g = p.layout_no_wrap(c.to_string(), f.clone(), color);
            let w = if c.is_ascii_digit() { adv } else { g.size().x };
            (g, w)
        })
        .collect();
    let w: f32 = parts.iter().map(|(_, w)| w).sum();
    let h = p.ctx().fonts(|fs| fs.row_height(&f));
    let r = align.anchor_size(pos, vec2(w, h));
    let mut x = r.left();
    for (g, cw) in parts {
        let gx = x + (cw - g.size().x) / 2.0;
        p.galley(pos2(gx, r.top()), g, color);
        x += cw;
    }
    r
}

// --- Números ----------------------------------------------------------------------------------------------------------

/// dB con signo y coma decimal ("−3,20"); `−∞` si no hay señal.
pub fn fmt_db(v: f32, decimals: usize) -> String {
    if !v.is_finite() || v < -200.0 {
        return "−∞".into();
    }
    let s = format!("{:+.*}", decimals, v).replace('.', ",");
    // signo menos tipográfico; el cero sin signo
    let s = if s.trim_start_matches(['+', '-']).chars().all(|c| c == '0' || c == ',') { s[1..].to_owned() } else { s };
    s.replacen('-', "−", 1)
}

/// Número escrito por el usuario: acepta coma, menos tipográfico y unidades detrás.
pub fn parse_number(text: &str) -> Option<f32> {
    let t: String = text.trim().replace('−', "-").replace(',', ".").chars().take_while(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.')).collect();
    t.parse().ok()
}

/// Píxel físico: las líneas finas salen nítidas.
pub fn snap(v: f32, ppp: f32) -> f32 {
    ((v * ppp).floor() + 0.5) / ppp
}

// --- Ayudas (tooltips) ------------------------------------------------------------------------------------------------

const TIP_DELAY_S: f64 = 0.55;

/// Silencia las ayudas de lo que queda debajo de un panel abierto (se activa antes de dibujar la capa de debajo y se
/// quita antes del panel).
pub fn mute_tips(ctx: &egui::Context, muted: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::new("tips-muted"), muted));
}

pub fn tips_muted(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(Id::new("tips-muted"))).unwrap_or(false)
}

/// Ayuda tras un momento quieto sobre `rect` (nada mientras se arrastra).
pub fn tip(ui: &Ui, rect: Rect, text: &str) {
    tip_placed(ui, rect, None, text);
}

/// Como `tip`, pero por debajo de `y`: para lo que no se puede tapar mientras se elige.
pub fn tip_below(ui: &Ui, rect: Rect, y: f32, text: &str) {
    tip_placed(ui, rect, Some(y), text);
}

fn tip_placed(ui: &Ui, rect: Rect, below: Option<f32>, text: &str) {
    if text.is_empty() || !ui.rect_contains_pointer(rect) || tips_muted(ui.ctx()) {
        return;
    }
    let ctx = ui.ctx();
    let (still, down, pos, now) =
        ctx.input(|i| (i.pointer.time_since_last_movement() as f64, i.pointer.any_down(), i.pointer.hover_pos(), i.time));
    let key = Id::new("tip-hover");
    let here = (rect.min.x.round() as i32, rect.min.y.round() as i32);
    let since = match ctx.memory(|m| m.data.get_temp::<((i32, i32), f64)>(key)) {
        Some((k, t)) if k == here => t,
        _ => {
            ctx.memory_mut(|m| m.data.insert_temp(key, (here, now)));
            now
        }
    };
    if down {
        return;
    }
    let wait = TIP_DELAY_S - still.min(now - since);
    if wait > 0.0 {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        return;
    }
    let Some(pos) = pos else { return };
    egui::Area::new(Id::new("tip"))
        .order(egui::Order::Tooltip)
        .fixed_pos(below.map_or(pos + vec2(14.0, 16.0), |y| egui::pos2(pos.x + 14.0, y)))
        .constrain(true)
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(th().popup)
                .stroke(stroke(1.0, th().ink))
                .corner_radius(CornerRadius::ZERO)
                .shadow(egui::Shadow::NONE)
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_max_width(330.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut job = egui::text::LayoutJob::default();
                    job.append(text, 0.0, egui::TextFormat { font_id: font(TXT), color: th().ink, line_height: Some(17.0), ..Default::default() });
                    job.wrap.max_width = 330.0;
                    ui.add(egui::Label::new(job).wrap());
                });
        });
}

// --- Gestos sobre parámetros -------------------------------------------------------------------------------------------

pub fn set_plain<P: Param>(setter: &ParamSetter, p: &P, v: P::Plain) {
    setter.begin_set_parameter(p);
    setter.set_parameter(p, v);
    setter.end_set_parameter(p);
}

/// Píxeles de rueda para todo el recorrido.
const WHEEL_PX: f32 = 600.0;

/// Arrastre relativo de un valor `v` en `[lo, hi]`: `px_per_unit` píxeles por unidad (Mayúsculas ×0,1). Devuelve el
/// valor nuevo mientras se arrastra o con la rueda. `vertical`: arriba sube; si no, a la derecha sube.
pub fn drag_value(ui: &Ui, resp: &Response, v: f32, lo: f32, hi: f32, px_per_unit: f32, vertical: bool) -> Option<f32> {
    let id = resp.id.with("anchor");
    let fine = ui.input(|i| i.modifiers.shift);
    let scale = if fine { 0.1 } else { 1.0 };
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()).unwrap_or_default();
        ui.memory_mut(|m| m.data.insert_temp(id, (v, origin, fine)));
    }
    if resp.dragged()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let (mut v0, mut origin, was_fine) = ui.memory(|m| m.data.get_temp::<(f32, Pos2, bool)>(id)).unwrap_or((v, pos, fine));
        if was_fine != fine {
            (v0, origin) = (v, pos);
            ui.memory_mut(|m| m.data.insert_temp(id, (v0, origin, fine)));
        }
        let d = pos - origin;
        let px = if vertical { -d.y } else { d.x };
        let nv = (v0 + px / px_per_unit * scale).clamp(lo, hi);
        return (nv != v).then_some(nv);
    }
    if resp.hovered() && !resp.dragged() {
        let s = ui.input(|i| i.smooth_scroll_delta.y + i.smooth_scroll_delta.x);
        if s != 0.0 {
            let nv = (v + s / WHEEL_PX * (hi - lo) * scale).clamp(lo, hi);
            return (nv != v).then_some(nv);
        }
    }
    None
}

/// Aplica a un parámetro lo que devuelve un control: gesto abierto mientras se arrastra; rueda y doble clic, de una vez.
pub fn apply<P: Param>(setter: &ParamSetter, p: &P, resp: &Response, new: Option<P::Plain>, default: Option<P::Plain>) {
    if resp.double_clicked() {
        if let Some(d) = default {
            set_plain(setter, p, d);
        }
        return;
    }
    if resp.drag_started() {
        setter.begin_set_parameter(p);
    }
    if let Some(v) = new {
        if resp.dragged() {
            setter.set_parameter(p, v);
        } else {
            set_plain(setter, p, v);
        }
    }
    if resp.drag_stopped() {
        setter.end_set_parameter(p);
    }
}

// --- Campo de valor (clic para escribir) ------------------------------------------------------------------------------

/// Número sobre su regla; clic para escribir. Devuelve el número escrito al confirmar con Intro.
pub fn value_field(ui: &mut Ui, id: &str, r: Rect, text: &str, color: Color32, size: f32) -> Option<f32> {
    text_field(ui, id, r, text, color, size, Align2::CENTER_CENTER, true).and_then(|s| parse_number(&s))
}

/// Un texto que se escribe con un clic; devuelve lo escrito al confirmar con Intro. `ruled`: con su regla debajo (si no,
/// solo con el ratón encima).
#[allow(clippy::too_many_arguments)]
pub fn text_field(ui: &mut Ui, id: &str, r: Rect, text: &str, color: Color32, size: f32, align: Align2, ruled: bool) -> Option<String> {
    let eid = Id::new(("value-edit", id));
    let editing = ui.memory(|m| m.data.get_temp::<(String, bool)>(eid));
    let p = ui.painter().clone();
    let Some((mut s, first)) = editing else {
        let resp = ui.interact(r, eid.with("box"), Sense::click()).on_hover_cursor(egui::CursorIcon::Text);
        tnum(&p, align.pos_in_rect(&r), align, text, font(size), color);
        if ruled || resp.hovered() {
            hline(&p, r.left(), r.right(), r.bottom() - PX, if resp.hovered() { color } else { th().rule });
        }
        if resp.clicked() {
            let plain = text.trim_end_matches(|c: char| c.is_alphabetic() || c == ' ' || c == '%').to_owned();
            let plain = if plain.is_empty() { text.to_owned() } else { plain };
            ui.memory_mut(|m| m.data.insert_temp(eid, (plain, true)));
        }
        return None;
    };
    p.rect_filled(r, 0.0, th().popup);
    outline(&p, r, th().ink);
    let edit = ui.put(
        r.shrink2(vec2(4.0, 2.0)),
        egui::TextEdit::singleline(&mut s)
            .frame(false)
            .font(font(size))
            .text_color(th().ink)
            .horizontal_align(egui::Align::Center)
            .vertical_align(egui::Align::Center)
            .desired_width(r.width() - 8.0),
    );
    if first {
        edit.request_focus();
        if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), edit.id) {
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(s.chars().count()));
            st.cursor.set_char_range(Some(all));
            egui::TextEdit::store_state(ui.ctx(), edit.id, st);
        }
    }
    if edit.lost_focus() {
        ui.memory_mut(|m| m.data.remove::<(String, bool)>(eid));
        return ui.input(|i| i.key_pressed(egui::Key::Enter)).then_some(s);
    }
    ui.memory_mut(|m| m.data.insert_temp(eid, (s, false)));
    None
}

// --- Pestañas -----------------------------------------------------------------------------------------------------------

/// Opciones en fila sobre una regla, a partes iguales; la elegida, a plena tinta y subrayada. Devuelve la que se pulsa (si
/// cambia).
pub fn segmented(ui: &mut Ui, id: &str, r: Rect, labels: &[&str], selected: usize, enabled: bool) -> Option<usize> {
    let p = ui.painter().clone();
    let w = r.width() / labels.len() as f32;
    let mut out = None;
    let base = grid(r.bottom() + 1.0);
    hline(&p, r.left(), r.right(), base, th().rule);
    for (i, l) in labels.iter().enumerate() {
        let cell = Rect::from_min_max(pos2((r.left() + i as f32 * w).round(), r.top()), pos2((r.left() + (i + 1) as f32 * w).round(), r.bottom() + 2.0));
        let resp = ui.interact(cell, Id::new(("seg", id, i)), Sense::click());
        let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
        let sel = i == selected;
        let col = match (enabled, sel || resp.hovered()) {
            (true, true) => th().ink,
            (true, false) => th().soft,
            (false, _) => th().rule,
        };
        let t = label(&p, pos2(cell.center().x.round(), r.center().y), Align2::CENTER_CENTER, l, TXT, col);
        if sel {
            p.rect_filled(Rect::from_min_max(pos2(t.left().round() - 1.0, base - 1.0), pos2(t.right().round() + 1.0, base + 1.0)), 0.0, col);
        }
        if resp.clicked() && enabled && !sel {
            out = Some(i);
        }
    }
    out
}

// --- Deslizador horizontal --------------------------------------------------------------------------------------------

/// Deslizador de `v` en `[lo, hi]` sobre `r`: una regla, el tramo lleno de 2 pt y un pulgar recto de 3 × 17.
pub fn hslider(ui: &mut Ui, id: &str, r: Rect, v: f32, lo: f32, hi: f32, enabled: bool) -> (Response, Option<f32>) {
    let sense = if enabled { Sense::click_and_drag() } else { Sense::hover() };
    let resp = ui.interact(r, Id::new(("hslider", id)), sense);
    let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::ResizeHorizontal) } else { resp };
    let cy = grid(r.center().y);
    let (x0, x1) = (r.left() + 1.0, r.right() - 2.0);
    let new = if enabled { drag_value(ui, &resp, v, lo, hi, (x1 - x0) / (hi - lo), false) } else { None };
    let shown = new.unwrap_or(v);
    let x = grid(x0 + (shown - lo) / (hi - lo) * (x1 - x0));
    let p = ui.painter();
    hline(p, r.left(), r.right(), cy, th().rule);
    if enabled {
        p.rect_filled(Rect::from_min_max(pos2(r.left(), cy - 0.5), pos2(x, cy + 1.5)), 0.0, th().ink);
    }
    let h = if enabled && (resp.hovered() || resp.dragged()) { 21.0 } else { 17.0 };
    p.rect_filled(Rect::from_center_size(pos2(x + 0.5, cy + 0.5), vec2(3.0, h)), 0.0, if enabled { th().ink } else { th().rule });
    (resp, new)
}

// --- Botones y casillas -----------------------------------------------------------------------------------------------

/// Un contorno que se invierte al pulsarlo (o mientras está abierto lo que abre). Devuelve el color de su dibujo.
pub fn button_shape(ui: &Ui, id: &str, r: Rect, open: bool) -> (Response, Color32) {
    let resp = ui.interact(r, Id::new(("button", id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let down = open || resp.is_pointer_button_down_on();
    if down {
        ui.painter().rect_filled(r, 0.0, th().ink);
    }
    outline(ui.painter(), r, th().ink);
    (resp, if down { th().base } else { th().ink })
}

pub fn button(ui: &mut Ui, id: &str, r: Rect, label: &str) -> Response {
    let (resp, col) = button_shape(ui, id, r, false);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, bold(TXT), col);
    resp
}

/// Un botón que no se puede pulsar ahora.
pub fn button_off(ui: &Ui, r: Rect, label: &str) {
    outline(ui.painter(), r, th().rule);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, bold(TXT), th().soft);
}

/// Una acción escrita en el texto: subrayada, sin caja. Devuelve la respuesta y su borde derecho.
pub fn link(ui: &mut Ui, id: &str, pos: Pos2, text: &str) -> (Response, f32) {
    let g = ui.painter().layout_no_wrap(text.to_owned(), font(TXT), th().ink);
    let r = Align2::LEFT_CENTER.anchor_size(pos, g.size());
    let resp = ui.interact(r.expand2(vec2(3.0, 4.0)), Id::new(("link", id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().galley(r.min, g, th().ink);
    let w = if resp.hovered() { 2.0 } else { PX };
    ui.painter().rect_filled(Rect::from_min_size(pos2(r.left(), grid(r.bottom()) - 1.0), vec2(r.width(), w)), 0.0, th().ink);
    (resp, r.right())
}

/// Fila de mezcla: el nombre, la cifra y, debajo, la regla con el tramo lleno desde `from` y un pulgar de 2 × 7. Se
/// arrastra desde cualquier sitio de la fila; la cifra se escribe. Lo cambiado, a plena tinta.
pub struct Row<'a> {
    pub id: &'a str,
    pub rect: Rect,
    pub name: &'a str,
    pub text: &'a str,
    /// Valor, valor de fábrica y origen del relleno, de 0 a 1.
    pub at: f32,
    pub default: f32,
    pub from: f32,
    /// Ancho de la cifra.
    pub field: f32,
}

pub enum RowEvent {
    None,
    /// Posición nueva, de 0 a 1.
    Moved(f32),
    /// Texto escrito en la cifra.
    Typed(String),
}

pub fn row(ui: &mut Ui, w: &Row) -> (Response, RowEvent) {
    let r = w.rect;
    let field = Rect::from_min_max(pos2(r.right() - w.field, r.top()), pos2(r.right(), r.bottom() - 3.0));
    let grab = Rect::from_min_max(r.min, pos2(field.left() - 4.0, r.bottom() + 2.0)).union(Rect::from_min_max(pos2(r.left(), r.bottom() - 3.0), r.max + vec2(0.0, 2.0)));
    let resp = ui.interact(grab, Id::new(("row", w.id)), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    let new = drag_value(ui, &resp, w.at, 0.0, 1.0, r.width() - 2.0, false);
    let at = new.unwrap_or(w.at);
    let changed = (at - w.default).abs() > 1e-4;
    let col = if changed || resp.hovered() || resp.dragged() { th().ink } else { th().soft };
    let typed = text_field(ui, w.id, field, w.text, col, TXT, Align2::RIGHT_CENTER, false);
    let p = ui.painter();
    label(p, pos2(r.left(), field.center().y), Align2::LEFT_CENTER, w.name, TXT, col);
    let y = grid(r.bottom() - 1.0);
    let x_of = |v: f32| r.left() + v.clamp(0.0, 1.0) * (r.width() - 2.0);
    hline(p, r.left(), r.right(), y, th().rule);
    let (a, b) = (x_of(w.from.min(at)), x_of(w.from.max(at)));
    if b - a > 0.5 {
        p.rect_filled(Rect::from_min_max(pos2(grid(a), y - 0.5), pos2(grid(b), y + 1.5)), 0.0, col);
    }
    let h = if resp.hovered() || resp.dragged() { 11.0 } else { 7.0 };
    p.rect_filled(Rect::from_center_size(pos2(grid(x_of(at)) + 1.0, y + 0.5), vec2(2.0, h)), 0.0, th().ink);
    (resp, typed.map_or(new.map_or(RowEvent::None, RowEvent::Moved), RowEvent::Typed))
}

/// Casilla con su texto, alineada a la izquierda de `r`.
pub fn checkbox(ui: &mut Ui, id: &str, r: Rect, on: bool, name: &str) -> Response {
    let resp = ui.interact(r, Id::new(("check", id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let b = Rect::from_min_size(pos2(r.left(), (r.center().y - 6.5).round()), vec2(13.0, 13.0));
    if on {
        p.rect_filled(b, 0.0, th().ink);
        let v = [vec2(3.0, 6.5), vec2(5.5, 9.0), vec2(10.0, 4.0)].map(|v| b.min + v);
        p.add(egui::Shape::line(v.to_vec(), stroke(1.5, th().base)));
    }
    outline(p, b, th().ink);
    label(p, pos2(b.right() + 6.0, r.center().y), Align2::LEFT_CENTER, name, TXT, th().ink);
    resp
}

/// Flecha para pasar al anterior (◂) o al siguiente (▸).
pub fn step_button(ui: &mut Ui, id: &str, c: Pos2, next: bool) -> Response {
    let r = Rect::from_center_size(c.round(), vec2(22.0, 22.0));
    let resp = ui.interact(r, Id::new(("step", id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let (s, d) = (if resp.hovered() { 5.5 } else { 4.5 }, if next { 1.0 } else { -1.0 });
    let c = r.center();
    ui.painter().add(egui::Shape::convex_polygon(vec![c + vec2(d * s, 0.0), c + vec2(-d * s * 0.6, -s), c + vec2(-d * s * 0.6, s)], th().ink, Stroke::NONE));
    resp
}

/// ▼ de 7 × 4 puntos (o ▲): abre una lista o una hoja.
pub fn arrow(p: &egui::Painter, c: Pos2, up: bool, col: Color32) {
    for i in 0..4 {
        let k = i as f32;
        let y = c.y.round() + if up { 1.0 - k } else { k - 1.0 };
        p.rect_filled(Rect::from_min_max(pos2(c.x.round() - 3.0 + k, y), pos2(c.x.round() + 4.0 - k, y + 1.0)), 0.0, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        assert_eq!(fmt_db(-3.2, 2), "−3,20");
        assert_eq!(fmt_db(4.0, 1), "+4,0");
        assert_eq!(fmt_db(-0.001, 2), "0,00");
        assert_eq!(fmt_db(f32::NEG_INFINITY, 2), "−∞");
        assert_eq!(parse_number("−3,5 dB"), Some(-3.5));
        assert_eq!(parse_number("+12"), Some(12.0));
        assert_eq!(parse_number("25 %"), Some(25.0));
        assert_eq!(parse_number("x"), None);
    }
}
