//! Los visores: la toma (una fila por pieza, con lo que entra en el kit a plena tinta) y los golpes de un pad por velocity.
//!
//! Los dos son la misma cosa vista de dos formas. Lo que suena se enciende en los dos a la vez: cada voz es un trozo de la
//! toma, así que se ve *qué golpe* está sonando y por dónde va.

use crate::theme::{Fades, fade, th};
use crate::widgets::*;
use auto_sample_core::detect::{Status, hop};
use auto_sample_core::engine::Sounding;
use auto_sample_core::kit::{Kit, Pad};
use nih_plug_egui::egui::{self, Align2, Id, Pos2, Rect, Response, Sense, Ui, pos2, vec2};

/// De arriba abajo en una fila de la toma (dB): por debajo no se ve.
pub const LANE_DB: f32 = 42.0;
/// Lo mismo con una sola pieza a todo el alto: caben los golpes más flojos que se detectan.
pub const SOLO_DB: f32 = 60.0;
/// Ejes posibles de la gráfica de golpes: (dB de arriba abajo, cada cuánto va una raya).
const HITS_AXES: [(f32, f32); 9] = [(1.5, 0.5), (3.0, 1.0), (6.0, 2.0), (12.0, 3.0), (18.0, 6.0), (24.0, 6.0), (36.0, 12.0), (48.0, 12.0), (60.0, 15.0)];

/// El eje más corto en el que lo más flojo (`depth` dB bajo lo más fuerte) aún deja un quinto de barra.
fn hits_axis(depth: f32) -> (f32, f32) {
    HITS_AXES.into_iter().find(|a| a.0 >= depth * 1.25).unwrap_or(HITS_AXES[HITS_AXES.len() - 1])
}
/// Barra y hueco (puntos).
const BAR: f32 = 3.0;
const STEP: f32 = 4.0;
/// Lo más cerca que se mira (segundos en toda la fila).
pub const MIN_SPAN_S: f64 = 0.25;

/// Qué trozo de la toma se ve (muestras).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub start: f64,
    pub len: f64,
}

impl Span {
    pub fn whole(kit: &Kit) -> Span {
        Span { start: 0.0, len: kit.frames as f64 }
    }
    /// Acerca (`by` < 1) o aleja dejando quieta la muestra `at`.
    pub fn zoom(&mut self, kit: &Kit, at: f64, by: f64) {
        let total = kit.frames as f64;
        let len = (self.len * by).clamp((MIN_SPAN_S * kit.sample_rate as f64).min(total), total);
        self.start = at - (at - self.start) * len / self.len;
        self.len = len;
        self.clamp(kit);
    }
    pub fn pan(&mut self, kit: &Kit, samples: f64) {
        self.start += samples;
        self.clamp(kit);
    }
    fn clamp(&mut self, kit: &Kit) {
        self.start = self.start.clamp(0.0, (kit.frames as f64 - self.len).max(0.0));
    }
    pub fn x(&self, r: Rect, sample: f64) -> f32 {
        r.left() + ((sample - self.start) / self.len) as f32 * r.width()
    }
    pub fn sample(&self, r: Rect, x: f32) -> f64 {
        self.start + ((x - r.left()) / r.width()) as f64 * self.len
    }
}

/// Un golpe concreto: (pad, índice en `hits`).
pub type HitId = (usize, usize);

/// Zona de la fila `i` de `n`: a partes iguales, sin pasar de 60 pt.
pub fn lane_rect(area: Rect, i: usize, n: usize) -> Rect {
    let h = (area.height() / n.max(1) as f32).min(60.0);
    Rect::from_min_size(pos2(area.left(), area.top() + i as f32 * h), vec2(area.width(), h))
}

/// La fila `i`, o nada si se está viendo otra pieza sola.
pub fn lane_of(area: Rect, i: usize, n: usize, solo: Option<usize>) -> Option<Rect> {
    match solo {
        Some(s) => (s == i).then_some(area),
        None => Some(lane_rect(area, i, n)),
    }
}

/// Qué parte de la toma es de un golpe del kit: lo que se corta.
fn slice_of(pad: &Pad, layer: usize) -> (usize, usize) {
    let l = &pad.layers[layer];
    let s = pad.hits[l.hit].start;
    (s, s + l.frames)
}

/// Revisión del kit, trozo que se ve, ancho y pieza que se ve sola.
type LaneKey = (u32, Span, f32, Option<usize>);

/// Lo que la toma calcula una vez por kit, tamaño y zoom: la altura y el origen de cada barra.
pub struct LaneCache {
    key: LaneKey,
    /// Por pad: (altura 0–1, si es de un golpe del kit).
    bars: Vec<Vec<(f32, bool)>>,
    /// Muestra de la toma en la que empieza la primera barra y muestras por barra.
    grid: (f64, f64),
}

impl LaneCache {
    pub fn get<'a>(slot: &'a mut Option<LaneCache>, kit: &Kit, revision: u32, span: Span, width: f32, solo: Option<usize>) -> &'a LaneCache {
        let key = (revision, span, width, solo);
        if slot.as_ref().is_none_or(|c| c.key != key) {
            *slot = Some(LaneCache::build(kit, key));
        }
        slot.as_ref().unwrap()
    }

    fn build(kit: &Kit, key: LaneKey) -> LaneCache {
        let (_, span, width, solo) = key;
        let range = if solo.is_some() { SOLO_DB } else { LANE_DB };
        let per_bar = span.len / (width / STEP) as f64;
        // las barras van sobre múltiplos fijos de la toma: al desplazarse no cambian de altura
        let first = (span.start / per_bar).floor();
        let n = (width / STEP).ceil() as usize + 1;
        let hop = hop(kit.sample_rate as f64);
        let bars = kit
            .pads
            .iter()
            .enumerate()
            .map(|(i, pad)| {
                if solo.is_some_and(|s| s != i) {
                    return Vec::new();
                }
                // los trozos del kit, en orden de toma
                let mut kept: Vec<(usize, usize)> = (0..pad.layers.len()).map(|l| slice_of(pad, l)).collect();
                kept.sort();
                (0..n)
                    .map(|b| {
                        let (a, z) = ((first + b as f64) * per_bar, (first + b as f64 + 1.0) * per_bar);
                        let i0 = ((a / hop as f64) as usize).min(pad.env.len());
                        let i1 = ((z / hop as f64).ceil() as usize).clamp(i0, pad.env.len());
                        let (mut top, mut at) = (0.0f32, i0);
                        for (i, &v) in pad.env[i0..i1].iter().enumerate() {
                            if v > top {
                                (top, at) = (v, i0 + i);
                            }
                        }
                        let k = kept.partition_point(|s| s.1 <= at * hop);
                        let inside = kept.get(k).is_some_and(|s| s.0 < (at + 1) * hop);
                        ((1.0 + auto_sample_core::gain_to_db(top) / range).max(0.0), inside)
                    })
                    .collect()
            })
            .collect();
        LaneCache { key, bars, grid: (first * per_bar, per_bar) }
    }
}

/// Las filas de la toma. `plot`: la zona de las barras, sin los nombres.
#[allow(clippy::too_many_arguments)]
pub fn take(ui: &Ui, plot: Rect, kit: &Kit, cache: &LaneCache, span: Span, selected: Option<HitId>, hovered: Option<HitId>, sounding: &[Sounding], peek: Option<(usize, usize, usize)>) {
    let clip = Rect::from_min_max(plot.min, plot.max + vec2(0.0, 2.0));
    let p = ui.painter().with_clip_rect(clip);
    let n = kit.pads.len();
    let solo = cache.key.3;
    let bottom = if solo.is_some() { plot.bottom() } else { lane_rect(plot, n - 1, n).bottom() };
    let ticks = time_ticks(span, kit.sample_rate as f64, plot);
    for &(t, _) in &ticks {
        vline(&p, span.x(plot, t), plot.top(), bottom, th().grid);
    }
    if solo.is_some() {
        for db in [12.0, 24.0, 36.0, 48.0] {
            let y = plot.bottom() - 1.0 - (1.0 - db / SOLO_DB) * (plot.height() - 5.0);
            hline(&p, plot.left(), plot.right(), y, th().grid);
        }
    }
    let mut fades = Fades::new(ui.ctx());
    let mut flat = Vec::new();
    let (x0, per_bar) = cache.grid;
    for (i, pad) in kit.pads.iter().enumerate() {
        let Some(lane) = lane_of(plot, i, n, solo) else { continue };
        let base = grid(lane.bottom()) - 1.0;
        let full = lane.height() - 5.0;
        let live: Vec<(f64, f64)> = sounding
            .iter()
            .filter(|s| s.pad == i && s.layer < pad.layers.len())
            .map(|s| (slice_of(pad, s.layer).0 as f64, s.at as f64))
            .chain(peek.filter(|p| p.0 == i).map(|p| (p.1 as f64, p.2 as f64)))
            .collect();
        for (b, &(h, kept)) in cache.bars[i].iter().enumerate() {
            if h <= 0.0 {
                continue;
            }
            let at = x0 + b as f64 * per_bar;
            let x = span.x(plot, at);
            let r = Rect::from_min_max(pos2(x, base - (h * full).max(1.0)), pos2(x + BAR, base));
            if live.iter().any(|&(a, z)| at + per_bar > a && at <= z) {
                flat.push(r);
            } else if kept {
                fades.bar(r, plot.min, th().out, fade);
            } else {
                fades.bar(r, plot.min, th().gone, |t| 1.0 - 0.5 * t);
            }
        }
    }
    fades.show(&p);
    // lo que suena va liso, sin grano: es un aviso
    for r in flat {
        p.rect_filled(r, 0.0, th().live);
    }
    for lane in (0..n).filter_map(|i| lane_of(plot, i, n, solo)) {
        hline(&p, plot.left(), plot.right(), lane.bottom() - 1.0, th().rule);
    }
    // con una pieza sola hay sitio para marcar dónde empieza cada golpe: lleno, en el kit; hueco, fuera
    if let Some(pad) = solo.and_then(|s| kit.pads.get(s)) {
        for h in pad.hits.iter().filter(|h| h.status != Status::Bleed) {
            // los de fuera, en su línea: de lejos se taparían
            let y = plot.top() + if h.status == Status::Used { 0.0 } else { 7.0 };
            let r = Rect::from_min_size(pos2(grid(span.x(plot, h.onset as f64) - 2.0), grid(y)), vec2(4.0, 5.0));
            if h.status == Status::Used {
                p.rect_filled(r, 0.0, th().ink);
            } else {
                outline(&p, r, th().soft);
            }
        }
    }
    for (hit, strong) in [(hovered, false), (selected, true)] {
        let Some((pad, h)) = hit else { continue };
        let Some(h) = kit.pads.get(pad).and_then(|p| p.hits.get(h)) else { continue };
        let Some(lane) = lane_of(plot, pad, n, solo) else { continue };
        let x = span.x(plot, h.onset as f64);
        vline(&p, x - 2.0, lane.top() + 2.0, lane.bottom() - 1.0, th().ink);
        if strong {
            // una bandera: se encuentra aunque haya golpes a los dos lados
            p.rect_filled(Rect::from_min_size(pos2(grid(x - 2.0), grid(lane.top() + 2.0)), vec2(6.0, 4.0)), 0.0, th().ink);
        }
    }
}

/// Segundos redondos que caben sin apretarse, con su rótulo.
fn time_ticks(span: Span, sr: f64, plot: Rect) -> Vec<(f64, String)> {
    let per_pt = span.len / sr / plot.width() as f64;
    let step = [0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0].into_iter().find(|s| s / per_pt >= 64.0).unwrap_or(1200.0);
    let first = (span.start / sr / step).ceil() as i64;
    (first..)
        .map(|k| k as f64 * step)
        .take_while(|t| t * sr <= span.start + span.len)
        .map(|t| (t * sr, clock(t, if step >= 1.0 { 0 } else if step >= 0.1 { 1 } else { 2 })))
        .collect()
}

/// «1:04,5».
pub fn clock(s: f64, decimals: usize) -> String {
    let unit = 10f64.powi(decimals as i32);
    let s = (s * unit).round() / unit;
    let (m, rest) = ((s / 60.0) as u32, s % 60.0);
    let w = if decimals == 0 { 2 } else { 3 + decimals };
    format!("{m}:{rest:0w$.decimals$}").replace('.', ",")
}

pub fn time_axis(ui: &Ui, plot: Rect, y: f32, kit: &Kit, span: Span) {
    for (t, text) in time_ticks(span, kit.sample_rate as f64, plot) {
        let x = span.x(plot, t);
        let align = if x < plot.left() + 12.0 {
            Align2::LEFT_CENTER
        } else if x > plot.right() - 12.0 {
            Align2::RIGHT_CENTER
        } else {
            Align2::CENTER_CENTER
        };
        tnum(ui.painter(), pos2(x, y), align, &text, font(SCALE), th().soft);
    }
}

/// La fila de debajo del ratón.
pub fn lane_at(plot: Rect, n: usize, solo: Option<usize>, q: Pos2) -> Option<usize> {
    (0..n).find(|&i| lane_of(plot, i, n, solo).is_some_and(|r| r.contains(q)))
}

/// El golpe más cercano al ratón en su fila (a menos de 8 pt).
pub fn hit_at(plot: Rect, kit: &Kit, span: Span, solo: Option<usize>, q: Pos2) -> Option<HitId> {
    let n = kit.pads.len();
    let pad = lane_at(plot, n, solo, q)?;
    let hits = &kit.pads[pad].hits;
    let far = |h: &auto_sample_core::detect::Hit| (span.x(plot, h.onset as f64) - q.x).abs();
    let rank = |h: &auto_sample_core::detect::Hit| {
        far(h) + match h.status {
            Status::Used => 0.0,
            Status::Bleed => 8.0,
            _ => 1.5,
        }
    };
    (0..hits.len())
        .filter(|&i| far(&hits[i]) < if hits[i].status == Status::Bleed { 4.0 } else { 8.0 })
        // a la misma distancia, mejor uno del kit; lo que se cuela de otra pieza, lo último
        .min_by(|&a, &b| rank(&hits[a]).total_cmp(&rank(&hits[b])))
        .map(|h| (pad, h))
}

// --- Golpes de un pad ----------------------------------------------------------------------------------------------------

fn velocity_x(r: Rect, v: f32) -> f32 {
    r.left() + (v - 1.0) / 127.0 * r.width()
}

pub struct HitsOut {
    pub resp: Response,
    /// Sitio (`Pad::slots`) bajo el ratón.
    pub over: Option<usize>,
}

/// Una barra por sitio del kit (`selected` y `sounding`, también sitios): de ancho, las velocities que lo tocan; de alto, lo fuerte que sonó.
pub fn hits(ui: &mut Ui, plot: Rect, pad: &Pad, selected: Option<usize>, sounding: &[usize]) -> HitsOut {
    let resp = ui.interact(plot, Id::new("hits"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter().clone();
    let over = resp.hover_pos().and_then(|q| {
        let v = (1.0 + (q.x - plot.left()) / plot.width() * 127.0).floor().clamp(1.0, 127.0) as u8;
        pad.slot_for(v)
    });
    let loudest = pad.layers.last().map_or(0.0, |l| pad.hits[l.hit].level_db as f32);
    // el eje se ajusta a lo que baja esta pieza: con poca dinámica, los golpes no se distinguirían
    let level = |s: &auto_sample_core::kit::Slot| pad.hits[pad.layers[s.turns[0].layer].hit].level_db as f32 - loudest;
    let depth = pad
        .slots
        .iter()
        .flat_map(|s| (s.zone.0..=s.zone.1).map(move |v| -(level(s) + auto_sample_core::gain_to_db(pad.trim[v as usize]))))
        .fold(0.0, f32::max);
    let (range, step) = hits_axis(depth);
    for k in 0..=(range / step) as usize {
        let db = k as f32 * step;
        let y = plot.top() + db / range * plot.height();
        hline(&p, plot.left(), plot.right(), y, th().grid);
        let text = if k == 0 { "0".to_owned() } else { format!("−{}", format!("{db:.*}", usize::from(step < 1.0)).replace('.', ",")) };
        // abajo del todo, la raya es la base
        tnum(&p, pos2(plot.left() - 8.0, y.clamp(plot.top() + 4.0, plot.bottom() - 4.0)), Align2::RIGHT_CENTER, &text, font(SCALE), th().soft);
    }
    let mut fades = Fades::new(ui.ctx());
    let mut flat = Vec::new();
    for (i, l) in pad.slots.iter().enumerate() {
        let (x0, x1) = (velocity_x(plot, l.zone.0 as f32), velocity_x(plot, l.zone.1 as f32 + 1.0));
        let db = pad.hits[pad.layers[l.turns[0].layer].hit].level_db as f32 - loudest;
        let h = (1.0 + db / range).clamp(0.02, 1.0) * plot.height();
        let gap = if x1 - x0 > 4.0 { 1.0 } else { 0.5 };
        let r = Rect::from_min_max(pos2(x0, plot.bottom() - h), pos2(x1 - gap, plot.bottom()));
        if pad.tuning.interpolate && l.zone.0 < l.zone.1 {
            // interpolado: cada velocity, a su altura
            for v in l.zone.0..=l.zone.1 {
                let db = db + auto_sample_core::gain_to_db(pad.trim[v as usize]);
                let h = (1.0 + db / range).clamp(0.02, 1.0) * plot.height();
                let right = if v == l.zone.1 { r.right() } else { velocity_x(plot, v as f32 + 1.0) };
                let step = Rect::from_min_max(pos2(velocity_x(plot, v as f32), plot.bottom() - h), pos2(right, plot.bottom()));
                if sounding.contains(&i) {
                    flat.push(step);
                } else {
                    fades.bar(step, plot.min, th().out, fade);
                }
            }
        } else if sounding.contains(&i) {
            flat.push(r);
        } else {
            fades.bar(r, plot.min, th().out, fade);
        }
    }
    fades.show(&p);
    for r in flat {
        p.rect_filled(r, 0.0, th().live);
    }
    hline(&p, plot.left(), plot.right(), plot.bottom(), th().rule);
    for (i, strong) in [(over, false), (selected, true)] {
        let Some(l) = i.and_then(|i| pad.slots.get(i)) else { continue };
        let (x0, x1) = (velocity_x(plot, l.zone.0 as f32), velocity_x(plot, l.zone.1 as f32 + 1.0));
        let h = if strong { 3.0 } else { 1.0 };
        p.rect_filled(Rect::from_min_max(pos2(x0, plot.bottom() + 1.0), pos2(x1 - 0.5, plot.bottom() + 1.0 + h)), 0.0, th().ink);
    }
    for v in [1, 32, 64, 96, 127] {
        let align = match v {
            1 => Align2::LEFT_CENTER,
            127 => Align2::RIGHT_CENTER,
            _ => Align2::CENTER_CENTER,
        };
        let x = if v == 127 { plot.right() } else { velocity_x(plot, v as f32 + if v == 1 { 0.0 } else { 0.5 }) };
        tnum(&p, pos2(x, plot.bottom() + 13.0), align, &v.to_string(), font(SCALE), th().soft);
    }
    HitsOut { resp, over }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hits_axis_follows_the_piece() {
        assert_eq!(hits_axis(0.0).0, 1.5);
        assert_eq!(hits_axis(2.4).0, 3.0);
        assert_eq!(hits_axis(10.7).0, 18.0);
        assert_eq!(hits_axis(28.7).0, 36.0);
        assert_eq!(hits_axis(90.0).0, 60.0);
        for (range, step) in HITS_AXES {
            assert!((range / step).fract() == 0.0);
        }
    }

    #[test]
    fn clocks() {
        assert_eq!(clock(64.5, 1), "1:04,5");
        assert_eq!(clock(59.96, 1), "1:00,0");
        assert_eq!(clock(5.0, 0), "0:05");
        assert_eq!(clock(192.0, 0), "3:12");
    }
}
