//! Ajustes por pieza e interpolación de nivel entre golpes, en el motor y en el Drum Rack.

use auto_sample_core::ableton::xml;
use auto_sample_core::config::{KitConfig, Tuning};
use auto_sample_core::detect::Status;
use auto_sample_core::engine::{Engine, Macros};
use auto_sample_core::kit::{self, Kit};
use auto_sample_core::{export, gain_to_db};
use auto_sample_harness::{Piece, scratch, write_take};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// Dos piezas con pocos golpes muy separados en nivel: cada sample cubre muchas velocities.
fn take(name: &str) -> KitConfig {
    let dir = scratch(name);
    let run = |t0: f32| -> Vec<(f32, f32)> { [0.06f32, 0.12, 0.25, 0.7].iter().enumerate().map(|(k, &a)| (t0 + k as f32 * 1.2, a)).collect() };
    write_take(
        &dir,
        &[Piece { name: "KICK", hz: 55.0, decay: 0.12, hits: &run(0.5) }, Piece { name: "SNARE", hz: 190.0, decay: 0.1, hits: &run(6.0) }],
        11.5,
    );
    KitConfig { folder: dir.display().to_string(), ..Default::default() }
}

fn build(c: &KitConfig) -> Kit {
    kit::build(c, &|_, _| {}).unwrap()
}

#[test]
fn a_piece_can_have_its_own_tuning() {
    let mut c = take("piezas");
    let plain = build(&c);
    c.tune_piece("KICK", Tuning { max_layers: 2, ..Default::default() });
    let k = build(&c);
    let layers = |k: &Kit, n: &str| k.pads.iter().find(|p| p.name == n).unwrap().layers.len();
    assert_eq!((layers(&plain, "KICK"), layers(&plain, "SNARE")), (4, 4));
    assert_eq!((layers(&k, "KICK"), layers(&k, "SNARE")), (2, 4), "la otra pieza no cambia");
    c.tune_piece("KICK", Tuning::default());
    assert!(c.pieces.is_empty(), "si vuelve a ser como las demás, deja de tener ajustes propios");
    c.tune_piece("KICK", Tuning { max_layers: 2, ..Default::default() });
    c.tune_all(Tuning { max_layers: 3, ..Default::default() });
    let k = build(&c);
    assert_eq!((layers(&k, "KICK"), layers(&k, "SNARE")), (3, 3));
}

#[test]
fn projects_saved_before_still_open() {
    let old = r#"{"folder":"/x","tuning":{"rise_db":7.0,"sep_db":10.0,"floor_db":-40.0,"foreign":true,"max_layers":64,"vel_mode":"Spread","vel_range_db":36.0,"sil_db":-60.0},"excluded":{}}"#;
    let c: KitConfig = serde_json::from_str(old).unwrap();
    assert!(c.pieces.is_empty() && !c.tuning.auto && !c.tuning.interpolate && c.tuning.rise_db == 7.0);
}

/// Pico de salida (dB) de una nota.
fn played(e: &mut Engine, note: u8, v: u8) -> f32 {
    e.reset();
    e.note_on(note, v, &Macros::default());
    let (mut l, mut r) = (vec![0.0f32; 24_000], vec![0.0f32; 24_000]);
    e.render(&mut l, &mut r, &Macros::default());
    gain_to_db(l.iter().fold(0.0, |m, v| m.max(v.abs())))
}

#[test]
fn interpolation_fills_between_hits_and_leaves_them_alone() {
    let mut c = take("interpola");
    let engine = |c: &KitConfig| {
        let mut e = Engine::new(Default::default());
        e.prepare(48_000.0);
        let k = build(c);
        let vs: Vec<u8> = k.pads[0].layers.iter().map(|l| l.velocity).collect();
        let note = k.pads[0].note.load(Ordering::Relaxed);
        e.set_kit(Arc::new(k));
        e.swap();
        (e, note, vs)
    };
    let (mut flat, note, vs) = engine(&c);
    c.tuning.interpolate = true;
    let (mut line, ..) = engine(&c);
    for &v in &vs {
        assert!((played(&mut flat, note, v) - played(&mut line, note, v)).abs() < 1e-3, "en la velocity de un golpe suena el golpe");
    }
    let all = |e: &mut Engine| -> Vec<f32> { (1..=127).map(|v| played(e, note, v)).collect() };
    let biggest = |x: &[f32]| x.windows(2).map(|w| w[1] - w[0]).fold(0.0, f32::max);
    let (a, b) = (all(&mut flat), all(&mut line));
    println!("salto mayor entre dos velocities: {:.1} dB sin interpolar, {:.2} dB interpolando", biggest(&a), biggest(&b));
    // no llega a los 0,3 dB de la cuesta: el nivel se mide en los cercanos y aquí, el pico de todos los micros
    assert!(biggest(&a) > 4.0 && biggest(&b) < 2.0);
    let moving = b.windows(2).filter(|w| w[1] > w[0]).count();
    assert!(moving > 115, "sube en casi cada velocity: {moving}");
}

#[test]
fn a_piece_spreads_by_itself_and_leaves_a_stray_hit_out() {
    use auto_sample_core::fit;
    let dir = scratch("repartir");
    let db = |d: f32| 0.7 * 10f32.powf(d / 20.0);
    // doce golpes en 9 dB y uno perdido a −34; la otra, mitad fuertes y mitad fantasma
    let mut kick: Vec<(f32, f32)> = (0..12).map(|k| (0.5 + 0.6 * k as f32, db(-9.0 * k as f32 / 11.0))).collect();
    kick.push((8.0, db(-34.0)));
    let ghosts: Vec<(f32, f32)> = (0..12).map(|k| (9.0 + 0.6 * k as f32, db(-0.4 * (k / 2) as f32 - 20.0 * (k % 2) as f32))).collect();
    write_take(&dir, &[Piece { name: "KICK", hz: 55.0, decay: 0.08, hits: &kick }, Piece { name: "SNARE", hz: 190.0, decay: 0.08, hits: &ghosts }], 17.0);
    let mut c = KitConfig { folder: dir.display().to_string(), ..Default::default() };
    let k = build(&c);
    let before: Vec<f64> = k.pads.iter().map(|p| fit::bend(&p.hits, p.tuning.vel_range_db as f64)).collect();
    c.tune_all(Tuning::factory());
    let k = build(&c);
    let (kick, snare) = (&k.pads[0], &k.pads[1]);
    assert_eq!((kick.layers.len(), kick.count(Status::TooSoft)), (12, 1), "el perdido, fuera");
    assert!((kick.tuning.vel_range_db - 9.0).abs() < 1.0, "{}", kick.tuning.vel_range_db);
    assert_eq!(snare.count(Status::TooSoft), 0, "los golpes fantasma no son golpes perdidos");
    let after = fit::bend(&kick.hits, kick.tuning.vel_range_db as f64);
    println!("desvío de la recta: {:.1} % → {:.1} %", 100.0 * before[0], 100.0 * after);
    assert!(after < 0.04 && after < before[0] / 3.0);
}

#[test]
fn the_drum_rack_interpolates_too() {
    let mut c = take("rack-interpola");
    c.tuning.interpolate = true;
    let k = build(&c);
    let adg = export::drum_rack(&k, &Macros::default(), Some(&scratch("rack-interpola-out")), &|_| {}).unwrap();
    let root = xml::read_preset(&adg).unwrap();
    // por cadena: las 127 velocities una sola vez, con la ganancia de su tramo
    let (mut covered, mut chains) = (0, 0);
    root.each(&mut |p| {
        if p.tag != "MultiSamplePart" {
            return;
        }
        let get = |path: &str| p.val(path).unwrap().parse::<f64>().unwrap();
        let (lo, hi, g) = (get("VelocityRange/Min") as usize, get("VelocityRange/Max") as usize, get("Volume"));
        chains += usize::from(lo == 1);
        covered += hi - lo + 1;
        assert!(k.pads.iter().any(|pad| (lo..=hi).all(|v| (pad.trim[v] as f64 - g).abs() < 1e-4)), "{lo}–{hi}: {g}");
    });
    assert_eq!(covered, 127 * chains);
    assert_eq!(chains, k.pads.iter().map(|p| p.mics.len()).sum::<usize>());
}
