//! Las tomas sintéticas y los proyectos al azar de `tools/compara_vst3.sh`.
//! uso: cargo run --release -p auto-sample-harness --example compara_tomas -- CARPETA (ruta absoluta)
use auto_sample_core::config::{KitConfig, PadConfig, PadConfigs, Tuning, VelMode};
use auto_sample_core::kit;
use auto_sample_harness::{Noise, Piece, demo_take, write_take};
use std::fmt::Write;
use std::path::PathBuf;

fn hits(t0: f32, n: usize, gap: f32) -> Vec<(f32, f32)> {
    (0..n).map(|k| (t0 + gap * k as f32, 0.7 * 10f32.powf((-28.0 + 28.0 * k as f32 / (n - 1) as f32) / 20.0))).collect()
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap());
    let (a, b, c) = (dir.join("tomaA"), dir.join("tomaB"), dir.join("tomaC"));
    let (k, s, t) = (hits(0.5, 8, 0.8), hits(7.2, 8, 0.8), hits(13.9, 6, 0.9));
    write_take(&a, &[Piece { name: "KICK IN", hz: 55.0, decay: 0.12, hits: &k }, Piece { name: "KICK OUT", hz: 48.0, decay: 0.2, hits: &k }, Piece { name: "CAJA", hz: 190.0, decay: 0.1, hits: &s }, Piece { name: "TOM", hz: 120.0, decay: 0.15, hits: &t }], 20.0);
    write_take(&b, &[Piece { name: "KICK", hz: 70.0, decay: 0.1, hits: &k }, Piece { name: "CHARLES", hz: 0.0, decay: 0.05, hits: &s }, Piece { name: "CENCERRO", hz: 560.0, decay: 0.12, hits: &t }], 20.0);
    demo_take(&c);
    let takes = [&a, &b];
    // los ataques de cada toma, para quitar y meter golpes
    let onsets: Vec<Vec<(String, Vec<usize>, Vec<String>)>> = takes
        .iter()
        .map(|d| {
            let kit = kit::build(&KitConfig { folder: d.display().to_string(), tuning: Tuning::factory(), ..Default::default() }, &|_, _| {}).unwrap();
            kit.pads.iter().map(|p| (p.name.clone(), p.layers.iter().map(|l| p.hits[l.hit].onset).collect(), p.mics.iter().map(|m| m.name.clone()).collect())).collect::<Vec<_>>()
        })
        .collect();
    let files: Vec<_> = takes.iter().map(|d| auto_sample_core::session::scan(d).unwrap().files()).collect();
    for (i, o) in onsets.iter().enumerate() {
        eprintln!("toma {}: {:?}", ["A", "B"][i], o.iter().map(|p| (&p.0, p.1.len(), p.2.len())).collect::<Vec<_>>());
    }
    let mut rnd = Noise::new(99);
    let mut unit = move || (rnd.next() + 1.0) * 0.5;
    let mut out = String::new();
    for k in 0..40 {
        let i = k % 2;
        let mut take = KitConfig { folder: takes[i].display().to_string(), tuning: Tuning::factory(), files: files[i].clone(), ..Default::default() };
        let mut pads = PadConfigs::new();
        for (name, on, mics) in &onsets[i] {
            if unit() < 0.5 {
                take.excluded.insert(name.clone(), on.iter().copied().filter(|_| unit() < 0.3).collect());
            }
            if unit() < 0.4 {
                let mode = [VelMode::Spread, VelMode::Strict, VelMode::Rank][(unit() * 2.99) as usize];
                take.pieces.insert(name.clone(), Tuning { vel_mode: mode, vel_range_db: 20.0 + 30.0 * unit(), sil_db: -70.0 + 30.0 * unit(), max_layers: 3 + (unit() * 10.0) as usize, interpolate: unit() < 0.5, alternate: unit() < 0.5, ..Default::default() });
            }
            let mut c = PadConfig { note: (unit() < 0.7).then(|| 30 + (unit() * 50.0) as u8), level_db: -12.0 + 18.0 * unit(), tune: -5.0 + 10.0 * unit(), ..Default::default() };
            for m in mics {
                c.mics.insert(m.clone(), (-9.0 + 12.0 * unit(), unit() < 0.15));
            }
            pads.insert(name.clone(), c);
        }
        let zoom = [100, 125, 150, 200][(unit() * 3.99) as usize];
        writeln!(out, "{}\t{}\t{}\t{}\t{zoom}", serde_json::to_string(&take).unwrap(), serde_json::to_string(&pads).unwrap(), (unit() * 1.99) as u8, (unit() * 1.99) as u8).unwrap();
    }
    std::fs::write(dir.join("proyectos.tsv"), out).unwrap();
}
