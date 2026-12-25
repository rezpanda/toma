//! Leer un sample a otra velocidad: sinc con ventana de Kaiser, en tabla, con el corte ajustado a la velocidad para que
//! subir el tono no pliegue los agudos.

use std::sync::OnceLock;

pub const TAPS: usize = 48;
const HALF: isize = TAPS as isize / 2;
const PHASES: usize = 512;
const BETA: f64 = 8.5;
/// Cortes disponibles, por octavas de velocidad: 1, 2^¼ … 8.
const PER_OCTAVE: f64 = 4.0;
const BANKS: usize = 13;

pub struct Sinc {
    /// Por corte, `PHASES + 1` filas de `TAPS`.
    banks: Vec<Vec<[f32; TAPS]>>,
}

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > 1e-12 * sum {
        term *= (x / (2.0 * k)).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

impl Sinc {
    /// La tabla, hecha una vez (tarda unos milisegundos: se pide antes de empezar el audio).
    pub fn get() -> &'static Sinc {
        static TABLE: OnceLock<Sinc> = OnceLock::new();
        TABLE.get_or_init(|| {
            let banks = (0..BANKS)
                .map(|b| {
                    // a velocidad 1 se deja pasar hasta 0,94 de Nyquist
                    let fc = 0.94 / 2f64.powf(b as f64 / PER_OCTAVE);
                    (0..=PHASES)
                        .map(|p| {
                            let frac = p as f64 / PHASES as f64;
                            let mut row = [0.0f64; TAPS];
                            for (k, v) in row.iter_mut().enumerate() {
                                let x = (k as isize - HALF + 1) as f64 - frac;
                                let w = x / HALF as f64;
                                let win = if w.abs() < 1.0 { bessel_i0(BETA * (1.0 - w * w).sqrt()) / bessel_i0(BETA) } else { 0.0 };
                                let a = std::f64::consts::PI * x * fc;
                                *v = win * if x.abs() < 1e-12 { fc } else { fc * a.sin() / a };
                            }
                            let sum: f64 = row.iter().sum();
                            row.map(|v| (v / sum) as f32)
                        })
                        .collect()
                })
                .collect();
            Sinc { banks }
        })
    }

    /// Los coeficientes para leer a `rate` en la fracción `frac`, y la primera muestra respecto a la entera.
    #[inline]
    pub fn kernel(&self, rate: f64, frac: f64) -> [f32; TAPS] {
        let b = if rate <= 1.0 { 0 } else { ((rate.log2() * PER_OCTAVE).ceil() as usize).min(BANKS - 1) };
        let x = frac * PHASES as f64;
        let i = (x as usize).min(PHASES - 1);
        let t = (x - i as f64) as f32;
        let (a, c) = (&self.banks[b][i], &self.banks[b][i + 1]);
        std::array::from_fn(|k| a[k] + (c[k] - a[k]) * t)
    }
}

/// `x` en la posición entera `i` más la fracción del núcleo; fuera del sample, silencio.
#[inline]
pub fn read(x: &[f32], i: isize, kernel: &[f32; TAPS]) -> f32 {
    let first = i - HALF + 1;
    if first >= 0 && first as usize + TAPS <= x.len() {
        let s = &x[first as usize..first as usize + TAPS];
        // por grupos de 8: el compilador lo vectoriza
        let mut acc = [0.0f32; 8];
        for (a, b) in s.chunks_exact(8).zip(kernel.chunks_exact(8)) {
            for k in 0..8 {
                acc[k] += a[k] * b[k];
            }
        }
        return acc.iter().sum();
    }
    kernel.iter().enumerate().map(|(k, c)| x.get((first + k as isize) as usize).map_or(0.0, |v| v * c)).sum()
}
