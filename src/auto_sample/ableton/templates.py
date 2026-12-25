"""Device skeletons cloned from the factory presets of the installed Live.

Nothing is invented: every device element comes from a preset that Live
itself saved (all 12.4 schema), then gets emptied (no chains, no samples,
no mappings, no factory preset names).
"""

from __future__ import annotations

import xml.etree.ElementTree as ET
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

from auto_sample.ableton import live
from auto_sample.ableton.xmltools import (child, clear, deep, default_preset_ref, read_preset,
                                          set_device_refs, set_manual, set_value, strip_mappings)

SOURCES = {
    "drum_kit": "Racks/Drum Racks/Sampled/Coral Kit.adg",
    "instrument_rack": "Racks/Instrument Racks/Bass/Electric Bass Soft.adg",
    "sampler": "Defaults/Instruments/Sampler.adv",
    "utility": "Devices/Audio Effects/Utility/Wide Stereo.adv",
    "glue": "Devices/Audio Effects/Glue Compressor/Drum - Rock Parallel Room.adv",
    "velocity": "Devices/MIDI Effects/Velocity/Add some Random.adv",
}

REFS = {  # name -> (category, builtin folder, device tag)
    "drum_rack": ("Instruments", "Drum Rack", "DrumGroupDevice"),
    "instrument_rack": ("Instruments", "Instrument Rack", "InstrumentGroupDevice"),
    "sampler": ("Instruments", "Sampler", "MultiSampler"),
    "utility": ("Audio Effects", "Utility", "StereoGain"),
    "glue": ("Audio Effects", "Glue Compressor", "GlueCompressor"),
    "velocity": ("MIDI Effects", "Velocity", "MidiVelocity"),
}


@dataclass
class Templates:
    app: Path
    header: dict
    drum_group: ET.Element     # <GroupDevicePreset> with an empty Drum Rack
    drum_branch: ET.Element    # <DrumBranchPreset>, no devices
    instr_group: ET.Element    # <GroupDevicePreset> with an empty Instrument Rack
    instr_branch: ET.Element   # <InstrumentBranchPreset>, no devices
    sampler: ET.Element        # <MultiSampler>, no samples
    sample_part: ET.Element    # <MultiSamplePart>, blank
    utility: ET.Element        # <StereoGain>
    glue: ET.Element           # <GlueCompressor>
    velocity: ET.Element       # <MidiVelocity>
    refs: dict


def _clean_rack(group_preset: ET.Element, ref: ET.Element) -> ET.Element:
    gp = deep(group_preset)
    dev = child(gp, "Device")[0]
    strip_mappings(dev)
    for i in range(16):
        set_value(dev, f"MacroDisplayNames.{i}", f"Macro {i + 1}")
        set_manual(dev, f"MacroControls.{i}", 0)
    for path in ("Branches", "ReturnBranches", "MacroVariations/MacroSnapshots"):
        node = dev.find(path)
        if node is not None:
            clear(node)
    clear(child(gp, "BranchPresets"))
    clear(child(gp, "ReturnBranchPresets"))
    set_device_refs(dev, ref)
    clear(child(gp, "PresetRef")).append(deep(ref))
    return gp


def _clean_branch(branch: ET.Element) -> ET.Element:
    b = deep(branch)
    strip_mappings(b)
    clear(child(b, "DevicePresets"))
    set_value(b, "Name", "")
    set_value(b, "IsSoloed", False)
    # SourceContext stays exactly as in the template: Live wants it empty in
    # Instrument Rack chains and a <BranchSourceContext> in Drum Rack pads.
    mixer = child(b, "MixerPreset").find(".//AudioBranchMixerDevice")
    set_manual(mixer, "Volume", 1)
    set_manual(mixer, "Panorama", 0)
    sends = mixer.find("SendInfos")
    if sends is not None:
        clear(sends)
    return b


def _clean_part(part: ET.Element) -> ET.Element:
    p = deep(part)
    p.set("HasImportedSlicePoints", "false")
    p.set("NeedsAnalysisData", "true")
    warp = child(p, "SampleWarpProperties")
    clear(child(warp, "WarpMarkers"))
    onsets = warp.find("Onsets")
    if onsets is not None:
        user = onsets.find("UserOnsets")
        if user is not None:
            clear(user)
        if onsets.find("HasUserOnsets") is not None:
            set_value(onsets, "HasUserOnsets", False)
    for tag in ("SlicePoints", "ManualSlicePoints", "BeatSlicePoints", "RegionSlicePoints"):
        node = p.find(tag)
        if node is not None:
            clear(node)
    sc = p.find("SampleRef/SourceContext")
    if sc is not None:
        clear(sc)
    return p


@lru_cache(maxsize=2)
def load(app: Path | None = None) -> Templates:
    app = app or live.find_live_app()
    lib = live.core_library(app)
    missing = [rel for rel in SOURCES.values() if not (lib / rel).exists()]
    if missing:
        raise FileNotFoundError(f"faltan presets de fábrica en {lib}: {missing}")
    src = {k: read_preset(lib / rel) for k, rel in SOURCES.items()}
    refs = {k: default_preset_ref(app, *v) for k, v in REFS.items()}

    kit = src["drum_kit"].find("GroupDevicePreset")
    rack = src["instrument_rack"].find("GroupDevicePreset")

    sampler = deep(src["sampler"][0])
    strip_mappings(sampler)
    clear(child(sampler, "Player/MultiSampleMap/SampleParts"))
    set_device_refs(sampler, refs["sampler"])

    devices = {}
    for key in ("utility", "glue", "velocity"):
        d = deep(src[key][0])
        strip_mappings(d)
        set_device_refs(d, refs[key])
        devices[key] = d

    return Templates(
        app=app,
        header=dict(src["sampler"].attrib),
        drum_group=_clean_rack(kit, refs["drum_rack"]),
        drum_branch=_clean_branch(child(kit, "BranchPresets").find("DrumBranchPreset")),
        instr_group=_clean_rack(rack, refs["instrument_rack"]),
        instr_branch=_clean_branch(child(rack, "BranchPresets").find("InstrumentBranchPreset")),
        sampler=sampler,
        sample_part=_clean_part(src["instrument_rack"].find(".//MultiSamplePart")),
        utility=devices["utility"],
        glue=devices["glue"],
        velocity=devices["velocity"],
        refs=refs,
    )
