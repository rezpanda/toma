"""Map hits to MIDI velocity layers.

Every hit gets a *target* velocity from its real loudness: the loudest hit
sits at 127 and every ``range_db / 126`` dB quieter is one step down (with
the default 36 dB, a hit 18 dB softer targets velocity ~64).

Modes:

* ``spread`` (default): keep every hit. Velocities stay in loudness order
  and as close as possible to their targets (least-squares isotonic fit),
  so a cluster of equally loud hits fans out over neighbouring velocities
  instead of being thrown away. With HUMANIZE this acts like round-robin.
* ``strict``: velocity = target; hits that land on an already used velocity
  are dropped. Most faithful dynamics, fewest samples.
* ``rank``: ignore levels, spread hits evenly over 1..127 by loudness order
  (the old behaviour).

Zones never overlap and always cover 1..127.
"""

from __future__ import annotations

import numpy as np

MODES = ("spread", "strict", "rank")


def targets(levels_db, range_db: float = 36.0) -> np.ndarray:
    lv = np.asarray(levels_db, dtype=float)
    return np.clip(127 + (lv - lv.max()) * 126 / range_db, 1, 127)


def _isotonic(y: np.ndarray) -> np.ndarray:
    """Least-squares non-decreasing fit (pool adjacent violators)."""
    blocks: list[list[float]] = []  # [sum, count]
    for v in y:
        blocks.append([float(v), 1.0])
        while len(blocks) > 1 and blocks[-2][0] / blocks[-2][1] > blocks[-1][0] / blocks[-1][1]:
            s, c = blocks.pop()
            blocks[-1][0] += s
            blocks[-1][1] += c
    return np.concatenate([np.full(int(c), s / c) for s, c in blocks])


def _subsample(order: np.ndarray, k: int) -> np.ndarray:
    if len(order) <= k:
        return order
    return order[np.round(np.linspace(0, len(order) - 1, k)).astype(int)]


def assign(levels_db: list[float], mode: str = "spread", range_db: float = 36.0,
           max_layers: int = 127) -> list[int | None]:
    """Velocity per hit (same order as ``levels_db``), or None if dropped."""
    if mode not in MODES:
        raise ValueError(f"unknown velocity mode {mode!r}, use one of {MODES}")
    n = len(levels_db)
    out: list[int | None] = [None] * n
    if n == 0:
        return out
    max_layers = max(1, min(127, max_layers))
    order = np.argsort(np.asarray(levels_db, dtype=float), kind="stable")  # quiet -> loud
    tgt = targets(levels_db, range_db)

    if mode == "rank":
        keep = _subsample(order, max_layers)
        vel = np.round(np.linspace(1, 127, len(keep))).astype(int) if len(keep) > 1 else [127]
        for idx, v in zip(keep, vel):
            out[idx] = int(v)
        return out

    if mode == "strict":
        best: dict[int, int] = {}
        for idx in order:
            v = int(round(tgt[idx]))
            cur = best.get(v)
            if cur is None or abs(tgt[idx] - v) < abs(tgt[cur] - v):
                best[v] = idx
        vs = sorted(best)
        for v in (vs if len(vs) <= max_layers else [vs[i] for i in _subsample(np.arange(len(vs)), max_layers)]):
            out[best[v]] = v
        return out

    keep = _subsample(order, max_layers)
    m = len(keep)
    i = np.arange(m)
    # v_k = z_k + k with z non-decreasing  <=>  v strictly increasing
    z = _isotonic(tgt[keep] - i)
    z = np.clip(np.round(z), 1, 128 - m)
    for idx, v in zip(keep, (z + i).astype(int)):
        out[idx] = int(v)
    return out


def zones(velocities: list[int]) -> list[tuple[int, int]]:
    """Contiguous (lo, hi) ranges for sorted, distinct velocities."""
    vs = sorted(velocities)
    if len(set(vs)) != len(vs):
        raise ValueError("velocities must be distinct")
    out = []
    for k, v in enumerate(vs):
        lo = 1 if k == 0 else (vs[k - 1] + v) // 2 + 1
        hi = 127 if k == len(vs) - 1 else (v + vs[k + 1]) // 2
        out.append((lo, hi))
    return out
