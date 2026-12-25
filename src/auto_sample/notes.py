"""Which MIDI note each piece lands on (General MIDI where the name is known)."""

from __future__ import annotations

GM = {
    36: ("KICK", "BOMBO", "BD", "BASSDRUM", "BASS"),
    37: ("RIM", "SIDESTICK", "STICK", "ARO"),
    38: ("SNARE", "CAJA", "SD", "SN"),
    39: ("CLAP", "PALMAS"),
    40: ("SNARE2", "CAJA2", "RIMSHOT"),
    41: ("TOMLOW", "FLOORTOM", "FLOOR", "TOMF", "TOMBASE", "TOM3", "BASE"),
    42: ("HIHAT", "HH", "HAT", "CHARLES", "CHARL", "CHARLESTON"),
    45: ("TOM", "TOMMID", "TOM2", "TOMMEDIO", "CABRA"),  # CABRA: tom de piel de cabra
    46: ("OPENHAT", "HHOPEN", "OHAT"),
    48: ("TOMHIGH", "TOMHI", "TOM1", "TOMALTO", "RACKTOM"),
    49: ("CRASH",),
    51: ("RIDE",),
    52: ("CHINA",),
    53: ("BELL", "CAMPANA", "RIDEBELL"),
    55: ("SPLASH",),
    56: ("COWBELL", "CENCERRO"),
}
ALIASES = {name: note for note, names in GM.items() for name in names}


def assign_notes(pieces: list[str], overrides: dict[str, int] | None = None) -> dict[str, int]:
    """GM note for known names, overrides first, unknown pieces on free notes from 37 up."""
    overrides = {k.upper(): v for k, v in (overrides or {}).items()}
    out: dict[str, int] = {}
    for p in pieces:
        if p in overrides:
            out[p] = overrides[p]
        elif p in ALIASES and ALIASES[p] not in out.values():
            out[p] = ALIASES[p]
    free = (n for n in range(37, 128) if n not in out.values() and n not in overrides.values())
    for p in sorted(pieces):
        if p not in out:
            out[p] = next(free)
    if len(set(out.values())) != len(out):
        raise ValueError(f"dos piezas en la misma nota: {out}")
    return out
