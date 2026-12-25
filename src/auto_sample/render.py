"""Cut, trim, normalise and write the one-shots.

* Every mic of a hit shares start and length (phase stays intact). The tail
  is trimmed where the *longest-ringing* mic (usually the room) has decayed
  below ``sil_db``, so the room never loses its tail to a close mic.
* One gain per piece for all its mics: mic balance and dynamics survive.
* Output keeps the source bit depth (24-bit by default), written once.
* Dual-mono sources (stereo files with L == R, typical of close mics) are
  written as mono; true stereo (OH, room) stays stereo.
"""

from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path

import numpy as np
import soundfile as sf

from auto_sample.detect import Hit
from auto_sample.session import Session, Track

KEEP_SUBTYPES = {"PCM_16", "PCM_24", "PCM_32", "FLOAT", "DOUBLE"}


@dataclass
class RenderParams:
    sil_db: float = -60.0       # tail ends where every mic is this far below its peak
    fade_in_s: float = 0.001
    fade_out_s: float = 0.015
    target_db: float = -0.3     # loudest sample of each piece after normalising


@dataclass(frozen=True)
class SampleFile:
    path: Path
    frames: int
    samplerate: int
    size: int
    mtime: int


def _read(sfile: sf.SoundFile, start: int, end: int) -> np.ndarray:
    sfile.seek(start)
    return sfile.read(end - start, dtype="float32", always_2d=True)


def _tail_end(seg: np.ndarray, sr: int, sil_db: float) -> int:
    mono = np.abs(seg).max(axis=1)
    peak = float(mono.max(initial=0.0))
    if peak <= 0:
        return 0
    loud = np.flatnonzero(mono >= peak * 10 ** (sil_db / 20))
    return int(loud[-1]) + 1 + int(0.010 * sr) if loud.size else 0


def _fades(seg: np.ndarray, sr: int, p: RenderParams) -> np.ndarray:
    n = len(seg)
    fi = min(n, max(1, int(p.fade_in_s * sr)))
    fo = min(n, max(1, int(p.fade_out_s * sr)))
    seg[:fi] *= (0.5 - 0.5 * np.cos(np.linspace(0, np.pi, fi)))[:, None]
    seg[n - fo:] *= (0.5 + 0.5 * np.cos(np.linspace(0, np.pi, fo)))[:, None]
    return seg


def render_piece(session: Session, piece: str, hits: list[Hit], out_dir: Path,
                 p: RenderParams) -> dict[str, list[Hit]]:
    """Write every kept hit of ``piece`` for every mic. Returns mic -> hits."""
    sr = session.samplerate
    mics: list[Track] = session.mics_for(piece)
    handles = {t.mic: sf.SoundFile(str(t.path)) for t in mics}
    try:
        # pass 1: common length per hit and the piece's peak
        lengths, peak = {}, 0.0
        for h in hits:
            segs = {m: _read(f, h.start, h.end) for m, f in handles.items()}
            n = max(_tail_end(s, sr, p.sil_db) for s in segs.values())
            n = max(min(n, h.end - h.start), int(0.05 * sr))
            lengths[id(h)] = n
            peak = max(peak, max(float(np.abs(s[:n]).max(initial=0.0)) for s in segs.values()))
        gain = (10 ** (p.target_db / 20)) / peak if peak > 0 else 1.0

        # pass 2: write
        for t in mics:
            folder = out_dir / piece / t.mic
            folder.mkdir(parents=True, exist_ok=True)
            subtype = t.subtype if t.subtype in KEEP_SUBTYPES else "PCM_24"
            for h in hits:
                n = lengths[id(h)]
                seg = _fades(_read(handles[t.mic], h.start, h.start + n) * gain, sr, p)
                if t.dual_mono:
                    seg = seg[:, :1]  # L == R: half the size, same sound in Sampler
                path = folder / f"{piece} {t.mic} v{h.velocity:03d}.wav"
                sf.write(str(path), seg, sr, subtype=subtype)
                st = os.stat(path)
                h.files[t.mic] = SampleFile(path, n, sr, st.st_size, int(st.st_mtime))
    finally:
        for f in handles.values():
            f.close()
    return {t.mic: hits for t in mics}
