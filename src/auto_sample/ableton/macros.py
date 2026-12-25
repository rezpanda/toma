"""The kit's macros: one table drives both the rack and the docs.

How the wiring works (all of it standard Live macro mapping):

    Drum Rack macro N ──> each pad's Instrument Rack macro N ──> devices in
                                                                its mic chains
    Drum Rack HUMANIZE ──> Velocity device at the start of each pad

The pad-level Velocity device sits *before* the mic chains on purpose: all
mics of a pad receive the same randomised velocity, so they always play the
same recorded hit.
"""

from __future__ import annotations

from dataclasses import dataclass

ALL = ("close", "overhead", "room")


@dataclass(frozen=True)
class Target:
    device: str          # sampler | utility | glue | velocity
    param: str           # XML path inside the device
    lo: float            # value at macro 0
    hi: float            # value at macro 127
    roles: tuple = ALL   # which mic chains


@dataclass(frozen=True)
class Macro:
    name: str
    default: float       # 0..127
    help: str
    targets: tuple
    pad_level: bool = False  # mapped straight from the Drum Rack (not via the pad rack)

    def value(self, t: Target) -> float:
        return t.lo + (t.hi - t.lo) * self.default / 127


MACROS: tuple[Macro, ...] = (
    Macro("CLOSE", 127, "Nivel de todos los micros cercanos (0 dB arriba del todo).",
          (Target("utility", "Gain", 0.0, 1.0, ("close",)),)),
    Macro("OVERHEAD", 127, "Nivel de los overheads.",
          (Target("utility", "Gain", 0.0, 1.0, ("overhead",)),)),
    Macro("ROOM", 127, "Nivel del room.",
          (Target("utility", "Gain", 0.0, 1.0, ("room",)),)),
    Macro("ROOM SMASH", 0, "Compresión bestia del room (Glue 10:1 con soft clip). 0 = apagado.",
          (Target("glue", "Threshold", 0.0, -30.0, ("room",)),
           Target("glue", "Makeup", 0.0, 12.0, ("room",)),
           Target("glue", "DryWet", 0.0, 1.0, ("room",)))),
    Macro("DISTANCE", 0, "Te alejas de la batería: bajan cercanos y OH, el room se queda.",
          (Target("sampler", "VolumeAndPan/Volume", -12.0, -36.0, ("close",)),
           Target("sampler", "VolumeAndPan/Volume", -12.0, -21.0, ("overhead",)))),
    Macro("DECAY", 127, "Longitud de las colas. Arriba = natural; abajo = seco y corto.",
          (Target("sampler", "VolumeAndPan/Envelope/DecayTime", 60.0, 12000.0),
           Target("sampler", "VolumeAndPan/Envelope/ReleaseTime", 60.0, 12000.0))),
    Macro("DYNAMICS", 0, "Exagera la diferencia suave/fuerte (Vel > Vol del Sampler). 0 = como se tocó.",
          (Target("sampler", "VolumeAndPan/VolumeVelScale", 0.0, 1.0),)),
    Macro("TUNE", 63.5, "Afinación de todo el kit, ±12 semitonos. Centro = original.",
          (Target("sampler", "Pitch/TransposeKey", -12.0, 12.0),)),
    Macro("WIDTH", 63.5, "Anchura estéreo de OH y room. Centro = original, abajo = mono.",
          (Target("utility", "StereoWidth", 0.0, 2.0, ("overhead", "room")),)),
    Macro("HUMANIZE", 0, "Varía la velocity al azar para que no suene siempre el mismo golpe.",
          (Target("velocity", "Random", 0.0, 32.0),), pad_level=True),
)

INNER = tuple(m for m in MACROS if not m.pad_level)
