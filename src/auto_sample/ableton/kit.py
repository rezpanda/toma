"""Assemble the Drum Rack.

    Drum Rack (10 macros)
    └── pad "KICK" (note 36)
        ├── Velocity            <- HUMANIZE
        └── Instrument Rack "KICK" (same macros, slaved to the Drum Rack)
            ├── chain IN        Sampler -> Utility
            ├── chain OUT       Sampler -> Utility
            ├── chain OVERHEAD  Sampler -> Utility
            └── chain ROOM      Sampler -> Glue -> Utility

Per-pad mic balance = the chain volume faders inside each pad (left free).
Per-pad tuning      = the pad's "Play" note in the Drum Rack I/O view.
"""

from __future__ import annotations

import xml.etree.ElementTree as ET
from dataclasses import dataclass, field
from pathlib import Path

from auto_sample.ableton.macros import INNER, MACROS, Macro
from auto_sample.ableton.templates import Templates
from auto_sample.ableton.xmltools import (child, deep, map_to_macro, number_lists, set_manual,
                                          set_value, wrap_device)
from auto_sample.render import SampleFile


@dataclass
class ChainSpec:
    name: str
    role: str                                   # close | overhead | room
    zones: list = field(default_factory=list)   # [(SampleFile, vel_lo, vel_hi)]


@dataclass
class PadSpec:
    name: str
    note: int
    chains: list[ChainSpec]


def _set_range(el: ET.Element, path: str, lo: int, hi: int) -> None:
    rng = child(el, path)
    for tag, v in (("Min", lo), ("Max", hi), ("CrossfadeMin", lo), ("CrossfadeMax", hi)):
        set_value(rng, tag, v)


def _setup_macros(rack_device: ET.Element, macros, visible: int) -> None:
    for i in range(16):
        set_value(rack_device, f"MacroDisplayNames.{i}", f"Macro {i + 1}")
    for m in macros:
        i = MACROS.index(m)
        set_value(rack_device, f"MacroDisplayNames.{i}", m.name)
        set_manual(rack_device, f"MacroControls.{i}", float(m.default))
        if rack_device.find(f"MacroDefaults.{i}") is not None:
            set_value(rack_device, f"MacroDefaults.{i}", float(m.default))
    set_value(rack_device, "NumVisibleMacroControls", visible)
    if rack_device.find("AreMacroControlsVisible") is not None:
        set_value(rack_device, "AreMacroControlsVisible", True)


def _apply_targets(device: ET.Element, kind: str, role: str, macros=INNER) -> None:
    for m in macros:
        for t in m.targets:
            if t.device == kind and role in t.roles:
                map_to_macro(device, t.param, MACROS.index(m), t.lo, t.hi, value=m.value(t))


def _sample_part(tpl: Templates, idx: int, sf: SampleFile, lo: int, hi: int,
                 user_library: Path | None) -> ET.Element:
    part = deep(tpl.sample_part)
    part.set("Id", str(idx))
    end = sf.frames - 1
    for path, v in (("Name", sf.path.stem), ("RootKey", 60), ("Detune", 0), ("TuneScale", 100),
                    ("Panorama", 0), ("Volume", 1), ("Link", False),
                    ("SampleStart", 0), ("SampleEnd", end),
                    ("SustainLoop/Start", 0), ("SustainLoop/End", end), ("SustainLoop/Mode", 0),
                    ("SustainLoop/Crossfade", 0), ("SustainLoop/Detune", 0),
                    ("ReleaseLoop/Start", 0), ("ReleaseLoop/End", end), ("ReleaseLoop/Mode", 3),
                    ("ReleaseLoop/Crossfade", 0), ("ReleaseLoop/Detune", 0),
                    ("IsActive", True), ("Solo", False)):
        set_value(part, path, v)
    _set_range(part, "KeyRange", 0, 127)
    _set_range(part, "VelocityRange", lo, hi)
    _set_range(part, "SelectorRange", 0, 127)

    ref = child(part, "SampleRef")
    fr = child(ref, "FileRef")
    rel = None
    if user_library is not None:
        try:
            rel = sf.path.resolve().relative_to(user_library.resolve()).as_posix()
        except ValueError:
            rel = None
    set_value(fr, "RelativePathType", 6 if rel else 0)
    set_value(fr, "RelativePath", rel or "")
    set_value(fr, "Path", str(sf.path.resolve()))
    set_value(fr, "Type", 2)
    set_value(fr, "LivePackName", "")
    set_value(fr, "LivePackId", "")
    set_value(fr, "OriginalFileSize", sf.size)
    set_value(fr, "OriginalCrc", 0)
    if fr.find("SourceHint") is not None:
        set_value(fr, "SourceHint", "")
    set_value(ref, "LastModDate", sf.mtime)
    set_value(ref, "DefaultDuration", sf.frames)
    set_value(ref, "DefaultSampleRate", sf.samplerate)
    set_value(part, "SampleWarpProperties/IsWarped", False)
    return part


def _sampler(tpl: Templates, chain: ChainSpec, user_library: Path | None) -> ET.Element:
    s = deep(tpl.sampler)
    for path, v in (("VolumeAndPan/Volume", -12.0), ("VolumeAndPan/VolumeVelScale", 0.0),
                    ("VolumeAndPan/Envelope/SustainLevel", 0.0),
                    ("VolumeAndPan/Envelope/DecayTime", 12000.0),
                    ("VolumeAndPan/Envelope/ReleaseTime", 12000.0),
                    ("Pitch/TransposeKey", 0)):
        set_manual(s, path, v)
    parts = child(s, "Player/MultiSampleMap/SampleParts")
    for k, (sf, lo, hi) in enumerate(chain.zones):
        parts.append(_sample_part(tpl, k, sf, lo, hi, user_library))
    _apply_targets(s, "sampler", chain.role)
    return s


def _utility(tpl: Templates, role: str) -> ET.Element:
    u = deep(tpl.utility)
    for path, v in (("StereoWidth", 1.0), ("MidSideBalance", 1.0), ("Mono", False),
                    ("BassMono", False), ("Gain", 1.0), ("Balance", 0.0), ("ChannelMode", 1),
                    ("PhaseInvertL", False), ("PhaseInvertR", False), ("Mute", False)):
        set_manual(u, path, v)
    _apply_targets(u, "utility", role)
    return u


def _glue(tpl: Templates) -> ET.Element:
    g = deep(tpl.glue)
    for path, v in (("Threshold", 0.0), ("Makeup", 0.0), ("DryWet", 0.0), ("Ratio", 2),
                    ("Attack", 2), ("Release", 1), ("Range", 70.0), ("PeakClipIn", True)):
        set_manual(g, path, v)
    _apply_targets(g, "glue", "room")
    return g


def _velocity(tpl: Templates) -> ET.Element:
    v = deep(tpl.velocity)
    for path, val in (("Drive", 0.0), ("Compand", 0.0), ("Random", 0.0), ("Mode", 0),
                      ("Operation", 0), ("MaxOut", 127.0), ("MinOut", 1.0)):
        set_manual(v, path, val)
    pad_macros = [m for m in MACROS if m.pad_level]
    _apply_targets(v, "velocity", "close", macros=pad_macros)
    return v


def _chain(tpl: Templates, idx: int, chain: ChainSpec, user_library: Path | None) -> ET.Element:
    b = deep(tpl.instr_branch)
    b.set("Id", str(idx))
    set_value(b, "Name", chain.name)
    zs = child(b, "ZoneSettings")
    _set_range(zs, "KeyRange", 0, 127)
    _set_range(zs, "VelocityRange", 0, 127)
    devices = child(b, "DevicePresets")
    devices.append(wrap_device(_sampler(tpl, chain, user_library), tpl.refs["sampler"]))
    if chain.role == "room":
        devices.append(wrap_device(_glue(tpl), tpl.refs["glue"]))
    devices.append(wrap_device(_utility(tpl, chain.role), tpl.refs["utility"]))
    return b


def _pad(tpl: Templates, idx: int, pad: PadSpec, user_library: Path | None) -> ET.Element:
    b = deep(tpl.drum_branch)
    b.set("Id", str(idx))
    set_value(b, "Name", pad.name)
    zs = child(b, "ZoneSettings")
    set_value(zs, "ReceivingNote", pad.note)
    set_value(zs, "SendingNote", 60)
    set_value(zs, "ChokeGroup", 0)

    rack = deep(tpl.instr_group)
    inner = child(rack, "Device/InstrumentGroupDevice")
    set_value(inner, "UserName", pad.name)
    _setup_macros(inner, INNER, visible=len(MACROS))
    for m in INNER:  # slave each pad macro to the Drum Rack macro with the same number
        i = MACROS.index(m)
        map_to_macro(inner, f"MacroControls.{i}", i, 0, 127, value=float(m.default))
    chains = child(rack, "BranchPresets")
    for k, c in enumerate(pad.chains):
        chains.append(_chain(tpl, k, c, user_library))

    devices = child(b, "DevicePresets")
    devices.append(wrap_device(_velocity(tpl), tpl.refs["velocity"]))
    devices.append(rack)
    return b


def build_kit(pads: list[PadSpec], tpl: Templates, user_library: Path | None) -> ET.Element:
    root = ET.Element("Ableton", tpl.header)
    group = deep(tpl.drum_group)
    root.append(group)
    drum = child(group, "Device/DrumGroupDevice")
    _setup_macros(drum, MACROS, visible=len(MACROS))
    branches = child(group, "BranchPresets")
    for i, pad in enumerate(sorted(pads, key=lambda p: p.note)):
        branches.append(_pad(tpl, i, pad, user_library))
    number_lists(root)
    return root
