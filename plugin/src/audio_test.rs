//! `process` de verdad, con kits que entran y salen mientras suenan notas: en su hilo no se reserva ni se libera nada, y
//! ningún kit se pierde ni se queda sin liberar. En debug el asignador de memoria es el de `assert_process_allocs`, así que
//! esto solo se compila en release (como se pasan aquí los tests).

use super::*;
use auto_sample_harness::{Piece, scratch, write_take};
use nih_plug::context::PluginApi;
use nih_plug::context::process::Transport;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Weak;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

thread_local!(static AUDIO: Cell<bool> = const { Cell::new(false) });
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static FREES: AtomicUsize = AtomicUsize::new(0);

struct Count;
#[global_allocator]
static A: Count = Count;

// SAFETY: todo lo hace `System`; aquí solo se cuenta.
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(AUDIO.get() as usize, Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        FREES.fetch_add(AUDIO.get() as usize, Ordering::Relaxed);
        unsafe { System.dealloc(p, l) }
    }
}

/// El host: notas de un vector ya hecho, y las tareas de fondo se apuntan para otro hilo.
struct Host<'a> {
    notes: std::slice::Iter<'a, NoteEvent<()>>,
    clean: &'a AtomicBool,
}
impl InitContext<TomaPlugin> for Host<'_> {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute(&self, _: Task) {}
    fn set_latency_samples(&self, _: u32) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}
impl ProcessContext<TomaPlugin> for Host<'_> {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, Task::Clean: Task) {
        self.clean.store(true, Ordering::Release);
    }
    fn execute_gui(&self, _: Task) {}
    fn transport(&self) -> &Transport {
        unimplemented!()
    }
    fn next_event(&mut self) -> Option<NoteEvent<()>> {
        self.notes.next().copied()
    }
    fn send_event(&mut self, _: NoteEvent<()>) {}
    fn set_latency_samples(&self, _: u32) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

#[test]
fn process_does_not_allocate_or_free() {
    const N: usize = 256;
    let takes = ["a", "b"].map(|name| {
        let dir = scratch(&format!("audio-{name}"));
        let hits: Vec<(f32, f32)> = (0..4).map(|k| (0.5 + k as f32 * 0.9, 0.1 * 1.6f32.powi(k))).collect();
        write_take(&dir, &[Piece { name: "KICK", hz: 55.0, decay: 0.15, hits: &hits }], 4.5);
        dir
    });
    let mut plugin = TomaPlugin::default();
    let (shared, params) = (plugin.shared.clone(), plugin.params.clone());
    let clean = &AtomicBool::new(false);
    let config = BufferConfig { sample_rate: 48_000.0, min_buffer_size: None, max_buffer_size: N as u32, process_mode: ProcessMode::Realtime };
    assert!(plugin.initialize(&TomaPlugin::AUDIO_IO_LAYOUTS[0], &config, &mut Host { notes: [].iter(), clean }));

    let (stop, blocks) = (&AtomicBool::new(false), &AtomicUsize::new(0));
    let mut kits: Vec<Weak<Kit>> = vec![];
    let (plugin, heard) = std::thread::scope(|s| {
        let audio = s.spawn(move || {
            let (mut l, mut r) = (vec![0.0f32; N], vec![0.0f32; N]);
            let note = NoteEvent::NoteOn { timing: 7, voice_id: None, channel: 0, note: 36, velocity: 0.9 };
            let mut buffer = Buffer::default();
            // SAFETY: `l` y `r` viven más que `buffer` y miden lo mismo.
            unsafe { buffer.set_slices(N, |c| *c = vec![&mut l[..], &mut r[..]]) };
            let mut heard = false;
            while !stop.load(Ordering::Acquire) {
                let notes = if blocks.load(Ordering::Relaxed) % 8 == 0 { std::slice::from_ref(&note) } else { &[] };
                let mut host = Host { notes: notes.iter(), clean };
                let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
                AUDIO.set(true);
                plugin.process(&mut buffer, &mut aux, &mut host);
                AUDIO.set(false);
                heard |= buffer.as_slice_immutable()[0].iter().any(|v| v.abs() > 0.01);
                blocks.fetch_add(1, Ordering::Release);
                std::thread::sleep(Duration::from_micros(20));
            }
            (plugin, heard)
        });
        // el hilo de fondo de nih-plug
        s.spawn(|| {
            while !stop.load(Ordering::Acquire) {
                if clean.swap(false, Ordering::AcqRel) {
                    shared.loader.clean();
                }
                std::thread::yield_now();
            }
        });
        let run = |n: usize| {
            let to = blocks.load(Ordering::Acquire) + n;
            while blocks.load(Ordering::Acquire) < to {
                std::thread::yield_now();
            }
        };
        run(50); // sin kit: los primeros bloques, con los candados sin estrenar
        for k in 0..20 {
            shared.loader.open(&takes[k % 2], &params.take, &params.pads);
            shared.loader.wait();
            kits.push(Arc::downgrade(&shared.loader.kit().expect("kit")));
            // a veces el siguiente kit llega antes de que el audio haya acabado con este
            for _ in 0..k * 20 {
                shared.loader.resend();
            }
            run(k * 10);
        }
        run(1000); // se apagan las voces y entra el último
        stop.store(true, Ordering::Release);
        audio.join().unwrap()
    });

    assert!(heard, "tiene que sonar algo");
    assert_eq!(ALLOCS.load(Ordering::Relaxed), 0, "reservas en el hilo de audio");
    assert_eq!(FREES.load(Ordering::Relaxed), 0, "liberaciones en el hilo de audio");
    // el último kit es el que suena, y de los demás no queda ninguno
    let last = shared.loader.kit().unwrap();
    assert!(plugin.engine.kit().is_some_and(|k| Arc::ptr_eq(k, &last)), "el último kit no ha llegado al audio");
    shared.loader.clean();
    assert_eq!(kits.iter().filter(|k| k.upgrade().is_some()).count(), 1, "kits sin liberar");
    drop((plugin, shared, last));
    assert!(kits.iter().all(|k| k.upgrade().is_none()), "el último kit no se libera con el plugin");
    takes.iter().for_each(|d| std::fs::remove_dir_all(d).unwrap());
}
