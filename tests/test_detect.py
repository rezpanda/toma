import numpy as np

from auto_sample import detect
from auto_sample.session import scan
from tests.conftest import SR


def _sigs(folder):
    s = scan(folder)
    return {p: detect.normalized(detect.read_abs_mono(s.close_mics(p)[0].path, s.frames))
            for p in s.pieces}


def test_onsets_found_within_a_millisecond(take):
    folder, hits = take
    found = detect.detect_hits(_sigs(folder), SR, detect.DetectParams())
    for piece, events in hits.items():
        real = sorted(h.onset for h in found[piece] if h.status == "ok")
        assert len(real) == len(events), (piece, [(h.onset / SR, h.status) for h in found[piece]])
        for onset, (t, _) in zip(real, events):
            assert abs(onset / SR - t) < 0.001


def test_bleed_is_attributed_to_the_right_piece(take):
    folder, _ = take
    found = detect.detect_hits(_sigs(folder), SR, detect.DetectParams())
    kick_times = {round(h.onset / SR, 2) for h in found["KICK"] if h.status == "ok"}
    assert 1.0 not in kick_times and 2.0 not in kick_times  # those are snare hits


def test_room_tail_ripple_is_not_a_new_hit():
    t = np.arange(int(1.0 * SR)) / SR
    # a kick-like room tail: 55 Hz beating against 61 Hz, decaying
    tail = np.exp(-t / 0.3) * np.abs(np.sin(2 * np.pi * 55 * t) + 0.9 * np.sin(2 * np.pi * 61 * t))
    sig = np.concatenate([np.zeros(SR // 10), tail]).astype(np.float32)
    sig /= sig.max()
    loose = detect.find_onsets(sig, SR, 12, -30, 0.012, 0.04)
    strict = detect.find_onsets(sig, SR, 12, -30, 0.012, 0.04, hold_s=0.08)
    assert len(strict) == 1 and len(loose) >= len(strict)
