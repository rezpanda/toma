//! Qué hay que cambiar en los ajustes de una pieza para que entre un golpe que está fuera, tocando lo menos posible.

use crate::config::{Tuning, VelMode};
use crate::detect::{self, Hit, SAME_S, Status};
use crate::kit::{self, Kit};
use crate::plan;

/// Unos ajustes con los que el golpe entra.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    pub tuning: Tuning,
    /// Golpes de la pieza en el kit con ellos. `None`: hasta volver a leer la toma no se sabe.
    pub layers: Option<usize>,
}

/// Cómo quedarían los golpes de una pieza con otros ajustes, sin volver a leer la toma. Vale para todo menos la sensibilidad,
/// que cambia qué golpes hay.
pub fn replan(kit: &Kit, pad: usize, t: &Tuning, excluded: &[usize]) -> Vec<Hit> {
    replan_with(kit, pad, t, excluded, &plan::events(kit.pads.iter().flat_map(|p| &p.hits), &kit.foreign))
}

fn replan_with(kit: &Kit, pad: usize, t: &Tuning, excluded: &[usize], events: &[usize]) -> Vec<Hit> {
    place(&kit.pads[pad].hits, t, excluded, events, kit.sample_rate as f64, kit.frames)
}

fn place(hits: &[Hit], t: &Tuning, excluded: &[usize], events: &[usize], sr: f64, frames: usize) -> Vec<Hit> {
    let mut hits = hits.to_vec();
    for h in &mut hits {
        (h.status, h.velocity, h.start, h.end, h.alternate) = (h.owner(t), None, 0, 0, false);
    }
    plan::slices(&mut hits, events, sr, frames, t);
    kit::choose_layers(&mut hits, excluded, sr, t);
    hits
}

/// Para un golpe encontrado. `None`: ya está, o es de otra pieza y ningún criterio razonable lo metería sin colar los demás.
pub fn for_hit(kit: &Kit, pad: usize, hit: usize) -> Option<Fit> {
    let p = kit.pads.get(pad)?;
    let h = p.hits.get(hit)?;
    if h.status == Status::Used || h.sep_db < 0.0 {
        return None;
    }
    let near = (SAME_S * kit.sample_rate as f64) as usize;
    let excluded: Vec<usize> = kit.config.excluded.get(&p.name).map_or(Vec::new(), |v| v.iter().copied().filter(|e| e.abs_diff(h.onset) > near).collect());
    let events = plan::events(kit.pads.iter().flat_map(|p| &p.hits), &kit.foreign);
    let run = |t: &Tuning| replan_with(kit, pad, t, &excluded, &events);
    let mut t = p.tuning.clone();
    for _ in 0..8 {
        let hits = run(&t);
        match hits[hit].status {
            Status::Used => {
                let count = |hits: &[Hit]| Some(hits.iter().filter(|h| h.status == Status::Used).count());
                if t.auto {
                    // si con la dinámica calculada de nuevo también entra, sigue en automático
                    let own = resolve(&p.hits, &t, &excluded, &events, kit.sample_rate as f64, kit.frames);
                    let hits = run(&own);
                    if hits[hit].status == Status::Used {
                        return Some(Fit { tuning: own, layers: count(&hits) });
                    }
                }
                return Some(Fit { tuning: Tuning { auto: false, ..t }, layers: count(&hits) });
            }
            Status::Overlap => t.sep_db = (h.sep_db as f32 * 10.0).floor() / 10.0,
            Status::TooSoft => {
                let loudest = hits.iter().filter(|h| h.owner(&t) == Status::Used && !h.forced).map(|h| h.level_db).fold(f64::NEG_INFINITY, f64::max);
                t.floor_db = (h.level_db - loudest).floor() as f32;
                if t.floor_db < -60.0 {
                    return None;
                }
            }
            Status::Crowded | Status::TooShort => {
                let from = (t.clean * 20.0).round() as i32;
                let fits = |c: i32| !matches!(run(&Tuning { clean: c as f32 / 20.0, ..t.clone() })[hit].status, Status::Crowded | Status::TooShort);
                t.clean = (0..from).rev().find(|&c| fits(c))? as f32 / 20.0;
            }
            Status::Spare => {
                let fits = |k: usize, mode| run(&Tuning { max_layers: k, vel_mode: mode, ..t.clone() })[hit].status == Status::Used;
                let more = |mode, from: usize| (from..=127).find(|&k| fits(k, mode)).map(|k| (k, mode));
                (t.max_layers, t.vel_mode) = more(t.vel_mode, t.max_layers + 1).or_else(|| more(VelMode::Spread, t.max_layers))?;
            }
            Status::Excluded | Status::Bleed => return None,
        }
    }
    None
}

/// Para un sitio de la toma en el que no se ha encontrado golpe: más sensibilidad. Puede que luego se quede fuera por otra cosa.
pub fn for_place(kit: &Kit, pad: usize, at: usize) -> Option<Fit> {
    let p = kit.pads.get(pad)?;
    let rise_db = detect::rise_for(&p.env, kit.sample_rate as f64, at, p.tuning.rise_db)?;
    Some(Fit { tuning: Tuning { rise_db, ..p.tuning.clone() }, layers: None })
}

/// Lo que cuesta perder toda la dinámica al dejar fuera golpes flojos sueltos (1 = tanto como perder todos los golpes).
const LOST_RANGE: f64 = 0.25;

/// Los ajustes con los que los golpes de una pieza quedan más repartidos por el teclado: el rango va del más fuerte al más
/// flojo, y uno suelto muy por debajo, que dejaría medio teclado con el mismo sample, se queda fuera. `t`: de dónde se parte;
/// la sensibilidad, la separación y el sitio limpio no se tocan. `None`: con menos de tres golpes no hay nada que repartir.
fn linear(hits: &[Hit], t: &Tuning, excluded: &[usize], events: &[usize], sr: f64, frames: usize) -> Option<Tuning> {
    let run = |t: &Tuning| place(hits, t, excluded, events, sr, frames);
    let wide = run(&Tuning { floor_db: -60.0, max_layers: 127, ..t.clone() });
    // cuánto está cada uno por debajo del más fuerte, de fuerte a flojo
    let mut down: Vec<f64> = wide.iter().filter(|h| matches!(h.status, Status::Used | Status::Spare)).map(|h| h.level_db).collect();
    down.sort_by(|a, b| b.total_cmp(a));
    let top = *down.first()?;
    down.iter_mut().for_each(|l| *l = top - *l);
    let (n, full) = (down.len(), *down.last()?);
    if n < 3 || full < 0.1 {
        return None;
    }
    // hasta dónde bajar: huecos pequeños (al cuadrado: uno grande es peor que muchos chicos) sin perder golpes ni dinámica
    let mut gaps = 0.0;
    let mut best = (f64::INFINITY, n - 1);
    for k in 1..n {
        gaps += (down[k] - down[k - 1]).powi(2);
        if k >= 2 && down[k] >= 0.1 {
            let cost = gaps / down[k].powi(2) + LOST_RANGE * (1.0 - down[k] / full) + (n - 1 - k) as f64 / n as f64;
            if cost < best.0 {
                best = (cost, k);
            }
        }
    }
    let last = best.1;
    let range = ((down[last] * 10.0).ceil() / 10.0).clamp(1.0, 60.0);
    // el corte, en mitad del hueco que lo separa de los que se quedan fuera
    let floor = if last + 1 == n { t.floor_db.min(-(range.ceil() as f32) - 1.0) } else { (-(down[last] + down[last + 1]) * 5.0).round() as f32 / 10.0 };
    let base = Tuning { floor_db: floor, vel_range_db: range as f32, max_layers: 127, interpolate: true, ..t.clone() };
    // «todos los golpes» si caben sin torcer el nivel; si no, «nivel exacto»
    let [all, exact] = [VelMode::Spread, VelMode::Strict].map(|m| Tuning { vel_mode: m, ..base.clone() });
    let (a, b) = (bend(&run(&all), range), bend(&run(&exact), range));
    Some(if a <= b * 1.15 + 0.005 { all } else { exact })
}

/// Los ajustes con los que se corta de verdad: en automático, los que salen de los golpes de la pieza.
pub fn resolve(hits: &[Hit], t: &Tuning, excluded: &[usize], events: &[usize], sr: f64, frames: usize) -> Tuning {
    if !t.auto {
        return t.clone();
    }
    linear(hits, t, excluded, events, sr, frames).unwrap_or_else(|| Tuning { interpolate: true, ..t.clone() })
}

/// Lo que se aparta de una recta el nivel que suena en cada velocity, sin interpolar: media de 1 a 127, en partes del rango.
pub fn bend(hits: &[Hit], range_db: f64) -> f64 {
    let mut points: Vec<(u8, f64)> = hits.iter().filter(|h| !h.alternate).filter_map(|h| Some((h.velocity?, h.level_db))).collect();
    points.sort_by_key(|p| p.0);
    let Some(top) = points.last().map(|p| p.1) else { return 1.0 };
    let zones = crate::velocity::zones(&points.iter().map(|p| p.0).collect::<Vec<_>>());
    let off = points.iter().zip(&zones).flat_map(|(p, z)| (z.0..=z.1).map(move |v| (p.1 - (top - (127 - v) as f64 * range_db / 126.0)).abs()));
    off.sum::<f64>() / 127.0 / range_db
}
