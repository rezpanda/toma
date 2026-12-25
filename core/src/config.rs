//! Lo que define un kit y se guarda con el proyecto: la carpeta, los ajustes de detección, las notas y los golpes quitados
//! a mano. Con lo mismo sale siempre el mismo kit.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VelMode {
    /// Todos los golpes, lo más cerca posible de su nivel real.
    Spread,
    /// Uno por velocity: la dinámica exacta, con menos golpes.
    Strict,
    /// Repartidos por orden, sin mirar el nivel.
    Rank,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuning {
    /// Subida (dB) para llamar golpe a algo.
    pub rise_db: f32,
    /// Cuánto más fuerte debe oírse en sus micros que en los de las demás piezas (dB).
    pub sep_db: f32,
    /// Golpes más flojos que el más fuerte de la pieza + esto: fuera (dB).
    pub floor_db: f32,
    /// Buscar en overheads y room golpes que ningún micro cercano explica.
    pub foreign: bool,
    pub max_layers: usize,
    pub vel_mode: VelMode,
    /// dB entre velocity 127 y 1.
    pub vel_range_db: f32,
    /// Dónde termina la cola (dB bajo el pico).
    pub sil_db: f32,
    /// Un sample que cubre varias velocities sigue el nivel que habría entre los golpes vecinos, en vez de sonar siempre igual.
    pub interpolate: bool,
    /// Cuánto sitio limpio se pide alrededor de un golpe: 1 = 80 ms antes y 150 después; 0, casi nada.
    pub clean: f32,
    /// Al repetir una nota, se turnan los golpes que caen en la misma velocity y no caben (round robin).
    pub alternate: bool,
    /// Rango, golpe más flojo, capas, reparto e interpolación salen de los golpes de cada pieza (`fit::resolve`) y no de aquí.
    /// Apagado en `Default`: es lo que leen los proyectos de antes, que tienen que sonar igual.
    pub auto: bool,
}

impl Tuning {
    /// Lo que trae el plugin en una toma nueva.
    pub fn factory() -> Self {
        Tuning { auto: true, ..Default::default() }
    }
    /// En automático, sin las cifras que no se usan: dos ajustes que hacen lo mismo son iguales.
    fn plain(self) -> Self {
        if !self.auto {
            return self;
        }
        Tuning { rise_db: self.rise_db, sep_db: self.sep_db, foreign: self.foreign, sil_db: self.sil_db, clean: self.clean, alternate: self.alternate, ..Tuning::factory() }
    }
    /// Pasa a automático.
    pub fn automatic(self) -> Self {
        Tuning { auto: true, ..self }.plain()
    }
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning { rise_db: 9.0, sep_db: 10.0, floor_db: -40.0, foreign: true, max_layers: 64, vel_mode: VelMode::Spread, vel_range_db: 36.0, sil_db: -60.0, interpolate: false, clean: 1.0, alternate: false, auto: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KitConfig {
    /// Carpeta con las pistas (vacía: todavía no hay toma).
    pub folder: String,
    /// Nombre y largo de sus archivos (`Session::files`): para reconocer la toma si se mueve la carpeta.
    pub files: Vec<(String, usize)>,
    pub tuning: Tuning,
    /// Piezas con ajustes propios. Lo de buscar golpes ajenos es de toda la toma y sale de `tuning`.
    pub pieces: BTreeMap<String, Tuning>,
    /// Golpes quitados a mano: pieza → muestra del ataque.
    pub excluded: BTreeMap<String, Vec<usize>>,
    /// Golpes metidos a mano, digan lo que digan los ajustes: pieza → muestra del ataque.
    pub included: BTreeMap<String, Vec<usize>>,
}

impl KitConfig {
    /// Los ajustes con los que se corta una pieza.
    pub fn tuning_for(&self, piece: &str) -> &Tuning {
        self.pieces.get(piece).unwrap_or(&self.tuning)
    }
    /// Quita un golpe (`on` = false) o lo mete digan lo que digan los ajustes.
    pub fn force(&mut self, piece: &str, onset: usize, on: bool, sr: f64) {
        self.forget(piece, onset, sr);
        let list = if on { &mut self.included } else { &mut self.excluded };
        list.entry(piece.to_owned()).or_default().push(onset);
    }
    /// Olvida lo decidido a mano sobre un golpe: vuelven a mandar los ajustes.
    pub fn forget(&mut self, piece: &str, onset: usize, sr: f64) {
        let near = (crate::detect::SAME_S * sr) as usize;
        for map in [&mut self.included, &mut self.excluded] {
            if let Some(v) = map.get_mut(piece) {
                v.retain(|e| e.abs_diff(onset) > near);
            }
            map.retain(|_, v| !v.is_empty());
        }
    }
    /// Si todas las piezas alternan golpes parecidos.
    pub fn alternates(&self) -> bool {
        self.tuning.alternate && self.pieces.values().all(|p| p.alternate)
    }
    /// Alternar o no en todas, sin tocar lo demás de cada una.
    pub fn alternate_all(&mut self, on: bool) {
        self.tuning.alternate = on;
        self.pieces.values_mut().for_each(|p| p.alternate = on);
        let all = &self.tuning;
        self.pieces.retain(|_, p| p != all);
    }
    /// Los mismos ajustes para todas.
    pub fn tune_all(&mut self, t: Tuning) {
        self.pieces.clear();
        self.tuning = t.plain();
    }
    /// Ajustes solo para una pieza.
    pub fn tune_piece(&mut self, piece: &str, t: Tuning) {
        let t = t.plain();
        self.tuning.foreign = t.foreign;
        self.pieces.values_mut().for_each(|p| p.foreign = t.foreign);
        if t == self.tuning {
            self.pieces.remove(piece);
        } else {
            self.pieces.insert(piece.to_owned(), t);
        }
    }
}

/// Ajustes de un pad que se oyen al momento, sin volver a cortar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PadConfig {
    pub note: Option<u8>,
    pub level_db: f32,
    pub tune: f32,
    /// Micro → nivel (dB) y si está callado.
    pub mics: BTreeMap<String, (f32, bool)>,
}

impl Default for PadConfig {
    fn default() -> Self {
        PadConfig { note: None, level_db: 0.0, tune: 0.0, mics: BTreeMap::new() }
    }
}

pub type PadConfigs = BTreeMap<String, PadConfig>;
