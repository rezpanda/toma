import xml.etree.ElementTree as ET

import pytest
import soundfile as sf

from auto_sample.ableton import inspect, live
from auto_sample.ableton.macros import MACROS
from auto_sample.ableton.xmltools import read_preset
from auto_sample.pipeline import Options, run

try:
    live.find_live_app()
    HAVE_LIVE = True
except FileNotFoundError:
    HAVE_LIVE = False


@pytest.mark.skipif(not HAVE_LIVE, reason="needs Ableton Live 12 installed (factory templates)")
def test_end_to_end(take, tmp_path):
    folder, hits = take
    res = run(folder, Options(name="SYNTH", out=tmp_path / "out"))
    assert res.adg.exists()
    assert inspect.check(res.adg) == []

    # every mic of every pad, 24-bit, same length per hit across mics;
    # dual-mono close mics written mono, true-stereo ROOM/OVERHEAD stay stereo
    for piece in hits:
        lengths = {}
        for wav in (res.samples / piece).rglob("*.wav"):
            info = sf.info(str(wav))
            assert info.subtype == "PCM_24"
            assert info.channels == (1 if wav.parent.name == "CLOSE" else 2), wav
            lengths.setdefault(wav.stem.split(" v")[-1], set()).add(info.frames)
        assert lengths and all(len(v) == 1 for v in lengths.values())


@pytest.mark.skipif(not HAVE_LIVE, reason="needs Ableton Live 12 installed")
def test_keep_stereo(take, tmp_path):
    folder, _ = take
    res = run(folder, Options(name="SYNTH", out=tmp_path / "out", keep_stereo=True))
    assert all(sf.info(str(w)).channels == 2 for w in res.samples.rglob("*.wav"))

    root = read_preset(res.adg)
    drum = root.find("GroupDevicePreset/Device/DrumGroupDevice")
    names = [drum.find(f"MacroDisplayNames.{i}").get("Value") for i in range(len(MACROS))]
    assert names == [m.name for m in MACROS]
    notes = sorted(int(p.find("ZoneSettings/ReceivingNote").get("Value"))
                   for p in root.find("GroupDevicePreset/BranchPresets"))
    assert notes == [36, 38]


@pytest.mark.skipif(not HAVE_LIVE, reason="needs Ableton Live 12 installed")
def test_rerun_leaves_earlier_kits_alone(take, tmp_path):
    folder, _ = take
    out = tmp_path / "out"
    first = run(folder, Options(name="SYNTH", out=out))
    before = {p: p.read_bytes() for p in (out / "SYNTH").rglob("*") if p.is_file()}
    second = run(folder, Options(name="SYNTH", out=out, vel_range_db=20))
    assert second.kit == "SYNTH 2" and second.adg != first.adg and second.adg.exists()
    assert before == {p: p.read_bytes() for p in (out / "SYNTH").rglob("*") if p.is_file()}
    assert run(folder, Options(name="SYNTH", out=out, force=True)).adg == first.adg
    (out / "OTHER" / "Samples").mkdir(parents=True)
    assert run(folder, Options(name="OTHER", out=out)).kit == "OTHER 2"
    assert not any((out / "OTHER" / "Samples").iterdir())


@pytest.mark.skipif(not HAVE_LIVE, reason="needs Ableton Live 12 installed")
def test_a_failed_kit_leaves_nothing(take, tmp_path, monkeypatch):
    folder, _ = take
    monkeypatch.setattr("auto_sample.pipeline.context_problems", lambda root: ["roto"])
    with pytest.raises(RuntimeError):
        run(folder, Options(name="SYNTH", out=tmp_path / "out"))
    assert not [p for p in (tmp_path / "out").rglob("*") if p.is_file() or p.name == "Samples"]


def test_dry_run_writes_nothing(take, tmp_path):
    folder, _ = take
    res = run(folder, Options(name="SYNTH", out=tmp_path / "out", dry_run=True))
    assert res.adg is None and not (tmp_path / "out").exists()
    assert res.pieces["KICK"]["layers"] == 4
