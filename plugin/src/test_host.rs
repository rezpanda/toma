//! Host de mentira para los tests de la UI y `examples/render_ui.rs`: aplica de verdad lo que la UI manda a los parámetros
//! y cuenta los gestos (begin/end), que deben ir emparejados.

use crate::params::TomaParams;
use crate::{Shared, TomaPlugin};
use auto_sample_core::engine::Engine;
use nih_plug::prelude::*;
use nih_plug::wrapper::state::PluginState;
use std::path::Path;
use std::sync::Mutex;

#[derive(Default)]
pub struct TestHost {
    /// Gestos abiertos y cambios recibidos, por nombre de parámetro.
    pub open: Mutex<Vec<String>>,
    pub changes: Mutex<Vec<(String, f32)>>,
    pub unbalanced: Mutex<Vec<String>>,
}

fn name(p: ParamPtr) -> String {
    // SAFETY: los punteros vienen de parámetros vivos.
    unsafe { p.name().to_owned() }
}

impl GuiContext for TestHost {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Vst3
    }
    fn request_resize(&self) -> bool {
        true
    }
    unsafe fn raw_begin_set_parameter(&self, p: ParamPtr) {
        self.open.lock().unwrap().push(name(p));
    }
    unsafe fn raw_set_parameter_normalized(&self, p: ParamPtr, v: f32) {
        let n = name(p);
        if !self.open.lock().unwrap().contains(&n) {
            self.unbalanced.lock().unwrap().push(format!("{n}: cambio fuera de un gesto"));
        }
        // SAFETY: ver `name`; sin audio corriendo.
        unsafe { p.set_normalized_value(v) };
        self.changes.lock().unwrap().push((n, v));
    }
    unsafe fn raw_end_set_parameter(&self, p: ParamPtr) {
        let n = name(p);
        let mut open = self.open.lock().unwrap();
        match open.iter().position(|x| *x == n) {
            Some(i) => {
                open.remove(i);
            }
            None => self.unbalanced.lock().unwrap().push(format!("{n}: end sin begin")),
        }
    }
    fn get_state(&self) -> PluginState {
        unimplemented!()
    }
    fn set_state(&self, _: PluginState) {}
}

/// Parámetros con algunos valores en sus unidades, por id.
pub fn params_with(values: &[(&str, f32)]) -> TomaParams {
    let params = TomaParams::default();
    for (id, ptr, _) in params.param_map() {
        if let Some((_, v)) = values.iter().find(|(k, _)| *k == id) {
            // SAFETY: punteros de unos parámetros vivos; sin audio corriendo.
            unsafe { ptr.set_normalized_value(ptr.preview_normalized(*v)) };
        }
    }
    params
}

/// El plugin por dentro, sin host: el mismo motor, cargador y reparto de notas que `process`.
pub struct Rig {
    pub params: TomaParams,
    pub shared: Shared,
    pub engine: Engine,
}

impl Rig {
    pub fn new(params: TomaParams, sample_rate: f64) -> Rig {
        let shared = Shared::default();
        let mut engine = Engine::new(shared.monitor.clone());
        engine.prepare(sample_rate);
        Rig { params, shared, engine }
    }

    /// Abre una toma y espera a que esté en el motor.
    pub fn open(&mut self, folder: &Path) {
        self.shared.loader.open(folder, &self.params.take, &self.params.pads);
        self.settle();
    }

    /// Espera al cargador y cambia de kit.
    pub fn settle(&mut self) {
        self.shared.loader.wait();
        if let Some(k) = self.shared.loader.take_for_audio() {
            self.engine.set_kit(k);
            self.run(4096);
            self.engine.swap();
        }
    }

    pub fn note(&mut self, note: u8, velocity: u8) {
        self.engine.note_on(note, velocity, &self.params.macros());
    }

    pub fn run(&mut self, samples: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (vec![0.0; samples], vec![0.0; samples]);
        for (a, b) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
            self.engine.render(a, b, &self.params.macros());
        }
        (l, r)
    }
}

/// Que el plugin de verdad se pueda crear sin host.
pub fn plugin() -> TomaPlugin {
    TomaPlugin::default()
}
