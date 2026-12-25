//! Tocar: el kit como una fila de dianas. Cada pieza es un círculo hecho con sus golpes de verdad: un anillo por capa, del
//! más flojo (el centro) al más fuerte (el borde). Donde se pincha es lo fuerte que suena; arrastrar arriba o abajo cambia el
//! nivel de la pieza, y el círculo crece o encoge. Debajo, cinco macros grandes y un botón para probar suerte.

use crate::Shared;
use crate::editor::{self, M, UiState, W, clipped, level_text, read, save_pads, snap_db, write};
use crate::params::TomaParams;
use crate::theme::{self, Fades, fade, th};
use crate::widgets::*;
use auto_sample_core::engine::Sounding;
use auto_sample_core::kit::{Kit, Pad, Slot};
use nih_plug::prelude::*;
use nih_plug_egui::egui::{self, Align2, Id, Mesh, Pos2, Rect, Sense, Ui, pos2, vec2};
use std::sync::Arc;

const TOP: f32 = 82.0;
const BOTTOM: f32 = 402.0;
const MACROS_Y: f32 = 420.0;
/// Lo que ocupa el nombre bajo cada círculo.
const NAME_H: f32 = 24.0;
/// Hasta dónde llega lo más flojo y desde dónde todo es lo más fuerte (partes del radio).
const INNER: f32 = 0.1;
const OUTER: f32 = 0.88;
/// Lo más flojo que se toca en el centro de una diana (dB bajo lo más fuerte): por debajo casi no se oye y se llega por MIDI.
const AUDIBLE_DB: f32 = 24.0;
/// Segundos que dura la onda de un golpe.
const RIPPLE_S: f32 = 0.45;

/// Lo dibujado que se guarda de un frame a otro.
#[derive(Default)]
pub struct Stage {
    key: Vec<u32>,
    mesh: Option<Arc<Mesh>>,
    /// Nivel (dB) del círculo que se arrastra, al empezar.
    held: f32,
}

/// Centro y radio máximo de cada pieza: en una, dos o tres filas al tresbolillo, las que dejen los círculos más grandes.
pub fn places(n: usize) -> Vec<(Pos2, f32)> {
    let (w, h) = (W - 2.0 * M, BOTTOM - TOP);
    let radius = |rows: usize| {
        let cols = n.div_ceil(rows) as f32 + if rows > 1 { 0.5 } else { 0.0 };
        (w / cols / 2.0 - 6.0).min((h / rows as f32 - NAME_H) / 2.0 - 2.0)
    };
    let rows = (1..=3).filter(|&r| r <= n.max(1)).max_by(|&a, &b| radius(a).total_cmp(&radius(b))).unwrap_or(1);
    let r = radius(rows);
    let row_h = h / rows as f32;
    let mut out = Vec::new();
    for row in 0..rows {
        let count = n / rows + usize::from(row < n % rows);
        let step = (w / (n.div_ceil(rows) as f32 + if rows > 1 { 0.5 } else { 0.0 })).min(2.0 * r + 56.0);
        let nudge = if rows > 1 { (row % 2) as f32 * 0.5 - 0.25 } else { 0.0 };
        let x0 = W / 2.0 - (count as f32 - 1.0) / 2.0 * step + if count == n.div_ceil(rows) && n % rows == 0 { nudge * step } else { 0.0 };
        for k in 0..count {
            out.push((pos2(x0 + k as f32 * step, TOP + (row as f32 + 0.5) * row_h - NAME_H / 2.0), r));
        }
    }
    out
}

/// Parte del radio máximo según el nivel: a 0 dB, 0,84; a +12, entero; muy bajo, 0,3.
fn size(db: f32) -> f32 {
    if db >= 0.0 { 0.84 + 0.16 * db / 12.0 } else { 0.3 + 0.54 * (1.0 + db / 36.0).max(0.0) }
}

/// Velocity según la distancia al centro (0–1): cuanto más afuera, más fuerte. En el centro, `soft`; en el borde, 127.
pub fn velocity_at(d: f32, soft: u8) -> u8 {
    // un borde ancho: pegar fuerte no puede pedir puntería
    let k = ((d - INNER) / (OUTER - INNER)).clamp(0.0, 1.0);
    (soft as f32 + (127.0 - soft as f32) * k).round() as u8
}
/// Lo que suena en el centro: el golpe más flojo de la pieza, pero nunca tan flojo que no se oiga.
pub fn softest(pad: &Pad) -> u8 {
    let level = |s: &Slot| pad.hits[pad.layers[s.turns[0].layer].hit].level_db as f32;
    let top = pad.slots.last().map_or(0.0, level);
    pad.slots.iter().find(|s| level(s) >= top - AUDIBLE_DB).map_or(1, |s| s.velocity.min(120))
}
/// La distancia en la que empieza una velocity (la vuelta de `velocity_at`).
fn distance_of(v: f32, soft: u8) -> f32 {
    let s = soft as f32;
    INNER + (OUTER - INNER) * ((v - s) / (127.0 - s)).clamp(0.0, 1.0)
}

/// Los anillos de una pieza, de dentro afuera: (dentro, fuera, sitios, opacidad). Los más finos de 3 puntos se juntan con el
/// siguiente.
fn rings(pad: &Pad, r: f32) -> Vec<(f32, f32, std::ops::RangeInclusive<usize>, f32)> {
    let mut out: Vec<(f32, f32, std::ops::RangeInclusive<usize>, f32)> = Vec::new();
    let level = |s: usize| pad.hits[pad.layers[pad.slots[s].turns[0].layer].hit].level_db as f32;
    let n = pad.slots.len();
    let soft = softest(pad);
    let (mut from, mut inner) = (0, 0.0);
    for (k, s) in pad.slots.iter().enumerate() {
        let last = k + 1 == n;
        let outer = if last { r } else { r * distance_of(s.zone.1 as f32 + 0.5, soft) };
        // los de por debajo del centro no tienen anillo: van con el primero
        if (outer - inner < 3.0 || s.zone.1 < soft) && !last {
            continue;
        }
        out.push((inner, outer, from..=k, (1.0 + (level(k) - level(n - 1)) / 42.0).clamp(0.35, 1.0)));
        (from, inner) = (k + 1, outer);
    }
    out
}

pub(crate) fn page(ui: &mut Ui, setter: &ParamSetter, params: &TomaParams, shared: &Shared, st: &mut UiState, kit: &Arc<Kit>, sounding: &[Sounding]) {
    let p = ui.painter().clone();
    let spots: Vec<(Pos2, f32, f32)> = places(kit.pads.len()).into_iter().zip(&kit.pads).map(|((c, max), pad)| (c, max, max * size(pad.level_db.get()))).collect();

    // los círculos en reposo, de una vez: solo cambian con el kit, el tamaño o el tema
    let key: Vec<u32> = [shared.loader.revision(), theme::index() as u32, ui.ctx().pixels_per_point().to_bits()].into_iter().chain(spots.iter().map(|s| s.2.to_bits())).collect();
    if st.stage.key != key || st.stage.mesh.is_none() {
        let mut f = Fades::new(ui.ctx());
        for (pad, &(c, _, r)) in kit.pads.iter().zip(&spots) {
            for (a, b, _, strong) in rings(pad, r) {
                let gap = if a > 0.0 { 0.75 } else { 0.0 };
                f.ring(c, a + gap, b, th().out, 0.35 * strong, strong);
            }
        }
        st.stage.mesh = Some(Arc::new(f.mesh()));
        st.stage.key = key;
    }
    if let Some(m) = &st.stage.mesh {
        p.add(egui::Shape::Mesh(m.clone()));
    }

    let mut reading = None;
    for (i, (pad, &(c, max, r))) in kit.pads.iter().zip(&spots).enumerate() {
        let empty = pad.layers.is_empty();
        if empty {
            p.circle_stroke(c, r, stroke(PX, th().rule));
        }
        // lo que suena: su anillo encendido y una onda que sale del borde
        for s in sounding.iter().filter(|s| s.pad == i) {
            let t = s.at.saturating_sub(pad.hits[pad.layers[s.layer].hit].start) as f32 / kit.sample_rate as f32 / RIPPLE_S;
            let ring = rings(pad, r).into_iter().find(|g| g.2.contains(&pad.slot_of(s.layer)));
            let from = ring.as_ref().map_or(r, |g| g.1);
            if t < 1.0 {
                // nunca pasa del radio máximo: debajo está el nombre
                let w = 1.0 + 2.5 * (1.0 - t);
                let out = from + (max - from) * (1.0 - (1.0 - t).powi(2)) - w / 2.0;
                p.circle_stroke(c, out, stroke(w, th().live));
            }
            // una línea, aunque el anillo sea ancho: relleno parecía un donut
            if let Some((a, b, ..)) = ring {
                if a <= 0.0 {
                    p.circle_filled(c, b.clamp(3.0, 9.0), th().live);
                } else {
                    let w = (b - a).clamp(1.5, 3.0);
                    p.circle_stroke(c, b - w / 2.0, stroke(w, th().live));
                }
            }
        }

        let zone = Rect::from_center_size(c, vec2(2.0 * r, 2.0 * r));
        let resp = ui.interact(zone, Id::new(("stage", i)), Sense::click_and_drag());
        let at = resp.interact_pointer_pos().or(resp.hover_pos()).map(|q| (q - c).length() / r);
        let inside = at.is_some_and(|d| d <= 1.0);
        if resp.hovered() && inside && !empty {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // al bajar el dedo, no al soltarlo: es un instrumento
        if ui.input(|u| u.pointer.primary_pressed()) && resp.is_pointer_button_down_on() && inside && !empty {
            let v = velocity_at(at.unwrap_or(1.0), softest(pad));
            shared.monitor.strike(i, v);
            st.pad = i;
            (st.hit, st.spot) = (None, None);
            st.stage.held = pad.level_db.get();
        }
        if resp.dragged() && st.pad == i {
            let start = ui.input(|u| u.pointer.press_origin());
            if let (Some(a), Some(b)) = (start, resp.interact_pointer_pos()) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                let db = snap_db((st.stage.held + (a.y - b.y) * 0.15).clamp(-36.0, 12.0));
                if db != pad.level_db.get() {
                    pad.level_db.set(db);
                    save_pads(params, kit);
                }
            }
        }
        let db = pad.level_db.get();
        let text = if empty {
            (resp.hovered()).then(|| format!("{}: ningún golpe se puede usar.", pad.name))
        } else if resp.dragged() {
            Some(format!("{}: nivel {}", pad.name, level_text(db)))
        } else if let (true, Some(d)) = (inside && resp.hovered(), at) {
            p.circle_stroke(c, (d * r).max(2.0), stroke(PX, th().ink));
            let v = velocity_at(d, softest(pad));
            pad.slot_for(v).map(|s| {
                let turns = pad.slots[s].turns.len();
                format!("{}: velocity {v}{}", pad.name, if turns > 1 { format!(", se turnan {turns} golpes") } else { String::new() })
            })
        } else {
            None
        };
        reading = reading.or(text);
        let w = 2.0 * max + 8.0;
        let size = if max > 60.0 { TITLE } else { TXT };
        name_under(&p, pos2(c.x, c.y + max + 12.0), w, &pad.name, size);
    }

    hline(&p, M, W - M, MACROS_Y - 8.0, th().ink);
    macros(ui, setter, params);
    let y = button_rect(0).center().y;
    if die(ui, button_rect(0)).clicked() {
        surprise(setter, params);
    }
    tip(ui, button_rect(0), "Sorpresa: mueve al azar los cinco mandos de arriba.");
    let touched = big(params).iter().any(|b| b.param.unmodulated_plain_value() != b.param.default_plain_value());
    if touched {
        if button(ui, "as-played", button_rect(1), "Como se grabó").clicked() {
            for b in big(params) {
                set_plain(setter, b.param, b.param.default_plain_value());
            }
        }
    } else {
        button_off(ui, button_rect(1), "Como se grabó");
    }
    let turns = read(&params.take).alternates();
    if checkbox(ui, "alternate", alternate_rect(), turns, "Alternar golpes").clicked() {
        let take = {
            let mut t = write(&params.take);
            t.alternate_all(!turns);
            t.clone()
        };
        shared.loader.ensure(&take, &params.pads);
    }
    tip(ui, alternate_rect(), "Así una nota repetida no suena siempre igual: se turnan los golpes parecidos de la misma velocity, en todas las piezas.");
    let hint = match (reading, shared.loader.error()) {
        (Some(t), _) => t,
        (None, Some(e)) => format!("No se ha podido abrir: {e}."),
        _ => {
            kit.warnings.first().cloned().unwrap_or_else(|| "Fuerte en el borde, flojo en el centro. Arrastra arriba o abajo para el nivel.".to_owned())
        }
    };
    label(&p, pos2(W - M, y), Align2::RIGHT_CENTER, &hint, TXT, th().soft);
}

/// El nombre, centrado y sin salirse de `w`.
fn name_under(p: &egui::Painter, c: Pos2, w: f32, name: &str, size: f32) {
    let g = p.layout_no_wrap(name.to_owned(), display(size), th().ink);
    if g.size().x <= w {
        p.galley(pos2(c.x - g.size().x / 2.0, c.y - g.size().y / 2.0), g, th().ink);
    } else {
        clipped(p, Rect::from_center_size(c, vec2(w, 20.0)), pos2(c.x - w / 2.0, c.y), name, SMALL, th().ink);
    }
}

/// Una macro grande, con lo que hay en cada punta.
struct Big<'a> {
    param: &'a FloatParam,
    ends: (&'static str, &'static str),
    /// Entre qué valores elige «Sorpresa», y de cuánto en cuánto.
    luck: (f32, f32, f32),
}

fn big(p: &TomaParams) -> [Big<'_>; 5] {
    [
        Big { param: &p.distance, ends: ("pegado", "lejos"), luck: (0.0, 0.6, 0.05) },
        Big { param: &p.smash, ends: ("limpio", "reventado"), luck: (0.0, 0.8, 0.05) },
        Big { param: &p.decay, ends: ("corta", "entera"), luck: (0.35, 1.0, 0.05) },
        Big { param: &p.tune, ends: ("grave", "agudo"), luck: (-5.0, 5.0, 1.0) },
        Big { param: &p.humanize, ends: ("clavado", "suelto"), luck: (0.0, 0.4, 0.05) },
    ]
}

pub fn macro_rect(k: usize) -> Rect {
    let w = (W - 2.0 * M - 4.0 * 16.0) / 5.0;
    Rect::from_min_size(pos2(M + k as f32 * (w + 16.0), MACROS_Y + 22.0), vec2(w, 52.0))
}
/// 0 «Sorpresa» (el dado), 1 «Como se grabó».
pub fn button_rect(k: usize) -> Rect {
    Rect::from_min_size(pos2(M + [0.0, 36.0][k], 540.0), vec2([26.0, 124.0][k], 26.0))
}

/// «Sorpresa»: el botón es la cara del cinco de un dado.
fn die(ui: &Ui, r: Rect) -> egui::Response {
    let (resp, col) = button_shape(ui, "surprise", r, false);
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (0.0, 0.0), (-1.0, 1.0), (1.0, 1.0)] {
        ui.painter().circle_filled(r.center() + vec2(x, y) * 6.5, 2.25, col);
    }
    resp
}

/// «Alternar golpes».
pub fn alternate_rect() -> Rect {
    Rect::from_min_size(pos2(button_rect(1).right() + 14.0, 540.0), vec2(128.0, 26.0))
}

fn macros(ui: &mut Ui, setter: &ParamSetter, params: &TomaParams) {
    let p = ui.painter().clone();
    let mut fades = Fades::new(ui.ctx());
    for (k, b) in big(params).into_iter().enumerate() {
        let r = macro_rect(k);
        let y = r.top() - 13.0;
        title(&p, r.left(), y, b.param.name());
        tnum(&p, pos2(r.right(), y + 1.0), Align2::RIGHT_CENTER, &b.param.to_string(), font(SMALL), th().soft);
        let resp = ui.interact(r, Id::new(("big", k)), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        let at = b.param.unmodulated_normalized_value();
        let default = b.param.default_normalized_value();
        let new = drag_value(ui, &resp, at, 0.0, 1.0, r.width(), false).map(|v| b.param.preview_plain(if default == 0.5 && (v - 0.5).abs() < 0.02 { 0.5 } else { v }));
        apply(setter, b.param, &resp, new, Some(b.param.default_plain_value()));
        let at = b.param.unmodulated_normalized_value();
        let x = |v: f32| r.left() + v * r.width();
        let from = if default == 0.5 { 0.5 } else { 0.0 };
        fades.bar(Rect::from_min_max(pos2(x(at.min(from)), r.top()), pos2(x(at.max(from)), r.bottom())), r.min, th().out, fade);
        outline(&p, r, if resp.hovered() || resp.dragged() { th().ink } else { th().rule });
        let w = if resp.hovered() || resp.dragged() { 4.0 } else { 3.0 };
        let cx = x(at).clamp(r.left() + w / 2.0, r.right() - w / 2.0);
        p.rect_filled(Rect::from_min_max(pos2(cx - w / 2.0, r.top()), pos2(cx + w / 2.0, r.bottom())), 0.0, th().ink);
        label(&p, pos2(r.left(), r.bottom() + 12.0), Align2::LEFT_CENTER, b.ends.0, SMALL, th().soft);
        label(&p, pos2(r.right(), r.bottom() + 12.0), Align2::RIGHT_CENTER, b.ends.1, SMALL, th().soft);
        if let Some((_, help)) = params.rows().iter().find(|(q, _)| q.name() == b.param.name()) {
            tip(ui, r, help);
        }
    }
    fades.show(&p);
}

fn surprise(setter: &ParamSetter, params: &TomaParams) {
    let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
    for b in big(params) {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let (lo, hi, step) = b.luck;
        let v = lo + (hi - lo) * (seed >> 40) as f32 / (1u64 << 24) as f32;
        set_plain(setter, b.param, ((v / step).round() * step).clamp(lo, hi));
    }
}

/// Donde pinchar una pieza para que suene con esa fuerza (pruebas).
pub fn spot(kit: &Kit, pad: usize, velocity: f32) -> Pos2 {
    let (c, max) = places(kit.pads.len())[pad];
    c + vec2(0.0, distance_of(velocity, softest(&kit.pads[pad])) * max * size(kit.pads[pad].level_db.get()))
}

const _: () = assert!(editor::HEIGHT as f32 > MACROS_Y + 150.0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circles_never_touch_nor_leave_the_stage() {
        for n in 1..=24 {
            let at = places(n);
            assert_eq!(at.len(), n);
            for (i, (c, r)) in at.iter().enumerate() {
                assert!(*r > 20.0, "{n}: {r}");
                assert!(c.x - r >= M - 0.5 && c.x + r <= W - M + 0.5 && c.y - r >= TOP - 0.5 && c.y + r + NAME_H <= BOTTOM + 3.0, "{n} piezas, la {i}");
                assert!(at[..i].iter().all(|(d, _)| (*d - *c).length() >= 2.0 * r), "{n} piezas: la {i} pisa a otra");
            }
        }
    }

    #[test]
    fn the_edge_is_loud_and_the_middle_is_soft() {
        assert_eq!((velocity_at(0.0, 48), velocity_at(0.9, 48), velocity_at(1.0, 48)), (48, 127, 127));
        for v in [50u8, 64, 100, 126] {
            assert!(velocity_at(distance_of(v as f32, 48), 48).abs_diff(v) <= 1, "{v}");
        }
    }
}
