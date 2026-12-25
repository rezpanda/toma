import numpy as np
import pytest
import soundfile as sf

from auto_sample.notes import assign_notes
from auto_sample.session import classify, is_dual_mono


def _wav(path, left, right):
    sf.write(str(path), np.stack([left, right], 1).astype(np.float32), 44100, subtype="PCM_24")
    return path


def test_dual_mono_detection(tmp_path):
    x = np.random.default_rng(0).uniform(-0.5, 0.5, 44100 * 3)
    assert is_dual_mono(_wav(tmp_path / "same.wav", x, x))
    other = x.copy()
    other[44100 * 2: 44100 * 2 + 4410] *= 0.5  # one short passage differs
    assert not is_dual_mono(_wav(tmp_path / "stereo.wav", x, other))
    assert not is_dual_mono(_wav(tmp_path / "silent.wav", x * 0, x * 0))


@pytest.mark.parametrize("stem, expected", [
    ("KICK IN", ("KICK", "IN", "close")),
    ("CABRA", ("CABRA", "CLOSE", "close")),
    ("CABRA XLR", ("CABRA", "XLR", "close")),
    ("kick_room", ("KICK", "ROOM", "room")),
    ("ROOM", (None, "ROOM", "room")),
    ("OH L", (None, "OH L", "overhead")),
    ("Overheads", (None, "OVERHEADS", "overhead")),
    ("TOMLOW OVERHEAD", ("TOMLOW", "OVERHEAD", "overhead")),
])
def test_classify(stem, expected):
    assert classify([stem]) == [expected]


@pytest.mark.parametrize("stems, expected", [  # same cases as core/src/session.rs
    ("TOM 1|TOM 02 IN|TOM 4|FLOOR TOM|RACK TOM 1", "TOM1/CLOSE|TOM2/IN|TOM4/CLOSE|FLOORTOM/CLOSE|RACKTOM1/CLOSE"),
    ("TOM LOW|TOM HIGH|HI HAT|BASS DRUM IN", "TOMLOW/CLOSE|TOMHIGH/CLOSE|HIHAT/CLOSE|BASSDRUM/IN"),
    ("SNARE 1|SNARE 2|RIDE BELL|TOMLOW 2", "SNARE/1|SNARE/2|RIDE/BELL|TOMLOW/2"),
    ("01 KICK IN|02 KICK OUT|3. GONG|04 ROOM", "KICK/IN|KICK/OUT|GONG/CLOSE|*/ROOM"),
    ("YUANYO_KICK|YUANYO_CABRA XLR|YUANYO_OH L", "KICK/CLOSE|CABRA/XLR|*/OH L"),
    ("2024-05-01 Mi Tema 01 KICK|2024-05-01 Mi Tema 02 GONG", "KICK/CLOSE|GONG/CLOSE"),
    ("GONG IN|GONG OUT|GONG ROOM", "GONG/IN|GONG/OUT|GONG/ROOM"),
    ("KICK IN|KICK OUT", "KICK/IN|KICK/OUT"),
    ("RACK TOM 1|RACK TOM 2", "RACKTOM1/CLOSE|RACKTOM2/CLOSE"),
    ("808 KICK|909 KICK", "808/KICK|909/KICK"),
])
def test_classify_together(stems, expected):
    assert "|".join(f"{p or '*'}/{m}" for p, m, _ in classify(stems.split("|"))) == expected


def test_notes_gm_and_unknown():
    notes = assign_notes(["KICK", "CABRA", "TOMLOW", "HIHAT", "GONG"])
    assert notes["KICK"] == 36 and notes["TOMLOW"] == 41 and notes["HIHAT"] == 42
    assert notes["CABRA"] == 45
    assert notes["GONG"] == 37  # unknown -> first free note from 37


def test_notes_override():
    assert assign_notes(["KICK", "CABRA"], {"cabra": 38})["CABRA"] == 38
