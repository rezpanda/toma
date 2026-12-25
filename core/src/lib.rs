//! El núcleo de Toma, sin dependencias del framework de plugin: de una carpeta con las pistas de una toma de batería en
//! directo a un kit por velocity que se toca (`engine`) o se exporta como Drum Rack de Ableton Live (`export`).
//!
//! Es el port de la versión en Python (`src/auto_sample`), que sigue siendo la referencia: `tools/compara_python.sh`
//! compara golpes, velocities, samples y rack con los suyos.

pub mod ableton;
pub mod audio;
pub mod config;
pub mod detect;
pub mod engine;
pub mod export;
pub mod fit;
pub mod kit;
pub mod notes;
pub mod plan;
pub mod session;
pub mod sinc;
pub mod smash;
pub mod velocity;

/// Los errores son frases para quien usa el plugin: en español y con la salida.
pub type Result<T> = std::result::Result<T, String>;

pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

pub fn gain_to_db(g: f32) -> f32 {
    20.0 * g.max(1e-9).log10()
}
