#!/usr/bin/env python3
"""Build the "Auto Sample" Max for Live MIDI effect.

    .venv/bin/python maxforlive/build_device.py            # -> maxforlive/build/
    .venv/bin/python maxforlive/build_device.py --install  # ...and into the User Library

The device is a thin UI: [Elegir carpeta…] [GENERAR] [Ver en Finder] and a
status line. The work is done by the auto-sample CLI of this repo, launched
from Node for Max with the repo's virtualenv (paths baked into config.json,
so re-run this script if you move the project).
MIDI passes straight through, so it can sit on any MIDI track.
"""

from __future__ import annotations

import argparse
import json
import shutil
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parent
JS = HERE / "auto_sample_device.js"
NAME = "Auto Sample"

BG = [0.17, 0.17, 0.17, 1.0]
FG = [0.86, 0.86, 0.86, 1.0]
ACCENT = [1.0, 0.66, 0.0, 1.0]


def obj(i, text, outs, outtype=None, ins=1, rect=(0, 0, 100, 22), **extra):
    box = {"id": f"obj-{i}", "maxclass": "newobj", "text": text, "numinlets": ins,
           "numoutlets": outs, "patching_rect": list(rect), "fontname": "Arial Bold",
           "fontsize": 10.0}
    if outtype is not None:
        box["outlettype"] = outtype
    box.update(extra)
    return {"box": box}


def msg(i, text, rect):
    return {"box": {"id": f"obj-{i}", "maxclass": "message", "text": text, "numinlets": 2,
                    "numoutlets": 1, "outlettype": [""], "patching_rect": list(rect),
                    "fontname": "Arial Bold", "fontsize": 10.0}}


def comment(i, text, rect, pres, size=10.0, bold=False, lines=1, color=FG):
    return {"box": {"id": f"obj-{i}", "maxclass": "comment", "text": text, "numinlets": 1,
                    "numoutlets": 0, "patching_rect": list(rect), "presentation": 1,
                    "presentation_rect": list(pres), "fontname": "Ableton Sans Bold" if bold
                    else "Ableton Sans Medium", "fontsize": size, "linecount": lines,
                    "textcolor": color}}


def button(i, text, rect, pres, accent=False):
    return {"box": {"id": f"obj-{i}", "maxclass": "textbutton", "text": text, "texton": text,
                    "numinlets": 1, "numoutlets": 3, "outlettype": ["", "", "int"],
                    "parameter_enable": 0, "mode": 0, "patching_rect": list(rect),
                    "presentation": 1, "presentation_rect": list(pres), "rounded": 4.0,
                    "fontname": "Ableton Sans Bold", "fontsize": 11.0,
                    "bgcolor": ACCENT if accent else [0.3, 0.3, 0.3, 1.0],
                    "bgoncolor": [0.9, 0.9, 0.9, 1.0],
                    "textcolor": [0.1, 0.1, 0.1, 1.0] if accent else FG,
                    "textoncolor": [0.1, 0.1, 0.1, 1.0]}}


def line(src, dst, outlet=0, inlet=0):
    return {"patchline": {"source": [f"obj-{src}", outlet], "destination": [f"obj-{dst}", inlet]}}


def patcher() -> dict:
    boxes = [
        obj(1, "midiin", 1, ["int"], rect=(20, 20, 45, 22)),
        obj(2, "midiout", 0, ins=1, rect=(20, 60, 50, 22)),
        comment(10, "AUTO SAMPLE", (120, 10, 120, 20), (8, 6, 200, 20), size=13.0, bold=True,
                color=ACCENT),
        button(11, "Elegir carpeta…", (120, 40, 110, 22), (8, 32, 128, 24)),
        obj(12, "t b", 1, ["bang"], rect=(120, 70, 30, 22)),
        obj(13, "opendialog fold", 2, ["", "bang"], rect=(120, 100, 90, 22)),
        obj(14, "prepend folder", 1, [""], rect=(120, 130, 85, 22)),
        comment(15, "—", (260, 40, 200, 20), (144, 35, 236, 20)),
        button(16, "GENERAR", (300, 70, 90, 26), (8, 62, 128, 28), accent=True),
        obj(17, "t b", 1, ["bang"], rect=(300, 100, 30, 22)),
        msg(18, "generate", (300, 130, 60, 22)),
        button(19, "Ver en Finder", (420, 70, 90, 26), (144, 62, 110, 28)),
        obj(20, "t b", 1, ["bang"], rect=(420, 100, 30, 22)),
        msg(21, "reveal", (420, 130, 50, 22)),
        obj(22, f"node.script {JS} @autostart 1 @watch 0", 2, ["", ""],
            rect=(120, 180, 400, 22),
            saved_object_attributes={"autostart": 1, "defer": 0, "watch": 0}),
        obj(23, "route folder status busy", 4, ["", "", "", ""], ins=2, rect=(120, 220, 160, 22)),
        obj(24, "prepend set", 1, [""], rect=(120, 260, 70, 22)),
        obj(25, "prepend set", 1, [""], rect=(220, 260, 70, 22)),
        comment(26, "", (220, 300, 360, 50), (8, 98, 372, 64), lines=3),
        obj(27, "sel 1 0", 3, ["bang", "bang", ""], ins=2, rect=(320, 260, 50, 22)),
        msg(28, "text GENERANDO…", (320, 300, 100, 22)),
        msg(29, "text GENERAR", (430, 300, 80, 22)),
    ]
    lines = [
        line(1, 2),
        line(11, 12), line(12, 13), line(13, 14), line(14, 22),
        line(16, 17), line(17, 18), line(18, 22),
        line(19, 20), line(20, 21), line(21, 22),
        line(22, 23),
        line(23, 24, 0), line(24, 15),
        line(23, 25, 1), line(25, 26),
        line(23, 27, 2), line(27, 28, 0), line(27, 29, 1), line(28, 16), line(29, 16),
    ]
    return {"patcher": {
        "fileversion": 1,
        "appversion": {"major": 8, "minor": 1, "revision": 2, "architecture": "x64", "modernui": 1},
        "classnamespace": "box",
        "rect": [100.0, 100.0, 640.0, 420.0],
        "openrect": [0.0, 0.0, 0.0, 169.0],
        "bglocked": 0,
        "openinpresentation": 1,
        "default_fontsize": 10.0, "default_fontface": 0, "default_fontname": "Arial Bold",
        "gridonopen": 1, "gridsize": [8.0, 8.0], "gridsnaponopen": 1, "objectsnaponopen": 1,
        "statusbarvisible": 2, "toolbarvisible": 1,
        "boxanimatetime": 500, "enablehscroll": 1, "enablevscroll": 1,
        "devicewidth": 390.0,
        "description": "Convierte una carpeta de pistas de batería en un Drum Rack.",
        "digest": "", "tags": "", "style": "", "subpatcher_template": "",
        "title": NAME, "dependency_cache": [], "latency": 0, "autosave": 0,
        "project": {"version": 1, "creationdate": 3590052786, "modificationdate": 3590052786,
                    "viewrect": [0.0, 0.0, 300.0, 500.0], "autoorganize": 1,
                    "hideprojectwindow": 1, "showdependencies": 1, "autolocalize": 0,
                    "contents": {"patchers": {}}, "layout": {}, "searchpath": {},
                    "detailsvisible": 0, "amxdtype": 1835887981, "readonly": 0,
                    "devpathtype": 0, "devpath": ".", "sortmode": 0, "viewmode": 0},
        "bgcolor": BG,
        "boxes": boxes,
        "lines": lines,
    }}


def amxd_bytes(patch: dict) -> bytes:
    """Live's container: 'ampf' + device type, empty 'meta', then the patch JSON."""
    body = (json.dumps(patch, indent="\t", ensure_ascii=False) + "\n").encode("utf-8") + b"\x00"
    return (b"ampf" + struct.pack("<I", 4) + b"mmmm"
            + b"meta" + struct.pack("<I", 4) + b"\x00\x00\x00\x00"
            + b"ptch" + struct.pack("<I", len(body)) + body)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--install", action="store_true",
                    help="copy the device to User Library/Presets/MIDI Effects/Max MIDI Effect")
    a = ap.parse_args()

    python = PROJECT / ".venv" / "bin" / "python"
    if not python.exists():
        print(f"✘ no encuentro {python}; crea el entorno primero (ver README)", file=sys.stderr)
        return 1
    if " " in str(JS):
        print(f"✘ la ruta del proyecto no puede tener espacios (node.script): {JS}", file=sys.stderr)
        return 1
    (HERE / "config.json").write_text(json.dumps(
        {"python": str(python), "project": str(PROJECT)}, indent=2) + "\n")

    out = HERE / "build" / f"{NAME}.amxd"
    out.parent.mkdir(exist_ok=True)
    out.write_bytes(amxd_bytes(patcher()))
    print(f"✔ {out}")

    if a.install:
        sys.path.insert(0, str(PROJECT / "src"))
        from auto_sample.ableton.live import find_user_library
        dest = find_user_library() / "Presets" / "MIDI Effects" / "Max MIDI Effect" / f"{NAME}.amxd"
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(out, dest)
        print(f"✔ instalado en {dest}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
