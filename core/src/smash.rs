//! Smash: la compresión bestia del room. Los mismos recorridos que la macro del Drum Rack: el umbral baja de 0 a −30 dB,
//! la ganancia sube de 0 a 12 y la mezcla, de 0 a 1; ratio 10:1, ataque corto, soltar en 200 ms y recorte suave.

const RATIO: f32 = 10.0;
const ATTACK_S: f32 = 0.0003;
const RELEASE_S: f32 = 0.2;

#[derive(Default)]
pub struct Smash {
    /// Reducción en curso (dB, ≥ 0).
    gr: f32,
    attack: f32,
    release: f32,
}

fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.5 { x } else { x.signum() * (0.5 + 0.5 * ((a - 0.5) * 2.0).tanh()) }
}

impl Smash {
    pub fn prepare(&mut self, sr: f32) {
        self.attack = 1.0 - (-1.0 / (ATTACK_S * sr)).exp();
        self.release = 1.0 - (-1.0 / (RELEASE_S * sr)).exp();
        self.gr = 0.0;
    }

    pub fn reset(&mut self) {
        self.gr = 0.0;
    }

    /// Reducción de ahora mismo (dB).
    pub fn reduction_db(&self) -> f32 {
        self.gr
    }

    /// `amount` de 0 a 1 al empezar y al acabar el tramo. A 0 no toca nada.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32], from: f32, to: f32) {
        if from <= 0.0 && to <= 0.0 {
            self.gr = 0.0;
            return;
        }
        let step = (to - from) / l.len().max(1) as f32;
        let mut a = from;
        for (x, y) in l.iter_mut().zip(r) {
            a += step;
            let level = crate::gain_to_db(x.abs().max(y.abs()));
            let want = (level + 30.0 * a).max(0.0) * (1.0 - 1.0 / RATIO);
            self.gr += (want - self.gr) * if want > self.gr { self.attack } else { self.release };
            let g = crate::db_to_gain(12.0 * a - self.gr);
            *x += (soft_clip(*x * g) - *x) * a;
            *y += (soft_clip(*y * g) - *y) * a;
        }
    }
}
