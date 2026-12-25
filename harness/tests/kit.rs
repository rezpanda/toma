//! De la carpeta al kit, con tomas sintéticas en las que se sabe dónde está cada golpe.

use auto_sample_core::config::{KitConfig, PadConfig, PadConfigs};
use auto_sample_core::detect::Status;
use auto_sample_core::engine::Macros;
use auto_sample_core::{export, kit};
use auto_sample_harness::{Piece, SR, scratch, write_take};
use std::sync::atomic::Ordering;

const KICK: [(f32, f32); 4] = [(0.5, 0.9), (1.5, 0.5), (2.5, 0.2), (3.5, 0.7)];
const SNARE: [(f32, f32); 4] = [(1.0, 0.8), (2.0, 0.3), (3.0, 0.6), (4.0, 0.9)];

fn take(name: &str, kick: &[(f32, f32)], snare: &[(f32, f32)]) -> KitConfig {
    let dir = scratch(name).join("toma");
    write_take(&dir, &[Piece { name: "KICK", hz: 0.0, decay: 0.08, hits: kick }, Piece { name: "SNARE", hz: 0.0, decay: 0.08, hits: snare }], 6.0);
    KitConfig { folder: dir.display().to_string(), ..Default::default() }
}

#[test]
fn every_hit_goes_to_its_piece_within_a_millisecond() {
    let k = kit::build(&take("golpes", &KICK, &SNARE), &|_, _| {}).unwrap();
    assert_eq!(k.pads.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["KICK", "SNARE"]);
    for (pad, real) in k.pads.iter().zip([KICK, SNARE]) {
        let used: Vec<f32> = pad.hits.iter().filter(|h| h.status == Status::Used).map(|h| h.onset as f32 / SR as f32).collect();
        assert_eq!(used.len(), 4, "{}: {used:?}", pad.name);
        assert!(used.iter().zip(real).all(|(a, (b, _))| (a - b).abs() < 0.001), "{}: {used:?}", pad.name);
        // más fuerte, más velocity
        let mut by_level: Vec<(f32, u8)> = real.iter().zip(pad.hits.iter().filter(|h| h.status == Status::Used)).map(|((_, a), h)| (*a, h.velocity.unwrap())).collect();
        by_level.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(by_level.windows(2).all(|w| w[0].1 < w[1].1), "{by_level:?}");
    }
    // el cercano, duplicado, se queda en mono; room y overheads, en estéreo
    assert_eq!(k.pads[0].mics.iter().map(|m| (m.name.as_str(), m.channels)).collect::<Vec<_>>(), [("CLOSE", 1), ("OVERHEAD", 2), ("ROOM", 2)]);
    for l in k.pads.iter().flat_map(|p| &p.layers) {
        assert_eq!(l.audio.iter().map(|a| a.len() / l.frames).collect::<Vec<_>>(), [1, 2, 2]);
    }
}

#[test]
fn simultaneous_and_removed_hits_stay_out() {
    let mut kick = KICK.to_vec();
    kick.push((4.0, 0.8)); // a la vez que la caja
    let mut c = take("quitados", &kick, &SNARE);
    let k = kit::build(&c, &|_, _| {}).unwrap();
    // ninguno de los dos sirve: en el que más se oye consta como «a la vez»; en el otro, como de otra pieza
    assert_eq!((k.pads[1].layers.len(), k.pads[1].count(Status::Overlap)), (3, 1));
    assert_eq!(k.pads[0].layers.len(), 4);
    let onset = k.pads[0].hits.iter().filter(|h| h.status == Status::Used).nth(1).unwrap().onset;
    c.excluded.insert("KICK".into(), vec![onset]);
    let k = kit::build(&c, &|_, _| {}).unwrap();
    assert_eq!((k.pads[0].layers.len(), k.pads[0].count(Status::Excluded)), (3, 1));
    assert_eq!(k.pads[0].hits.iter().find(|h| h.onset == onset).unwrap().status, Status::Excluded);
}

#[test]
fn errors_say_what_to_do() {
    let c = KitConfig { folder: "/no/existe".into(), ..Default::default() };
    assert!(kit::build(&c, &|_, _| {}).err().unwrap().contains("no encuentro la carpeta"));
    let empty = scratch("vacia");
    let c = KitConfig { folder: empty.display().to_string(), ..Default::default() };
    assert!(kit::build(&c, &|_, _| {}).err().unwrap().contains("no hay pistas"));
}

#[test]
fn the_drum_rack_carries_pads_macros_and_mics() {
    let k = kit::build(&take("rack", &KICK, &SNARE), &|_, _| {}).unwrap();
    if auto_sample_core::ableton::live::app().is_err() {
        return; // sin Live no hay plantillas
    }
    let mut pad = PadConfig { note: Some(40), tune: -2.25, level_db: -6.0, ..Default::default() };
    pad.mics.insert("ROOM".into(), (-12.0, false));
    pad.mics.insert("OVERHEAD".into(), (0.0, true));
    k.apply(&PadConfigs::from([("SNARE".into(), pad)]));
    assert_eq!(k.pads[1].note.load(Ordering::Relaxed), 40);
    let out = scratch("rack-salida");
    let m = Macros { smash: 0.5, ..Default::default() };
    let adg = export::drum_rack(&k, &m, Some(&out), &|_| {}).unwrap();
    // rehacerlo crea otro y no toca ni un archivo del primero
    let files = || walk(&out.join("toma")).into_iter().map(|p| (std::fs::read(&p).unwrap(), p)).collect::<Vec<_>>();
    let before = files();
    let again = export::drum_rack(&k, &m, Some(&out), &|_| {}).unwrap();
    assert!(before.len() > 10 && again.ends_with("toma 2/toma 2.adg") && again.exists() && files() == before);
    let root = auto_sample_core::ableton::xml::read_preset(&adg).unwrap();
    let group = root.at("GroupDevicePreset").unwrap();
    assert_eq!(group.at("Device/DrumGroupDevice/MacroControls.3").unwrap().val("Manual"), Some("63.5"));
    let snare = &group.at("BranchPresets").unwrap().kids[1];
    assert_eq!(snare.val("ZoneSettings/ReceivingNote"), Some("40"));
    assert_eq!(snare.val("ZoneSettings/SendingNote"), Some("58"));
    let chains = &snare.find("GroupDevicePreset").unwrap().at("BranchPresets").unwrap().kids;
    let volume = |i: usize| chains[i].at("MixerPreset").unwrap().find("AudioBranchMixerDevice").unwrap().at("Volume").unwrap().val("Manual").unwrap().parse::<f32>().unwrap();
    assert!((volume(0) - 1.0).abs() < 1e-3 && volume(1) == 0.0 && (volume(2) - 0.2512).abs() < 1e-3);
    assert_eq!(chains[0].find("Pitch").unwrap().at("TransposeFine").unwrap().val("Manual"), Some("-25"));
}

/// Si falla a medias, no queda nada a medias ni se pierde el anterior.
#[test]
fn a_failed_drum_rack_leaves_nothing_behind() {
    let k = kit::build(&take("rack-roto", &KICK, &SNARE), &|_, _| {}).unwrap();
    if auto_sample_core::ableton::live::app().is_err() {
        return;
    }
    let out = scratch("rack-roto-salida");
    let first = export::drum_rack(&k, &Macros::default(), Some(&out), &|_| {}).unwrap();
    let before = walk(&out);
    // a mitad de los samples
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| export::drum_rack(&k, &Macros::default(), Some(&out), &|p| assert!(p < 0.4))));
    assert!(r.is_err() && first.exists());
    assert_eq!(walk(&out), before);
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut all: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).flat_map(|p| if p.is_dir() { walk(&p) } else { vec![p] }).collect();
    all.sort();
    all
}
