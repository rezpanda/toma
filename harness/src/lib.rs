//! Tomas sintéticas para las pruebas (ráfagas de ruido que caen, con los golpes en sitios conocidos) y cómo tocarlas.

use auto_sample_core::audio::{Depth, write_wav};
use std::path::{Path, PathBuf};

pub const SR: u32 = 44_100;

pub struct Noise(u64);

impl Noise {
    pub fn new(seed: u64) -> Self {
        Noise(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    /// De −1 a 1.
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) as f32
    }
}

/// Una pieza de la toma: nombre, cuerpo (Hz; 0 = ruido), caída (s) y golpes (segundo, amplitud).
pub struct Piece<'a> {
    pub name: &'a str,
    pub hz: f32,
    pub decay: f32,
    pub hits: &'a [(f32, f32)],
}

/// Escribe un micro cercano por pieza (mono duplicado, con sangrado de las demás), un ROOM retrasado 10 ms y un OVERHEAD.
pub fn write_take(dir: &Path, pieces: &[Piece], seconds: f32) {
    std::fs::create_dir_all(dir).unwrap();
    let sr = SR as f32;
    let n = (seconds * sr) as usize;
    let mut rnd = Noise::new(7);
    let direct: Vec<Vec<f32>> = pieces
        .iter()
        .map(|p| {
            let mut x = vec![0.0f32; n];
            for &(t, a) in p.hits {
                let i0 = (t * sr) as usize;
                for i in i0..n.min(i0 + (p.decay * 10.0 * sr) as usize) {
                    let s = (i - i0) as f32 / sr;
                    let tone = if p.hz > 0.0 { (std::f32::consts::TAU * p.hz * s + 1.2).sin() } else { 0.0 };
                    let mix = if p.hz > 0.0 { 0.75 * tone + 0.25 * rnd.next() * (-s * 60.0).exp() } else { rnd.next() };
                    x[i] += a * (-s / p.decay).exp() * mix;
                }
            }
            x
        })
        .collect();
    let mix: Vec<f32> = (0..n).map(|i| direct.iter().map(|d| d[i]).sum()).collect();
    let mut save = |name: &str, f: &dyn Fn(usize) -> (f32, f32)| {
        let (mut l, mut r) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for i in 0..n {
            let hiss = rnd.next() * 1e-5;
            let (a, b) = f(i);
            l.push(a + hiss);
            r.push(b + hiss);
        }
        write_wav(&dir.join(name), &[&l, &r], SR, Depth::Int24).unwrap();
    };
    for (p, d) in pieces.iter().zip(&direct) {
        save(&format!("{}.wav", p.name), &|i| {
            let v = d[i] + 0.05 * (mix[i] - d[i]);
            (v, v)
        });
    }
    let late = (0.010 * sr) as usize;
    save("ROOM.wav", &|i| {
        let v = if i >= late { 0.5 * mix[i - late] } else { 0.0 };
        (v, v * 0.9)
    });
    save("OVERHEAD.wav", &|i| (mix[i] * 0.7, mix[i] * 0.6));
}

/// Una carpeta temporal propia de la prueba, vacía.
pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("toma-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Una toma que se parece a una de verdad, para enseñar la ventana: seis piezas, una con dos micros, golpes de flojo a
/// fuerte, algunos a la vez (no valen) y un plato que ningún micro cercano explica.
pub fn demo_take(dir: &Path) {
    let mut rnd = Noise::new(21);
    // cada pieza, en su rato; de flojo a fuerte con altibajos
    let mut run = |t0: f32, n: usize, gap: f32| -> Vec<(f32, f32)> {
        (0..n)
            .map(|k| {
                let up = k as f32 / (n - 1) as f32;
                let db = (-34.0 + 34.0 * up.powf(0.8) + 3.0 * rnd.next()).min(-0.5);
                (t0 + gap * (k as f32 + 0.12 * rnd.next()), 0.7 * 10f32.powf(db / 20.0))
            })
            .collect()
    };
    let mut kick = run(1.0, 16, 1.0);
    let mut snare = run(18.5, 22, 0.9);
    let (tom, floor, hat) = (run(39.5, 12, 1.1), run(54.0, 10, 1.3), run(68.0, 18, 0.7));
    let bell = run(82.0, 7, 1.2);
    // a la vez que otra pieza
    kick.extend([(24.82, 0.3), (72.36, 0.4)]);
    snare.extend([(70.18, 0.35)]);
    write_take(
        dir,
        &[
            Piece { name: "KICK IN", hz: 55.0, decay: 0.16, hits: &kick },
            Piece { name: "KICK OUT", hz: 48.0, decay: 0.24, hits: &kick },
            Piece { name: "CAJA", hz: 190.0, decay: 0.12, hits: &snare },
            Piece { name: "TOM", hz: 120.0, decay: 0.3, hits: &tom },
            Piece { name: "GOLIAT", hz: 75.0, decay: 0.4, hits: &floor },
            Piece { name: "CHARLES", hz: 0.0, decay: 0.05, hits: &hat },
            Piece { name: "CENCERRO", hz: 560.0, decay: 0.15, hits: &bell },
        ],
        92.0,
    );
}

/// Muchas piezas y muchos micros en la primera: lo que más aprieta la ventana.
pub fn crowded_take(dir: &Path) {
    let names = [
        "KICK IN", "KICK OUT", "KICK SUB", "KICK TRIGGER", "SNARE TOP", "SNARE BOTTOM", "HIHAT", "TOM1", "TOM2", "FLOOR", "CRASH", "RIDE", "CHINA", "CENCERRO", "PANDERETA",
        "BLOQUEDEMADERA",
    ];
    let piece = |n: &str| n.split(' ').next().unwrap().to_owned();
    let mut kinds: Vec<String> = Vec::new();
    let hits: Vec<Vec<(f32, f32)>> = names
        .iter()
        .map(|n| {
            let p = piece(n);
            let k = kinds.iter().position(|x| *x == p).unwrap_or_else(|| {
                kinds.push(p);
                kinds.len() - 1
            });
            (0..5).map(|i| (0.5 + k as f32 * 3.0 + i as f32 * 0.55, 0.05 * 1.8f32.powi(i))).collect()
        })
        .collect();
    let pieces: Vec<Piece> = names.iter().zip(&hits).enumerate().map(|(i, (name, hits))| Piece { name, hz: 60.0 + 45.0 * i as f32, decay: 0.08, hits }).collect();
    write_take(dir, &pieces, 40.0);
}
