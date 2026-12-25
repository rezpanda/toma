//! Alternar golpes parecidos: qué se turna con qué, en el motor y en el Drum Rack.

use auto_sample_core::ableton::xml;
use auto_sample_core::config::{KitConfig, Tuning};
use auto_sample_core::detect::Status;
use auto_sample_core::engine::{Engine, Macros, Monitor};
use auto_sample_core::export;
use auto_sample_core::kit::{self, Kit, TURNS};
use auto_sample_harness::{Piece, scratch, write_take};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

fn build(c: &KitConfig) -> Kit {
    kit::build(c, &|_, _| {}).unwrap()
}

/// Doce golpes en cuatro niveles, con sitio solo para cuatro, y una pieza con dos muy distintos.
fn take(name: &str) -> KitConfig {
    let dir = scratch(name);
    let kick: Vec<(f32, f32)> = (0..12).map(|k| (0.5 + k as f32 * 0.8, 0.7 * 10f32.powf((-9.0 * (k / 3) as f32 - 0.3 * (k % 3) as f32) / 20.0))).collect();
    write_take(&dir, &[Piece { name: "KICK", hz: 55.0, decay: 0.1, hits: &kick }, Piece { name: "SNARE", hz: 190.0, decay: 0.1, hits: &[(10.5, 0.1), (11.5, 0.7)] }], 12.5);
    KitConfig { folder: dir.display().to_string(), tuning: Tuning { max_layers: 4, alternate: true, ..Default::default() }, ..Default::default() }
}

fn check(k: &Kit) {
    for p in &k.pads {
        assert_eq!(p.layers.len(), p.count(Status::Used));
        // cada golpe, en un solo sitio
        assert_eq!(p.slots.iter().map(|s| s.turns.len()).sum::<usize>(), p.layers.len());
        for s in &p.slots {
            let level = |l: usize| p.hits[p.layers[l].hit].level_db;
            assert!((1..=TURNS).contains(&s.turns.len()));
            assert_eq!(s.turns[0].gain, 1.0);
            for t in &s.turns {
                let heard = level(t.layer) + 20.0 * (t.gain as f64).log10();
                assert!((heard - level(s.turns[0].layer)).abs() < 1e-3 && (level(t.layer) - level(s.turns[0].layer)).abs() <= 1.0, "todos al mismo nivel, y parecidos");
            }
        }
    }
}

#[test]
fn a_repeated_note_takes_turns() {
    let c = take("turnos");
    let k = Arc::new(build(&c));
    check(&k);
    let (kick, snare) = (&k.pads[0], &k.pads[1]);
    assert_eq!((kick.layers.len(), kick.count(Status::Spare)), (12, 0), "entran los que no cabían");
    assert!(snare.slots.iter().all(|s| s.turns.len() == 1), "18 dB de diferencia no se turnan");
    let m = Arc::new(Monitor::default());
    let mut e = Engine::new(m.clone());
    e.prepare(48_000.0);
    e.set_kit(k.clone());
    e.swap();
    let mut run = |vs: &[u8]| -> Vec<usize> {
        e.reset();
        let (mut l, mut r) = (vec![0.0; 64], vec![0.0; 64]);
        e.render(&mut l, &mut r, &Macros::default());
        vs.iter().map(|&v| {
            let before: Vec<_> = m.sounding().map(|s| s.layer).collect();
            e.note_on(k.pads[0].note.load(Ordering::Relaxed), v, &Macros::default());
            e.render(&mut l, &mut r, &Macros::default());
            let mut now: Vec<_> = m.sounding().map(|s| s.layer).collect();
            for b in before {
                now.remove(now.iter().position(|x| *x == b).unwrap());
            }
            now[0]
        }).collect()
    };
    let same = run(&[127; 9]);
    assert_eq!(same[..3], same[3..6]);
    assert!(same[0] != same[1] && same[1] != same[2] && same[0] != same[2], "{same:?}");
    let mixed: Vec<u8> = (0..40).map(|i| 90 + (i * 7 % 38) as u8).collect();
    let a = run(&mixed);
    assert_eq!(a, run(&mixed), "dos renders iguales suenan igual");
    // sin alternar, como siempre
    let plain = build(&KitConfig { tuning: Tuning { alternate: false, ..c.tuning.clone() }, ..c });
    assert_eq!((plain.pads[0].layers.len(), plain.pads[0].count(Status::Spare)), (4, 8));
    assert!(plain.pads[0].slots.iter().all(|s| s.turns.len() == 1));
}

#[test]
fn the_drum_rack_takes_turns_in_every_mic_at_once() {
    let k = build(&take("turnos-rack"));
    let adg = export::drum_rack(&k, &Macros::default(), Some(&scratch("turnos-rack-out")), &|_| {}).unwrap();
    let root = xml::read_preset(&adg).unwrap();
    let mut maps: Vec<(String, Vec<(String, String, String)>)> = Vec::new();
    root.each(&mut |n| {
        if n.tag == "MultiSampleMap" {
            let mut parts = Vec::new();
            n.each(&mut |p| {
                if p.tag == "MultiSamplePart" {
                    // el nombre, sin el micro: «v100 b»
                    let name = p.val("Name").unwrap();
                    parts.push((name[name.rfind(" v").unwrap()..].to_owned(), p.val("VelocityRange/Min").unwrap().to_owned(), p.val("Volume").unwrap().to_owned()));
                }
            });
            maps.push((n.val("RoundRobin").unwrap().to_owned(), parts));
        }
    });
    let kick = k.pads[0].mics.len();
    let turning: Vec<_> = maps.iter().filter(|m| m.0 == "true").collect();
    assert_eq!((turning.len(), maps.len()), (kick, kick + k.pads[1].mics.len()));
    assert!(turning.iter().all(|m| m.1 == turning[0].1), "los micros llevan las mismas zonas en el mismo orden");
    assert_eq!(turning[0].1.len(), k.pads[0].slots.iter().map(|s| s.turns.len()).sum::<usize>());
}

#[test]
#[ignore]
fn the_real_take_too() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sessions/drum_yy/pre_samples");
    let c = KitConfig { folder: dir.display().to_string(), tuning: Tuning { alternate: true, ..Default::default() }, ..Default::default() };
    let k = build(&c);
    check(&k);
    for p in &k.pads {
        let turns: Vec<usize> = (1..=127).map(|v| p.slots[p.slot_for(v).unwrap()].turns.len()).collect();
        println!("{}: {} golpes, {} sin sitio; velocities con turno: {} de 127, media {:.1}", p.name, p.layers.len(), p.count(Status::Spare), turns.iter().filter(|t| **t > 1).count(), turns.iter().sum::<usize>() as f32 / 127.0);
    }
    // la captura del usuario: con pocos golpes y sitio para todos, nada se turna
    let cabra = k.pads.iter().find(|p| p.name == "CABRA").unwrap();
    assert!(cabra.slots.iter().all(|s| s.turns.len() == 1));
    println!("{} MB", k.bytes / 1_000_000);
    let t = std::time::Instant::now();
    let out = scratch("turnos-real");
    let adg = export::drum_rack(&k, &Macros::default(), Some(&out), &|_| {}).unwrap();
    println!("rack: {} KB en {:.1} s", adg.metadata().unwrap().len() / 1000, t.elapsed().as_secs_f32());
}
