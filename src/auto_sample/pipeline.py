"""The whole job: folder of stems -> samples + .adg + report."""

from __future__ import annotations

import json
import shutil
from collections import Counter
from dataclasses import asdict, dataclass, field
from itertools import count
from pathlib import Path
from typing import Callable

import numpy as np

from auto_sample import __version__, detect, velocity
from auto_sample.ableton import live, templates
from auto_sample.ableton.kit import ChainSpec, PadSpec, build_kit
from auto_sample.ableton.inspect import context_problems
from auto_sample.ableton.xmltools import list_id_problems, write_preset
from auto_sample.detect import DetectParams, Hit
from auto_sample.notes import assign_notes
from auto_sample.plan import SliceParams, plan_slices
from auto_sample.render import RenderParams, render_piece
from auto_sample.session import Session, scan

MARKER = ".auto_sample"
GENERIC_FOLDERS = {"pre_samples", "presamples", "samples", "stems", "audio", "wav", "wavs",
                   "bounce", "bounces", "export", "exports", "multitrack", "pistas"}

STATUS_ES = {
    "ok": "usados",
    "duplicate": "no caben (límite de capas o misma velocity)",
    "too_soft": "demasiado flojos (ruido)",
    "crowded": "otro golpe sonaba justo antes",
    "too_short": "otro golpe justo después",
    "overlap": "a la vez que otra pieza",
}


@dataclass
class Options:
    name: str | None = None
    out: Path | None = None             # None = User Library
    notes: dict = field(default_factory=dict)
    vel_mode: str = "spread"
    vel_range_db: float = 36.0
    max_layers: int = 64
    keep_stereo: bool = False           # True = never fold dual-mono files to mono
    force: bool = False
    dry_run: bool = False
    detect: DetectParams = field(default_factory=DetectParams)
    slice: SliceParams = field(default_factory=SliceParams)
    render: RenderParams = field(default_factory=RenderParams)


@dataclass
class Result:
    kit: str
    adg: Path | None
    samples: Path | None
    pieces: dict
    warnings: list


Log = Callable[[str, str], None]


def kit_name(folder: Path) -> str:
    return folder.parent.name if folder.name.lower() in GENERIC_FOLDERS else folder.name


def output_paths(kit: str, opts: Options) -> tuple[Path, Path, Path | None]:
    """(adg, samples dir, user library or None)."""
    lib = live.find_user_library()
    if opts.out is None:
        return (lib / "Presets" / "Instruments" / "Drum Rack" / f"{kit}.adg",
                lib / "Samples" / "auto_sample" / kit, lib)
    base = Path(opts.out).expanduser().resolve() / kit
    inside = lib.resolve() in base.parents
    return base / f"{kit}.adg", base / "Samples", lib if inside else None


def _prepare(name: str, opts: Options) -> tuple[str, Path, Path, Path | None]:
    """Make the samples folder. Returns (kit name, adg, samples, user library or None).

    A Live set may be using the samples of an earlier kit, so without --force the kit
    gets the first free name: "kit", "kit 2", "kit 3"...
    """
    for n in count(1):
        kit = name if n == 1 else f"{name} {n}"
        adg, samples, lib = output_paths(kit, opts)
        if opts.force and samples.exists():
            shutil.rmtree(samples)
        elif not opts.force and adg.exists():
            continue
        try:
            samples.mkdir(parents=True)
        except FileExistsError:
            continue
        (samples / MARKER).write_text(f"auto_sample {__version__}\n")
        return kit, adg, samples, lib


def _piece_signal(session: Session, piece: str) -> np.ndarray:
    sig = None
    for t in session.close_mics(piece):
        s = detect.normalized(detect.read_abs_mono(t.path, session.frames))
        sig = s if sig is None else np.maximum(sig, s)
    return sig


def run(folder: str | Path, opts: Options, log: Log = lambda stage, msg: None) -> Result:
    log("scan", "leyendo pistas y comprobando cuáles son mono duplicado…")
    session = scan(folder, detect_mono=not opts.keep_stereo)
    sr = session.samplerate
    kit = opts.name or kit_name(session.folder)
    pieces = sorted(session.pieces)
    notes = assign_notes(pieces, opts.notes)
    shared = [t.mic for t in session.shared]
    log("scan", f"{len(session.tracks)} pistas, {len(pieces)} piezas ({', '.join(pieces)})"
               + (f", compartidos: {', '.join(shared)}" if shared else ""))
    mono = [t.path.stem for t in session.tracks if t.dual_mono]
    stereo = [t.path.stem for t in session.tracks if t.out_channels == 2]
    if mono:
        log("scan", f"mono duplicado → se guardan en mono: {', '.join(mono)}")
    if stereo:
        log("scan", f"estéreo real → se quedan en estéreo: {', '.join(stereo)}")
    for w in session.warnings:
        log("warning", w)

    log("detect", "buscando golpes en los micros cercanos…")
    sigs = {p: _piece_signal(session, p) for p in pieces}
    hits = detect.detect_hits(sigs, sr, opts.detect)
    del sigs
    known = np.array([h.onset for hs in hits.values() for h in hs if h.status != "bleed"],
                     dtype=np.int64)
    foreign = np.zeros(0, dtype=np.int64)
    if session.shared:
        log("detect", "buscando golpes ajenos en OH/ROOM (platos, etc.)…")
        shared_sigs = [detect.normalized(detect.read_abs_mono(t.path, session.frames))
                       for t in session.shared]
        foreign = detect.foreign_onsets(shared_sigs, known, sr, opts.detect)
        del shared_sigs
        if len(foreign):
            log("detect", f"{len(foreign)} golpes ajenos en OH/ROOM (platos u otros): "
                          "los cortes de alrededor se acortan para no incluirlos")
    plan_slices(hits, foreign, sr, session.frames, opts.slice)

    for p in pieces:
        ok = [h for h in hits[p] if h.status == "ok"]
        vels = velocity.assign([h.level_db for h in ok], opts.vel_mode,
                               opts.vel_range_db, opts.max_layers)
        for h, v in zip(ok, vels):
            h.velocity = v
            if v is None:
                h.status = "duplicate"

    summary = {p: _summary(hits[p], notes[p]) for p in pieces}
    for p in pieces:
        s = summary[p]
        log("plan", f"{p} → nota {notes[p]}: {s['layers']} capas de {s['candidates']} golpes"
                    + _reasons(s["discarded"]))
    if not any(s["layers"] for s in summary.values()):
        raise RuntimeError("no ha quedado ningún golpe utilizable; revisa los umbrales")

    if opts.dry_run:
        return Result(kit, None, None, summary, session.warnings)

    kit, adg, samples_dir, lib = _prepare(kit, opts)
    try:
        _write_kit(session, kit, adg, samples_dir, lib, pieces, notes, hits, foreign, opts, log)
    except BaseException:  # half a kit is no use, and it would take the name
        shutil.rmtree(samples_dir, ignore_errors=True)
        if not opts.force:
            adg.unlink(missing_ok=True)
        raise
    log("done", str(adg))
    return Result(kit, adg, samples_dir, summary, session.warnings)


def _write_kit(session: Session, kit: str, adg: Path, samples_dir: Path, lib: Path | None,
               pieces: list, notes: dict, hits: dict, foreign: np.ndarray, opts: Options,
               log: Log) -> None:
    pads = []
    for p in pieces:
        used = sorted((h for h in hits[p] if h.status == "ok"), key=lambda h: h.velocity)
        if not used:
            log("warning", f"{p}: sin golpes utilizables, no tendrá pad")
            continue
        log("render", f"cortando {p} ({len(used)} capas × {len(session.mics_for(p))} micros)…")
        render_piece(session, p, used, samples_dir, opts.render)
        zones = velocity.zones([h.velocity for h in used])
        chains = [ChainSpec(t.mic, t.role, [(h.files[t.mic], lo, hi)
                                            for h, (lo, hi) in zip(used, zones)])
                  for t in session.mics_for(p)]
        pads.append(PadSpec(p, notes[p], chains))

    log("rack", "montando el Drum Rack…")
    tpl = templates.load()
    root = build_kit(pads, tpl, lib)
    log("rack", "comprobando el rack contra los presets de fábrica de Live…")
    problems = list_id_problems(root) + context_problems(root)
    if problems:
        raise RuntimeError("el rack generado no pasaría la carga de Live:\n  "
                           + "\n  ".join(problems[:10]))
    write_preset(root, adg)
    _write_report(samples_dir / "kit.json", session, kit, adg, notes, hits, foreign, opts)


def _summary(hits: list[Hit], note: int) -> dict:
    c = Counter(h.status for h in hits if h.status != "bleed")
    return {"note": note, "candidates": sum(c.values()), "layers": c.get("ok", 0),
            "discarded": {k: v for k, v in c.items() if k != "ok"}}


def _reasons(discarded: dict) -> str:
    if not discarded:
        return ""
    parts = [f"{n} {STATUS_ES.get(k, k)}" for k, n in sorted(discarded.items(), key=lambda kv: -kv[1])]
    return " — descartados: " + ", ".join(parts)


def _write_report(path: Path, session: Session, kit: str, adg: Path, notes: dict,
                  hits: dict, foreign: np.ndarray, opts: Options) -> None:
    sr = session.samplerate
    data = {
        "version": __version__,
        "kit": kit,
        "adg": str(adg),
        "source": str(session.folder),
        "samplerate": sr,
        "tracks": [{"file": t.path.name, "piece": t.piece, "mic": t.mic, "role": t.role,
                    "channels_in": t.channels, "channels_out": t.out_channels}
                   for t in session.tracks],
        "notes": notes,
        "foreign_hits_s": [round(int(f) / sr, 4) for f in foreign],
        "params": {"detect": asdict(opts.detect), "slice": asdict(opts.slice),
                   "render": asdict(opts.render), "vel_mode": opts.vel_mode,
                   "vel_range_db": opts.vel_range_db},
        "hits": {p: [{"time_s": round(h.onset / sr, 4), "level_db": round(h.level_db, 2),
                      "status": h.status, "velocity": h.velocity,
                      "window_s": round((h.end - h.start) / sr, 3) if h.end else None}
                     for h in hs if h.status != "bleed"]
                 for p, hs in hits.items()},
    }
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False))
