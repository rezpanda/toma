//! Del kit en memoria a la User Library: los samples, el Drum Rack y un informe.

use crate::ableton::{check, live, rack, templates, xml};
use crate::audio::write_wav;
use crate::engine::Macros;
use crate::kit::Kit;
use crate::{Result, db_to_gain, detect::Status};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::UNIX_EPOCH;

/// Marca de las carpetas de samples que crea auto_sample.
const MARKER: &str = ".auto_sample";

/// Dónde va: la User Library de Live o, para las pruebas, otra carpeta.
pub fn paths(name: &str, out: Option<&Path>) -> (PathBuf, PathBuf, Option<PathBuf>) {
    match out {
        Some(o) => (o.join(name).join(format!("{name}.adg")), o.join(name).join("Samples"), None),
        None => {
            let lib = live::user_library();
            (lib.join("Presets/Instruments/Drum Rack").join(format!("{name}.adg")), lib.join("Samples/auto_sample").join(name), Some(lib))
        }
    }
}

/// Lo que se está escribiendo: si no se termina, se borra.
struct Draft {
    adg: PathBuf,
    samples: PathBuf,
    done: bool,
}

impl Draft {
    /// El primer nombre libre: «kit», «kit 2», «kit 3»… Un set de Live puede estar usando los samples de los anteriores, así que
    /// no se tocan.
    fn new(name: &str, out: Option<&Path>) -> Result<(Draft, Option<PathBuf>)> {
        let fail = |e: std::io::Error| format!("no puedo escribir el kit: {e}");
        for n in 1.. {
            let (adg, samples, lib) = paths(&if n == 1 { name.to_owned() } else { format!("{name} {n}") }, out);
            if adg.exists() {
                continue;
            }
            if let Some(up) = samples.parent() {
                std::fs::create_dir_all(up).map_err(fail)?;
            }
            // crear la carpeta es lo que reserva el nombre
            match std::fs::create_dir(&samples) {
                Ok(()) => return Ok((Draft { adg, samples, done: false }, lib)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(fail(e)),
            }
        }
        unreachable!()
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        if !self.done {
            let _ = std::fs::remove_dir_all(&self.samples);
            let _ = std::fs::remove_file(&self.adg);
        }
    }
}

/// Crea un Drum Rack nuevo con las macros donde estén en el plugin. Devuelve el .adg.
pub fn drum_rack(kit: &Kit, m: &Macros, out: Option<&Path>, progress: &dyn Fn(f32)) -> Result<PathBuf> {
    let fail = |e: std::io::Error| format!("no puedo escribir el kit: {e}");
    let app = live::app()?;
    let tpl = templates::load(&app)?;
    let (mut draft, lib) = Draft::new(&kit.name, out)?;
    let (adg, samples) = (draft.adg.clone(), draft.samples.clone());
    std::fs::write(samples.join(MARKER), format!("auto_sample {}\n", env!("CARGO_PKG_VERSION"))).map_err(fail)?;
    // Live guarda la ruta de verdad, sin enlaces
    let samples = samples.canonicalize().map_err(fail)?;
    let lib = lib.map(|l| l.canonicalize().unwrap_or(l));

    let total: usize = kit.pads.iter().map(|p| p.mics.len() * p.layers.len()).sum();
    let mut done = 0;
    let mut pads = Vec::new();
    for pad in kit.pads.iter().filter(|p| !p.layers.is_empty()) {
        let mut chains = Vec::new();
        for (k, mic) in pad.mics.iter().enumerate() {
            let dir = samples.join(&pad.name).join(&mic.name);
            std::fs::create_dir_all(&dir).map_err(fail)?;
            let mut files = Vec::new();
            for (n, l) in pad.layers.iter().enumerate() {
                // los que se turnan comparten velocity: «v100», «v100 b», «v100 c»…
                let same = pad.layers[n + 1..].iter().take_while(|x| x.velocity == l.velocity).count() as u8;
                let turn = if same > 0 { format!(" {}", (b'a' + same) as char) } else { String::new() };
                let path = dir.join(format!("{} {} v{:03}{turn}.wav", pad.name, mic.name, l.velocity));
                let ch: Vec<&[f32]> = (0..mic.channels).map(|c| l.channel(k, c)).collect();
                write_wav(&path, &ch, kit.sample_rate, mic.depth)?;
                let meta = std::fs::metadata(&path).map_err(fail)?;
                let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
                files.push(rack::SampleFile { path, frames: l.frames, sample_rate: kit.sample_rate, size: meta.len(), modified });
                done += 1;
                progress(0.9 * done as f32 / total.max(1) as f32);
            }
            // al interpolar, el mismo sample va varias veces, cada una con el volumen de su tramo; al alternar, los que se turnan
            // comparten tramo y en el mismo orden en todos los micros: así van a la vez
            let mut zones = Vec::new();
            for s in &pad.slots {
                let (mut from, last) = s.zone;
                for v in from..=last {
                    let gain = pad.trim[v as usize];
                    if v == last || pad.trim[v as usize + 1] != gain {
                        zones.extend(s.turns.iter().map(|t| rack::Zone { file: files[t.layer].clone(), from, to: v, gain: gain * t.gain }));
                        from = v + 1;
                    }
                }
            }
            chains.push(rack::Chain { name: mic.name.clone(), role: mic.role, volume: mic.gain(), zones, alternate: pad.slots.iter().any(|s| s.turns.len() > 1) });
        }
        pads.push(rack::PadSpec {
            name: pad.name.clone(),
            note: pad.note.load(Ordering::Relaxed),
            volume: db_to_gain(pad.level_db.get()),
            tune: pad.tune.get(),
            chains,
        });
    }
    let root = rack::build(&mut pads, &tpl, lib.as_deref(), m)?;
    let mut problems = check::list_ids(&root);
    problems.extend(check::misplaced(&root, &app));
    if let Some(p) = problems.first() {
        return Err(format!("Live no cargaría este Drum Rack: {p}"));
    }
    xml::write_preset(&root, &adg)?;
    std::fs::write(samples.join("kit.json"), serde_json::to_vec_pretty(&report(kit, &adg)).unwrap_or_default()).map_err(fail)?;
    draft.done = true;
    progress(1.0);
    Ok(adg)
}

/// Cada golpe, su nivel, su velocity y por qué no está si no está.
pub fn report(kit: &Kit, adg: &Path) -> serde_json::Value {
    use serde_json::json;
    let sr = kit.sample_rate as f64;
    // con el formato y no multiplicando: redondea los empates como Python
    let secs = |n: usize| format!("{:.4}", n as f64 / sr).parse::<f64>().unwrap_or(0.0);
    let notes: serde_json::Map<_, _> = kit.pads.iter().map(|p| (p.name.clone(), json!(p.note.load(Ordering::Relaxed)))).collect();
    let hits: serde_json::Map<_, _> = kit
        .pads
        .iter()
        .map(|p| {
            let list: Vec<_> = p
                .hits
                .iter()
                .filter(|h| h.status != Status::Bleed)
                .map(|h| json!({"time_s": secs(h.onset), "level_db": (h.level_db * 100.0).round() / 100.0, "status": h.status.id(), "velocity": h.velocity}))
                .collect();
            (p.name.clone(), json!(list))
        })
        .collect();
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "kit": adg.file_stem().map(|s| s.to_string_lossy()),
        "adg": adg.display().to_string(),
        "source": kit.folder.display().to_string(),
        "samplerate": kit.sample_rate,
        "notes": notes,
        "foreign_hits_s": kit.foreign.iter().map(|&f| secs(f)).collect::<Vec<_>>(),
        "config": kit.config,
        "hits": hits,
    })
}
