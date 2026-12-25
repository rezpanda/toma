//! Los esqueletos de los dispositivos, clonados de los presets de fábrica del Live instalado y vaciados (sin cadenas,
//! samples, conexiones ni nombres).

use super::live;
use super::xml::{Node, read_preset};
use crate::Result;
use std::path::Path;

pub const KIT: &str = "Racks/Drum Racks/Sampled/Coral Kit.adg";
pub const RACK: &str = "Racks/Instrument Racks/Bass/Electric Bass Soft.adg";
pub const SAMPLER: &str = "Defaults/Instruments/Sampler.adv";
pub const UTILITY: &str = "Devices/Audio Effects/Utility/Wide Stereo.adv";
pub const GLUE: &str = "Devices/Audio Effects/Glue Compressor/Drum - Rock Parallel Room.adv";
pub const VELOCITY: &str = "Devices/MIDI Effects/Velocity/Add some Random.adv";
pub const SOURCES: [&str; 6] = [KIT, RACK, SAMPLER, UTILITY, GLUE, VELOCITY];

/// Un dispositivo y la referencia a su preset por defecto.
pub struct Part {
    pub device: Node,
    pub preset: Node,
}

pub struct Templates {
    pub header: Vec<(String, String)>,
    pub drum_group: Node,
    pub drum_branch: Node,
    pub instr_group: Node,
    pub instr_branch: Node,
    pub sample_part: Node,
    pub sampler: Part,
    pub utility: Part,
    pub glue: Part,
    pub velocity: Part,
}

/// `<AbletonDefaultPresetRef>` al dispositivo de fábrica, como lo escribe Live.
fn default_ref(app: &Path, category: &str, folder: &str, device: &str) -> Node {
    let rel = format!("Devices/{category}/{folder}");
    let mut fr = Node::new("FileRef");
    for (tag, v) in [
        ("RelativePathType", "7".to_owned()),
        ("RelativePath", rel.clone()),
        ("Path", app.join("Contents/App-Resources/Builtin").join(&rel).display().to_string()),
        ("Type", "2".into()),
        ("LivePackName", String::new()),
        ("LivePackId", String::new()),
        ("OriginalFileSize", "0".into()),
        ("OriginalCrc", "0".into()),
        ("SourceHint", String::new()),
    ] {
        fr.kids.push(Node::value(tag, v));
    }
    let mut id = Node::new("DeviceId");
    id.set("Name", device);
    let mut r = Node::new("AbletonDefaultPresetRef");
    r.set("Id", "0");
    r.kids = vec![fr, id];
    r
}

fn point_to(device: &mut Node, preset: &Node) {
    if let Some(last) = device.at_mut("LastPresetRef") {
        if last.at("Value").is_none() {
            last.kids.push(Node::new("Value"));
        }
        last.at_mut("Value").unwrap().kids = vec![preset.clone()];
    }
    device.set_if("UserName", "");
    device.set_if("Annotation", "");
}

fn clean_rack(group: &Node, preset: &Node) -> Result<Node> {
    let mut g = group.clone();
    let dev = g.child("Device")?.kids.first_mut().ok_or("un rack de fábrica vacío")?;
    dev.strip_mappings();
    for i in 0..16 {
        dev.set_value(&format!("MacroDisplayNames.{i}"), format!("Macro {}", i + 1))?;
        dev.set_manual(&format!("MacroControls.{i}"), 0i64)?;
    }
    for path in ["Branches", "ReturnBranches", "MacroVariations/MacroSnapshots"] {
        if let Some(n) = dev.at_mut(path) {
            n.kids.clear();
        }
    }
    point_to(dev, preset);
    g.child("BranchPresets")?.kids.clear();
    g.child("ReturnBranchPresets")?.kids.clear();
    g.child("PresetRef")?.kids = vec![preset.clone()];
    Ok(g)
}

fn clean_branch(group: &Node, tag: &str) -> Result<Node> {
    let mut b = group.at("BranchPresets").and_then(|b| b.at(tag)).ok_or("un rack de fábrica sin cadenas")?.clone();
    b.strip_mappings();
    b.child("DevicePresets")?.kids.clear();
    b.set_value("Name", "")?;
    b.set_value("IsSoloed", false)?;
    // `SourceContext` se queda como está: Live lo quiere vacío en un Instrument Rack y lleno en los pads
    let mixer = mixer(&mut b)?;
    mixer.set_manual("Volume", 1i64)?;
    mixer.set_manual("Panorama", 0i64)?;
    if let Some(s) = mixer.at_mut("SendInfos") {
        s.kids.clear();
    }
    Ok(b)
}

/// El mezclador de una cadena (volumen y panorama).
pub fn mixer(branch: &mut Node) -> Result<&mut Node> {
    branch.child("MixerPreset")?.find_mut("AudioBranchMixerDevice").ok_or_else(|| "una cadena sin mezclador".into())
}

fn clean_part(rack: &Node) -> Result<Node> {
    let mut p = rack.find("MultiSamplePart").ok_or("el Sampler de fábrica no tiene samples")?.clone();
    p.set("HasImportedSlicePoints", "false");
    p.set("NeedsAnalysisData", "true");
    p.child("SampleWarpProperties/WarpMarkers")?.kids.clear();
    p.set_if("SampleWarpProperties/Onsets/HasUserOnsets", false);
    for path in ["SampleWarpProperties/Onsets/UserOnsets", "SlicePoints", "ManualSlicePoints", "BeatSlicePoints", "RegionSlicePoints", "SampleRef/SourceContext"] {
        if let Some(n) = p.at_mut(path) {
            n.kids.clear();
        }
    }
    Ok(p)
}

pub fn load(app: &Path) -> Result<Templates> {
    let lib = live::core_library(app);
    let read = |rel: &str| {
        let path = lib.join(rel);
        if !path.exists() {
            return Err(format!("a tu Live le falta un preset de fábrica: {rel}"));
        }
        read_preset(&path)
    };
    let (kit, rack, sampler) = (read(KIT)?, read(RACK)?, read(SAMPLER)?);
    let header = sampler.attrs.clone();
    let part = |root: &Node, category: &str, folder: &str, tag: &str| -> Result<Part> {
        let preset = default_ref(app, category, folder, tag);
        let mut device = root.kids.first().ok_or("un preset de fábrica vacío")?.clone();
        device.strip_mappings();
        point_to(&mut device, &preset);
        Ok(Part { device, preset })
    };
    let mut sampler = part(&sampler, "Instruments", "Sampler", "MultiSampler")?;
    sampler.device.child("Player/MultiSampleMap/SampleParts")?.kids.clear();
    let kit_group = kit.at("GroupDevicePreset").ok_or("el Drum Rack de fábrica no es un rack")?;
    let rack_group = rack.at("GroupDevicePreset").ok_or("el Instrument Rack de fábrica no es un rack")?;
    Ok(Templates {
        header,
        drum_group: clean_rack(kit_group, &default_ref(app, "Instruments", "Drum Rack", "DrumGroupDevice"))?,
        drum_branch: clean_branch(kit_group, "DrumBranchPreset")?,
        instr_group: clean_rack(rack_group, &default_ref(app, "Instruments", "Instrument Rack", "InstrumentGroupDevice"))?,
        instr_branch: clean_branch(rack_group, "InstrumentBranchPreset")?,
        sample_part: clean_part(&rack)?,
        sampler,
        utility: part(&read(UTILITY)?, "Audio Effects", "Utility", "StereoGain")?,
        glue: part(&read(GLUE)?, "Audio Effects", "Glue Compressor", "GlueCompressor")?,
        velocity: part(&read(VELOCITY)?, "MIDI Effects", "Velocity", "MidiVelocity")?,
    })
}
