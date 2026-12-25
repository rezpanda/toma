//! Encontrar los golpes en los micros cercanos y decidir de qué pieza es cada uno.
//!
//! - Un *ataque* es un salto de `rise_db` sobre el nivel de 12 ms antes, en una envolvente de pico de 1,45 ms.
//! - El *nivel* de un golpe es su pico en los primeros 25 ms, respecto a lo más fuerte de la pieza (0 dB).
//! - *Sangrado*: el micro del bombo también oye la caja. Un golpe es de una pieza si sus micros lo oyen claramente más
//!   fuerte, cada uno en su escala, que los de las demás.

use crate::config::Tuning;

/// Resolución de la envolvente (muestras): 64 a 44,1 y 48 kHz, 128 a 88,2 y 96… Siempre entre 1,3 y 1,5 ms.
pub fn hop(sr: f64) -> usize {
    64 * ((sr / 48_000.0 + 0.5) as usize).max(1)
}
const ENV_WINDOW: usize = 6;
const LEVEL_WINDOW_S: f64 = 0.025;
const LOOKBACK_S: f64 = 0.012;
const FLOOR_DB: f32 = -45.0;
const MIN_GAP_S: f64 = 0.04;
const SHARED_RISE_DB: f32 = 12.0;
const SHARED_FLOOR_DB: f32 = -30.0;
const SHARED_HOLD_S: f64 = 0.08;
const HOLD_DB: f32 = 3.0;
const EXPLAIN_BEFORE_S: f64 = 0.005;
const EXPLAIN_AFTER_S: f64 = 0.060;
/// Dos ataques de una pieza más cerca que esto son el mismo (entre dos detectados hay 40 ms).
pub const SAME_S: f64 = 0.018;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// Está en el kit.
    Used,
    /// Es de otra pieza que se cuela.
    Bleed,
    /// A la vez que otra pieza.
    Overlap,
    TooSoft,
    /// Otro golpe sonaba justo antes.
    Crowded,
    /// Otro golpe llega justo después.
    TooShort,
    /// No cabe en las capas.
    Spare,
    /// Quitado a mano.
    Excluded,
}

impl Status {
    /// Por qué no está en el kit.
    pub fn reason(self) -> &'static str {
        match self {
            Status::Used => "en el kit",
            Status::Bleed => "es de otra pieza",
            Status::Overlap => "a la vez que otra pieza",
            Status::TooSoft => "demasiado flojo",
            Status::Crowded => "otro golpe sonaba justo antes",
            Status::TooShort => "otro golpe llega justo después",
            Status::Spare => "ya hay otros parecidos",
            Status::Excluded => "quitado a mano",
        }
    }
    /// Identificador que usaba el informe de la versión en Python.
    pub fn id(self) -> &'static str {
        match self {
            Status::Used => "ok",
            Status::Bleed => "bleed",
            Status::Overlap => "overlap",
            Status::TooSoft => "too_soft",
            Status::Crowded => "crowded",
            Status::TooShort => "too_short",
            Status::Spare => "duplicate",
            Status::Excluded => "excluded",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Hit {
    /// Muestra del ataque en los micros cercanos.
    pub onset: usize,
    /// 0 dB = lo más fuerte de la pieza.
    pub level_db: f64,
    pub status: Status,
    pub start: usize,
    pub end: usize,
    pub velocity: Option<u8>,
    /// Cuánto más fuerte se oye en sus micros que en los de las demás (dB).
    pub sep_db: f64,
    /// Corta los golpes de alrededor. Lo que se cuela de otra pieza, no: allí ya está el golpe de verdad.
    pub event: bool,
    /// Metido a mano.
    pub forced: bool,
    /// No cabía en las capas y está para turnarse con el de su misma velocity.
    pub alternate: bool,
}

impl Hit {
    /// De quién es, según los ajustes.
    pub fn owner(&self, t: &Tuning) -> Status {
        if self.forced || self.sep_db >= t.sep_db as f64 {
            Status::Used
        } else if self.sep_db < 0.0 {
            Status::Bleed
        } else {
            Status::Overlap
        }
    }
}

/// |x| del canal más fuerte, con el pico en 1.
pub fn rectified(ch: &[Vec<f32>]) -> Vec<f32> {
    let mut s: Vec<f32> = ch[0].iter().map(|v| v.abs()).collect();
    for c in &ch[1..] {
        for (a, b) in s.iter_mut().zip(c) {
            *a = a.max(b.abs());
        }
    }
    let peak = s.iter().copied().fold(0.0, f32::max);
    if peak > 0.0 {
        s.iter_mut().for_each(|v| *v /= peak);
    }
    s
}

fn peak(s: &[f32]) -> f32 {
    s.iter().copied().fold(0.0, f32::max)
}

/// Pico de cada tramo de `hop` muestras (sin el resto final).
pub fn hop_peaks(sig: &[f32], sr: f64) -> Vec<f32> {
    sig.chunks_exact(hop(sr)).map(peak).collect()
}

/// Máximo de los últimos `w` valores en cada punto.
fn trailing_max(x: &[f32], w: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(x.len());
    let mut q: std::collections::VecDeque<usize> = Default::default();
    for i in 0..x.len() {
        while q.back().is_some_and(|&j| x[j] <= x[i]) {
            q.pop_back();
        }
        q.push_back(i);
        if q[0] + w <= i {
            q.pop_front();
        }
        out.push(x[q[0]]);
    }
    out
}

fn hops(seconds: f64, sr: f64) -> usize {
    ((seconds * sr / hop(sr) as f64).round_ties_even() as usize).max(1)
}

/// Ataques (muestras) en una señal de `rectified`. Con `hold`, además debe superar en 3 dB lo más fuerte de los últimos
/// 80 ms: la cola de un room sube y baja unos 10 dB y parecería golpes nuevos.
pub fn find_onsets(sig: &[f32], sr: f64, rise_db: f32, floor_db: f32, hold: bool) -> Vec<usize> {
    let lag = hops(LOOKBACK_S, sr);
    rises(&hop_peaks(sig, sr), sr, rise_db, floor_db, hold).into_iter().map(|(k, before)| refine(sig, sr, before, k, lag)).collect()
}

fn envelope(peaks: &[f32]) -> Vec<f32> {
    trailing_max(peaks, ENV_WINDOW).iter().map(|v| 20.0 * (v + 1e-9).log10()).collect()
}

/// Ataques sobre los picos de `hop_peaks`: (tramo, nivel de antes).
fn rises(peaks: &[f32], sr: f64, rise_db: f32, floor_db: f32, hold: bool) -> Vec<(usize, f32)> {
    let env = envelope(peaks);
    let lag = hops(LOOKBACK_S, sr);
    let recent = if hold { trailing_max(&env, hops(SHARED_HOLD_S, sr)) } else { Vec::new() };
    let gap = hops(MIN_GAP_S, sr);
    let mut out = Vec::new();
    let mut last: Option<usize> = None;
    for k in lag..env.len() {
        let before = env[k - lag];
        if env[k] - before < rise_db || env[k] < floor_db || (hold && env[k] < recent[k - lag] + HOLD_DB) {
            continue;
        }
        if last.is_none_or(|l| k - l >= gap) {
            last = Some(k);
            out.push((k, before));
        }
    }
    out
}

/// Donde más sube el sonido entre dos muestras de la toma, aunque no llegue a contar como golpe: (muestra, dB de nivel).
/// `peaks`: los de `hop_peaks`.
pub fn best_rise(peaks: &[f32], sr: f64, from: usize, to: usize) -> Option<(usize, f32)> {
    let lag = hops(LOOKBACK_S, sr);
    // la envolvente de este trozo y poco más: esto se pide al pasar el ratón
    let hop = hop(sr);
    let a = (from / hop).saturating_sub(lag + ENV_WINDOW);
    let b = (to / hop + 1).min(peaks.len());
    if a + lag >= b {
        return None;
    }
    let env = envelope(&peaks[a..b]);
    let rise = |k: usize| env[k] - env[k - lag];
    let k = (lag.max(from / hop - a)..env.len()).filter(|&k| env[k] > -70.0).max_by(|&i, &j| rise(i).total_cmp(&rise(j)))?;
    (rise(k) >= 2.0).then(|| ((a + k) * hop, peaks[a + k..(a + k + hops(LEVEL_WINDOW_S, sr)).min(peaks.len())].iter().fold(env[k], |m, v| m.max(20.0 * (v + 1e-9).log10()))))
}

/// El salto más grande que se puede pedir para que haya un golpe en `at`, si lo hay por debajo de `below`.
pub fn rise_for(peaks: &[f32], sr: f64, at: usize, below: f32) -> Option<f32> {
    let near = (SAME_S * sr) as usize;
    (0..).map(|i| (below * 2.0).ceil() / 2.0 - 0.5 * (i + 1) as f32).take_while(|r| *r >= 3.0).find(|&r| rises(peaks, sr, r, FLOOR_DB, false).iter().any(|&(k, _)| (k * hop(sr)).abs_diff(at) <= near))
}

/// Del tramo de la envolvente a la primera muestra del ataque.
fn refine(sig: &[f32], sr: f64, before_db: f32, k: usize, lag: usize) -> usize {
    let hop = hop(sr);
    let s0 = (k - lag) * hop;
    let s1 = sig.len().min((k + 1) * hop);
    let top = peak(&sig[s0..sig.len().min((k + 20) * hop)]);
    let thr = (crate::db_to_gain(before_db) * 1.5).max(top * 0.1);
    sig[s0..s1].iter().position(|&v| v > thr).map_or(k * hop, |i| s0 + i)
}

fn level_at(sig: &[f32], onset: usize, sr: f64, before_s: f64) -> f64 {
    let a = onset.saturating_sub((before_s * sr) as usize);
    let b = sig.len().min(onset + (LEVEL_WINDOW_S * sr) as usize);
    20.0 * (peak(&sig[a..b]) as f64 + 1e-9).log10()
}

/// Golpes de cada pieza (una señal de `rectified`, unos ajustes y los metidos a mano, por pieza), con los que son de otra ya
/// marcados.
pub fn detect(sigs: &[Vec<f32>], sr: f64, tunings: &[&Tuning], included: &[&[usize]]) -> Vec<Vec<Hit>> {
    sigs.iter()
        .enumerate()
        .map(|(p, sig)| {
            let t = tunings[p];
            let near = (SAME_S * sr) as usize;
            // (ataque, si se ha encontrado solo, si está metido a mano)
            let mut onsets: Vec<(usize, bool, bool)> = find_onsets(sig, sr, t.rise_db, FLOOR_DB, false).into_iter().map(|o| (o, true, false)).collect();
            for &e in included[p].iter().filter(|&&e| e < sig.len()) {
                match onsets.iter_mut().filter(|o| o.0.abs_diff(e) <= near).min_by_key(|o| o.0.abs_diff(e)) {
                    Some(o) => o.2 = true,
                    None => {
                        let lag = hops(LOOKBACK_S, sr);
                        let hop = hop(sr);
                        let k = (e / hop).max(lag);
                        let before = 20.0 * (peak(&sig[(k - lag).saturating_sub(ENV_WINDOW) * hop..(k - lag + 1) * hop]) + 1e-9).log10();
                        onsets.push((refine(sig, sr, before, k, lag), false, true));
                    }
                }
            }
            onsets.sort();
            onsets
                .into_iter()
                .map(|(onset, found, forced)| {
                    let own = level_at(sig, onset, sr, 0.0);
                    let other = sigs.iter().enumerate().filter(|(q, _)| *q != p).map(|(_, s)| level_at(s, onset, sr, 0.005)).fold(f64::NEG_INFINITY, f64::max);
                    let sep = own - other;
                    let mut h = Hit { onset, level_db: own, status: Status::Used, start: 0, end: 0, velocity: None, sep_db: sep, event: found && (sep >= 0.0 || sep >= t.sep_db as f64), forced, alternate: false };
                    h.status = h.owner(t);
                    h
                })
                .collect()
        })
        .collect()
}

/// Ataques en un micro compartido que ningún micro cercano explica (platos, otras piezas). `known`, ordenado.
pub fn foreign_onsets(sig: &[f32], known: &[usize], sr: f64) -> Vec<usize> {
    let (after, before) = ((EXPLAIN_AFTER_S * sr) as usize, (EXPLAIN_BEFORE_S * sr) as usize);
    find_onsets(sig, sr, SHARED_RISE_DB, SHARED_FLOOR_DB, true)
        .into_iter()
        .filter(|&o| {
            let i = known.partition_point(|&k| k + after < o);
            known.get(i).is_none_or(|&k| k > o + before)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ringing_room_tail_is_one_hit() {
        let sr = 44_100.0;
        let mut sig = vec![0.0f32; 4410];
        sig.extend((0..44_100).map(|i| {
            let t = i as f64 / sr;
            let tau = std::f64::consts::TAU;
            ((-t / 0.3).exp() * ((tau * 55.0 * t).sin() + 0.9 * (tau * 61.0 * t).sin()).abs()) as f32
        }));
        let sig = rectified(&[sig]);
        assert_eq!(find_onsets(&sig, sr, 12.0, -30.0, true).len(), 1);
    }

    /// El mismo sonido da los mismos golpes, en el mismo sitio, a cualquier frecuencia de muestreo.
    #[test]
    fn the_sample_rate_does_not_change_the_hits() {
        let found = |sr: f64| -> Vec<f64> {
            // golpes de 45 Hz con cola: con una ventana corta, cada medio ciclo parece otro
            let x: Vec<f32> = (0..(4.0 * sr) as usize)
                .map(|i| {
                    let t = i as f64 / sr;
                    let s = t % 0.5 - 0.1;
                    if s < 0.0 { 0.0 } else { ((-s / 0.12).exp() * (std::f64::consts::TAU * 45.0 * s + 1.0).sin()) as f32 }
                })
                .collect();
            find_onsets(&rectified(&[x]), sr, 6.0, FLOOR_DB, false).iter().map(|&o| o as f64 / sr).collect()
        };
        let want = found(44_100.0);
        assert_eq!(want.len(), 8);
        for sr in [48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0] {
            let got = found(sr);
            assert!(got.len() == 8 && got.iter().zip(&want).all(|(a, b)| (a - b).abs() < 0.001), "{sr}: {got:?}");
        }
    }
}
