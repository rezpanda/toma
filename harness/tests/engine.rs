//! El sampler, medido: suena la grabación tal cual, el ataque cae en la nota y subir el tono no pliega agudos.

use auto_sample_core::config::KitConfig;
use auto_sample_core::engine::{Engine, Macros, Monitor, VOICES};
use auto_sample_core::kit::{self, Kit};
use auto_sample_core::sinc::{self, Sinc};
use auto_sample_core::{db_to_gain, gain_to_db};
use auto_sample_harness::{Piece, SR, scratch, write_take};
use std::sync::Arc;

fn kit(name: &str) -> Arc<Kit> {
    let dir = scratch(name).join("toma");
    write_take(
        &dir,
        &[
            Piece { name: "KICK", hz: 60.0, decay: 0.15, hits: &[(0.5, 0.2), (1.5, 0.5), (2.5, 0.9)] },
            Piece { name: "SNARE", hz: 0.0, decay: 0.08, hits: &[(1.0, 0.3), (2.0, 0.8)] },
        ],
        4.0,
    );
    Arc::new(kit::build(&KitConfig { folder: dir.display().to_string(), ..Default::default() }, &|_, _| {}).unwrap())
}

fn engine(kit: &Arc<Kit>, sr: f64) -> (Engine, Arc<Monitor>) {
    let m = Arc::new(Monitor::default());
    let mut e = Engine::new(m.clone());
    e.prepare(sr);
    e.set_kit(kit.clone());
    e.swap();
    (e, m)
}

fn play(e: &mut Engine, n: usize, block: usize, m: &Macros) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    for (a, b) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        e.render(a, b, m);
    }
    (l, r)
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// Diferencia máxima respecto al pico de `a` (dB).
fn null_db(a: &[f32], b: &[f32]) -> f32 {
    let d: Vec<f32> = a.iter().zip(b).map(|(x, y)| x - y).collect();
    gain_to_db(peak(&d) / peak(a))
}

#[test]
fn at_the_take_rate_it_plays_the_recording_untouched() {
    let k = kit("exacto");
    let (mut e, _) = engine(&k, SR as f64);
    let m = Macros::default();
    e.note_on(36, 127, &m);
    let layer = k.pads[0].layers.last().unwrap();
    let (l, r) = play(&mut e, layer.frames + 100, 512, &m);
    let g = db_to_gain(-12.0);
    let want = |c: usize| -> Vec<f32> { (0..layer.frames).map(|i| g * (layer.channel(0, 0)[i] + layer.channel(1, c)[i] + layer.channel(2, c)[i])).collect() };
    let (dl, dr) = (null_db(&want(0), &l), null_db(&want(1), &r));
    println!("null con la grabación: {dl:.0} / {dr:.0} dB");
    assert!(dl < -130.0 && dr < -130.0);
    assert!(l[layer.frames..].iter().all(|v| *v == 0.0));
    // el ataque, en la latencia declarada
    assert_eq!(layer.attack, e.latency());
}

#[test]
fn the_attack_stays_on_the_note_at_any_rate_and_pitch() {
    let k = kit("ataque");
    for sr in [44_100.0, 48_000.0, 96_000.0] {
        for tune in [-12.0, 0.0, 7.0, 12.0] {
            let (mut e, _) = engine(&k, sr);
            let m = Macros { tune, overhead: 0.0, room: 0.0, ..Default::default() };
            e.note_on(36, 127, &m);
            let (l, _) = play(&mut e, sr as usize / 10, 512, &m);
            let top = peak(&l);
            let first = l.iter().position(|v| v.abs() > 0.1 * top).unwrap() as f64;
            let late_ms = (first - e.latency() as f64) / sr * 1000.0;
            assert!(late_ms.abs() < 0.5, "{sr} Hz, {tune} st: el ataque cae a {late_ms:.2} ms");
        }
    }
}

#[test]
fn the_output_does_not_depend_on_the_block_size() {
    let k = kit("bloques");
    let m = Macros { tune: 3.0, smash: 0.6, width: 1.5, decay: 0.5, ..Default::default() };
    let run = |block: usize| {
        let (mut e, _) = engine(&k, 48_000.0);
        e.note_on(38, 127, &m);
        play(&mut e, 20_000, block, &m).0
    };
    let a = run(512);
    for block in [1, 33, 480, 4096] {
        let d = null_db(&a, &run(block));
        assert!(d < -100.0, "bloques de {block}: {d:.0} dB");
    }
}

#[test]
fn resampling_is_clean_and_does_not_fold() {
    let t = Sinc::get();
    let tau = std::f64::consts::TAU;
    let residue = |hz: f64, rate: f64| -> f64 {
        let x: Vec<f32> = (0..40_000).map(|i| (tau * hz * i as f64 / 44_100.0).sin() as f32).collect();
        let y: Vec<f64> = (0..8192)
            .map(|j| {
                let p = 500.0 + j as f64 * rate;
                sinc::read(&x, p.floor() as isize, &t.kernel(rate, p.fract())) as f64
            })
            .collect();
        if hz * rate < 22_050.0 {
            // lo que queda al quitar el seno que debe salir
            let w = tau * hz * rate / 44_100.0;
            let (mut ss, mut cc, mut sc, mut ys, mut yc) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for (j, v) in y.iter().enumerate() {
                let (s, c) = (w * j as f64).sin_cos();
                (ss, cc, sc, ys, yc) = (ss + s * s, cc + c * c, sc + s * c, ys + v * s, yc + v * c);
            }
            let det = ss * cc - sc * sc;
            let (a, b) = ((ys * cc - yc * sc) / det, (yc * ss - ys * sc) / det);
            y.iter().enumerate().map(|(j, v)| (v - a * (w * j as f64).sin() - b * (w * j as f64).cos()).abs()).fold(0.0, f64::max)
        } else {
            y.iter().map(|v| v.abs()).fold(0.0, f64::max)
        }
    };
    for (hz, rate, max_db) in [(997.0, 0.91875, -70.0), (997.0, 1.5, -70.0), (10_000.0, 0.5, -70.0), (15_000.0, 2.0, -70.0), (20_000.0, 1.4, -60.0)] {
        let db = 20.0 * residue(hz, rate).log10();
        println!("{hz} Hz a velocidad {rate}: residuo {db:.0} dB");
        assert!(db < max_db, "{hz} Hz a {rate}: {db:.0} dB");
    }
}

#[test]
fn macros_do_what_they_say() {
    let k = kit("macros");
    let level = |m: Macros, v: u8| {
        let (mut e, _) = engine(&k, SR as f64);
        e.note_on(36, v, &m);
        let (l, r) = play(&mut e, 22_050, 512, &m);
        (peak(&l), l, r)
    };
    let d = Macros::default();
    let only = |c: f32, o: f32, r: f32| Macros { close: c, overhead: o, room: r, ..d };
    let silent = level(only(0.0, 0.0, 0.0), 127).0;
    assert_eq!(silent, 0.0);
    let half = gain_to_db(level(only(0.5, 0.0, 0.0), 127).0 / level(only(1.0, 0.0, 0.0), 127).0);
    assert!((half + 6.02).abs() < 0.05, "cercanos al 50 %: {half:.2} dB");
    // Distancia: −24 dB en cercanos, −9 en overheads, el room se queda
    for (m, want) in [(only(1.0, 0.0, 0.0), -24.0), (only(0.0, 1.0, 0.0), -9.0), (only(0.0, 0.0, 1.0), 0.0)] {
        let got = gain_to_db(level(Macros { distance: 1.0, ..m }, 127).0 / level(m, 127).0);
        assert!((got - want).abs() < 0.1, "Distancia: {got:.2} dB, esperaba {want}");
    }
    // Anchura 0 = mono en overheads y room
    let (_, l, r) = level(Macros { width: 0.0, ..d }, 127);
    assert!(null_db(&l, &r) < -100.0);
    // Dinámica: el golpe flojo, más flojo; el de 127, igual
    let soft = gain_to_db(level(Macros { dynamics: 1.0, ..d }, 32).0 / level(d, 32).0);
    let hard = gain_to_db(level(Macros { dynamics: 1.0, ..d }, 127).0 / level(d, 127).0);
    assert!((soft - gain_to_db(32.0 / 127.0)).abs() < 0.1 && hard.abs() < 0.01, "Dinámica: {soft:.1} y {hard:.1} dB");
    // Cola: −60 dB a los 60 ms
    let (_, l, _) = level(Macros { decay: 0.0, ..d }, 127);
    assert!(gain_to_db(peak(&l[132 + 2646..]) / peak(&l)) < -55.0);
    // Smash: aplasta el room (el cuerpo del golpe y su cola se acercan)
    let body_over_tail = |m: Macros| {
        let l = level(m, 127).1;
        let rms = |a: usize, b: usize| gain_to_db((l[a..b].iter().map(|v| v * v).sum::<f32>() / (b - a) as f32).sqrt());
        rms(1000, 3500) - rms(17_000, 22_000)
    };
    let (dry, wet) = (body_over_tail(only(0.0, 0.0, 1.0)), body_over_tail(Macros { smash: 1.0, ..only(0.0, 0.0, 1.0) }));
    println!("Smash: del cuerpo a la cola, {dry:.1} → {wet:.1} dB");
    assert!(dry - wet > 5.0);
}

#[test]
fn humanize_moves_between_neighbour_hits() {
    let k = kit("humanizar");
    let (mut e, mon) = engine(&k, SR as f64);
    let m = Macros { humanize: 1.0, ..Default::default() };
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..60 {
        e.note_on(36, 100, &m);
        play(&mut e, 64, 64, &m);
        seen.extend(mon.sounding().map(|s| s.layer));
    }
    assert!(seen.len() > 1, "{seen:?}");
}

#[test]
fn it_survives_a_flood_of_notes_and_a_kit_change() {
    let (a, b) = (kit("uno"), kit("dos"));
    let (mut e, mon) = engine(&a, 48_000.0);
    let m = Macros::default();
    for i in 0..500u32 {
        e.note_on(if i % 2 == 0 { 36 } else { 38 }, (i % 127 + 1) as u8, &m);
        let (l, _) = play(&mut e, 64, 64, &m);
        assert!(l.iter().all(|v| v.is_finite()));
    }
    assert!(mon.sounding().count() <= VOICES && mon.sounding().count() > 10);
    e.set_kit(b.clone());
    assert!(e.swap().is_none(), "no cambia mientras suena");
    play(&mut e, 480, 64, &m); // 10 ms
    assert!(Arc::ptr_eq(&e.swap().expect("ya no suena nada"), &a));
    assert!(Arc::ptr_eq(e.kit().unwrap(), &b));
}

/// Con todas las voces ocupadas, la que se quita se apaga en 5 ms: ni salto ni nota perdida.
#[test]
fn a_stolen_voice_fades_out() {
    let dir = scratch("robo").join("toma");
    // un tono grave y largo: cualquier corte se ve como un salto
    write_take(&dir, &[Piece { name: "KICK", hz: 50.0, decay: 0.6, hits: &[(0.5, 0.9)] }, Piece { name: "SNARE", hz: 0.0, decay: 0.05, hits: &[(5.0, 0.8)] }], 6.0);
    let k = Arc::new(kit::build(&KitConfig { folder: dir.display().to_string(), ..Default::default() }, &|_, _| {}).unwrap());
    let m = Macros { overhead: 0.0, room: 0.0, ..Default::default() };
    // lo que queda al restar las notas de más es la voz que se apaga (la primera)
    let run = |notes: usize, block: usize| {
        let (mut e, _) = engine(&k, SR as f64);
        for _ in 0..notes.min(VOICES) {
            e.note_on(36, 127, &m);
        }
        let mut out = play(&mut e, 3000, block, &m).0;
        for _ in VOICES..notes {
            e.note_on(36, 127, &m);
        }
        out.extend(play(&mut e, 3000, block, &m).0);
        out
    };
    let one = run(1, 512);
    let (full, over) = (run(VOICES, 512), run(VOICES + 1, 512));
    // sin robo: la mezcla llena más una nota nueva
    let gone: Vec<f32> = (0..3000).map(|i| full[3000 + i] + one[i] - over[3000 + i]).collect();
    let jump = gone.windows(2).map(|w| (w[1] - w[0]).abs()).fold(gone[0].abs(), f32::max);
    println!("robo: salto {:.4} del pico de la voz", jump / peak(&one));
    assert!(jump < 0.03 * peak(&one));
    // a los 5 ms ya no está
    assert!((300..3000).all(|i| (gone[i] - one[3000 + i]).abs() < 1e-3));
    assert!(null_db(&over, &run(VOICES + 1, 33)) < -100.0);
}

/// Lo peor que se le puede pedir: las 48 voces siempre ocupadas, con Smash y afinado (que obliga a remuestrear).
#[test]
fn a_full_engine_is_far_from_real_time() {
    let dir = auto_sample_harness::scratch("carga");
    auto_sample_harness::crowded_take(&dir);
    let kit = auto_sample_core::kit::build(&auto_sample_core::config::KitConfig { folder: dir.display().to_string(), ..Default::default() }, &|_, _| {}).unwrap();
    let notes: Vec<u8> = kit.pads.iter().map(|p| p.note.load(std::sync::atomic::Ordering::Relaxed)).collect();
    let mut e = auto_sample_core::engine::Engine::new(Default::default());
    e.prepare(48_000.0);
    e.set_kit(std::sync::Arc::new(kit));
    e.swap();
    let m = auto_sample_core::engine::Macros { smash: 0.7, tune: -3.0, ..Default::default() };
    let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
    let (blocks, t) = (3750, std::time::Instant::now()); // 10 s
    for k in 0..blocks {
        e.note_on(notes[k % notes.len()], 100, &m);
        e.render(&mut l, &mut r, &m);
    }
    let load = t.elapsed().as_secs_f64() / (blocks as f64 * 128.0 / 48_000.0);
    println!("motor lleno: {:.1} % de un núcleo", load * 100.0);
    assert!(load < 0.5, "{load}");
}
