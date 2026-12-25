"""Sanity checks for a generated kit (also handy on any Drum Rack).

    python -m auto_sample.ableton.inspect "My Kit.adg"
"""

from __future__ import annotations

import sys
from collections import Counter
from functools import lru_cache
import xml.etree.ElementTree as ET
from pathlib import Path

from auto_sample.ableton.xmltools import list_id_problems, read_preset


def _val(el, path):
    n = el.find(path)
    return None if n is None else n.get("Value")


def _contexts(root, device_root: bool = False) -> set[tuple[str, str, str]]:
    """(grandparent, parent, tag) for every element. A bare .adv device is
    treated as if it sat inside a rack's <Device> slot."""
    parent = {c: p for p in root.iter() for c in p}
    name = lambda el: "Device" if device_root and el is root else el.tag
    out = set()
    for el in root.iter():
        p = parent.get(el)
        g = parent.get(p) if p is not None else None
        out.add((name(g) if g is not None else "", name(p) if p is not None else "", el.tag))
    return out


@lru_cache(maxsize=1)
def _live_contexts() -> frozenset:
    """Every context in which Live itself writes each element.

    Built from all factory racks of the installed Live (~1000 files, ~7 s)
    and cached per Live version in ~/Library/Caches/auto_sample/.
    """
    import json
    import plistlib

    from auto_sample.ableton import live, templates
    app = live.find_live_app()
    try:
        version = plistlib.loads((app / "Contents" / "Info.plist").read_bytes())["CFBundleShortVersionString"]
    except (OSError, KeyError, plistlib.InvalidFileException):
        version = app.name
    cache = Path.home() / "Library" / "Caches" / "auto_sample" / f"contexts-{version.split()[0]}.json"
    if cache.exists():
        return frozenset(tuple(c) for c in json.loads(cache.read_text()))
    lib = live.core_library(app)
    files = sorted(lib.glob("Racks/**/*.adg")) + [lib / r for r in templates.SOURCES.values()]
    ctx = set()
    for f in files:
        try:
            ctx |= _contexts(read_preset(f), device_root=f.suffix == ".adv")
        except (OSError, ET.ParseError, EOFError):
            continue
    cache.parent.mkdir(parents=True, exist_ok=True)
    cache.write_text(json.dumps(sorted(ctx)))
    return frozenset(ctx)


def context_problems(root) -> list[str]:
    """Elements placed where Live never puts them ("Unknown class ..." on load)."""
    known = _live_contexts()
    bad = sorted({c for c in _contexts(root) if c not in known and c[1] != "Device"})
    return [f"<{t}> dentro de <{g}>/<{p}>: Live nunca lo escribe ahí" for g, p, t in bad]


def check(adg: Path) -> list[str]:
    """Return a list of problems (empty = fine). Prints a short tree."""
    root = read_preset(adg)
    problems = list_id_problems(root) + context_problems(root)
    group = root.find("GroupDevicePreset")
    drum = group.find("Device/DrumGroupDevice")
    if drum is None:
        return ["no es un Drum Rack"]
    names = [_val(drum, f"MacroDisplayNames.{i}") for i in range(int(_val(drum, "NumVisibleMacroControls")))]
    print(f"Drum Rack  macros: {', '.join(names)}")
    notes = Counter()
    for pad in group.find("BranchPresets"):
        note = int(_val(pad, "ZoneSettings/ReceivingNote"))
        notes[note] += 1
        print(f"  pad {_val(pad, 'Name'):10s} nota {note}")
        rack = pad.find(".//InstrumentGroupDevice")
        slaved = sum(1 for i in range(16) if rack.find(f"MacroControls.{i}/KeyMidi") is not None)
        for chain in pad.find("DevicePresets").find("GroupDevicePreset").find("BranchPresets"):
            devs = [d[0].tag for d in chain.iter("Device") if len(d)]
            parts = list(chain.iter("MultiSamplePart"))
            cover = Counter()
            for p in parts:
                lo, hi = int(_val(p, "VelocityRange/Min")), int(_val(p, "VelocityRange/Max"))
                if lo > hi:
                    problems.append(f"{_val(pad, 'Name')}/{_val(chain, 'Name')}: zona {lo}>{hi}")
                for v in range(lo, hi + 1):
                    cover[v] += 1
                f = Path(_val(p, "SampleRef/FileRef/Path"))
                if not f.exists():
                    problems.append(f"falta el archivo {f}")
            gaps = [v for v in range(1, 128) if cover[v] == 0]
            dups = [v for v in range(1, 128) if cover[v] > 1]
            if gaps:
                problems.append(f"{_val(pad, 'Name')}/{_val(chain, 'Name')}: velocities sin sample {gaps[:5]}")
            if dups:
                problems.append(f"{_val(pad, 'Name')}/{_val(chain, 'Name')}: velocities con 2 samples {dups[:5]}")
            mapped = sum(1 for km in chain.iter("KeyMidi"))
            print(f"      {_val(chain, 'Name'):9s} {len(parts):3d} samples  {' → '.join(devs)}  ({mapped} mapeos)")
        print(f"      macros del pad conectadas al Drum Rack: {slaved}")
    for n, c in notes.items():
        if c > 1:
            problems.append(f"nota {n} usada por {c} pads")
    return problems


def main(argv=None) -> int:
    args = argv or sys.argv[1:]
    bad = check(Path(args[0]))
    for p in bad:
        print("✘", p)
    print("✔ sin problemas" if not bad else f"{len(bad)} problemas")
    return 1 if bad else 0


if __name__ == "__main__":
    raise SystemExit(main())
