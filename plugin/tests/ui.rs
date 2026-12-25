//! La ventana manejada con un ratón de mentira: lo que se toca hace lo que dice, los gestos van emparejados, el estado va y
//! vuelve con el proyecto y un frame cuesta menos de 1 ms.

use auto_sample::editor::{self, UiState};
use auto_sample::loader::Export;
use auto_sample::params::TomaParams;
use auto_sample::test_host::{Rig, TestHost};
use auto_sample::{play, views};
use auto_sample_core::config::Tuning;
use auto_sample_core::detect::Status;
use auto_sample_core::kit::Kit;
use auto_sample_harness::{Piece, scratch, write_take};
use nih_plug::prelude::{ParamSetter, Params};
use nih_plug_egui::egui::{self, Event, Modifiers, PointerButton, Pos2, pos2, vec2};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

struct Sim {
    ctx: egui::Context,
    rig: Rig,
    host: TestHost,
    st: UiState,
    t: f64,
    mods: Modifiers,
}

impl Sim {
    fn new() -> Sim {
        let ctx = egui::Context::default();
        editor::setup(&ctx);
        let mut s = Sim { ctx, rig: Rig::new(TomaParams::default(), 48_000.0), host: TestHost::default(), st: UiState::default(), t: 0.0, mods: Modifiers::NONE };
        assert_eq!(s.rig.params.view.load(Ordering::Relaxed), 1, "se abre en «tocar»");
        s.rig.params.view.store(0, Ordering::Relaxed);
        s.frame(vec![]);
        s
    }
    fn with_take(name: &str) -> Sim {
        let mut s = Sim::new();
        let dir = take(name);
        s.rig.open(&dir);
        s.frame(vec![]);
        s
    }
    fn input(&mut self, events: Vec<Event>) -> egui::RawInput {
        self.t += 0.05;
        let size = editor::window_size_for(&self.rig.params);
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(size.0 as f32, size.1 as f32))),
            time: Some(self.t),
            modifiers: self.mods,
            events,
            ..Default::default()
        }
    }
    fn run(&mut self, input: egui::RawInput) {
        let setter = ParamSetter::new(&self.host);
        let _ = self.ctx.run(input, |ctx| editor::draw(ctx, &setter, &self.rig.params, &self.rig.shared, &mut self.st));
    }
    fn frame(&mut self, events: Vec<Event>) {
        let i = self.input(events);
        self.run(i);
    }
    fn button(&self, p: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: self.mods }
    }
    fn click(&mut self, p: Pos2) {
        self.t += 1.0; // que dos clics seguidos no sean un doble clic
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![self.button(p, true)]);
        self.frame(vec![self.button(p, false)]);
        self.frame(vec![]);
    }
    fn double_click(&mut self, p: Pos2) {
        self.t += 1.0;
        self.frame(vec![Event::PointerMoved(p)]);
        for _ in 0..2 {
            self.frame(vec![self.button(p, true)]);
            self.frame(vec![self.button(p, false)]);
        }
        self.frame(vec![]);
    }
    fn drag(&mut self, a: Pos2, b: Pos2) {
        self.press_drag(a, b);
        self.release(b);
    }
    fn press_drag(&mut self, a: Pos2, b: Pos2) {
        self.t += 1.0;
        self.frame(vec![Event::PointerMoved(a)]);
        self.frame(vec![self.button(a, true)]);
        for k in 1..=10 {
            self.frame(vec![Event::PointerMoved(a + (b - a) * (k as f32 / 10.0))]);
        }
    }
    fn release(&mut self, p: Pos2) {
        self.frame(vec![self.button(p, false)]);
        self.frame(vec![]);
    }
    fn key(&mut self, key: egui::Key) {
        self.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: self.mods }]);
        self.frame(vec![]);
    }
    /// Clic en un campo, escribe y acepta.
    fn type_in(&mut self, p: Pos2, text: &str) {
        self.click(p);
        self.frame(vec![Event::Text(text.into())]);
        self.key(egui::Key::Enter);
    }
    fn kit(&self) -> Arc<Kit> {
        self.rig.shared.loader.kit().expect("sin kit")
    }
    fn balanced(&self) {
        assert!(self.host.open.lock().unwrap().is_empty(), "gestos sin cerrar");
        assert!(self.host.unbalanced.lock().unwrap().is_empty(), "{:?}", self.host.unbalanced.lock().unwrap());
    }
}

fn take(name: &str) -> PathBuf {
    let dir = scratch(&format!("ui-{name}"));
    let run = |t0: f32| -> Vec<(f32, f32)> { (0..8).map(|k| (t0 + k as f32 * 0.9, 0.03 * 1.5f32.powi(k))).collect() };
    let (a, b, c) = (run(0.5), run(8.5), run(16.5));
    write_take(
        &dir,
        &[
            Piece { name: "KICK", hz: 55.0, decay: 0.15, hits: &a },
            Piece { name: "SNARE", hz: 190.0, decay: 0.1, hits: &b },
            Piece { name: "TOM", hz: 110.0, decay: 0.2, hits: &c },
        ],
        24.5,
    );
    dir
}

/// Donde cae en la pantalla un golpe de la toma.
fn hit_pos(s: &Sim, pad: usize, hit: usize) -> Pos2 {
    let kit = s.kit();
    let plot = editor::take_rect();
    let span = s.st.span.unwrap_or_else(|| views::Span::whole(&kit));
    let x = plot.left() + ((kit.pads[pad].hits[hit].onset as f64 - span.start) / span.len) as f32 * plot.width();
    pos2(x + 1.0, views::lane_rect(plot, pad, kit.pads.len()).center().y)
}

#[test]
fn mix_rows_move_parameters_in_gestures() {
    let mut s = Sim::with_take("mix");
    let r = editor::mix_rect(2);
    let name = pos2(r.left() + 60.0, r.bottom() - 10.0);
    s.drag(name, name - vec2(60.0, 0.0));
    let room = s.rig.params.room.value();
    assert!(room < 0.8 && room > 0.4, "arrastrar 60 de 174 pt deja el room en {room}");
    s.balanced();

    s.mods = Modifiers::SHIFT;
    s.drag(name, name - vec2(60.0, 0.0));
    s.mods = Modifiers::NONE;
    let fine = room - s.rig.params.room.value();
    assert!(fine > 0.0 && fine < 0.1, "con Shift tiene que ir más fino: {fine}");

    s.frame(vec![Event::PointerMoved(name), Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, 20.0), modifiers: Modifiers::NONE }]);
    for _ in 0..10 {
        s.frame(vec![]);
    }
    s.t += 2.0;
    s.frame(vec![]);
    s.frame(vec![]);
    s.balanced();

    s.double_click(name);
    assert_eq!(s.rig.params.room.value(), 1.0, "el doble clic vuelve a fábrica");
    s.type_in(pos2(r.right() - 10.0, r.bottom() - 10.0), "-6");
    assert!((s.rig.params.room.value() - 0.501).abs() < 0.001, "escribir −6 dB deja {}", s.rig.params.room.value());
    s.balanced();
}

#[test]
fn pads_play_and_keep_their_settings() {
    let mut s = Sim::with_take("pads");
    let n = s.kit().pads.len();
    assert_eq!(n, 3);
    s.rig.run(512);
    assert_eq!(s.rig.shared.monitor.count.load(Ordering::Relaxed), 0);
    let r = editor::pad_rect(1, n);
    s.click(pos2(r.left() + 80.0, r.center().y));
    assert_eq!(s.st.pad, 1);
    s.rig.run(512);
    assert_eq!(s.rig.shared.monitor.count.load(Ordering::Relaxed), 1, "elegir un pad lo hace sonar");
    assert!(s.rig.shared.monitor.sounding().any(|v| v.pad == 1));

    // la nota: se la cambia al que la tenía
    let before: Vec<u8> = s.kit().pads.iter().map(|p| p.note.load(Ordering::Relaxed)).collect();
    let note = editor::pad_rect(0, n);
    s.type_in(pos2(note.left() + 14.0, note.center().y), &before[1].to_string());
    let after: Vec<u8> = s.kit().pads.iter().map(|p| p.note.load(Ordering::Relaxed)).collect();
    assert_eq!((after[0], after[1]), (before[1], before[0]));

    // un micro más bajo y callado
    let mics = s.kit().pads[1].mics.len();
    let m = editor::mic_rect(0, mics);
    s.type_in(pos2(m.right() - 40.0, m.bottom() - 10.0), "-12");
    assert_eq!(s.kit().pads[1].mics[0].gain_db.get(), -12.0);
    s.click(pos2(m.right() - 10.0, m.bottom() - 9.0));
    assert!(s.kit().pads[1].mics[0].muted.load(Ordering::Relaxed));

    // todo eso va con el proyecto, y vuelve
    let saved = s.rig.params.serialize_fields();
    let mut other = Sim::new();
    other.rig.params.deserialize_fields(&saved);
    other.frame(vec![]);
    other.rig.settle();
    other.frame(vec![]);
    let kit = other.kit();
    assert_eq!(kit.pads.iter().map(|p| p.note.load(Ordering::Relaxed)).collect::<Vec<_>>(), after);
    assert_eq!(kit.pads[1].mics[0].gain_db.get(), -12.0);
    assert!(kit.pads[1].mics[0].muted.load(Ordering::Relaxed));
}

#[test]
fn a_hit_can_be_taken_out_and_put_back() {
    let mut s = Sim::with_take("hits");
    let layers = s.kit().pads[0].layers.len();
    let hit = s.kit().pads[0].layers[3].hit;
    let onset = s.kit().pads[0].hits[hit].onset;
    s.click(hit_pos(&s, 0, hit));
    assert_eq!(s.st.hit, Some((0, hit)));
    s.rig.run(512);
    assert!(s.rig.shared.monitor.sounding().any(|v| v.pad == 0 && v.layer == 3), "el clic lo hace sonar");

    s.click(editor::toggle_hit_rect().center());
    s.rig.settle();
    s.frame(vec![]);
    assert_eq!(s.kit().pads[0].layers.len(), layers - 1);
    let out = s.kit().pads[0].hits.iter().position(|h| h.status == Status::Excluded).expect("no consta como quitado");
    assert!(s.kit().pads[0].hits[out].onset.abs_diff(onset) < 64);
    assert_eq!(s.rig.params.take.read().unwrap().excluded["KICK"].len(), 1);

    s.click(hit_pos(&s, 0, out));
    s.click(editor::toggle_hit_rect().center());
    s.rig.settle();
    s.frame(vec![]);
    assert_eq!(s.kit().pads[0].layers.len(), layers);
    assert!(s.rig.params.take.read().unwrap().excluded.is_empty());
}

#[test]
fn a_hit_outside_is_heard_and_can_come_in() {
    let mut s = Sim::with_take("outside");
    let done = |s: &mut Sim| {
        s.rig.settle();
        s.frame(vec![]);
        s.frame(vec![]);
    };
    // solo caben tres
    s.rig.params.take.write().unwrap().tuning = Tuning { max_layers: 3, ..Default::default() };
    s.frame(vec![]);
    done(&mut s);
    let out = s.kit().pads[0].hits.iter().position(|h| h.status == Status::Spare).unwrap();
    let onset = s.kit().pads[0].hits[out].onset;
    let span = views::Span { start: 0.0, len: s.kit().frames as f64 / 2.0 };
    s.st.span = Some(span);
    let p = hit_pos(&s, 0, out);
    s.click(p);
    s.rig.run(512);
    assert!(s.rig.shared.monitor.peeking().is_some_and(|at| at.abs_diff(onset) < 2000), "se oye la toma en ese punto");

    s.click(editor::bring_rect(1).center());
    done(&mut s);
    let k = s.kit();
    assert_eq!(k.pads[0].layers.len(), 3, "ocupa el sitio de otro");
    assert!(k.pads[0].hits[out].forced && k.pads[0].hits[out].status == Status::Used);
    assert_eq!((s.st.hit, s.st.span), (Some((0, out)), Some(span)), "se sigue mirando lo mismo");
    // se puede volver a quitar, y devolver ya no lo fuerza
    s.click(editor::toggle_hit_rect().center());
    done(&mut s);
    assert!(s.rig.params.take.read().unwrap().included.is_empty());
    assert_ne!(s.kit().pads[0].hits[out].status, Status::Used);

    // por criterio: solo cambia esa pieza
    let out = s.kit().pads[0].hits.iter().position(|h| h.status == Status::Spare).unwrap();
    let p = hit_pos(&s, 0, out);
    s.click(p);
    s.click(editor::bring_rect(0).center());
    done(&mut s);
    assert_eq!(s.kit().pads[0].hits[out].status, Status::Used);
    let take = s.rig.params.take.read().unwrap().clone();
    assert!(take.pieces["KICK"].max_layers > 3 && take.pieces.len() == 1 && take.included.is_empty());
    s.balanced();
}

#[test]
fn one_piece_can_fill_the_take() {
    let mut s = Sim::with_take("solo");
    s.st.pad = 1;
    s.click(editor::solo_button_rect().center());
    assert!(s.st.solo);
    let (plot, kit) = (editor::take_rect(), s.kit());
    let h = kit.pads[1].hits.iter().position(|h| h.status == Status::Used).unwrap();
    let x = views::Span::whole(&kit).x(plot, kit.pads[1].hits[h].onset as f64);
    s.click(pos2(x + 1.0, plot.top() + 10.0));
    assert_eq!(s.st.hit, Some((1, h)), "en toda la altura manda la pieza ampliada");
    let before = s.st.span.unwrap().len;
    s.click(editor::span_button_rect(1).center());
    let span = s.st.span.unwrap();
    assert!((span.len - before / 2.0).abs() < 1.0);
    let onset = kit.pads[1].hits[h].onset as f64;
    assert!((span.start..span.start + span.len).contains(&onset), "acerca hacia lo elegido");
    s.click(editor::span_button_rect(0).center());
    assert_eq!(s.st.span.unwrap().len, before);
}

#[test]
fn similar_hits_take_turns_with_one_click() {
    let mut s = Sim::with_take("turns");
    s.rig.params.take.write().unwrap().tune_piece("TOM", Tuning { max_layers: 5, ..Default::default() });
    s.frame(vec![]);
    s.rig.settle();
    s.click(editor::view_rect().center() - vec2(35.0, 0.0));
    let at = play::alternate_rect().left_center() + vec2(8.0, 0.0);
    s.click(at);
    s.rig.settle();
    s.frame(vec![]);
    assert!(s.kit().pads.iter().all(|p| p.tuning.alternate));
    assert_eq!(s.rig.params.take.read().unwrap().pieces["TOM"].max_layers, 5, "lo propio de cada pieza se queda");
    s.click(at);
    s.rig.settle();
    s.frame(vec![]);
    assert!(!s.rig.params.take.read().unwrap().alternates() && s.kit().pads.iter().all(|p| !p.tuning.alternate));
}

/// De fábrica, cada pieza con su dinámica. A mano se parte de lo calculado, y «automática» vuelve.
#[test]
fn each_piece_fits_its_own_dynamics() {
    let mut s = Sim::with_take("auto");
    let done = |s: &mut Sim| {
        s.rig.settle();
        s.frame(vec![]);
    };
    for p in &s.kit().pads {
        // siete pasos de 3,5 dB
        assert!(p.tuning.auto && (p.tuning.vel_range_db - 24.6).abs() < 1.5, "{}: {}", p.name, p.tuning.vel_range_db);
        let v: Vec<u8> = p.slots.iter().map(|s| s.velocity).collect();
        assert!(v[0] <= 2 && v.windows(2).all(|w| (12..=24).contains(&(w[1] - w[0]))), "{v:?}");
    }
    let range = s.kit().pads[0].tuning.vel_range_db;
    s.click(editor::detect_button_rect().center());
    let row = editor::detect_row_rect(editor::AUTO_ROW);
    s.click(pos2(row.right() - 40.0, row.center().y));
    s.click(editor::detect_apply_rect(1, false).center());
    done(&mut s);
    let take = s.rig.params.take.read().unwrap().clone();
    assert!(take.tuning.auto && take.pieces.len() == 1 && !take.pieces["KICK"].auto);
    assert_eq!(s.kit().pads[0].tuning.vel_range_db, range);
    s.click(pos2(row.left() + 180.0, row.center().y));
    s.click(editor::detect_apply_rect(1, true).center());
    done(&mut s);
    assert!(s.rig.params.take.read().unwrap().pieces.is_empty(), "otra vez como todo el kit");
}

/// Un proyecto de antes suena igual; al abrir otra toma en él, lo de fábrica de ahora.
#[test]
fn older_projects_keep_their_dynamics() {
    let dir = take("viejo");
    let mut rig = Rig::new(TomaParams::default(), 48_000.0);
    let old = format!(r#"{{"folder":{:?},"tuning":{{"rise_db":9.0,"vel_range_db":36.0,"max_layers":64}}}}"#, dir.display().to_string());
    rig.params.deserialize_fields(&[("take".to_owned(), old)].into());
    let t = rig.params.take.read().unwrap().clone();
    rig.shared.loader.ensure(&t, &rig.params.pads);
    rig.settle();
    let kit = rig.shared.loader.kit().unwrap();
    assert!(kit.pads.iter().all(|p| !p.tuning.auto && !p.tuning.interpolate && p.tuning.vel_range_db == 36.0));
    rig.open(&take("viejo-otra-toma"));
    // con las mismas pistas y largo es la misma toma: sigue igual
    assert!(!rig.shared.loader.kit().unwrap().pads[0].tuning.auto);
    let other = scratch("ui-viejo-nueva");
    write_take(&other, &[Piece { name: "KICK", hz: 60.0, decay: 0.1, hits: &[(0.5, 0.8)] }], 2.0);
    rig.open(&other);
    assert!(rig.shared.loader.kit().unwrap().pads[0].tuning.auto);
}

#[test]
fn the_take_zooms_around_the_pointer() {
    let mut s = Sim::with_take("zoom");
    let plot = editor::take_rect();
    let p = pos2(plot.left() + 0.75 * plot.width(), plot.center().y);
    let whole = s.st.span.unwrap();
    let under = |s: &Sim| s.st.span.unwrap().sample(plot, p.x);
    let before = under(&s);
    s.frame(vec![Event::PointerMoved(p)]);
    for _ in 0..8 {
        s.frame(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, 30.0), modifiers: Modifiers::NONE }]);
    }
    for _ in 0..20 {
        s.frame(vec![]);
    }
    let near = s.st.span.unwrap();
    assert!(near.len < whole.len * 0.6, "la rueda no acerca: {} de {}", near.len, whole.len);
    assert!((under(&s) - before).abs() < whole.len * 0.002, "lo de debajo del ratón se mueve");
    s.drag(p, p - vec2(50.0, 0.0));
    assert!(s.st.span.unwrap().start > near.start, "arrastrar a la izquierda avanza");
    assert_eq!(s.st.hit, None, "arrastrar no elige");
}

#[test]
fn detection_applies_to_one_piece_or_to_all() {
    let mut s = Sim::with_take("detect");
    s.click(editor::detect_button_rect().center());
    assert!(s.st.detect_open);
    let layers = |s: &Sim| s.kit().pads.iter().map(|p| p.layers.len()).collect::<Vec<_>>();
    let (before, rev) = (layers(&s), s.rig.shared.loader.revision());
    let r = editor::detect_row_rect(8);
    // el máximo solo está a mano
    let auto = editor::detect_row_rect(editor::AUTO_ROW);
    s.click(pos2(auto.right() - 40.0, auto.center().y));
    let max = |s: &mut Sim, n: &str| s.type_in(pos2(r.right() - 40.0, r.center().y), n);
    let done = |s: &mut Sim| {
        s.rig.settle();
        s.frame(vec![]);
    };
    max(&mut s, "3");
    done(&mut s);
    assert_eq!(s.rig.shared.loader.revision(), rev, "sin aplicar no cambia nada");

    s.click(editor::detect_apply_rect(1, false).center());
    done(&mut s);
    assert_eq!(layers(&s), [3, before[1], before[2]], "solo la pieza elegida");
    assert!(s.st.detect_open, "la hoja sigue abierta para ver qué sale");

    max(&mut s, "5");
    s.click(editor::detect_apply_rect(0, false).center());
    done(&mut s);
    assert_eq!(layers(&s), [5, 5, 5]);
    assert!(s.rig.params.take.read().unwrap().pieces.is_empty());

    max(&mut s, "2");
    s.click(pos2(20.0, 300.0));
    assert!(!s.st.detect_open, "un clic fuera la cierra");
    done(&mut s);
    assert_eq!(layers(&s), [5, 5, 5], "y lo que no se aplicó se olvida");
}

#[test]
fn the_play_view_hits_harder_at_the_edge() {
    let mut s = Sim::with_take("play");
    s.click(editor::view_rect().center() - vec2(35.0, 0.0));
    assert_eq!(s.rig.params.view.load(Ordering::Relaxed), 1);
    let top = s.kit().pads[1].slots.len() - 1;
    let soft = s.kit().pads[1].layer_for(play::softest(&s.kit().pads[1])).unwrap();
    assert!(soft < top);
    for (v, layer) in [(127.0, top), (2.0, soft)] {
        s.rig.engine.reset();
        s.t += 1.0;
        let at = play::spot(&s.kit(), 1, v);
        s.frame(vec![Event::PointerMoved(at)]);
        s.frame(vec![s.button(at, true)]);
        s.rig.run(64);
        assert!(s.rig.shared.monitor.sounding().any(|x| x.pad == 1 && x.layer == layer), "{v}: suena al bajar el dedo, sin soltar");
        s.frame(vec![s.button(at, false)]);
    }
    // arrastrar hacia arriba sube el nivel, y se guarda
    let at = play::spot(&s.kit(), 1, 60.0);
    s.drag(at, at - vec2(0.0, 40.0));
    let db = s.kit().pads[1].level_db.get();
    assert!(db > 3.0 && db < 9.0, "{db}");
    assert_eq!(s.rig.params.pads.read().unwrap()["SNARE"].level_db, db);

    s.click(play::button_rect(0).center());
    let m = s.rig.params.macros();
    assert!(m != Default::default(), "«Sorpresa» mueve algo");
    assert!((0.0..=0.6).contains(&m.distance) && (0.0..=0.8).contains(&m.smash) && m.decay >= 0.35 && m.tune.abs() <= 5.0);
    s.click(play::button_rect(1).center());
    assert_eq!(s.rig.params.macros(), Default::default(), "«Como se grabó» lo deja como estaba");
    let r = play::macro_rect(0);
    s.drag(r.left_center() + vec2(5.0, 0.0), r.center());
    assert!(s.rig.params.distance.value() > 0.3);
    s.balanced();
}

#[test]
fn dropping_a_folder_opens_it_and_a_bad_one_says_why() {
    let mut s = Sim::new();
    let dir = take("drop");
    let mut i = s.input(vec![]);
    i.dropped_files = vec![egui::DroppedFile { path: Some(dir.join("KICK.wav")), ..Default::default() }];
    s.run(i);
    s.rig.settle();
    s.frame(vec![]);
    assert_eq!(s.kit().pads.len(), 3, "de un archivo suelto vale su carpeta");
    assert_eq!(s.rig.params.take.read().unwrap().folder, dir.display().to_string());

    let empty = scratch("ui-nada");
    let mut i = s.input(vec![]);
    i.dropped_files = vec![egui::DroppedFile { path: Some(empty), ..Default::default() }];
    s.run(i);
    s.rig.settle();
    s.frame(vec![]);
    assert!(s.rig.shared.loader.error().is_some());
    assert_eq!(s.kit().pads.len(), 3, "el kit de antes sigue");
}

#[test]
fn the_keyboard_belongs_to_the_host() {
    let mut s = Sim::with_take("keys");
    assert!(!s.ctx.wants_keyboard_input());
    let r = editor::pad_rect(1, 3);
    s.click(pos2(r.left() + 80.0, r.center().y));
    assert!(!s.ctx.wants_keyboard_input(), "un clic en un pad no se queda el teclado");
    let m = editor::mix_rect(0);
    s.click(pos2(m.right() - 10.0, m.bottom() - 10.0));
    assert!(s.ctx.wants_keyboard_input(), "un campo abierto sí");
    s.key(egui::Key::Escape);
    assert!(!s.ctx.wants_keyboard_input(), "Escape lo devuelve");
}

#[test]
fn size_and_theme_are_kept() {
    let mut s = Sim::with_take("size");
    s.click(editor::theme_button_rect().center());
    assert_eq!(s.rig.params.theme.load(Ordering::Relaxed), 1);
    s.click(editor::zoom_button_rect().center());
    assert!(s.st.zoom_open);
    s.click(editor::zoom_item_rect(2).center());
    assert!(!s.st.zoom_open);
    assert_eq!(editor::window_size_for(&s.rig.params), (1350, 927));
    let saved = s.rig.params.serialize_fields();
    let p = TomaParams::default();
    p.deserialize_fields(&saved);
    assert_eq!((p.zoom.load(Ordering::Relaxed), p.theme.load(Ordering::Relaxed)), (150, 1));
}

#[test]
fn the_rack_comes_out_of_the_loader() {
    let s = Sim::with_take("rack");
    let out = scratch("ui-rack-out");
    s.rig.shared.loader.export_rack(s.rig.params.macros(), Some(out));
    let path = loop {
        match s.rig.shared.loader.export().0 {
            Export::Done(p) => break p,
            Export::Failed(e) => panic!("{e}"),
            _ => std::thread::sleep(std::time::Duration::from_millis(5)),
        }
    };
    assert!(path.extension().is_some_and(|e| e == "adg") && path.exists());
}

#[test]
fn a_frame_is_cheap() {
    let mut s = Sim::with_take("cost");
    for (view, theme) in [(0, 0), (0, 1), (0, 2), (1, 0), (1, 2)] {
        s.rig.params.view.store(view, Ordering::Relaxed);
        s.rig.params.theme.store(theme, Ordering::Relaxed);
        let mut ms: Vec<f32> = (0..200)
            .map(|k| {
                s.rig.note(36, 60 + (k % 60) as u8);
                s.rig.run(800);
                s.frame(vec![]);
                s.st.last_frame_ms
            })
            .collect();
        ms.sort_by(f32::total_cmp);
        println!("vista {view}, tema {theme}: mediana {:.3} ms, p99 {:.3} ms", ms[100], ms[198]);
        assert!(ms[100] < 1.0);
    }
}

/// Mover la carpeta no se lleva lo hecho a mano; abrir otra toma, sí.
#[test]
fn a_moved_take_keeps_everything() {
    let dir = take("mudanza");
    let to = |n: &str| dir.with_file_name(format!("{}-{n}", dir.file_name().unwrap().to_string_lossy()));
    let work = |rig: &Rig| {
        let kit = rig.shared.loader.kit().unwrap();
        let onset = kit.pads[0].hits.iter().find(|h| h.status == Status::Used).unwrap().onset;
        rig.params.take.write().unwrap().force(&kit.pads[0].name, onset, false, kit.sample_rate as f64);
        kit.pads[0].level_db.set(-7.0);
        *rig.params.pads.write().unwrap() = kit.pad_configs();
    };
    // con la toma abierta; al volver al proyecto; y con un proyecto que no guardó los archivos
    for (n, reload, old) in [("a", false, false), ("b", true, false), ("c", true, true)] {
        let (here, there) = (to(&format!("{n}1")), to(&format!("{n}2")));
        copy(&dir, &here);
        let mut rig = Rig::new(TomaParams::default(), 48_000.0);
        rig.open(&here);
        work(&rig);
        if old {
            rig.params.take.write().unwrap().files.clear();
        }
        std::fs::rename(&here, &there).unwrap();
        if reload {
            let new = TomaParams::default();
            new.deserialize_fields(&rig.params.serialize_fields());
            rig = Rig::new(new, 48_000.0);
            rig.shared.loader.ensure(&rig.params.take.read().unwrap().clone(), &rig.params.pads);
            rig.settle();
            assert!(rig.shared.loader.error().is_some());
        }
        // una carpeta equivocada por el camino no borra nada
        let empty = to("vacia");
        std::fs::create_dir_all(&empty).unwrap();
        rig.open(&empty);
        rig.open(&there);
        assert_eq!(rig.shared.loader.error(), None);
        let kit = rig.shared.loader.kit().unwrap();
        assert_eq!((kit.folder.as_path(), kit.pads[0].count(Status::Excluded), kit.pads[0].level_db.get()), (there.as_path(), 1, -7.0), "caso {n}");
        // otra toma con los mismos nombres empieza de cero
        let other = to("otra");
        write_take(&other, &[Piece { name: "KICK", hz: 60.0, decay: 0.1, hits: &[(0.5, 0.8)] }], 2.0);
        rig.open(&other);
        assert!(rig.params.take.read().unwrap().excluded.is_empty() && rig.params.pads.read().unwrap().is_empty());
    }
}

fn copy(from: &std::path::Path, to: &std::path::Path) {
    let _ = std::fs::remove_dir_all(to);
    std::fs::create_dir_all(to).unwrap();
    for f in std::fs::read_dir(from).unwrap() {
        let f = f.unwrap();
        std::fs::copy(f.path(), to.join(f.file_name())).unwrap();
    }
}
