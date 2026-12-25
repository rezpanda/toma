//! Toma sin DAW.
//!
//!   toma analiza CARPETA                        golpes, capas y descartes de cada pieza
//!   toma rack CARPETA [--out DIR]               Drum Rack (sin --out, en la User Library de Live)
//!   toma toca CARPETA SALIDA.wav [macro=valor…] toca el kit: cada pad, de flojo a fuerte
//!     macros: close overhead room smash distance decay dynamics tune width humanize output

use auto_sample_core::audio::{Depth, write_wav};
use auto_sample_core::config::KitConfig;
use auto_sample_core::detect::Status;
use auto_sample_core::engine::{Engine, Macros, Monitor};
use auto_sample_core::{export, kit, notes};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        eprintln!("✘ {e}");
        std::process::exit(1);
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let (Some(cmd), Some(folder)) = (args.first(), args.get(1)) else {
        return Err("uso: toma <analiza|rack|toca> CARPETA …".into());
    };
    let folder = Path::new(folder).canonicalize().map_err(|e| format!("{folder}: {e}"))?;
    let t = Instant::now();
    let kit = kit::build(&KitConfig { folder: folder.display().to_string(), ..Default::default() }, &|_, _| {})?;
    println!("«{}»: {} pistas, {} Hz, {:.1} MB de samples, en {:.2} s", kit.name, kit.tracks, kit.sample_rate, kit.bytes as f64 / 1e6, t.elapsed().as_secs_f64());
    for p in &kit.pads {
        let n = p.note.load(Ordering::Relaxed);
        let all = p.hits.len() - p.count(Status::Bleed);
        let mut why: Vec<(usize, &str)> =
            [Status::Overlap, Status::TooSoft, Status::Crowded, Status::TooShort, Status::Spare].iter().map(|&s| (p.count(s), s.reason())).filter(|x| x.0 > 0).collect();
        why.sort_by_key(|w| std::cmp::Reverse(w.0));
        let why: Vec<String> = why.iter().map(|(n, w)| format!("{n} {w}")).collect();
        println!("  {:8} {} ({n}): {} capas de {all} golpes{}{}", p.name, notes::name(n), p.layers.len(), if why.is_empty() { "" } else { "; fuera: " }, why.join(", "));
    }
    match cmd.as_str() {
        "analiza" => {}
        "rack" => {
            let out = args.iter().position(|a| a == "--out").and_then(|i| args.get(i + 1)).map(PathBuf::from);
            println!("✔ {}", export::drum_rack(&kit, &Macros::default(), out.as_deref(), &|_| {})?.display());
        }
        "toca" => {
            let wav = args.get(2).ok_or("falta el WAV de salida")?;
            let mut m = Macros::default();
            for (k, v) in args[3..].iter().filter_map(|a| a.split_once('=')) {
                let v: f32 = v.parse().map_err(|_| format!("{k}={v}"))?;
                *match k {
                    "close" => &mut m.close,
                    "overhead" => &mut m.overhead,
                    "room" => &mut m.room,
                    "smash" => &mut m.smash,
                    "distance" => &mut m.distance,
                    "decay" => &mut m.decay,
                    "dynamics" => &mut m.dynamics,
                    "tune" => &mut m.tune,
                    "width" => &mut m.width,
                    "humanize" => &mut m.humanize,
                    "output" => &mut m.output_db,
                    _ => return Err(format!("no hay ninguna macro «{k}»")),
                } = v;
            }
            let sr = 48_000u32;
            let mut e = Engine::new(Arc::new(Monitor::default()));
            e.prepare(sr as f64);
            let pads: Vec<u8> = kit.pads.iter().map(|p| p.note.load(Ordering::Relaxed)).collect();
            e.set_kit(Arc::new(kit));
            e.swap();
            let (mut l, mut r) = (Vec::new(), Vec::new());
            for note in pads {
                for v in [20u8, 45, 70, 95, 127] {
                    e.note_on(note, v, &m);
                    let (mut a, mut b) = (vec![0.0f32; sr as usize / 2], vec![0.0f32; sr as usize / 2]);
                    e.render(&mut a, &mut b, &m);
                    l.extend(a);
                    r.extend(b);
                }
            }
            write_wav(Path::new(wav), &[&l, &r], sr, Depth::Int24)?;
            println!("✔ {wav}");
        }
        _ => return Err(format!("no conozco «{cmd}»")),
    }
    Ok(())
}
