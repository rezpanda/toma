"""Synthetic multitrack takes: decaying noise bursts with known onsets."""

from __future__ import annotations

import numpy as np
import pytest
import soundfile as sf

SR = 44100


def burst(n: int, amp: float, decay_s: float, rng: np.random.Generator) -> np.ndarray:
    t = np.arange(n) / SR
    return (amp * np.exp(-t / decay_s) * rng.uniform(-1, 1, n)).astype(np.float32)


def make_take(folder, hits: dict[str, list[tuple[float, float]]], seconds: float = 6.0,
              bleed: float = 0.05, seed: int = 1):
    """Write close mics (+ bleed between pieces), a shared ROOM and OVERHEAD.

    ``hits``: piece -> [(time_s, amplitude), ...]
    """
    rng = np.random.default_rng(seed)
    n = int(seconds * SR)
    direct = {p: np.zeros(n, np.float32) for p in hits}
    for p, events in hits.items():
        for t, a in events:
            i = int(t * SR)
            b = burst(min(n - i, int(0.8 * SR)), a, 0.08, rng)
            direct[p][i:i + len(b)] += b
    noise = lambda: rng.normal(0, 1e-5, n).astype(np.float32)
    for p in hits:
        close = direct[p] + bleed * sum(direct[q] for q in hits if q != p) + noise()
        sf.write(folder / f"{p} CLOSE.wav", np.stack([close, close], 1), SR, subtype="PCM_24")
    mix = sum(direct.values())
    delay = int(0.01 * SR)
    room = np.concatenate([np.zeros(delay, np.float32), mix[:-delay]]) * 0.5 + noise()
    sf.write(folder / "ROOM.wav", np.stack([room, room * 0.9], 1), SR, subtype="PCM_24")
    sf.write(folder / "OVERHEAD.wav", np.stack([mix * 0.7, mix * 0.6], 1), SR, subtype="PCM_24")
    return folder


@pytest.fixture
def take(tmp_path):
    src = tmp_path / "take"
    src.mkdir()
    hits = {
        "KICK": [(0.5, 0.9), (1.5, 0.5), (2.5, 0.2), (3.5, 0.7)],
        "SNARE": [(1.0, 0.8), (2.0, 0.3), (3.0, 0.6), (4.0, 0.9)],
    }
    return make_take(src, hits), hits
