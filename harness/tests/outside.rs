//! Los golpes que se quedan fuera: oírlos, meterlos a mano y encontrar los ajustes con los que entran.

use auto_sample_core::config::{KitConfig, Tuning};
use auto_sample_core::detect::{self, Status};
use auto_sample_core::engine::{Engine, Macros, Monitor};
use auto_sample_core::fit;
use auto_sample_core::kit::{self, Kit};
use auto_sample_harness::{Piece, demo_take, scratch, write_take};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

fn build(c: &KitConfig) -> Kit {
    kit::build(c, &|_, _| {}).unwrap()
}

/// Con ajustes estrechos, para que haya golpes fuera por todos los motivos.
fn narrow(folder: &Path) -> KitConfig {
    let tuning = Tuning { max_layers: 6, floor_db: -22.0, sep_db: 14.0, ..Default::default() };
    KitConfig { folder: folder.display().to_string(), tuning, ..Default::default() }
}

/// Prueba unos cuantos golpes de cada motivo y dice cuántos ha probado de cada uno.
fn every_reason(c: &KitConfig, per_reason: usize) -> BTreeMap<Status, (usize, usize)> {
    let k = build(c);
    let sr = k.sample_rate as f64;
    let mut seen: BTreeMap<Status, (usize, usize)> = BTreeMap::new();
    for (p, pad) in k.pads.iter().enumerate() {
        let again = fit::replan(&k, p, &pad.tuning, &[]);
        assert!(again.iter().zip(&pad.hits).all(|(a, b)| (a.status, a.velocity, a.start, a.end) == (b.status, b.velocity, b.start, b.end)), "{}: replan no da lo mismo que cortar", pad.name);
        for (i, h) in pad.hits.iter().enumerate().filter(|(_, h)| h.status != Status::Used) {
            let n = seen.entry(h.status).or_default();
            if n.0 >= per_reason {
                continue;
            }
            n.0 += 1;
            // a mano: entra siempre, y los demás se quedan donde estaban
            let mut hand = c.clone();
            hand.force(&pad.name, h.onset, true, sr);
            let got = build(&hand);
            assert_eq!(got.pads[p].hits[i].status, Status::Used, "{} {}: a mano no entra ({:?})", pad.name, h.onset, h.status);
            assert!(got.pads[p].layers.len() >= pad.layers.len(), "{}", pad.name);
            for (a, b) in got.pads.iter().zip(&k.pads).filter(|(a, _)| a.name != pad.name) {
                assert_eq!(a.layers.len(), b.layers.len(), "{} cambia al meter uno en {}", a.name, pad.name);
            }
            // por criterio
            match fit::for_hit(&k, p, i) {
                Some(f) => {
                    n.1 += 1;
                    let mut t = c.clone();
                    t.tune_piece(&pad.name, f.tuning.clone());
                    let got = build(&t);
                    assert_eq!(got.pads[p].hits[i].status, Status::Used, "{} {}: {:?} → {:?}", pad.name, h.onset, h.status, f.tuning);
                    assert_eq!(Some(got.pads[p].layers.len()), f.layers);
                }
                None => assert!(h.status == Status::Bleed || h.sep_db < 0.0 || pad.hits.len() > 100, "{} {}: {:?} sin arreglo", pad.name, h.onset, h.status),
            }
        }
    }
    seen
}

#[test]
fn anything_outside_can_come_in() {
    let dir = scratch("fuera");
    demo_take(&dir);
    let seen = every_reason(&narrow(&dir), 3);
    println!("motivo: (probados, con criterio) {seen:?}");
    for s in [Status::Spare, Status::TooSoft, Status::Bleed] {
        assert!(seen.contains_key(&s), "la toma no tiene {s:?}");
    }
}

/// La toma del autor, si está en este ordenador: `cargo test --release -p auto-sample-harness -- --ignored --nocapture`.
#[test]
#[ignore]
fn the_real_take_too() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sessions/drum_yy/pre_samples");
    let c = KitConfig { folder: dir.display().to_string(), ..Default::default() };
    println!("motivo: (probados, con criterio) {:?}", every_reason(&c, 6));
}

#[test]
fn a_place_without_a_hit_can_become_one() {
    let dir = scratch("sin-golpe");
    // uno flojo encima de la cola de uno fuerte: poco salto
    let pairs = |t0: f32| -> Vec<(f32, f32)> { (0..3).flat_map(|k| [(t0 + 1.5 * k as f32, 0.7), (t0 + 1.5 * k as f32 + 0.35, 0.4)]).collect() };
    write_take(&dir, &[Piece { name: "KICK", hz: 70.0, decay: 0.2, hits: &pairs(0.5) }, Piece { name: "TOM", hz: 160.0, decay: 0.2, hits: &pairs(5.5) }], 10.5);
    let deaf = KitConfig { folder: dir.display().to_string(), tuning: Tuning { rise_db: 24.0, ..Default::default() }, ..Default::default() };
    let all = build(&KitConfig { tuning: Tuning::default(), ..deaf.clone() });
    let k = build(&deaf);
    let sr = k.sample_rate as f64;
    let same = (detect::SAME_S * sr) as usize;
    let mut tried = 0;
    for (p, pad) in k.pads.iter().enumerate() {
        for h in all.pads[p].hits.iter().filter(|h| h.event && pad.hits.iter().all(|x| x.onset.abs_diff(h.onset) > same)).take(2) {
            tried += 1;
            let (at, level) = detect::best_rise(&pad.env, sr, h.onset - 500, h.onset + 500).expect("ahí hay algo");
            assert!(at.abs_diff(h.onset) <= same && (level as f64 - h.level_db).abs() < 3.0, "{at} {level} y era {} {}", h.onset, h.level_db);
            let mut hand = deaf.clone();
            hand.force(&pad.name, at, true, sr);
            let got = build(&hand);
            let x = got.pads[p].hits.iter().find(|x| x.forced).expect("no está");
            assert_eq!(x.status, Status::Used);
            assert!(x.onset.abs_diff(h.onset) < 64, "el ataque se afina: {} y era {}", x.onset, h.onset);
            let f = fit::for_place(&k, p, at).expect("con más sensibilidad sale");
            let mut t = deaf.clone();
            t.tune_piece(&pad.name, f.tuning);
            assert!(build(&t).pads[p].hits.iter().any(|x| x.onset.abs_diff(at) <= same));
        }
    }
    assert!(tried == 4, "{tried}");
}

#[test]
fn the_take_can_be_heard_at_any_block_size() {
    let dir = scratch("oir");
    demo_take(&dir);
    let k = Arc::new(build(&narrow(&dir)));
    let h = k.pads[0].hits.iter().find(|h| h.status != Status::Used).unwrap();
    let play = |block: usize| {
        let m = Arc::new(Monitor::default());
        let mut e = Engine::new(m.clone());
        e.prepare(48_000.0);
        e.set_kit(k.clone());
        e.swap();
        m.peek(h.onset - 132, 300);
        let (mut l, mut r) = (vec![0.0; 19_200], vec![0.0; 19_200]);
        for (a, b) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
            e.render(a, b, &Macros::default());
        }
        assert_eq!(m.peeking(), None, "se acaba solo");
        l
    };
    let a = play(512);
    assert!(a.iter().any(|v| v.abs() > 1e-3) && a[14_400..].iter().all(|v| *v == 0.0));
    assert!(play(33).iter().zip(&a).all(|(x, y)| (x - y).abs() < 1e-6));
}
