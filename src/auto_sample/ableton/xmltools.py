"""Small helpers for Ableton's XML dialect.

Conventions copied from presets saved by Live 12.4:

* A parameter is an element with a ``<Manual Value=..>`` child.
* Mapping a parameter to macro N of the *nearest enclosing rack* = adding
  ``<KeyMidi>`` (Channel 16, NoteOrController N) right before ``<Manual>``
  and setting ``<MidiControllerRange>`` to the range in the parameter's own
  units. A nested rack's macro is mapped to the outer rack the same way.
"""

from __future__ import annotations

import copy
import gzip
import xml.etree.ElementTree as ET
from pathlib import Path


def fmt(value) -> str:
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, float):
        if value == int(value):
            return str(int(value))
        return f"{value:.10f}".rstrip("0").rstrip(".")  # never scientific notation
    return str(value)


def read_preset(path: Path) -> ET.Element:
    with gzip.open(path, "rb") as f:
        return ET.fromstring(f.read())


def write_preset(root: ET.Element, path: Path) -> None:
    ET.indent(root, space="\t")
    body = ET.tostring(root, encoding="unicode")
    path.parent.mkdir(parents=True, exist_ok=True)
    with gzip.open(path, "wb") as f:
        f.write(('<?xml version="1.0" encoding="UTF-8"?>\n' + body + "\n").encode("utf-8"))


def child(el: ET.Element, path: str) -> ET.Element:
    found = el.find(path)
    if found is None:
        raise KeyError(f"<{el.tag}> has no {path!r}")
    return found


def set_value(el: ET.Element, path: str, value) -> None:
    child(el, path).set("Value", fmt(value))


def set_manual(el: ET.Element, path: str, value) -> ET.Element:
    param = child(el, path)
    child(param, "Manual").set("Value", fmt(value))
    return param


def _key_midi(macro: int) -> ET.Element:
    km = ET.Element("KeyMidi")
    for tag, val in (("PersistentKeyString", ""), ("IsNote", "false"), ("Channel", "16"),
                     ("NoteOrController", str(macro)), ("LowerRangeNote", "-1"),
                     ("UpperRangeNote", "-1"), ("ControllerMapMode", "0")):
        ET.SubElement(km, tag, Value=val)
    return km


def map_to_macro(el: ET.Element, path: str, macro: int, lo, hi, value=None) -> None:
    """Map parameter ``path`` under ``el`` to macro ``macro`` over [lo, hi]."""
    param = child(el, path)
    for old in param.findall("KeyMidi"):
        param.remove(old)
    manual = child(param, "Manual")
    param.insert(list(param).index(manual), _key_midi(macro))
    rng = param.find("MidiControllerRange")
    if rng is None:
        rng = ET.Element("MidiControllerRange")
        ET.SubElement(rng, "Min")
        ET.SubElement(rng, "Max")
        param.insert(list(param).index(manual) + 1, rng)
    child(rng, "Min").set("Value", fmt(lo))
    child(rng, "Max").set("Value", fmt(hi))
    if value is not None:
        manual.set("Value", fmt(value))


# List containers whose members Live requires to carry Id="0".."n-1" (learned
# from presets saved by Live 12; a missing Id = "Not all list members have Ids").
ID_LISTS = {"BranchPresets", "ReturnBranchPresets", "DevicePresets", "Device", "MixerPreset",
            "PresetRef", "SampleParts", "SendInfos", "MacroSnapshots", "TimeSignatures"}


def number_lists(root: ET.Element) -> None:
    """Give every member of every Live list a sequential Id."""
    for parent in root.iter():
        if parent.tag in ID_LISTS:
            for i, c in enumerate(parent):
                c.set("Id", str(i))


def list_id_problems(root: ET.Element) -> list[str]:
    """Lists Live would reject: members without Id, or Ids not 0..n-1."""
    problems = []
    for parent in root.iter():
        kids = list(parent)
        if not kids:
            continue
        ids = [k.get("Id") for k in kids]
        if parent.tag in ID_LISTS and ids != [str(i) for i in range(len(kids))]:
            problems.append(f"<{parent.tag}> con Ids {ids[:6]} (deben ser 0..{len(kids) - 1})")
        elif None in ids and any(i is not None for i in ids) and len({k.tag for k in kids}) == 1:
            problems.append(f"<{parent.tag}>: no todos sus <{kids[0].tag}> tienen Id")
    return problems


def strip_mappings(el: ET.Element) -> None:
    """Remove every MIDI/macro mapping below ``el`` (templates come mapped)."""
    for parent in el.iter():
        for km in parent.findall("KeyMidi"):
            parent.remove(km)


def clear(el: ET.Element) -> ET.Element:
    for c in list(el):
        el.remove(c)
    return el


def deep(el: ET.Element) -> ET.Element:
    return copy.deepcopy(el)


def default_preset_ref(app: Path, category: str, folder: str, device_tag: str) -> ET.Element:
    """<AbletonDefaultPresetRef> pointing at Live's built-in device, as Live writes it."""
    ref = ET.Element("AbletonDefaultPresetRef", Id="0")
    fr = ET.SubElement(ref, "FileRef")
    rel = f"Devices/{category}/{folder}"
    abs_path = app / "Contents" / "App-Resources" / "Builtin" / "Devices" / category / folder
    for tag, val in (("RelativePathType", "7"), ("RelativePath", rel), ("Path", str(abs_path)),
                     ("Type", "2"), ("LivePackName", ""), ("LivePackId", ""),
                     ("OriginalFileSize", "0"), ("OriginalCrc", "0"), ("SourceHint", "")):
        ET.SubElement(fr, tag, Value=val)
    ET.SubElement(ref, "DeviceId", Name=device_tag)
    return ref


def set_device_refs(device: ET.Element, ref: ET.Element) -> None:
    """Point a device's LastPresetRef at ``ref`` (drops factory preset names)."""
    lpr = device.find("LastPresetRef")
    if lpr is not None:
        value = lpr.find("Value")
        if value is None:
            value = ET.SubElement(lpr, "Value")
        clear(value).append(deep(ref))
    for tag in ("UserName", "Annotation"):
        node = device.find(tag)
        if node is not None:
            node.set("Value", "")


def wrap_device(device: ET.Element, ref: ET.Element, overwrite_protection: str = "3077") -> ET.Element:
    """<AbletonDevicePreset> wrapper used inside rack chains."""
    w = ET.Element("AbletonDevicePreset", Id="0")
    ET.SubElement(w, "OverwriteProtectionNumber", Value=overwrite_protection)
    ET.SubElement(w, "Device").append(device)
    ET.SubElement(w, "PresetRef").append(deep(ref))
    return w
