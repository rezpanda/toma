//! Parámetros del plugin: las diez macros del Drum Rack y la salida. Los ids **no se cambian nunca**: los DAW los guardan en
//! los proyectos. El motor lo suaviza todo.
//!
//! La toma (carpeta, detección, golpes quitados) y los ajustes de cada pad no son parámetros del host, porque cambian con
//! el kit: se guardan con el proyecto.

use crate::widgets::{fmt_db, parse_number};
use auto_sample_core::config::{KitConfig, PadConfigs, Tuning};
use auto_sample_core::engine::Macros;
use auto_sample_core::{db_to_gain, gain_to_db};
use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::sync::atomic::{AtomicU8, AtomicU16};
use std::sync::{Arc, RwLock};

#[derive(Params)]
pub struct TomaParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,
    /// Tamaño de toda la interfaz (%).
    #[persist = "zoom"]
    pub zoom: Arc<AtomicU16>,
    /// Tema de color (índice de `theme::THEMES`).
    #[persist = "ui-theme"]
    pub theme: Arc<AtomicU8>,
    /// Vista: 0 editar, 1 tocar (con la que se abre).
    #[persist = "view"]
    pub view: Arc<AtomicU8>,
    /// La toma y cómo se corta.
    #[persist = "take"]
    pub take: Arc<RwLock<KitConfig>>,
    /// Nota, nivel, tono y micros de cada pad.
    #[persist = "pads"]
    pub pads: Arc<RwLock<PadConfigs>>,

    #[id = "close"]
    pub close: FloatParam,
    #[id = "overhead"]
    pub overhead: FloatParam,
    #[id = "room"]
    pub room: FloatParam,
    #[id = "smash"]
    pub smash: FloatParam,
    #[id = "distance"]
    pub distance: FloatParam,
    #[id = "decay"]
    pub decay: FloatParam,
    #[id = "dynamics"]
    pub dynamics: FloatParam,
    #[id = "tune"]
    pub tune: FloatParam,
    #[id = "width"]
    pub width: FloatParam,
    #[id = "humanize"]
    pub humanize: FloatParam,
    #[id = "output"]
    pub output: FloatParam,
}

/// Nivel de un bus: de 0 a 1 en ganancia (a la mitad, −6 dB), escrito en dB.
fn level(name: &str) -> FloatParam {
    FloatParam::new(name, 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_value_to_string(Arc::new(|v| if v < 1e-4 { "−∞ dB".into() } else { format!("{} dB", fmt_db(gain_to_db(v), 1)) }))
        .with_string_to_value(Arc::new(|s| if s.contains('∞') { Some(0.0) } else { parse_number(s).map(|db| db_to_gain(db).min(1.0)) }))
}

/// De 0 a `max` veces, escrito en %.
fn percent(name: &str, default: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max })
        .with_value_to_string(Arc::new(|v| format!("{:.0} %", v * 100.0)))
        .with_string_to_value(Arc::new(|s| parse_number(s).map(|v| v / 100.0)))
}

impl Default for TomaParams {
    fn default() -> Self {
        TomaParams {
            editor_state: crate::editor::default_state(),
            zoom: Arc::new(AtomicU16::new(100)),
            theme: Arc::new(AtomicU8::new(0)),
            view: Arc::new(AtomicU8::new(1)),
            take: Arc::new(RwLock::new(KitConfig { tuning: Tuning::factory(), ..Default::default() })),
            pads: Default::default(),
            close: level("Close"),
            overhead: level("Overhead"),
            room: level("Room"),
            smash: percent("Room Smash", 0.0, 1.0),
            distance: percent("Distance", 0.0, 1.0),
            decay: percent("Decay", 1.0, 1.0).with_value_to_string(Arc::new(|v| if v >= 0.9995 { "entera".into() } else { format!("{:.0} %", v * 100.0) }))
                .with_string_to_value(Arc::new(|s| if s.trim().eq_ignore_ascii_case("entera") { Some(1.0) } else { parse_number(s).map(|v| v / 100.0) })),
            dynamics: percent("Dynamics", 0.0, 1.0),
            tune: FloatParam::new("Tune", 0.0, FloatRange::Linear { min: -12.0, max: 12.0 })
                .with_step_size(0.01)
                .with_value_to_string(Arc::new(|v| format!("{} st", fmt_db(v, 2))))
                .with_string_to_value(Arc::new(parse_number)),
            width: percent("Width", 1.0, 2.0),
            humanize: percent("Humanize", 0.0, 1.0),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 24.0 })
                .with_step_size(0.01)
                .with_value_to_string(Arc::new(|v| format!("{} dB", fmt_db(v, 1))))
                .with_string_to_value(Arc::new(parse_number)),
        }
    }
}

impl TomaParams {
    pub fn macros(&self) -> Macros {
        Macros {
            close: self.close.value(),
            overhead: self.overhead.value(),
            room: self.room.value(),
            smash: self.smash.value(),
            distance: self.distance.value(),
            decay: self.decay.value(),
            dynamics: self.dynamics.value(),
            tune: self.tune.value(),
            width: self.width.value(),
            humanize: self.humanize.value(),
            output_db: self.output.value(),
        }
    }

    /// Las filas de Mezcla, en orden, con su ayuda.
    pub fn rows(&self) -> [(&FloatParam, &'static str); 11] {
        [
            (&self.close, "Nivel de los micros cercanos de todo el kit."),
            (&self.overhead, "Nivel de los overheads."),
            (&self.room, "Nivel del room."),
            (&self.smash, "Compresión muy fuerte del room (10:1, con recorte suave). A 0, el room como se grabó."),
            (&self.distance, "Te alejas de la batería: bajan los cercanos (hasta 24 dB) y los overheads (hasta 9), y el room se queda."),
            (&self.decay, "Largo de las colas. «Entera» es lo que se grabó; hacia la izquierda, más cortas."),
            (&self.dynamics, "Exagera la diferencia entre flojo y fuerte. A 0, como se tocó."),
            (&self.tune, "Tono de todo el kit, en semitonos. El de una sola pieza está junto a su nombre."),
            (&self.width, "Anchura estéreo de overheads y room. 100 % es la grabada; 0 %, mono."),
            (&self.humanize, "Mueve la velocity al azar (hasta ±32) para que no suene siempre el mismo golpe."),
            (&self.output, "Nivel de salida. A 0 dB quedan 12 de margen, como en el Drum Rack."),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_drum_rack_ones_and_text_goes_both_ways() {
        let p = TomaParams::default();
        assert_eq!(p.macros(), Macros::default());
        for (text, p, want) in [("−6,0 dB", &p.close, 0.501), ("50 %", &p.smash, 0.5), ("−3,5 st", &p.tune, -3.5), ("150", &p.width, 1.5)] {
            let v = p.preview_plain(p.string_to_normalized_value(text).unwrap());
            assert!((v - want).abs() < 0.01, "{text}: {v}");
        }
        assert_eq!(p.close.to_string(), "0,0 dB");
        assert_eq!(p.decay.to_string(), "entera");
    }
}
