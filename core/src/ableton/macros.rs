//! Las diez macros del Drum Rack: una tabla manda en todo.
//!
//! La macro N del Drum Rack mueve la N del rack de cada pad, y esa, los dispositivos de las cadenas de sus micros. HUMANIZE
//! va directa al Velocity que abre cada pad, antes de las cadenas: todos los micros reciben la misma velocity al azar y
//! tocan el mismo golpe.

use crate::engine::Macros;
use crate::session::Role;

#[derive(Clone, Copy, PartialEq)]
pub enum Device {
    Sampler,
    Utility,
    Glue,
    Velocity,
}

pub struct Target {
    pub device: Device,
    pub param: &'static str,
    /// Valor con la macro a 0 y a 127.
    pub lo: f64,
    pub hi: f64,
    pub roles: &'static [Role],
}

pub struct Macro {
    pub name: &'static str,
    /// Posición (0–127) para unos ajustes del plugin.
    pub position: fn(&Macros) -> f64,
    pub targets: &'static [Target],
    /// Conectada al Drum Rack sin pasar por el rack del pad.
    pub pad_level: bool,
}

impl Target {
    pub fn value(&self, position: f64) -> f64 {
        self.lo + (self.hi - self.lo) * position / 127.0
    }
}

const ALL: &[Role] = &[Role::Close, Role::Overhead, Role::Room];
const CLOSE: &[Role] = &[Role::Close];
const OH: &[Role] = &[Role::Overhead];
const ROOM: &[Role] = &[Role::Room];
const WIDE: &[Role] = &[Role::Overhead, Role::Room];

const DECAY_MS: (f64, f64) = (60.0, 12_000.0);

const fn t(device: Device, param: &'static str, lo: f64, hi: f64, roles: &'static [Role]) -> Target {
    Target { device, param, lo, hi, roles }
}

pub const MACROS: [Macro; 10] = [
    Macro { name: "CLOSE", position: |m| m.close as f64 * 127.0, targets: &[t(Device::Utility, "Gain", 0.0, 1.0, CLOSE)], pad_level: false },
    Macro { name: "OVERHEAD", position: |m| m.overhead as f64 * 127.0, targets: &[t(Device::Utility, "Gain", 0.0, 1.0, OH)], pad_level: false },
    Macro { name: "ROOM", position: |m| m.room as f64 * 127.0, targets: &[t(Device::Utility, "Gain", 0.0, 1.0, ROOM)], pad_level: false },
    Macro {
        name: "ROOM SMASH",
        position: |m| m.smash as f64 * 127.0,
        targets: &[t(Device::Glue, "Threshold", 0.0, -30.0, ROOM), t(Device::Glue, "Makeup", 0.0, 12.0, ROOM), t(Device::Glue, "DryWet", 0.0, 1.0, ROOM)],
        pad_level: false,
    },
    Macro {
        name: "DISTANCE",
        position: |m| m.distance as f64 * 127.0,
        targets: &[t(Device::Sampler, "VolumeAndPan/Volume", -12.0, -36.0, CLOSE), t(Device::Sampler, "VolumeAndPan/Volume", -12.0, -21.0, OH)],
        pad_level: false,
    },
    Macro {
        name: "DECAY",
        position: |m| m.decay_seconds().map_or(127.0, |s| ((s as f64 * 1000.0 - DECAY_MS.0) / (DECAY_MS.1 - DECAY_MS.0) * 127.0).clamp(0.0, 127.0)),
        targets: &[
            t(Device::Sampler, "VolumeAndPan/Envelope/DecayTime", DECAY_MS.0, DECAY_MS.1, ALL),
            t(Device::Sampler, "VolumeAndPan/Envelope/ReleaseTime", DECAY_MS.0, DECAY_MS.1, ALL),
        ],
        pad_level: false,
    },
    Macro { name: "DYNAMICS", position: |m| m.dynamics as f64 * 127.0, targets: &[t(Device::Sampler, "VolumeAndPan/VolumeVelScale", 0.0, 1.0, ALL)], pad_level: false },
    Macro { name: "TUNE", position: |m| (m.tune as f64 + 12.0) / 24.0 * 127.0, targets: &[t(Device::Sampler, "Pitch/TransposeKey", -12.0, 12.0, ALL)], pad_level: false },
    Macro { name: "WIDTH", position: |m| m.width as f64 / 2.0 * 127.0, targets: &[t(Device::Utility, "StereoWidth", 0.0, 2.0, WIDE)], pad_level: false },
    Macro { name: "HUMANIZE", position: |m| m.humanize as f64 * 127.0, targets: &[t(Device::Velocity, "Random", 0.0, 32.0, ALL)], pad_level: true },
];
