"""Read a folder of multitrack WAVs and work out what each file is.

Naming convention (case-insensitive, words split by space, ``_`` or ``-``):

* ``KICK IN.wav``, ``KICK OUT.wav``, ``CABRA.wav``  -> close mics. The first word
  is the *piece* (the pad), the rest is the mic name (``CLOSE`` if empty).
* ``ROOM.wav``, ``OVERHEAD.wav``, ``OH L.wav``       -> *shared* mics: they hear
  every piece and get sliced for all of them.
* ``KICK ROOM.wav``                                  -> a room/OH mic that only
  belongs to one piece (the old, hand-split workflow). Still supported.
* ``TOM 1.wav``, ``TOM LOW.wav``, ``FLOOR TOM.wav``  -> the piece name is both
  words (``TOM1``, ``TOMLOW``, ``FLOORTOM``).
* ``01 KICK.wav``, ``YUANYO_KICK.wav``               -> a leading number, and
  whatever every file starts with, are ignored.
"""

from __future__ import annotations

import re
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np
import soundfile as sf

from auto_sample.notes import ALIASES

OVERHEAD_WORDS = {"OH", "OHS", "OVERHEAD", "OVERHEADS", "OVER", "CYM", "CYMBALS"}
ROOM_WORDS = {"ROOM", "ROOMS", "AMB", "AMBIENT", "AMBIENCE", "AMBIENTE", "FAR", "HALL", "SALA"}
SHARED_WORDS = OVERHEAD_WORDS | ROOM_WORDS

ROLE_ORDER = {"close": 0, "overhead": 1, "room": 2}
AUDIO_EXTS = {".wav", ".aif", ".aiff", ".flac"}


def _words(text: str) -> list[str]:
    return [w for w in re.split(r"[\s_\-]+", text.upper()) if w]


def mic_role(words: list[str]) -> str:
    if any(w in OVERHEAD_WORDS for w in words):
        return "overhead"
    if any(w in ROOM_WORDS for w in words):
        return "room"
    return "close"


@dataclass(frozen=True)
class Track:
    path: Path
    piece: str | None  # None for shared mics
    mic: str           # display name of the chain, e.g. "IN", "CLOSE", "ROOM"
    role: str          # "close" | "overhead" | "room"
    samplerate: int
    frames: int
    channels: int
    subtype: str
    dual_mono: bool = False  # stereo file whose two channels are identical

    @property
    def shared(self) -> bool:
        return self.piece is None

    @property
    def out_channels(self) -> int:
        """Channels worth writing: a dual-mono file is written as mono."""
        return 1 if self.dual_mono else self.channels


@dataclass
class Session:
    folder: Path
    tracks: list[Track]
    samplerate: int
    frames: int  # usable length (shortest file)
    warnings: list[str] = field(default_factory=list)

    @property
    def shared(self) -> list[Track]:
        return sorted((t for t in self.tracks if t.shared), key=_track_sort_key)

    @property
    def pieces(self) -> dict[str, list[Track]]:
        """Piece name -> its own tracks (close first)."""
        out: dict[str, list[Track]] = defaultdict(list)
        for t in self.tracks:
            if t.piece:
                out[t.piece].append(t)
        return {p: sorted(ts, key=_track_sort_key) for p, ts in out.items()}

    def close_mics(self, piece: str) -> list[Track]:
        own = self.pieces[piece]
        close = [t for t in own if t.role == "close"]
        return close or own  # a piece with only room-ish mics still needs a detector

    def mics_for(self, piece: str) -> list[Track]:
        """Every track that gets sliced for this piece: its own + shared."""
        own = self.pieces[piece]
        own_names = {t.mic for t in own}
        shared = [t for t in self.shared if t.mic not in own_names]
        return sorted(own + shared, key=_track_sort_key)


def _track_sort_key(t: Track):
    return (ROLE_ORDER[t.role], t.mic)


NUMBERED = {"TOM", "RACKTOM", "FLOORTOM"}  # with a number they are another piece, not another mic


def _is_number(word: str) -> bool:
    return word.isascii() and word.isdigit()


def _piece(w: list[str]) -> tuple[str, int]:
    """Piece name and how many words it takes."""
    name, used = w[0], 1
    # "RIDE BELL" may be a mic of the ride, and "SNARE 2" the second one of the snare
    if len(w) > 1 and not _is_number(w[1]) and name != "RIDE" and name + w[1] in ALIASES:
        name, used = name + w[1], 2
    if len(w) > used and name in NUMBERED and _is_number(w[used]):
        name, used = name + (w[used].lstrip("0") or "0"), used + 1
    return name, used


def _name(w: list[str], piece: str, used: int) -> tuple[str | None, str, str]:
    if w[0] in SHARED_WORDS:
        return None, " ".join(w), mic_role(w)
    return piece, " ".join(w[used:]) or "CLOSE", mic_role(w[used:])


def _starts_known(w: list[str]) -> bool:
    p = _piece(w)[0]
    return p in ALIASES or any(p.startswith(n) and _is_number(p[len(n):]) for n in NUMBERED)


def _drop_numbers(files: list[list[str]]) -> list[list[str]]:
    out = []
    for w in files:
        while len(w) > 1 and _is_number(w[0].rstrip(".)")):
            w = w[1:]
        out.append(w)
    return out


def _drop_prefix(files: list[list[str]]) -> list[list[str]]:
    """Drop what every file starts with (project, date) if a known piece shows up behind it."""
    w = files
    while len(w) > 1 and all(len(x) > 1 and x[0] == w[0][0] and not _starts_known(x)
                             and x[0] not in SHARED_WORDS for x in w):
        w = _drop_numbers([x[1:] for x in w])
    return w if any(_starts_known(x) for x in w) else files


def classify(stems: list[str]) -> list[tuple[str | None, str, str]]:
    """(piece, mic, role) of every file stem. They are read together: what they share is not the piece."""
    raw = [_words(s) for s in stems]
    if not all(raw):
        raise ValueError(f"empty file name: {stems[raw.index([])]!r}")
    names = [_name(w, *_piece(w)) for w in _drop_prefix(_drop_numbers(raw))]
    if len({n[:2] for n in names}) < len(names):  # what was dropped told two files apart
        names = [_name(w, w[0], 1) for w in raw]
    return names


DUAL_MONO_DB = -80.0  # channels closer than this (re file peak) count as identical
BLOCK = 1 << 20


def is_dual_mono(path: Path, threshold_db: float = DUAL_MONO_DB) -> bool:
    """True if a 2-channel file carries the same signal on both channels.

    Reads the whole file in blocks: one differing passage anywhere (a pan,
    a stereo effect) is enough to keep it stereo.
    """
    peak = diff = 0.0
    with sf.SoundFile(str(path)) as f:
        if f.channels != 2:
            return False
        for block in f.blocks(blocksize=BLOCK, dtype="float32", always_2d=True):
            peak = max(peak, float(np.abs(block).max(initial=0.0)))
            diff = max(diff, float(np.abs(block[:, 0] - block[:, 1]).max(initial=0.0)))
    return peak > 0 and diff <= peak * 10 ** (threshold_db / 20)


def scan(folder: str | Path, detect_mono: bool = True) -> Session:
    folder = Path(folder).expanduser().resolve()
    if not folder.is_dir():
        raise FileNotFoundError(f"no existe la carpeta: {folder}")
    files = sorted(p for p in folder.iterdir()
                   if p.suffix.lower() in AUDIO_EXTS and not p.name.startswith("."))
    if not files:
        raise FileNotFoundError(f"no hay WAV/AIFF en {folder}")

    tracks, warnings = [], []
    for p, (piece, mic, role) in zip(files, classify([p.stem for p in files])):
        info = sf.info(str(p))
        mono = detect_mono and info.channels == 2 and is_dual_mono(p)
        tracks.append(Track(p, piece, mic, role, info.samplerate, info.frames,
                            info.channels, info.subtype, mono))

    rates = {t.samplerate for t in tracks}
    if len(rates) > 1:
        raise ValueError(f"los archivos tienen sample rates distintos: {sorted(rates)}")
    lengths = {t.frames for t in tracks}
    if len(lengths) > 1:
        warnings.append(
            "los archivos no miden lo mismo; uso el más corto. Exporta todas las "
            "pistas desde el mismo punto de inicio para no perder la alineación.")
    if not any(t.piece for t in tracks):
        raise ValueError("no encuentro ningún micro de pieza (p. ej. 'KICK IN.wav')")

    close = [t.piece for t in tracks if t.piece and t.role == "close"]
    if len(close) > 2 and len(set(close)) == 1 and close[0] not in ALIASES:
        warnings.append(f"todas las pistas han ido a «{close[0]}»: pon la pieza al principio "
                        "del nombre del archivo.")

    seen = defaultdict(list)
    for t in tracks:
        seen[(t.piece, t.mic)].append(t.path.name)
    for (piece, mic), names in seen.items():
        if len(names) > 1:
            raise ValueError(f"dos archivos para el mismo micro {piece or ''} {mic}: {names}")

    return Session(folder, tracks, rates.pop(), min(lengths), warnings)
