"""auto-sample CLI.

    auto-sample "test/drum_yy/pre_samples"
    auto-sample pistas/ --name "YUANYO" --note CABRA=38
    auto-sample pistas/ --dry-run            # only report what it would do
    auto-sample pistas/ --json               # machine-readable progress (Max for Live)
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from auto_sample import __version__
from auto_sample.pipeline import Options, run


def _note(arg: str) -> tuple[str, int]:
    try:
        piece, note = arg.split("=", 1)
        n = int(note)
        if not 0 <= n <= 127:
            raise ValueError
        return piece.strip().upper(), n
    except ValueError:
        raise argparse.ArgumentTypeError(f"usa PIEZA=NOTA (0-127), p. ej. CABRA=38; no {arg!r}")


def parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(
        prog="auto-sample",
        description="Convierte una toma multipista de batería en un Drum Rack de Ableton Live.")
    ap.add_argument("folder", type=Path, help="carpeta con los WAV (KICK IN.wav, ROOM.wav, …)")
    ap.add_argument("--name", help="nombre del kit (por defecto, el de la carpeta)")
    ap.add_argument("--out", type=Path,
                    help="carpeta de salida (por defecto, la User Library de Live)")
    ap.add_argument("--note", type=_note, action="append", default=[], metavar="PIEZA=NOTA",
                    help="fuerza la nota MIDI de una pieza (repetible)")
    ap.add_argument("--force", action="store_true", help="sobrescribe el kit de ese nombre (sin esto, crea otro: «kit 2»)")
    ap.add_argument("--dry-run", action="store_true", help="analiza y resume, sin escribir nada")
    ap.add_argument("--json", action="store_true", help="progreso en líneas JSON")
    ap.add_argument("--version", action="version", version=f"auto-sample {__version__}")

    v = ap.add_argument_group("velocity")
    v.add_argument("--vel-mode", choices=("spread", "strict", "rank"), default="spread",
                   help="spread: todos los golpes, lo más cerca posible de su nivel real (def.); "
                        "strict: solo uno por velocity; rank: repartir por orden")
    v.add_argument("--vel-range-db", type=float, default=36.0,
                   help="dB entre velocity 127 y 1 (def. 36)")
    v.add_argument("--max-layers", type=int, default=64,
                   help="máximo de capas por pieza (def. 64; hasta 127)")

    o = ap.add_argument_group("archivos")
    o.add_argument("--keep-stereo", action="store_true",
                   help="no convertir a mono las pistas mono duplicado (L = R)")

    d = ap.add_argument_group("detección")
    d.add_argument("--rise-db", type=float, default=9.0, help="subida mínima para un golpe")
    d.add_argument("--sep-db", type=float, default=10.0,
                   help="cuánto más fuerte debe oírse en su micro que en los demás")
    d.add_argument("--floor-db", type=float, default=-40.0,
                   help="descarta golpes más flojos que el más fuerte + esto")
    d.add_argument("--no-foreign", action="store_true",
                   help="no buscar golpes ajenos (platos) en OH/ROOM")

    s = ap.add_argument_group("cortes")
    s.add_argument("--min-len", type=float, default=0.15, help="duración mínima en s")
    s.add_argument("--max-len", type=float, default=4.0, help="duración máxima en s")
    s.add_argument("--pre-guard", type=float, default=0.08,
                   help="s libres antes del golpe (en OH/ROOM no debe sonar nada)")
    s.add_argument("--sil-db", type=float, default=-60.0, help="umbral de fin de cola en dB")
    return ap


def options(a: argparse.Namespace) -> Options:
    o = Options(name=a.name, out=a.out, notes=dict(a.note), vel_mode=a.vel_mode,
                vel_range_db=a.vel_range_db, max_layers=a.max_layers,
                keep_stereo=a.keep_stereo, force=a.force,
                dry_run=a.dry_run)
    o.detect.rise_db = a.rise_db
    o.detect.sep_db = a.sep_db
    if a.no_foreign:
        o.detect.shared_rise_db = float("inf")
    o.slice.floor_db = a.floor_db
    o.slice.min_len_s = a.min_len
    o.slice.max_len_s = a.max_len
    o.slice.pre_guard_s = a.pre_guard
    o.render.sil_db = a.sil_db
    return o


def main(argv: list[str] | None = None) -> int:
    a = parser().parse_args(argv)

    def log(stage: str, msg: str) -> None:
        if a.json:
            print(json.dumps({"event": stage, "message": msg}, ensure_ascii=False), flush=True)
        else:
            prefix = {"warning": "⚠ ", "done": "✔ "}.get(stage, "· ")
            print(prefix + (f"Kit listo: {msg}" if stage == "done" else msg), flush=True)

    try:
        res = run(a.folder, options(a), log)
    except (FileNotFoundError, FileExistsError, ValueError, RuntimeError) as e:
        if a.json:
            print(json.dumps({"event": "error", "message": str(e)}, ensure_ascii=False), flush=True)
        else:
            print(f"✘ {e}", file=sys.stderr)
        return 1
    if a.json:
        print(json.dumps({"event": "result", "kit": res.kit,
                          "adg": str(res.adg) if res.adg else None,
                          "pieces": res.pieces}, ensure_ascii=False), flush=True)
    elif a.dry_run:
        print("(dry-run: no se ha escrito nada)")
    return 0
