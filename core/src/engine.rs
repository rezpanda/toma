//! El sampler: una nota dispara un golpe de la toma con todos sus micros en fase.
//!
//! - Cada voz lee los micros en la misma posición y los suma en tres buses: cercanos, overheads y room. Las macros van
//!   sobre los buses (con el mismo recorrido que las del Drum Rack); el balance de cada pad, en la voz.
//! - Los golpes suenan enteros aunque se suelte la nota.
//! - Sin cambiar el tono y a la frecuencia de la toma, la lectura es muestra a muestra: lo que suena es la grabación.
//! - Los samples empiezan 3 ms antes del ataque. Ese adelanto es la latencia declarada: el ataque cae en la nota.
//! - `render` no reserva memoria. El kit nuevo entra cuando las voces del anterior se han apagado (5 ms), y el viejo se
//!   devuelve para liberarlo fuera del audio.

use crate::kit::{AtomicF32, Kit};
use crate::plan::PREROLL_S;
use crate::session::Role;
use crate::sinc::{self, Sinc};
use crate::smash::Smash;
use crate::{db_to_gain, gain_to_db};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Voces que suenan a la vez.
pub const VOICES: usize = 48;
/// Sitios de más, para que la voz que se quita al pasar de `VOICES` se apague en vez de cortarse.
const SLOTS: usize = VOICES + 16;
const CHUNK: usize = 32;
/// El mismo margen que deja el Sampler del Drum Rack: los micros se suman.
const HEADROOM_DB: f32 = -12.0;
const KILL_S: f32 = 0.005;
const SMOOTH_S: f32 = 0.01;

/// Las macros, en unidades de quien las toca.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Macros {
    /// Ganancia de cada bus, de 0 a 1.
    pub close: f32,
    pub overhead: f32,
    pub room: f32,
    /// 0 a 1.
    pub smash: f32,
    pub distance: f32,
    /// 1 = natural.
    pub decay: f32,
    pub dynamics: f32,
    /// Semitonos.
    pub tune: f32,
    /// 0 mono, 1 original, 2 el doble de ancho.
    pub width: f32,
    pub humanize: f32,
    /// Salida (dB).
    pub output_db: f32,
}

impl Default for Macros {
    fn default() -> Self {
        Macros { close: 1.0, overhead: 1.0, room: 1.0, smash: 0.0, distance: 0.0, decay: 1.0, dynamics: 0.0, tune: 0.0, width: 1.0, humanize: 0.0, output_db: 0.0 }
    }
}

impl Macros {
    /// Segundos hasta −60 dB; `None` = la cola entera.
    pub fn decay_seconds(&self) -> Option<f32> {
        (self.decay < 0.9995).then(|| 0.06 * 2000f32.powf(self.decay.max(0.0)))
    }
    /// Cuánto baja Distancia los cercanos y los overheads (dB).
    pub fn distance_db(&self) -> (f32, f32) {
        (-24.0 * self.distance, -9.0 * self.distance)
    }
    /// Lo que se mueve al azar la velocity, como mucho.
    pub fn humanize_steps(&self) -> f32 {
        32.0 * self.humanize
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    on: bool,
    pad: usize,
    layer: usize,
    /// Posición de lectura (muestras del sample).
    pos: f64,
    /// Ganancia de Dinámica.
    gain: f32,
    /// Cola de Cola.
    env: f32,
    /// Apagado rápido: 1 = suena; baja hasta 0.
    kill: f32,
    killing: bool,
    age: u64,
}

/// Un trozo de la toma que suena desde la ventana.
#[derive(Clone, Copy)]
struct Peek {
    from: f64,
    /// Muestras del host tocadas y por tocar.
    done: usize,
    len: usize,
}

/// Lo que el audio deja a la ventana.
pub struct Monitor {
    /// Voces que suenan: 0 = nada; si no, `1 << 63 | pad << 52 | capa << 40 | posición en la toma (muestras)`.
    voices: [AtomicU64; SLOTS],
    pub peak: [AtomicF32; 2],
    pub smash_db: AtomicF32,
    pub count: AtomicU32,
    /// Golpe de la ventana: `1 << 31 | pad << 20 | velocity << 12 | capa` (velocity 0: la capa, tal como se grabó), más un contador para repetir el mismo.
    audition: AtomicU64,
    /// Trozo de la toma que se quiere oír: `contador << 56 | milisegundos << 40 | muestra`.
    peek: AtomicU64,
    /// Por dónde va: 0 = callado; si no, la muestra más uno.
    peeking: AtomicU64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sounding {
    pub pad: usize,
    pub layer: usize,
    /// Muestra de la toma que suena.
    pub at: usize,
}

impl Default for Monitor {
    fn default() -> Self {
        Monitor {
            voices: std::array::from_fn(|_| AtomicU64::new(0)),
            peak: Default::default(),
            smash_db: Default::default(),
            count: Default::default(),
            audition: Default::default(),
            peek: Default::default(),
            peeking: Default::default(),
        }
    }
}

impl Monitor {
    pub fn sounding(&self) -> impl Iterator<Item = Sounding> + '_ {
        self.voices.iter().map(|v| v.load(Ordering::Relaxed)).filter(|v| v >> 63 == 1).map(|v| Sounding {
            pad: (v >> 52 & 0x7ff) as usize,
            layer: (v >> 40 & 0xfff) as usize,
            at: (v & 0xff_ffff_ffff) as usize,
        })
    }

    /// Toca una capa desde la ventana.
    pub fn audition(&self, pad: usize, layer: usize) {
        self.ask((pad as u64) << 20 | layer as u64);
    }

    /// Toca un pad desde la ventana como si llegara una nota de esa velocity.
    pub fn strike(&self, pad: usize, velocity: u8) {
        self.ask((pad as u64) << 20 | (velocity.clamp(1, 127) as u64) << 12);
    }

    /// Toca un trozo de la toma tal como se grabó, con todas las pistas. Calla lo que estuviera tocando así.
    pub fn peek(&self, at: usize, ms: u16) {
        let n = (self.peek.load(Ordering::Relaxed) >> 56).wrapping_add(1) & 0xff;
        self.peek.store(n << 56 | (ms as u64) << 40 | at as u64 & 0xff_ffff_ffff, Ordering::Relaxed);
    }

    /// Por qué muestra de la toma va lo de `peek`.
    pub fn peeking(&self) -> Option<usize> {
        (self.peeking.load(Ordering::Relaxed) as usize).checked_sub(1)
    }

    fn ask(&self, what: u64) {
        let n = (self.audition.load(Ordering::Relaxed) >> 32).wrapping_add(1) & 0xffff_ffff;
        self.audition.store(n << 32 | 1 << 31 | what, Ordering::Relaxed);
    }
}

struct Smooth {
    v: f32,
}

impl Smooth {
    /// Avanza un tramo hacia `to` y devuelve (antes, después).
    fn step(&mut self, to: f32, k: f32) -> (f32, f32) {
        let a = self.v;
        self.v = if (to - a).abs() < 1e-5 { to } else { a + (to - a) * k };
        (a, self.v)
    }
}

pub struct Engine {
    sr: f64,
    latency: usize,
    kit: Option<Arc<Kit>>,
    /// El que espera a que callen las voces (`Some(None)`: quitar el que hay).
    next: Option<Option<Arc<Kit>>>,
    voices: [Voice; SLOTS],
    clock: u64,
    bus: [[[f32; CHUNK]; 2]; 3],
    smash: Smash,
    /// close, overhead, room, smash, width, output.
    smooth: [Smooth; 6],
    fresh: bool,
    seed: u64,
    monitor: Arc<Monitor>,
    audition: u64,
    peek: Option<Peek>,
    peek_word: u64,
    sinc: &'static Sinc,
}

impl Engine {
    pub fn new(monitor: Arc<Monitor>) -> Self {
        Engine {
            sr: 44_100.0,
            latency: 132,
            kit: None,
            next: None,
            voices: [Voice::default(); SLOTS],
            clock: 0,
            bus: [[[0.0; CHUNK]; 2]; 3],
            smash: Smash::default(),
            smooth: [1.0, 1.0, 1.0, 0.0, 1.0, 1.0].map(|v| Smooth { v }),
            fresh: true,
            seed: 0x9E37_79B9_7F4A_7C15,
            audition: monitor.audition.load(Ordering::Relaxed),
            peek: None,
            peek_word: monitor.peek.load(Ordering::Relaxed),
            monitor,
            sinc: Sinc::get(),
        }
    }

    pub fn prepare(&mut self, sr: f64) {
        self.sr = sr;
        self.latency = latency(sr);
        self.smash.prepare(sr as f32);
        self.reset();
    }

    pub fn latency(&self) -> usize {
        self.latency
    }

    pub fn reset(&mut self) {
        self.voices.iter_mut().for_each(|v| v.on = false);
        self.peek = None;
        if let Some(k) = &self.kit {
            k.pads.iter().for_each(|p| p.restart_turns());
        }
        self.smash.reset();
        self.fresh = true;
    }

    pub fn kit(&self) -> Option<&Arc<Kit>> {
        self.kit.as_ref()
    }

    /// Deja un kit (o ninguno) para cuando callen las voces del actual. Devuelve el que esperaba, si lo había, para liberarlo
    /// fuera del audio.
    pub fn set_kit(&mut self, kit: impl Into<Option<Arc<Kit>>>) -> Option<Arc<Kit>> {
        self.voices.iter_mut().for_each(|v| v.killing = true);
        self.peek = None;
        self.next.replace(kit.into()).flatten()
    }

    /// Cambia al kit que espera si ya no suena nada. Devuelve el viejo, para liberarlo fuera del audio.
    pub fn swap(&mut self) -> Option<Arc<Kit>> {
        if self.voices.iter().any(|v| v.on) {
            return None;
        }
        let next = self.next.take()?;
        std::mem::replace(&mut self.kit, next)
    }

    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Nota con velocity de 1 a 127, en el principio del próximo `render`.
    pub fn note_on(&mut self, note: u8, velocity: u8, m: &Macros) {
        let Some(kit) = self.kit.clone() else { return };
        let Some(pad) = kit.pad_for_note(note) else { return };
        if self.next.is_some() {
            return; // está entrando otro kit
        }
        self.play(&kit, pad, velocity, m);
    }

    fn play(&mut self, kit: &Kit, pad: usize, velocity: u8, m: &Macros) {
        let spread = m.humanize_steps();
        let v = velocity as f32 + (self.random() * 2.0 - 1.0) * spread;
        let v = (v.round() as i32).clamp(1, 127) as u8;
        if let Some(turn) = kit.pads[pad].next_turn(v) {
            // como el «Vel › Vol» del Sampler
            self.start(kit, pad, turn.layer, turn.gain * kit.pads[pad].trim[v as usize] * (1.0 - m.dynamics * (1.0 - v as f32 / 127.0)), m);
        }
    }

    fn start(&mut self, kit: &Kit, pad: usize, layer: usize, gain: f32, m: &Macros) {
        let l = &kit.pads[pad].layers[layer];
        // el ataque cae justo en la latencia, a cualquier velocidad de lectura
        let pos = l.attack as f64 - self.latency as f64 * self.rate(kit, pad, m);
        // con todas ocupadas, la más vieja se apaga
        let alive = |v: &Voice| v.on && !v.killing;
        if self.voices.iter().filter(|v| alive(v)).count() >= VOICES
            && let Some(old) = self.voices.iter_mut().filter(|v| alive(v)).min_by_key(|v| v.age)
        {
            old.killing = true;
        }
        // y si ni así hay sitio (más de 16 en 5 ms), la que más se ha apagado ya
        let i = self.voices.iter().position(|v| !v.on).unwrap_or_else(|| (0..SLOTS).min_by(|&a, &b| self.voices[a].kill.total_cmp(&self.voices[b].kill)).unwrap_or(0));
        self.clock += 1;
        self.voices[i] = Voice { on: true, pad, layer, pos, gain, env: 1.0, kill: 1.0, killing: false, age: self.clock };
    }

    fn rate(&self, kit: &Kit, pad: usize, m: &Macros) -> f64 {
        let semis = (m.tune + kit.pads[pad].tune.get()) as f64;
        let base = kit.sample_rate as f64 / self.sr;
        if semis == 0.0 { base } else { base * 2f64.powf(semis / 12.0) }
    }

    /// Suma nada: escribe en `l` y `r` lo que suena.
    pub fn render(&mut self, l: &mut [f32], r: &mut [f32], m: &Macros) {
        let asked = self.monitor.audition.load(Ordering::Relaxed);
        if asked != self.audition {
            self.audition = asked;
            let (pad, velocity, layer) = ((asked >> 20 & 0x7ff) as usize, (asked >> 12 & 0x7f) as u8, (asked & 0xfff) as usize);
            if let Some(kit) = self.kit.clone()
                && self.next.is_none()
                && kit.pads.get(pad).is_some_and(|p| layer < p.layers.len())
            {
                if velocity > 0 {
                    self.play(&kit, pad, velocity, m);
                } else {
                    self.start(&kit, pad, layer, 1.0, m);
                }
            }
        }
        let asked = self.monitor.peek.load(Ordering::Relaxed);
        if asked != self.peek_word {
            self.peek_word = asked;
            let len = ((asked >> 40 & 0xffff) as f64 / 1000.0 * self.sr) as usize;
            self.peek = self.next.is_none().then_some(Peek { from: (asked & 0xff_ffff_ffff) as f64, done: 0, len });
        }
        let n = l.len();
        let mut peak = [0.0f32; 2];
        for a in (0..n).step_by(CHUNK) {
            let b = (a + CHUNK).min(n);
            self.chunk(&mut l[a..b], &mut r[a..b], m);
            self.hear_take(&mut l[a..b], &mut r[a..b], m);
            for (p, ch) in peak.iter_mut().zip([&l[a..b], &r[a..b]]) {
                *p = ch.iter().fold(*p, |m, v| m.max(v.abs()));
            }
        }
        self.publish(n, peak);
    }

    fn chunk(&mut self, l: &mut [f32], r: &mut [f32], m: &Macros) {
        let n = l.len();
        for b in &mut self.bus {
            b[0][..n].fill(0.0);
            b[1][..n].fill(0.0);
        }
        if let Some(kit) = self.kit.clone() {
            for i in 0..SLOTS {
                if self.voices[i].on {
                    self.voice(i, &kit, n, m);
                }
            }
        }
        // macros sobre los buses
        let k = 1.0 - (-(n as f32) / (SMOOTH_S * self.sr as f32)).exp();
        let (close_db, oh_db) = m.distance_db();
        let want = [m.close * db_to_gain(close_db), m.overhead * db_to_gain(oh_db), m.room, m.smash, m.width, db_to_gain(m.output_db + HEADROOM_DB)];
        if std::mem::take(&mut self.fresh) {
            self.smooth.iter_mut().zip(want).for_each(|(s, w)| s.v = w);
        }
        let mut g = [(0.0, 0.0); 6];
        for (g, (s, w)) in g.iter_mut().zip(self.smooth.iter_mut().zip(want)) {
            *g = s.step(w, k);
        }
        {
            let [rl, rr] = &mut self.bus[2];
            // el umbral se mide con el mismo margen que en el Drum Rack
            let h = db_to_gain(HEADROOM_DB);
            if g[3].0 > 0.0 || g[3].1 > 0.0 {
                rl[..n].iter_mut().chain(&mut rr[..n]).for_each(|v| *v *= h);
                self.smash.process(&mut rl[..n], &mut rr[..n], g[3].0, g[3].1);
                rl[..n].iter_mut().chain(&mut rr[..n]).for_each(|v| *v /= h);
            } else {
                self.smash.reset();
            }
        }
        let inv = 1.0 / n as f32;
        for i in 0..n {
            let t = (i + 1) as f32 * inv;
            let at = |k: usize| g[k].0 + (g[k].1 - g[k].0) * t;
            let (mut x, mut y) = (self.bus[0][0][i] * at(0), self.bus[0][1][i] * at(0));
            let w = at(4);
            let wl = self.bus[1][0][i] * at(1) + self.bus[2][0][i] * at(2);
            let wr = self.bus[1][1][i] * at(1) + self.bus[2][1][i] * at(2);
            if w == 1.0 {
                x += wl;
                y += wr;
            } else {
                let (mid, side) = ((wl + wr) * 0.5, (wl - wr) * 0.5 * w);
                x += mid + side;
                y += mid - side;
            }
            l[i] = x * at(5);
            r[i] = y * at(5);
        }
    }

    /// Suma el trozo de la toma de `Monitor::peek`. No pasa por las macros: es lo que se grabó.
    fn hear_take(&mut self, l: &mut [f32], r: &mut [f32], m: &Macros) {
        let (Some(p), Some(kit)) = (&mut self.peek, &self.kit) else { return };
        let rate = kit.sample_rate as f64 / self.sr;
        let g = db_to_gain(m.output_db - 6.0) / 32768.0;
        let fade = (0.01 * self.sr) as f32;
        let at = |i: usize, c: usize| kit.mix.get(i).map_or(0.0, |s| s[c] as f32);
        for (l, r) in l.iter_mut().zip(r) {
            if p.done >= p.len {
                break;
            }
            let pos = p.from + p.done as f64 * rate;
            let (i, f) = (pos as usize, pos.fract() as f32);
            let g = g * ((p.len - p.done) as f32 / fade).min(1.0) * ((p.done + 1) as f32 / 32.0).min(1.0);
            *l += (at(i, 0) * (1.0 - f) + at(i + 1, 0) * f) * g;
            *r += (at(i, 1) * (1.0 - f) + at(i + 1, 1) * f) * g;
            p.done += 1;
        }
        if p.done >= p.len {
            self.peek = None;
        }
    }

    fn voice(&mut self, i: usize, kit: &Kit, n: usize, m: &Macros) {
        let rate = self.rate(kit, self.voices[i].pad, m);
        let v = &mut self.voices[i];
        let pad = &kit.pads[v.pad];
        let layer = &pad.layers[v.layer];
        let level = v.gain * db_to_gain(pad.level_db.get());
        // lo que multiplica a cada muestra: Cola y el apagado rápido
        let fall = m.decay_seconds().map_or(1.0, |t| (-6.907_755 / (t * self.sr as f32)).exp());
        let drop = if v.killing { 1.0 / (KILL_S * self.sr as f32) } else { 0.0 };
        let mut amp = [0.0f32; CHUNK];
        for (j, a) in amp[..n].iter_mut().enumerate() {
            *a = v.env * v.kill;
            // la cola empieza en el ataque, no en los 3 ms de antes
            // (con holgura: el redondeo no puede adelantarla una muestra según el bloque)
            if v.pos + j as f64 * rate >= layer.attack as f64 - 1e-6 {
                v.env *= fall;
            }
            v.kill = (v.kill - drop).max(0.0);
        }
        let exact = rate == 1.0 && v.pos.fract() == 0.0;
        let mut kernels = [[0.0f32; sinc::TAPS]; CHUNK];
        let mut whole = [0isize; CHUNK];
        if !exact {
            for j in 0..n {
                let p = v.pos + j as f64 * rate;
                let f = p.floor();
                whole[j] = f as isize;
                kernels[j] = self.sinc.kernel(rate, p - f);
            }
        }
        for (k, mic) in pad.mics.iter().enumerate() {
            let g = level * mic.gain();
            if g == 0.0 {
                continue;
            }
            let bus = &mut self.bus[match mic.role {
                Role::Close => 0,
                Role::Overhead => 1,
                Role::Room => 2,
            }];
            let mut mono = [0.0f32; CHUNK];
            for c in 0..mic.channels {
                let x = layer.channel(k, c);
                if exact {
                    let p = v.pos as isize;
                    for (j, o) in mono[..n].iter_mut().enumerate() {
                        *o = x.get((p + j as isize) as usize).copied().unwrap_or(0.0);
                    }
                } else {
                    for j in 0..n {
                        mono[j] = sinc::read(x, whole[j], &kernels[j]);
                    }
                }
                let outs = if mic.channels == 1 { 0..2 } else { c..c + 1 };
                for o in outs {
                    for j in 0..n {
                        bus[o][j] += mono[j] * amp[j] * g;
                    }
                }
            }
        }
        v.pos += n as f64 * rate;
        if v.pos >= layer.frames as f64 || v.kill <= 0.0 || v.env < 1e-5 {
            v.on = false;
        }
    }

    fn publish(&mut self, n: usize, peak: [f32; 2]) {
        let m = &self.monitor;
        let at = self.peek.zip(self.kit.as_ref()).map_or(0, |(p, k)| (p.from + p.done as f64 * k.sample_rate as f64 / self.sr) as u64 + 1);
        m.peeking.store(at, Ordering::Relaxed);
        let mut count = 0;
        for (slot, v) in m.voices.iter().zip(&self.voices) {
            // las que se están apagando ya no cuentan
            let word = match (&self.kit, v.on && !v.killing) {
                (Some(kit), true) => {
                    count += 1;
                    let l = &kit.pads[v.pad].layers[v.layer];
                    let at = kit.pads[v.pad].hits[l.hit].start + v.pos.max(0.0) as usize;
                    1 << 63 | (v.pad as u64) << 52 | (v.layer as u64) << 40 | at as u64
                }
                _ => 0,
            };
            slot.store(word, Ordering::Relaxed);
        }
        m.count.store(count, Ordering::Relaxed);
        m.smash_db.set(self.smash.reduction_db());
        // el pico cae 24 dB por segundo
        let fall = db_to_gain(-24.0 * n as f32 / self.sr as f32);
        for (slot, p) in m.peak.iter().zip(peak) {
            slot.set(p.max(slot.get() * fall));
        }
    }
}

/// Muestras entre la nota y el ataque, a la frecuencia del host.
pub fn latency(sr: f64) -> usize {
    (PREROLL_S * sr) as usize
}

/// Pico en dBFS.
pub fn peak_db(m: &Monitor) -> f32 {
    gain_to_db(m.peak[0].get().max(m.peak[1].get()))
}
