//! De la carpeta al kit en memoria: leer, detectar, planificar, cortar y normalizar.
//!
//! - Todos los micros de un golpe empiezan y acaban en la misma muestra. La cola termina donde el micro que más suena
//!   (normalmente el room) cae `sil_db`.
//! - Una sola ganancia por pieza para todos sus micros: se conservan el balance y la dinámica.
//! - Lo mono duplicado (L = R, lo típico de un micro cercano) se queda en mono.

use crate::audio::{self, Depth};
use crate::config::{KitConfig, PadConfig, PadConfigs, Tuning};
use crate::detect::{self, Hit, Status};
use crate::session::{self, Role, Session};
use crate::{Result, db_to_gain, fit, notes, plan, velocity};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering};

const FADE_IN_S: f64 = 0.001;
const FADE_OUT_S: f64 = 0.015;
const TAIL_PAD_S: f64 = 0.010;
const MIN_CUT_S: f64 = 0.05;
const TARGET_DB: f32 = -0.3;
/// Hasta aquí, las pistas se quedan en memoria entre detectar y cortar; si ocupan más, se leen dos veces.
const CACHE_BYTES: usize = 1 << 30;

/// f32 atómico: ajustes que la ventana cambia mientras el audio los lee.
#[derive(Default)]
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn new(v: f32) -> Self {
        AtomicF32(AtomicU32::new(v.to_bits()))
    }
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Ordering::Relaxed);
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

/// Un micro de un pad.
pub struct Mic {
    pub name: String,
    pub role: Role,
    /// Archivo del que sale.
    pub file: String,
    /// 1 si la pista era mono o mono duplicado.
    pub channels: usize,
    pub depth: Depth,
    pub gain_db: AtomicF32,
    pub muted: AtomicBool,
}

impl Mic {
    pub fn gain(&self) -> f32 {
        if self.muted.load(Ordering::Relaxed) { 0.0 } else { db_to_gain(self.gain_db.get()) }
    }
}

/// Cuántos golpes se turnan como mucho en una velocity.
pub const TURNS: usize = 4;
/// Lo que puede distar del de su velocity uno que no cabía: dB, y parte del rango (con un rango estrecho, 1 dB es medio teclado).
const TWIN_DB: f64 = 1.0;
const TWIN_RANGE: f64 = 0.05;

/// Uno de los golpes que se turnan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub layer: usize,
    /// Lo que lo deja al nivel del primero.
    pub gain: f32,
}

/// Unas velocities y los golpes que las tocan: el suyo y, si se alterna, los que caían en la misma y no
/// cabían. Un golpe está en un solo sitio: el que ya tiene su velocity no se turna en la de otro.
pub struct Slot {
    pub zone: (u8, u8),
    pub velocity: u8,
    pub turns: Vec<Turn>,
    /// A cuál le toca.
    next: AtomicUsize,
}

/// Un golpe cortado: el sample de cada micro, todos del mismo largo.
pub struct Layer {
    /// Índice en `Pad::hits`.
    pub hit: usize,
    pub velocity: u8,
    /// Velocities que lo disparan.
    pub zone: (u8, u8),
    pub frames: usize,
    /// Muestra del sample en la que cae el ataque.
    pub attack: usize,
    /// Por micro (en el orden de `Pad::mics`), los canales uno detrás de otro.
    pub audio: Vec<Vec<f32>>,
}

impl Layer {
    pub fn channel(&self, mic: usize, ch: usize) -> &[f32] {
        &self.audio[mic][ch * self.frames..(ch + 1) * self.frames]
    }
}

pub struct Pad {
    pub name: String,
    pub note: AtomicU8,
    pub level_db: AtomicF32,
    /// Semitonos.
    pub tune: AtomicF32,
    pub mics: Vec<Mic>,
    /// Todos los golpes encontrados en sus micros, en orden (también los que no están en el kit).
    pub hits: Vec<Hit>,
    /// Todos los golpes del kit, de flojo a fuerte.
    pub layers: Vec<Layer>,
    /// Las velocities, de 1 a 127, repartidas.
    pub slots: Vec<Slot>,
    /// Sitio (`slots`) de cada velocity.
    map: [u8; 128],
    /// Ganancia de cada velocity sobre su sample: 1, salvo si se interpola entre golpes.
    pub trim: [f32; 128],
    /// Los ajustes con los que se cortó (en automático, ya con sus cifras).
    pub tuning: Tuning,
    /// Pico cada `detect::hop` muestras de la toma, en sus micros cercanos (1 = lo más fuerte).
    pub env: Vec<f32>,
}

impl Pad {
    pub fn layer_for(&self, velocity: u8) -> Option<usize> {
        self.slot_for(velocity).map(|s| self.slots[s].turns[0].layer)
    }

    pub fn slot_for(&self, velocity: u8) -> Option<usize> {
        (!self.slots.is_empty()).then(|| self.map[velocity.clamp(1, 127) as usize] as usize)
    }

    /// El sitio de una capa.
    pub fn slot_of(&self, layer: usize) -> usize {
        self.map[self.layers[layer].velocity as usize] as usize
    }

    /// A quién le toca sonar con esa velocity. Lo llama el audio: ni reserva ni espera.
    pub fn next_turn(&self, velocity: u8) -> Option<Turn> {
        let s = &self.slots[self.slot_for(velocity)?];
        let n = s.turns.len();
        let k = s.next.load(Ordering::Relaxed) % n;
        s.next.store((k + 1) % n, Ordering::Relaxed);
        Some(s.turns[k])
    }

    /// Vuelve a empezar los turnos: dos renders iguales suenan igual.
    pub fn restart_turns(&self) {
        self.slots.iter().for_each(|s| s.next.store(0, Ordering::Relaxed));
    }

    pub fn count(&self, s: Status) -> usize {
        self.hits.iter().filter(|h| h.status == s).count()
    }

    pub fn config(&self) -> PadConfig {
        PadConfig {
            note: Some(self.note.load(Ordering::Relaxed)),
            level_db: self.level_db.get(),
            tune: self.tune.get(),
            mics: self.mics.iter().map(|m| (m.name.clone(), (m.gain_db.get(), m.muted.load(Ordering::Relaxed)))).collect(),
        }
    }
}

pub struct Kit {
    pub name: String,
    pub folder: PathBuf,
    pub config: KitConfig,
    pub sample_rate: u32,
    /// Largo de la toma.
    pub frames: usize,
    pub tracks: usize,
    /// Sus archivos (`Session::files`).
    pub files: Vec<(String, usize)>,
    /// Por su nota de fábrica.
    pub pads: Vec<Pad>,
    /// Golpes en overheads y room que no son de ninguna pieza (platos…).
    pub foreign: Vec<usize>,
    pub warnings: Vec<String>,
    /// La toma entera, con todas las pistas sumadas: para oír lo que no está en el kit.
    pub mix: Vec<[i16; 2]>,
    /// Memoria de los samples y de `mix`.
    pub bytes: usize,
}

impl Kit {
    /// Pone notas, niveles y micros guardados.
    pub fn apply(&self, pads: &PadConfigs) {
        let names: Vec<String> = self.pads.iter().map(|p| p.name.clone()).collect();
        let chosen: BTreeMap<String, u8> = pads.iter().filter_map(|(k, v)| v.note.map(|n| (k.clone(), n))).collect();
        let notes = notes::assign(&names, &chosen);
        for pad in &self.pads {
            pad.note.store(notes[&pad.name], Ordering::Relaxed);
            let Some(c) = pads.get(&pad.name) else { continue };
            pad.level_db.set(c.level_db);
            pad.tune.set(c.tune);
            for m in &pad.mics {
                if let Some(&(g, mute)) = c.mics.get(&m.name) {
                    m.gain_db.set(g);
                    m.muted.store(mute, Ordering::Relaxed);
                }
            }
        }
    }

    pub fn pad_configs(&self) -> PadConfigs {
        self.pads.iter().map(|p| (p.name.clone(), p.config())).collect()
    }

    pub fn pad_for_note(&self, note: u8) -> Option<usize> {
        self.pads.iter().position(|p| p.note.load(Ordering::Relaxed) == note)
    }
}

const GENERIC: [&str; 13] =
    ["pre_samples", "presamples", "samples", "stems", "audio", "wav", "wavs", "bounce", "bounces", "export", "exports", "multitrack", "pistas"];

/// El nombre de la carpeta, o el de la de encima si se llama «stems», «pistas»…
pub fn kit_name(folder: &Path) -> String {
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    let own = name(folder).unwrap_or_else(|| "kit".into());
    if GENERIC.contains(&own.to_lowercase().as_str()) { folder.parent().and_then(name).unwrap_or(own) } else { own }
}

/// En qué anda la construcción (para enseñarlo) y de 0 a 1 cuánto lleva.
pub type Progress<'a> = &'a (dyn Fn(&str, f32) + Sync);

/// Aplica `f` a cada elemento en unos pocos hilos (el disco y la memoria no dan para más) y devuelve en orden.
fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> Result<R> + Sync) -> Result<Vec<R>> {
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<Result<R>>>> = Mutex::new((0..items.len()).map(|_| None).collect());
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).min(6).min(items.len().max(1));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    let r = f(item);
                    out.lock().unwrap()[i] = Some(r);
                }
            });
        }
    });
    out.into_inner().unwrap().into_iter().map(|r| r.unwrap_or_else(|| Err("se ha interrumpido la lectura".into()))).collect()
}

/// Una pista tras la primera lectura.
struct Heard {
    channels: usize,
    /// |x| con el pico en 1.
    sig: Vec<f32>,
    audio: Option<Vec<Vec<f32>>>,
}

fn load(path: &Path, frames: usize) -> Result<Vec<Vec<f32>>> {
    let mut ch = audio::read(path, frames)?;
    if audio::is_dual_mono(&ch) {
        ch.truncate(1);
    }
    ch.truncate(2); // de un archivo con más de dos canales, los dos primeros
    Ok(ch)
}

pub fn build(config: &KitConfig, progress: Progress) -> Result<Kit> {
    let folder = PathBuf::from(&config.folder);
    progress("Leyendo las pistas", 0.0);
    let session = session::scan(&folder)?;
    let t = &config.tuning;
    let pieces = session.pieces();
    let mut tunings: Vec<Tuning> = pieces.iter().map(|p| config.tuning_for(p).clone()).collect();
    let sr = session.sample_rate as f64;
    let size: usize = session.tracks.iter().map(|x| session.frames * x.info.channels.min(2) * 4).sum();
    let keep = size <= CACHE_BYTES;
    let done = AtomicUsize::new(0);
    let total = session.tracks.len() as f32;
    let mut heard = parallel(&session.tracks, |x| {
        let ch = load(&x.path, session.frames)?;
        let sig = detect::rectified(&ch);
        let k = done.fetch_add(1, Ordering::Relaxed) + 1;
        progress("Leyendo las pistas", 0.6 * k as f32 / total);
        Ok(Heard { channels: ch.len(), sig, audio: keep.then_some(ch) })
    })?;

    progress("Buscando golpes", 0.62);
    let sigs: Vec<Vec<f32>> = pieces
        .iter()
        .map(|p| {
            let mics = session.close_mics(p);
            let mut s = std::mem::take(&mut heard[mics[0]].sig);
            for &m in &mics[1..] {
                for (a, b) in s.iter_mut().zip(std::mem::take(&mut heard[m].sig)) {
                    *a = a.max(b);
                }
            }
            s
        })
        .collect();
    let list = |m: &BTreeMap<String, Vec<usize>>, p: &String| m.get(p).cloned().unwrap_or_default();
    let included: Vec<Vec<usize>> = pieces.iter().map(|p| list(&config.included, p)).collect();
    let mut hits = detect::detect(&sigs, sr, &tunings.iter().collect::<Vec<_>>(), &included.iter().map(|v| &v[..]).collect::<Vec<_>>());
    let mut known: Vec<usize> = hits.iter().flatten().filter(|h| h.event).map(|h| h.onset).collect();
    known.sort();
    let mut foreign = Vec::new();
    if t.foreign {
        for i in session.shared() {
            foreign.extend(detect::foreign_onsets(&heard[i].sig, &known, sr));
        }
        foreign.sort();
        foreign.dedup();
    }
    heard.iter_mut().for_each(|h| h.sig = Vec::new());
    let envs: Vec<Vec<f32>> = sigs.iter().map(|s| detect::hop_peaks(s, sr)).collect();
    drop(sigs);
    let events = plan::events(hits.iter().flatten(), &foreign);
    for ((p, hs), t) in pieces.iter().zip(&mut hits).zip(&mut tunings) {
        let excluded = list(&config.excluded, p);
        *t = fit::resolve(hs, t, &excluded, &events, sr, session.frames);
        plan::slices(hs, &events, sr, session.frames, t);
        choose_layers(hs, &excluded, sr, t);
    }
    if hits.iter().flatten().all(|h| h.status != Status::Used) {
        return Err("no queda ningún golpe que se pueda usar: baja «Separación» o sube «Sensibilidad» en Ajustes".into());
    }

    // cortar: cada pista, de una vez, para todas las piezas que la usan
    progress("Cortando", 0.7);
    let uses: Vec<Vec<usize>> = pieces.iter().map(|p| session.mics_for(p)).collect();
    let done = AtomicUsize::new(0);
    let heard_ref = &heard;
    // por pista: (pieza, [golpe → canales]); los golpes, en el orden de velocity
    type Cuts = Vec<(usize, Vec<Vec<Vec<f32>>>)>;
    let order: Vec<Vec<usize>> = hits
        .iter()
        .map(|hs| {
            let mut o: Vec<usize> = (0..hs.len()).filter(|&i| hs[i].status == Status::Used).collect();
            // en la misma velocity, el último es el que manda
            o.sort_by_key(|&i| (hs[i].velocity, !hs[i].alternate));
            o
        })
        .collect();
    let ids: Vec<usize> = (0..session.tracks.len()).collect();
    let sum = Mutex::new(vec![[0.0f32; 2]; session.frames]);
    let cuts: Vec<Cuts> = parallel(&ids, |&i| {
        let again;
        let ch = match &heard_ref[i].audio {
            Some(a) => a,
            None => {
                again = load(&session.tracks[i].path, session.frames)?;
                &again
            }
        };
        {
            let (l, r) = (&ch[0], &ch[ch.len() - 1]);
            let mut sum = sum.lock().unwrap_or_else(|e| e.into_inner());
            for ((s, l), r) in sum.iter_mut().zip(l).zip(r) {
                *s = [s[0] + l, s[1] + r];
            }
        }
        let mut out = Vec::new();
        for (p, u) in uses.iter().enumerate() {
            if u.contains(&i) {
                let segs = order[p].iter().map(|&h| ch.iter().map(|c| c[hits[p][h].start..hits[p][h].end].to_vec()).collect()).collect();
                out.push((p, segs));
            }
        }
        let k = done.fetch_add(1, Ordering::Relaxed) + 1;
        progress("Cortando", 0.7 + 0.25 * k as f32 / total);
        Ok(out)
    })?;
    let channels: Vec<usize> = heard.iter().map(|h| h.channels).collect();
    drop(heard);

    let mut by_piece: Vec<BTreeMap<usize, Vec<Vec<Vec<f32>>>>> = pieces.iter().map(|_| BTreeMap::new()).collect();
    for (i, c) in cuts.into_iter().enumerate() {
        for (p, segs) in c {
            by_piece[p].insert(i, segs);
        }
    }
    let mut pads = Vec::new();
    for (p, env) in envs.into_iter().enumerate() {
        let segs: Vec<Vec<Vec<Vec<f32>>>> = uses[p].iter().map(|i| by_piece[p].remove(i).unwrap_or_default()).collect();
        pads.push(make_pad(&session, &pieces[p], &uses[p], &channels, std::mem::take(&mut hits[p]), &order[p], segs, env, sr, &tunings[p]));
    }
    let sum = sum.into_inner().unwrap_or_else(|e| e.into_inner());
    let top = sum.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-9);
    let mix: Vec<[i16; 2]> = sum.iter().map(|s| s.map(|v| (v / top * 32767.0) as i16)).collect();
    drop(sum);
    let bytes: usize = pads.iter().flat_map(|p| &p.layers).flat_map(|l| &l.audio).map(|a| a.len() * 4).sum();
    let mut kit = Kit {
        name: kit_name(&folder),
        folder,
        config: config.clone(),
        sample_rate: session.sample_rate,
        frames: session.frames,
        tracks: session.tracks.len(),
        files: session.files(),
        pads,
        foreign,
        warnings: session.warnings,
        bytes: bytes + mix.len() * 4,
        mix,
    };
    kit.apply(&PadConfigs::new());
    // de grave a agudo, como en el teclado
    kit.pads.sort_by_key(|p| p.note.load(Ordering::Relaxed));
    progress("Listo", 1.0);
    Ok(kit)
}

/// Quita los golpes marcados a mano y reparte los demás en velocities.
pub(crate) fn choose_layers(hits: &mut [Hit], excluded: &[usize], sr: f64, t: &Tuning) {
    // con otra sensibilidad el ataque puede caer unas muestras más allá
    let near = (0.005 * sr) as usize;
    for h in hits.iter_mut().filter(|h| h.status == Status::Used) {
        if !h.forced && excluded.iter().any(|&e| e.abs_diff(h.onset) <= near) {
            h.status = Status::Excluded;
        }
    }
    let used: Vec<usize> = (0..hits.len()).filter(|&i| hits[i].status == Status::Used).collect();
    let levels: Vec<f64> = used.iter().map(|&i| hits[i].level_db).collect();
    let must: Vec<bool> = used.iter().map(|&i| hits[i].forced).collect();
    for (&i, v) in used.iter().zip(velocity::assign(&levels, &must, t.vel_mode, t.vel_range_db as f64, t.max_layers)) {
        hits[i].velocity = v;
        if v.is_none() {
            hits[i].status = Status::Spare;
        }
    }
    if t.alternate {
        // los que no caben, con el de nivel más parecido que tenga turnos libres
        let mains: Vec<usize> = used.iter().copied().filter(|&i| hits[i].status == Status::Used).collect();
        let limit = TWIN_DB.min(TWIN_RANGE * t.vel_range_db as f64);
        let mut taken = vec![1; mains.len()];
        let spare: Vec<usize> = used.iter().copied().filter(|&i| hits[i].velocity.is_none()).collect();
        for i in spare {
            let far = |k: usize| (hits[mains[k]].level_db - hits[i].level_db).abs();
            if let Some(k) = (0..mains.len()).filter(|&k| taken[k] < TURNS && far(k) <= limit).min_by(|&a, &b| far(a).total_cmp(&far(b))) {
                taken[k] += 1;
                (hits[i].status, hits[i].velocity, hits[i].alternate) = (Status::Used, hits[mains[k]].velocity, true);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn make_pad(session: &Session, name: &str, mics: &[usize], channels: &[usize], hits: Vec<Hit>, order: &[usize], mut segs: Vec<Vec<Vec<Vec<f32>>>>, env: Vec<f32>, sr: f64, t: &Tuning) -> Pad {
    let peak_of = |s: &[f32]| s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let sil = db_to_gain(t.sil_db);
    // largo de cada golpe: donde calla el micro que más dura
    let tail = |ch: &[Vec<f32>]| -> usize {
        let thr = ch.iter().map(|c| peak_of(c)).fold(0.0, f32::max) * sil;
        let last = ch.iter().filter_map(|c| c.iter().rposition(|v| v.abs() >= thr && *v != 0.0)).max();
        last.map_or(0, |l| l + 1 + (TAIL_PAD_S * sr) as usize)
    };
    let frames: Vec<usize> = (0..order.len())
        .map(|k| {
            let whole = segs[0][k][0].len();
            let n = segs.iter().map(|m| tail(&m[k])).max().unwrap_or(0);
            n.min(whole).max(((MIN_CUT_S * sr) as usize).min(whole))
        })
        .collect();
    let top = segs.iter().flat_map(|m| m.iter().zip(&frames)).flat_map(|(ch, &n)| ch.iter().map(move |c| peak_of(&c[..n]))).fold(0.0, f32::max);
    let gain = if top > 0.0 { db_to_gain(TARGET_DB) / top } else { 1.0 };

    // los que mandan en su velocity (capa, golpe); los demás se turnan con ellos
    let mains: Vec<(usize, usize)> = order.iter().copied().enumerate().filter(|(_, h)| !hits[*h].alternate).collect();
    let vs: Vec<u8> = mains.iter().map(|&(_, h)| hits[h].velocity.unwrap_or(1)).collect();
    let zones = velocity::zones(&vs);
    let mut map = [0u8; 128];
    let trim = if t.interpolate {
        let points: Vec<(u8, f64)> = mains.iter().zip(&vs).map(|(&(_, h), &v)| (v, hits[h].level_db)).collect();
        velocity::between(&points, &zones, t.vel_range_db as f64).map(db_to_gain)
    } else {
        [1.0; 128]
    };
    let slots: Vec<Slot> = mains
        .iter()
        .enumerate()
        .map(|(s, &(k, h))| {
            for v in zones[s].0..=zones[s].1 {
                map[v as usize] = s as u8;
            }
            let mut turns = vec![k];
            if t.alternate {
                turns.extend((0..order.len()).filter(|&j| hits[order[j]].alternate && hits[order[j]].velocity == Some(vs[s])));
            }
            let turns = turns.into_iter().map(|j| Turn { layer: j, gain: if j == k { 1.0 } else { db_to_gain((hits[h].level_db - hits[order[j]].level_db) as f32) } }).collect();
            Slot { zone: zones[s], velocity: vs[s], turns, next: AtomicUsize::new(0) }
        })
        .collect();
    let layers: Vec<Layer> = order
        .iter()
        .enumerate()
        .map(|(k, &h)| {
            let n = frames[k];
            let audio = segs
                .iter_mut()
                .map(|m| {
                    let mut out = Vec::with_capacity(n * m[k].len());
                    for mut c in std::mem::take(&mut m[k]) {
                        c.truncate(n);
                        c.iter_mut().for_each(|v| *v *= gain);
                        fades(&mut c, sr);
                        out.extend_from_slice(&c);
                    }
                    out
                })
                .collect();
            let velocity = hits[h].velocity.unwrap_or(1);
            Layer { hit: h, velocity, zone: slots[map[velocity as usize] as usize].zone, frames: n, attack: hits[h].onset - hits[h].start, audio }
        })
        .collect();
    let mics = mics
        .iter()
        .map(|&i| {
            let x = &session.tracks[i];
            Mic {
                name: x.mic.clone(),
                role: x.role,
                file: x.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                channels: channels[i],
                depth: x.info.depth,
                gain_db: AtomicF32::new(0.0),
                muted: AtomicBool::new(false),
            }
        })
        .collect();
    Pad { name: name.to_owned(), note: AtomicU8::new(0), level_db: AtomicF32::new(0.0), tune: AtomicF32::new(0.0), mics, hits, layers, slots, map, trim, tuning: t.clone(), env }
}

fn fades(x: &mut [f32], sr: f64) {
    use std::f64::consts::PI;
    let n = x.len();
    let len = |s: f64| ((s * sr) as usize).max(1).min(n);
    let (fi, fo) = (len(FADE_IN_S), len(FADE_OUT_S));
    let at = |i: usize, m: usize| if m > 1 { PI * i as f64 / (m - 1) as f64 } else { 0.0 };
    for (i, v) in x[..fi].iter_mut().enumerate() {
        *v *= (0.5 - 0.5 * at(i, fi).cos()) as f32;
    }
    for (i, v) in x[n - fo..].iter_mut().enumerate() {
        *v *= (0.5 + 0.5 * at(i, fo).cos()) as f32;
    }
}
