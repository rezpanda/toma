//! Montar el Drum Rack.
//!
//! ```text
//! Drum Rack (10 macros)
//! └── pad «KICK» (nota 36)
//!     ├── Velocity                 ← HUMANIZE
//!     └── Instrument Rack «KICK»   (las mismas macros, conectadas a las del Drum Rack)
//!         ├── IN        Sampler → Utility
//!         ├── OVERHEAD  Sampler → Utility
//!         └── ROOM      Sampler → Glue → Utility
//! ```
//! El balance de micros de un pad son los volúmenes de sus cadenas; su nivel, el de la cadena del pad; y su afinación, la
//! nota «Play» (semitonos) y el ajuste fino del Sampler (centésimas).

use super::macros::{Device, MACROS};
use super::templates::{Part, Templates, mixer};
use super::xml::Node;
use crate::Result;
use crate::engine::Macros;
use crate::session::Role;
use std::path::{Path, PathBuf};

/// Un sample escrito en disco.
#[derive(Clone)]
pub struct SampleFile {
    pub path: PathBuf,
    pub frames: usize,
    pub sample_rate: u32,
    pub size: u64,
    pub modified: u64,
}

/// Un sample y las velocities que lo disparan.
pub struct Zone {
    pub file: SampleFile,
    pub from: u8,
    pub to: u8,
    /// Ganancia lineal, como la guarda Live.
    pub gain: f32,
}

pub struct Chain {
    pub name: String,
    pub role: Role,
    /// Ganancia lineal (Live admite hasta +6 dB).
    pub volume: f32,
    pub zones: Vec<Zone>,
    /// Las zonas que se pisan se turnan (round robin del Sampler).
    pub alternate: bool,
}

pub struct PadSpec {
    pub name: String,
    pub note: u8,
    pub volume: f32,
    /// Semitonos.
    pub tune: f32,
    pub chains: Vec<Chain>,
}

const MAX_VOLUME: f64 = 1.995_262_4;

fn set_range(n: &mut Node, path: &str, lo: i64, hi: i64) -> Result<()> {
    let r = n.child(path)?;
    for (tag, v) in [("Min", lo), ("Max", hi), ("CrossfadeMin", lo), ("CrossfadeMax", hi)] {
        r.set_value(tag, v)?;
    }
    Ok(())
}

fn setup_macros(rack: &mut Node, m: &Macros, inner: bool) -> Result<()> {
    for i in 0..16 {
        rack.set_value(&format!("MacroDisplayNames.{i}"), format!("Macro {}", i + 1))?;
    }
    for (i, mac) in MACROS.iter().enumerate().filter(|(_, x)| !(inner && x.pad_level)) {
        let v = (mac.position)(m);
        rack.set_value(&format!("MacroDisplayNames.{i}"), mac.name)?;
        rack.set_manual(&format!("MacroControls.{i}"), v)?;
        rack.set_if(&format!("MacroDefaults.{i}"), v);
    }
    rack.set_value("NumVisibleMacroControls", MACROS.len() as i64)?;
    rack.set_if("AreMacroControlsVisible", true);
    Ok(())
}

/// Conecta un dispositivo a las macros que le tocan.
fn connect(device: &mut Node, kind: Device, role: Role, m: &Macros) -> Result<()> {
    for (i, mac) in MACROS.iter().enumerate() {
        for t in mac.targets.iter().filter(|t| t.device == kind && t.roles.contains(&role)) {
            device.map_to_macro(t.param, i, t.lo, t.hi, t.value((mac.position)(m)))?;
        }
    }
    Ok(())
}

fn sample_part(tpl: &Templates, idx: usize, z: &Zone, lib: Option<&Path>) -> Result<Node> {
    let f = &z.file;
    let mut p = tpl.sample_part.clone();
    p.set("Id", idx as i64);
    let end = f.frames as i64 - 1;
    p.set_value("Name", f.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())?;
    for (path, v) in [
        ("RootKey", 60),
        ("Detune", 0),
        ("TuneScale", 100),
        ("Panorama", 0),
        ("SampleStart", 0),
        ("SampleEnd", end),
        ("SustainLoop/Start", 0),
        ("SustainLoop/End", end),
        ("SustainLoop/Mode", 0),
        ("SustainLoop/Crossfade", 0),
        ("SustainLoop/Detune", 0),
        ("ReleaseLoop/Start", 0),
        ("ReleaseLoop/End", end),
        ("ReleaseLoop/Mode", 3),
        ("ReleaseLoop/Crossfade", 0),
        ("ReleaseLoop/Detune", 0),
    ] {
        p.set_value(path, v as i64)?;
    }
    if z.gain == 1.0 { p.set_value("Volume", 1i64)? } else { p.set_value("Volume", z.gain as f64)? };
    for (path, v) in [("Link", false), ("IsActive", true), ("Solo", false), ("SampleWarpProperties/IsWarped", false)] {
        p.set_value(path, v)?;
    }
    set_range(&mut p, "KeyRange", 0, 127)?;
    set_range(&mut p, "VelocityRange", z.from as i64, z.to as i64)?;
    set_range(&mut p, "SelectorRange", 0, 127)?;

    let rel = lib.and_then(|l| f.path.strip_prefix(l).ok()).map(|r| r.display().to_string());
    let r = p.child("SampleRef")?;
    r.set_value("LastModDate", f.modified as i64)?;
    r.set_value("DefaultDuration", f.frames as i64)?;
    r.set_value("DefaultSampleRate", f.sample_rate as i64)?;
    let fr = r.child("FileRef")?;
    fr.set_value("RelativePathType", if rel.is_some() { 6i64 } else { 0 })?;
    fr.set_value("RelativePath", rel.unwrap_or_default())?;
    fr.set_value("Path", f.path.display().to_string())?;
    fr.set_value("Type", 2i64)?;
    fr.set_value("LivePackName", "")?;
    fr.set_value("LivePackId", "")?;
    fr.set_value("OriginalFileSize", f.size as i64)?;
    fr.set_value("OriginalCrc", 0i64)?;
    fr.set_if("SourceHint", "");
    Ok(p)
}

fn sampler(tpl: &Templates, c: &Chain, cents: i64, lib: Option<&Path>, m: &Macros) -> Result<Node> {
    let mut s = tpl.sampler.device.clone();
    for (path, v) in [
        ("VolumeAndPan/Volume", -12.0),
        ("VolumeAndPan/VolumeVelScale", 0.0),
        ("VolumeAndPan/Envelope/SustainLevel", 0.0),
        ("VolumeAndPan/Envelope/DecayTime", 12_000.0),
        ("VolumeAndPan/Envelope/ReleaseTime", 12_000.0),
        ("Pitch/TransposeKey", 0.0),
    ] {
        s.set_manual(path, v)?;
    }
    if cents != 0 {
        s.set_manual("Pitch/TransposeFine", cents)?;
    }
    for (k, z) in c.zones.iter().enumerate() {
        let part = sample_part(tpl, k, z, lib)?;
        s.child("Player/MultiSampleMap/SampleParts")?.kids.push(part);
    }
    if c.alternate {
        // hacia delante y sin volver a empezar, como en los presets de fábrica que lo usan
        let map = s.child("Player/MultiSampleMap")?;
        map.set_value("RoundRobin", true)?;
        map.set_value("RoundRobinMode", 0i64)?;
        map.set_value("RoundRobinResetPeriod", 0i64)?;
    }
    connect(&mut s, Device::Sampler, c.role, m)?;
    Ok(s)
}

fn utility(tpl: &Templates, role: Role, m: &Macros) -> Result<Node> {
    let mut u = tpl.utility.device.clone();
    for (path, v) in [("StereoWidth", 1i64), ("MidSideBalance", 1), ("Gain", 1), ("Balance", 0), ("ChannelMode", 1)] {
        u.set_manual(path, v)?;
    }
    for path in ["Mono", "BassMono", "PhaseInvertL", "PhaseInvertR", "Mute"] {
        u.set_manual(path, false)?;
    }
    connect(&mut u, Device::Utility, role, m)?;
    Ok(u)
}

fn glue(tpl: &Templates, m: &Macros) -> Result<Node> {
    let mut g = tpl.glue.device.clone();
    for (path, v) in [("Threshold", 0i64), ("Makeup", 0), ("DryWet", 0), ("Ratio", 2), ("Attack", 2), ("Release", 1), ("Range", 70)] {
        g.set_manual(path, v)?;
    }
    g.set_manual("PeakClipIn", true)?;
    connect(&mut g, Device::Glue, Role::Room, m)?;
    Ok(g)
}

fn velocity(tpl: &Templates, m: &Macros) -> Result<Node> {
    let mut v = tpl.velocity.device.clone();
    for (path, x) in [("Drive", 0i64), ("Compand", 0), ("Random", 0), ("Mode", 0), ("Operation", 0), ("MaxOut", 127), ("MinOut", 1)] {
        v.set_manual(path, x)?;
    }
    connect(&mut v, Device::Velocity, Role::Close, m)?;
    Ok(v)
}

/// `<AbletonDevicePreset>`: lo que envuelve a un dispositivo dentro de una cadena.
fn wrap(device: Node, part: &Part) -> Node {
    let mut d = Node::new("Device");
    d.kids.push(device);
    let mut r = Node::new("PresetRef");
    r.kids.push(part.preset.clone());
    let mut w = Node::new("AbletonDevicePreset");
    w.set("Id", "0");
    w.kids = vec![Node::value("OverwriteProtectionNumber", "3077"), d, r];
    w
}

fn chain(tpl: &Templates, idx: usize, c: &Chain, cents: i64, lib: Option<&Path>, m: &Macros) -> Result<Node> {
    let mut b = tpl.instr_branch.clone();
    b.set("Id", idx as i64);
    b.set_value("Name", c.name.as_str())?;
    set_range(&mut b, "ZoneSettings/KeyRange", 0, 127)?;
    set_range(&mut b, "ZoneSettings/VelocityRange", 0, 127)?;
    mixer(&mut b)?.set_manual("Volume", (c.volume as f64).min(MAX_VOLUME))?;
    let mut devices = vec![wrap(sampler(tpl, c, cents, lib, m)?, &tpl.sampler)];
    if c.role == Role::Room {
        devices.push(wrap(glue(tpl, m)?, &tpl.glue));
    }
    devices.push(wrap(utility(tpl, c.role, m)?, &tpl.utility));
    b.child("DevicePresets")?.kids = devices;
    Ok(b)
}

fn pad(tpl: &Templates, idx: usize, p: &PadSpec, lib: Option<&Path>, m: &Macros) -> Result<Node> {
    let mut b = tpl.drum_branch.clone();
    b.set("Id", idx as i64);
    b.set_value("Name", p.name.as_str())?;
    b.set_value("ZoneSettings/ReceivingNote", p.note as i64)?;
    let semis = p.tune.round();
    b.set_value("ZoneSettings/SendingNote", (60.0 + semis).clamp(0.0, 127.0) as i64)?;
    b.set_value("ZoneSettings/ChokeGroup", 0i64)?;
    mixer(&mut b)?.set_manual("Volume", (p.volume as f64).min(MAX_VOLUME))?;

    let mut rack = tpl.instr_group.clone();
    let inner = rack.child("Device/InstrumentGroupDevice")?;
    inner.set_value("UserName", p.name.as_str())?;
    setup_macros(inner, m, true)?;
    for (i, mac) in MACROS.iter().enumerate().filter(|(_, x)| !x.pad_level) {
        inner.map_to_macro(&format!("MacroControls.{i}"), i, 0.0, 127.0, (mac.position)(m))?;
    }
    let cents = ((p.tune - semis) * 100.0).round() as i64;
    for (k, c) in p.chains.iter().enumerate() {
        let c = chain(tpl, k, c, cents, lib, m)?;
        rack.child("BranchPresets")?.kids.push(c);
    }
    b.child("DevicePresets")?.kids = vec![wrap(velocity(tpl, m)?, &tpl.velocity), rack];
    Ok(b)
}

/// Listas cuyos miembros llevan `Id="0"…"n-1"`.
pub const ID_LISTS: [&str; 10] =
    ["BranchPresets", "ReturnBranchPresets", "DevicePresets", "Device", "MixerPreset", "PresetRef", "SampleParts", "SendInfos", "MacroSnapshots", "TimeSignatures"];

/// El preset entero. `lib`: la User Library, si los samples están dentro (rutas relativas).
pub fn build(pads: &mut [PadSpec], tpl: &Templates, lib: Option<&Path>, m: &Macros) -> Result<Node> {
    pads.sort_by_key(|p| p.note);
    let mut group = tpl.drum_group.clone();
    setup_macros(group.child("Device/DrumGroupDevice")?, m, false)?;
    for (i, p) in pads.iter().enumerate() {
        let b = pad(tpl, i, p, lib, m)?;
        group.child("BranchPresets")?.kids.push(b);
    }
    let mut root = Node::new("Ableton");
    root.attrs = tpl.header.clone();
    root.kids.push(group);
    root.each_mut(&mut |n| {
        if ID_LISTS.contains(&n.tag.as_str()) {
            for (i, k) in n.kids.iter_mut().enumerate() {
                k.set("Id", i as i64);
            }
        }
    });
    Ok(root)
}
