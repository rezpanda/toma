"""Decide where every usable hit starts and ends.

All mics of a hit are cut at the *same* sample positions, so the phase
relationship between close mics, overheads and room is preserved.

A hit is cut from ``onset - preroll`` until just before the next event of
*any* piece (or a foreign hit heard in OH/ROOM), because shared mics hear
everything. Hits that would end up too short, or that start while a
previous hit is still ringing in the shared mics, are discarded and
reported.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from auto_sample.detect import Hit


@dataclass
class SliceParams:
    preroll_s: float = 0.003     # keep this much before the attack
    min_len_s: float = 0.15      # shorter slices are useless as one-shots
    max_len_s: float = 4.0
    pre_guard_s: float = 0.08    # previous event must be at least this far back
    floor_db: float = -40.0      # hits quieter than loudest-hit + floor are noise


def plan_slices(hits: dict[str, list[Hit]], foreign: np.ndarray, sr: int,
                total_frames: int, p: SliceParams) -> None:
    """Fill ``start``/``end``/``status`` of every hit in place."""
    events = [h.onset for hs in hits.values() for h in hs if h.status != "bleed"]
    events = np.unique(np.concatenate([np.array(events, dtype=np.int64), foreign]))
    preroll = int(p.preroll_s * sr)
    tol = int(0.002 * sr)

    for piece_hits in hits.values():
        ok = [h for h in piece_hits if h.status == "ok"]
        if not ok:
            continue
        loudest = max(h.level_db for h in ok)
        for h in ok:
            if h.level_db < loudest + p.floor_db:
                h.status = "too_soft"
                continue
            i = np.searchsorted(events, h.onset - tol)
            prev = events[i - 1] if i > 0 else None
            j = np.searchsorted(events, h.onset + tol, side="right")
            nxt = events[j] if j < len(events) else total_frames + preroll
            if prev is not None and h.onset - prev < p.pre_guard_s * sr:
                h.status = "crowded"
                continue
            h.start = max(0, h.onset - preroll)
            h.end = int(min(nxt - preroll, h.onset + p.max_len_s * sr, total_frames))
            if h.end - h.start < p.min_len_s * sr:
                h.status = "too_short"
