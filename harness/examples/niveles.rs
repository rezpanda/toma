//! Cómo quedan repartidos los golpes de una toma, con los ajustes fijos de Python y con la dinámica automática.
//!   cargo run --release -p auto-sample-harness --example niveles -- CARPETA
use auto_sample_core::{config::{KitConfig, Tuning}, fit, kit};

fn main() {
    let c = KitConfig { folder: std::env::args().nth(1).expect("falta la carpeta"), ..Default::default() };
    let k = kit::build(&c, &|_, _| {}).unwrap();
    let auto = kit::build(&KitConfig { tuning: Tuning::factory(), ..c }, &|_, _| {}).unwrap();
    println!("memoria: {:.0} y {:.0} MB", k.bytes as f64 / 1e6, auto.bytes as f64 / 1e6);
    for (p, pad) in k.pads.iter().enumerate() {
        let show = |name: &str, t: &auto_sample_core::config::Tuning| {
            let h = fit::replan(&k, p, t, &[]);
            let mut v: Vec<u8> = h.iter().filter(|h| !h.alternate).filter_map(|h| h.velocity).collect();
            v.sort();
            let z = auto_sample_core::velocity::zones(&v);
            let widest = z.iter().map(|z| z.1 - z.0 + 1).max().unwrap_or(0);
            println!("{:8} {name:8} rango {:4.1} suelo {:5.1} {:?}: {} golpes, el que más cubre {widest} velocities, desvío {:.1} %", pad.name, t.vel_range_db, t.floor_db, t.vel_mode, v.len(), 100.0 * fit::bend(&h, t.vel_range_db as f64));
        };
        show("fijo", &pad.tuning);
        show("auto", &auto.pads[p].tuning);
    }
}
