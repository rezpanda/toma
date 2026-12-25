//! Dónde empieza y acaba cada golpe. Todos los micros se cortan en las *mismas* muestras: así se conserva la fase entre
//! cercanos, overheads y room.
//!
//! Un golpe va desde 3 ms antes del ataque hasta justo antes del siguiente de *cualquier* pieza, porque los micros
//! compartidos lo oyen todo. Los que quedarían demasiado cortos, o pisados por uno anterior, se descartan.

use crate::config::Tuning;
use crate::detect::{Hit, Status};

pub const PREROLL_S: f64 = 0.003;
const MIN_LEN_S: f64 = 0.15;
const MAX_LEN_S: f64 = 4.0;
const PRE_GUARD_S: f64 = 0.08;
/// Lo mínimo que dura un golpe cuando se pide menos sitio limpio, o ninguno.
const SHORTEST_S: f64 = 0.03;

/// Todo lo que corta: los golpes de todas las piezas y los ajenos.
pub fn events<'a>(hits: impl Iterator<Item = &'a Hit>, foreign: &[usize]) -> Vec<usize> {
    let mut e: Vec<usize> = hits.filter(|h| h.event).map(|h| h.onset).chain(foreign.iter().copied()).collect();
    e.sort();
    e.dedup();
    e
}

/// Corta los golpes de una pieza. A los metidos a mano solo se les pide que quede algo.
pub fn slices(piece: &mut [Hit], events: &[usize], sr: f64, frames: usize, t: &Tuning) {
    let preroll = (PREROLL_S * sr) as usize;
    let tol = (0.002 * sr) as usize;
    let shortest = (SHORTEST_S * sr) as usize;
    let loudest = piece.iter().filter(|h| h.status == Status::Used && !h.forced).map(|h| h.level_db).fold(f64::NEG_INFINITY, f64::max);
    for h in piece.iter_mut().filter(|h| h.status == Status::Used) {
        if !h.forced && h.level_db < loudest + t.floor_db as f64 {
            h.status = Status::TooSoft;
            continue;
        }
        let i = events.partition_point(|&e| e + tol < h.onset);
        if !h.forced && i > 0 && ((h.onset - events[i - 1]) as f64) < PRE_GUARD_S * t.clean as f64 * sr {
            h.status = Status::Crowded;
            continue;
        }
        let loose = h.forced || t.clean < 1.0;
        let j = events.partition_point(|&e| e <= h.onset + if loose { shortest + preroll } else { tol });
        let next = events.get(j).map_or(frames, |&e| e.saturating_sub(preroll));
        h.start = h.onset.saturating_sub(preroll);
        h.end = next.min((h.onset as f64 + MAX_LEN_S * sr) as usize).min(frames);
        let min = if h.forced { SHORTEST_S } else { (MIN_LEN_S * t.clean as f64).max(SHORTEST_S) };
        if (h.end.saturating_sub(h.start) as f64) < min * sr {
            h.status = Status::TooShort;
        }
    }
}
