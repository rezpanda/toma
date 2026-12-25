//! Toma (crates `auto-sample*`) como plugin: un instrumento VST3 y CLAP con nih-plug; el AU sale del CLAP con clap-wrapper.
//! Los ids que guardan los proyectos (CLAP, clase VST3, códigos AU, ids de parámetros) no cambian nunca.
//!
//! - El motor es `Engine`, de la librería. El bloque se parte en cada nota: los golpes caen en su muestra.
//! - El kit se construye en un hilo (`loader`) y entra en el audio con un intercambio, sin reservar ni liberar ahí.
//! - Al exportar (offline), si el kit aún se está construyendo, se espera: un render no puede salir a medias.
//! - La latencia declarada son los 3 ms que los samples llevan antes del ataque.

// `nih_export_vst3!` (vst3_com) deja un punto y coma en una macro: aviso de la dependencia.
#![allow(semicolon_in_expressions_from_non_local_macros)]

pub mod editor;
pub mod loader;
pub mod panel;
pub mod params;
pub mod play;
pub mod test_host;
pub mod theme;
pub mod views;
pub mod widgets;

use auto_sample_core::engine::{self, Engine, Monitor};
use auto_sample_core::kit::Kit;
use loader::Loader;
use nih_plug::prelude::*;
use params::TomaParams;
use std::sync::{Arc, RwLockReadGuard};

/// Lo que puede durar un golpe: 4 s de la toma, a la mitad de velocidad.
const TAIL_S: f32 = 8.0;

/// Lo que comparten el audio y la ventana.
#[derive(Default)]
pub struct Shared {
    pub monitor: Arc<Monitor>,
    pub loader: Arc<Loader>,
}

pub enum Task {
    /// Libera el kit que el audio ha soltado.
    Clean,
}

pub struct TomaPlugin {
    params: Arc<TomaParams>,
    shared: Arc<Shared>,
    engine: Engine,
    /// Un kit que el motor ha soltado y todavía no ha encontrado quien lo libere.
    spent: Option<Arc<Kit>>,
    offline: bool,
    sample_rate: f32,
}

impl Default for TomaPlugin {
    fn default() -> Self {
        let shared = Arc::new(Shared::default());
        TomaPlugin { params: Arc::new(TomaParams::default()), engine: Engine::new(shared.monitor.clone()), shared, spent: None, offline: false, sample_rate: 44_100.0 }
    }
}

fn read<T>(l: &std::sync::RwLock<T>) -> RwLockReadGuard<'_, T> {
    l.read().unwrap_or_else(|e| e.into_inner())
}

impl TomaPlugin {
    fn retire(&mut self, old: Option<Arc<Kit>>, context: &mut impl ProcessContext<Self>) {
        if let Some(k) = self.spent.take().or(old) {
            self.spent = self.shared.loader.give_back(k);
            context.execute_background(Task::Clean);
        }
    }
}

impl Plugin for TomaPlugin {
    const NAME: &'static str = "Toma";
    const VENDOR: &'static str = "rezpanda";
    const URL: &'static str = "https://github.com/rezpanda/auto-sample";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] =
        &[AudioIOLayout { main_input_channels: None, main_output_channels: NonZeroU32::new(2), ..AudioIOLayout::const_default() }];
    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = Task;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn task_executor(&mut self) -> TaskExecutor<Self> {
        let loader = self.shared.loader.clone();
        Box::new(move |Task::Clean| loader.clean())
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone(), self.shared.clone())
    }

    fn initialize(&mut self, _layout: &AudioIOLayout, buffer: &BufferConfig, context: &mut impl InitContext<Self>) -> bool {
        self.offline = buffer.process_mode == ProcessMode::Offline;
        self.sample_rate = buffer.sample_rate;
        self.engine.prepare(buffer.sample_rate as f64);
        context.set_latency_samples(self.engine.latency() as u32);
        // el estado del proyecto ya está puesto: la toma que pida, con sus pads
        self.shared.loader.apply(&self.params.pads);
        self.shared.loader.ensure(&read(&self.params.take), &self.params.pads);
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        if self.offline {
            self.shared.loader.wait();
        }
        // un solo kit viejo en tránsito: no se coge otro hasta que alguien se lo lleve
        if self.spent.is_some() {
            self.retire(None, context);
        } else if let Some(kit) = self.shared.loader.take_for_audio() {
            let old = self.engine.set_kit(kit);
            self.retire(old, context);
        }
        if self.spent.is_none() {
            let old = self.engine.swap();
            self.retire(old, context);
        }

        let macros = self.params.macros();
        let n = buffer.samples();
        let [l, r] = buffer.as_slice() else { return ProcessStatus::Error("hacen falta dos canales") };
        let mut at = 0;
        let mut event = context.next_event();
        while at < n {
            while let Some(e) = event {
                if e.timing() as usize > at {
                    break;
                }
                if let NoteEvent::NoteOn { note, velocity, .. } = e {
                    self.engine.note_on(note, (velocity * 127.0).round() as u8, &macros);
                }
                event = context.next_event();
            }
            let end = event.map_or(n, |e| (e.timing() as usize).clamp(at + 1, n));
            self.engine.render(&mut l[at..end], &mut r[at..end], &macros);
            at = end;
        }
        ProcessStatus::Tail((TAIL_S * self.sample_rate) as u32)
    }
}

impl ClapPlugin for TomaPlugin {
    const CLAP_ID: &'static str = "com.rezpanda.auto-sample";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("De una toma de batería en directo a un kit por velocity, con todos sus micros");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::Instrument, ClapFeature::Sampler, ClapFeature::Drum, ClapFeature::Stereo];
}

impl Vst3Plugin for TomaPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"AutoSampleRzpd01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Instrument, Vst3SubCategory::Drum, Vst3SubCategory::Sampler, Vst3SubCategory::Stereo];
}

nih_export_clap!(TomaPlugin);
nih_export_vst3!(TomaPlugin);

/// Pico de salida (dBFS), para la ventana.
pub fn output_peak_db(s: &Shared) -> f32 {
    engine::peak_db(&s.monitor)
}
