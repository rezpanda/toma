"""Find drum hits in close mics and decide which piece each one belongs to.

Everything works on a fast peak envelope (one value every ``hop(sr)`` samples):

* an *onset* is a jump of ``rise_db`` above the level ``lookback`` earlier,
* a hit's *level* is its peak in the first 25 ms, in dB relative to the
  loudest sample of that mic (0 dB = loudest),
* *bleed*: the kick mic also hears the snare. A candidate is only a real hit
  of piece P if P's mics hear it clearly louder (relative to their own
  scale) than every other piece's mics do.
"""

from __future__ import annotations

from dataclasses import dataclass, field

import numpy as np
import soundfile as sf

ENV_WINDOW = 6           # running max over ~8.7 ms, smooths LF ripple
LEVEL_WINDOW_S = 0.025   # hit level = peak in this window after the onset


def hop(sr: int) -> int:
    """Envelope resolution in samples: 64 at 44.1/48 kHz, 128 at 88.2/96... (1.3-1.5 ms)."""
    return 64 * max(1, int(sr / 48000 + 0.5))


@dataclass
class DetectParams:
    rise_db: float = 9.0           # jump needed to call an onset
    lookback_s: float = 0.012      # ...compared with the level this long before
    floor_db: float = -45.0        # ignore onsets quieter than this (re mic peak)
    min_gap_s: float = 0.04        # two onsets of the same piece closer than this = one
    sep_db: float = 10.0           # real hit must beat other pieces' mics by this much
    shared_rise_db: float = 12.0   # stricter detector for foreign hits in OH/ROOM
    shared_floor_db: float = -30.0
    shared_hold_s: float = 0.08    # ...and must beat the last 80 ms of tail by 3 dB
    explain_before_s: float = 0.005  # a shared-mic onset this close to a known hit...
    explain_after_s: float = 0.060   # ...is that hit arriving late, not a foreign one


@dataclass
class Hit:
    piece: str
    onset: int            # sample index of the attack in the close mics
    level_db: float       # 0 dB = loudest sample of the piece's mics
    status: str = "ok"    # ok | bleed | overlap | too_soft | crowded | too_short | duplicate
    separation_db: float = float("inf")
    start: int = 0
    end: int = 0
    velocity: int | None = None
    files: dict = field(default_factory=dict)  # mic -> SampleFile (filled by render)


def read_abs_mono(path, frames: int) -> np.ndarray:
    """|x| folded to mono (max over channels), float32."""
    x, _ = sf.read(str(path), frames=frames, dtype="float32", always_2d=True)
    return np.abs(x).max(axis=1)


def normalized(sig: np.ndarray) -> np.ndarray:
    peak = float(sig.max()) if sig.size else 0.0
    return sig / peak if peak > 0 else sig


def envelope_db(sig: np.ndarray, sr: int) -> np.ndarray:
    h = hop(sr)
    n = len(sig) // h
    frames = sig[: n * h].reshape(n, h).max(axis=1)
    padded = np.concatenate([np.zeros(ENV_WINDOW - 1, dtype=frames.dtype), frames])
    env = np.lib.stride_tricks.sliding_window_view(padded, ENV_WINDOW).max(axis=1)
    return 20.0 * np.log10(env + 1e-9)


def find_onsets(sig: np.ndarray, sr: int, rise_db: float, floor_db: float,
                lookback_s: float, min_gap_s: float, hold_s: float = 0.0,
                hold_db: float = 3.0) -> np.ndarray:
    """Onset sample indices in a normalised |signal| (peak = 1).

    With ``hold_s`` an onset must also beat the loudest level of the previous
    ``hold_s`` by ``hold_db``: ringing room tails swing up and down by ~10 dB
    and would otherwise look like new hits.
    """
    env = envelope_db(sig, sr)
    lag = max(1, round(lookback_s * sr / hop(sr)))
    if len(env) <= lag:
        return np.zeros(0, dtype=np.int64)
    rise = env[lag:] - env[:-lag]
    ok = (rise >= rise_db) & (env[lag:] >= floor_db)
    if hold_s > 0:
        h = max(1, round(hold_s * sr / hop(sr)))
        padded = np.concatenate([np.full(h - 1, -np.inf), env])
        recent = np.lib.stride_tricks.sliding_window_view(padded, h).max(axis=1)
        ok &= env[lag:] >= recent[:-lag] + hold_db
    cand = np.flatnonzero(ok) + lag
    gap = max(1, round(min_gap_s * sr / hop(sr)))
    picked, last = [], -gap
    for k in cand:
        if k - last >= gap:
            picked.append(k)
            last = k
    return np.array([_refine(sig, sr, env, k, lag) for k in picked], dtype=np.int64)


def _refine(sig: np.ndarray, sr: int, env: np.ndarray, k: int, lag: int) -> int:
    """Move a frame-level trigger to the first sample of the attack."""
    h = hop(sr)
    s0 = max(0, (k - lag) * h)
    s1 = min(len(sig), (k + 1) * h)
    before = 10 ** (env[k - lag] / 20)
    peak = float(sig[s0: min(len(sig), (k + 20) * h)].max(initial=0.0))
    thr = max(before * 1.5, peak * 0.1)
    above = np.flatnonzero(sig[s0:s1] > thr)
    return int(s0 + above[0]) if above.size else int(k * h)


def level_at(sig: np.ndarray, onset: int, sr: int, before_s: float = 0.0) -> float:
    a = max(0, onset - int(before_s * sr))
    b = min(len(sig), onset + int(LEVEL_WINDOW_S * sr))
    peak = float(sig[a:b].max(initial=0.0))
    return 20.0 * np.log10(peak + 1e-9)


def detect_hits(piece_sigs: dict[str, np.ndarray], sr: int, p: DetectParams) -> dict[str, list[Hit]]:
    """Candidates per piece, each tagged ok / bleed / overlap."""
    out: dict[str, list[Hit]] = {}
    for piece, sig in piece_sigs.items():
        onsets = find_onsets(sig, sr, p.rise_db, p.floor_db, p.lookback_s, p.min_gap_s)
        hits = []
        for o in onsets:
            own = level_at(sig, o, sr)
            others = [level_at(s, o, sr, before_s=0.005)
                      for q, s in piece_sigs.items() if q != piece]
            sep = own - max(others) if others else float("inf")
            status = "ok" if sep >= p.sep_db else ("bleed" if sep < 0 else "overlap")
            hits.append(Hit(piece, int(o), own, status, sep))
        out[piece] = hits
    return out


def foreign_onsets(shared_sigs: list[np.ndarray], known: np.ndarray, sr: int,
                   p: DetectParams) -> np.ndarray:
    """Onsets in OH/ROOM that no close mic explains (cymbals, other drums...)."""
    known = np.sort(known)
    found = []
    for sig in shared_sigs:
        for o in find_onsets(sig, sr, p.shared_rise_db, p.shared_floor_db,
                             p.lookback_s, p.min_gap_s, hold_s=p.shared_hold_s):
            i = np.searchsorted(known, o - int(p.explain_after_s * sr))
            explained = i < len(known) and known[i] <= o + int(p.explain_before_s * sr)
            if not explained:
                found.append(int(o))
    return np.unique(np.array(found, dtype=np.int64))
