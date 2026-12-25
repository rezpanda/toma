//! Dibuja la UI sin ventana (egui + rasterizador por software) y la guarda en PNG, para revisarla sin abrir un DAW.
//! Lo que se ve sale del análisis y del motor de verdad: una toma sintética (o `toma=RUTA`) y unas notas. También mide el
//! coste de un frame.
//!
//! uso: cargo run --release -p auto-sample --example render_ui -- out.png [clave=valor ...]
//!   scale=1|2         píxeles por punto (2 = Retina, por defecto)
//!   zoom=100|125|150|200
//!   tema=0|1|2        ocre, claro, oscuro
//!   toma=RUTA         una carpeta con pistas (por defecto, la sintética)
//!   muchas=1          la sintética de muchas piezas y micros
//!   vacio=1           sin toma · falta=1 con una carpeta que no existe · cargando=0..1 a medias
//!   pad=N golpe=N     el pad elegido y el golpe elegido de ese pad
//!   amplia=1          la pieza elegida sola · fuera=N  el golpe N de los que están fuera del pad
//!   mano=1            la dinámica, a mano y con las cifras fijas
//!   tramo=a,b         segundos de la toma que se ven
//!   quitar=N          quita los N primeros golpes buenos del pad elegido
//!   notas=n:v,n:v     lo que suena al hacer la captura (por defecto 36:100; notas=0, nada)
//!   vista=1           tocar (sin toma, siempre) · interpola=1 (con mano=1) · alterna=1 · solo=N (N capas solo para el pad elegido) · detalles=1 (con detect=1)
//!   detect=1 about=1 zoommenu=1 exportar=1 soltar=1
//!   hover=x,y         ratón quieto en (x, y) puntos
//!   <id>=valor        parámetro en sus unidades (room=0.5, tune=-3…)

use auto_sample::editor::{self, UiState};
use auto_sample::test_host::{Rig, TestHost, params_with};
use auto_sample::views::Span;
use nih_plug::prelude::ParamSetter;
use nih_plug_egui::egui::{self, Color32, ImageData, Pos2, TextureId, epaint};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

struct Texture {
    w: usize,
    h: usize,
    px: Vec<Color32>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).cloned().unwrap_or_else(|| "ui.png".into());
    let kv: Vec<(String, String)> =
        args.iter().skip(2).filter_map(|a| a.split_once('=')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect();
    let get = |k: &str| kv.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    let flag = |k: &str| get(k).is_some_and(|v| v == "1");
    let pair = |k: &str| get(k).and_then(|s| s.split_once(',').and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))));
    let scale: f32 = get("scale").and_then(|s| s.parse().ok()).unwrap_or(2.0);
    let values: Vec<(&str, f32)> = kv.iter().filter_map(|(k, v)| v.parse().ok().map(|x| (k.as_str(), x))).collect();
    let params = params_with(&values);
    if let Some(z) = get("zoom").and_then(|v| v.parse().ok()) {
        params.zoom.store(z, Ordering::Relaxed);
    }
    if let Some(t) = get("tema").and_then(|v| v.parse().ok()) {
        params.theme.store(t, Ordering::Relaxed);
    }

    params.view.store((flag("vista") || flag("vacio") || flag("falta")) as u8, Ordering::Relaxed);

    params.take.write().unwrap().tuning.alternate = flag("alterna");
    let mut rig = Rig::new(params, 48_000.0);
    let mut state = UiState::default();
    state.pad = get("pad").and_then(|v| v.parse().ok()).unwrap_or(1);
    if flag("falta") {
        rig.open(&PathBuf::from("/Volumes/Disco de Ana/tomas/martes"));
    } else if !flag("vacio") {
        let folder = get("toma").map(PathBuf::from).unwrap_or_else(|| {
            let many = flag("muchas");
            let dir = std::env::temp_dir().join(if many { "toma-demo-1/Muchas" } else { "toma-demo-1/Martes" });
            if !dir.join("ROOM.wav").exists() {
                if many { auto_sample_harness::crowded_take(&dir) } else { auto_sample_harness::demo_take(&dir) }
            }
            dir
        });
        rig.open(&folder);
        let kit = rig.shared.loader.kit().expect("la toma no da kit");
        let pad = &kit.pads[state.pad.min(kit.pads.len() - 1)];
        if let Some(n) = get("quitar").and_then(|v| v.parse::<usize>().ok()) {
            let out = pad.layers.iter().take(n).map(|l| pad.hits[l.hit].onset).collect();
            let take = {
                let mut t = rig.params.take.write().unwrap();
                t.excluded.insert(pad.name.clone(), out);
                t.clone()
            };
            rig.shared.loader.ensure(&take, &rig.params.pads);
            rig.settle();
        }
        if flag("mano") {
            let take = {
                let mut t = rig.params.take.write().unwrap();
                t.tune_all(auto_sample_core::config::Tuning { interpolate: flag("interpola"), ..Default::default() });
                t.clone()
            };
            rig.shared.loader.ensure(&take, &rig.params.pads);
            rig.settle();
        }
        if let Some(n) = get("solo").and_then(|v| v.parse::<usize>().ok()) {
            let take = {
                let mut t = rig.params.take.write().unwrap();
                let own = auto_sample_core::config::Tuning { max_layers: n, ..Default::default() };
                t.tune_piece(&pad.name, own);
                t.clone()
            };
            rig.shared.loader.ensure(&take, &rig.params.pads);
            rig.settle();
        }
        for n in get("notas").unwrap_or("36:100".into()).split(',').filter_map(|n| n.split_once(':')) {
            rig.note(n.0.parse().unwrap(), n.1.parse().unwrap());
        }
        rig.run(2048);
    }
    if flag("exportar") {
        rig.shared.loader.export_rack(rig.params.macros(), Some(std::env::temp_dir().join("toma-demo-rack")));
        while rig.shared.loader.export().0 == auto_sample::loader::Export::Running {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    if let Some(at) = get("cargando").and_then(|v| v.parse().ok()) {
        rig.shared.loader.pretend_loading(1, at);
    }
    state.detect_open = flag("detect");
    state.details = flag("detalles");
    state.about_open = flag("about");
    state.zoom_open = flag("zoommenu");

    let (width, height) = (editor::WIDTH, editor::HEIGHT);
    let hover = pair("hover").map(|(x, y)| Pos2::new(x as f32, y as f32));
    let dropping = flag("soltar");
    let host = TestHost::default();
    let setter = ParamSetter::new(&host);
    let ctx = egui::Context::default();
    editor::setup(&ctx);
    let mut viewports = egui::ViewportIdMap::default();
    viewports.insert(egui::ViewportId::ROOT, egui::ViewportInfo { native_pixels_per_point: Some(scale), ..Default::default() });
    let frame = std::cell::Cell::new(0);
    let input = || {
        let k = frame.get();
        frame.set(k + 1);
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(width as f32, height as f32))),
            time: Some(k as f64 * 2.0),
            viewports: viewports.clone(),
            events: match hover {
                Some(p) if k == 0 => vec![egui::Event::PointerMoved(p)],
                _ => vec![],
            },
            hovered_files: if dropping { vec![Default::default()] } else { vec![] },
            ..Default::default()
        }
    };
    let mut textures: HashMap<TextureId, Texture> = HashMap::new();
    let mut shapes = Vec::new();
    let mut costs = Vec::new();
    for k in 0..8 {
        if k == 1 {
            // tras el primer frame, que es el que ve el kit nuevo y borra lo elegido
            state.hit = get("golpe").and_then(|v| v.parse().ok()).map(|h| (state.pad, h));
            state.solo = flag("amplia");
            if let (Some(n), Some(kit)) = (get("fuera").and_then(|v| v.parse::<usize>().ok()), rig.shared.loader.kit()) {
                let hits = &kit.pads[state.pad].hits;
                state.hit = (0..hits.len()).filter(|&i| hits[i].velocity.is_none() && hits[i].event).nth(n).map(|h| (state.pad, h));
            }
            if let (Some((a, b)), Some(kit)) = (pair("tramo"), rig.shared.loader.kit()) {
                let sr = kit.sample_rate as f64;
                state.span = Some(Span { start: a * sr, len: (b - a) * sr });
            }
        }
        let t0 = std::time::Instant::now();
        let o = ctx.run(input(), |ctx| editor::draw(ctx, &setter, &rig.params, &rig.shared, &mut state));
        let prims = ctx.tessellate(o.shapes.clone(), ctx.pixels_per_point());
        if k >= 3 {
            costs.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        drop(prims);
        for (id, delta) in o.textures_delta.set {
            let (w, h) = (delta.image.width(), delta.image.height());
            let px: Vec<Color32> = match &delta.image {
                ImageData::Color(c) => c.pixels.clone(),
                ImageData::Font(f) => f.srgba_pixels(None).collect(),
            };
            match (delta.pos, textures.get_mut(&id)) {
                (Some([x0, y0]), Some(t)) => {
                    for y in 0..h {
                        for x in 0..w {
                            t.px[(y0 + y) * t.w + x0 + x] = px[y * w + x];
                        }
                    }
                }
                _ => {
                    textures.insert(id, Texture { w, h, px });
                }
            }
        }
        shapes = o.shapes;
    }
    costs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    eprintln!("coste de un frame (egui + teselado): mediana {:.2} ms, máx {:.2} ms", costs[costs.len() / 2], costs[costs.len() - 1]);

    // Píxeles por punto del último frame: nativos × zoom.
    let ppp = ctx.pixels_per_point();
    let prims = ctx.tessellate(shapes, ppp);
    let (w, h) = ((width as f32 * ppp) as usize, (height as f32 * ppp) as usize);
    let mut img = vec![[0f32; 4]; w * h];
    for p in prims {
        let epaint::Primitive::Mesh(mesh) = p.primitive else { continue };
        let tex = textures.get(&mesh.texture_id);
        let clip = p.clip_rect;
        let (cx0, cy0) = ((clip.min.x * ppp).max(0.0) as i32, (clip.min.y * ppp).max(0.0) as i32);
        let (cx1, cy1) = ((clip.max.x * ppp).min(w as f32) as i32, (clip.max.y * ppp).min(h as f32) as i32);
        for t in mesh.indices.chunks(3) {
            let v = [&mesh.vertices[t[0] as usize], &mesh.vertices[t[1] as usize], &mesh.vertices[t[2] as usize]];
            let pt = |i: usize| (v[i].pos.x * ppp, v[i].pos.y * ppp);
            let (a, b, c) = (pt(0), pt(1), pt(2));
            // un píxel justo en un borde compartido es de un solo triángulo (regla de arriba-izquierda, como la GPU):
            // si lo pintan los dos, lo transparente sale el doble de opaco
            let turn = ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).signum();
            let owns = |p: (f32, f32), q: (f32, f32)| {
                let (dx, dy) = ((q.0 - p.0) * turn, (q.1 - p.1) * turn);
                dy < 0.0 || (dy == 0.0 && dx > 0.0)
            };
            let own = [owns(b, c), owns(c, a), owns(a, b)];
            let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
            if area.abs() < 1e-9 {
                continue;
            }
            let x0 = (a.0.min(b.0).min(c.0).floor() as i32).max(cx0);
            let x1 = (a.0.max(b.0).max(c.0).ceil() as i32).min(cx1);
            let y0 = (a.1.min(b.1).min(c.1).floor() as i32).max(cy0);
            let y1 = (a.1.max(b.1).max(c.1).ceil() as i32).min(cy1);
            for y in y0..y1 {
                for x in x0..x1 {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = ((b.0 - px) * (c.1 - py) - (b.1 - py) * (c.0 - px)) / area;
                    let w1 = ((c.0 - px) * (a.1 - py) - (c.1 - py) * (a.0 - px)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if [w0, w1, w2].iter().zip(own).any(|(&w, own)| w < -1e-6 || (w <= 1e-6 && !own)) {
                        continue;
                    }
                    let lerp = |f: &dyn Fn(usize) -> f32| w0 * f(0) + w1 * f(1) + w2 * f(2);
                    let mut src = [0f32; 4];
                    for (k, s) in src.iter_mut().enumerate() {
                        *s = lerp(&|i| v[i].color.to_array()[k] as f32 / 255.0);
                    }
                    if let Some(t) = tex {
                        // repetición (el grano); el atlas de letras siempre cae en [0, 1]
                        let u = lerp(&|i| v[i].uv.x).rem_euclid(1.0);
                        let vv = lerp(&|i| v[i].uv.y).rem_euclid(1.0);
                        let tx = ((u * t.w as f32) as usize).min(t.w - 1);
                        let ty = ((vv * t.h as f32) as usize).min(t.h - 1);
                        let tc = t.px[ty * t.w + tx].to_array();
                        for k in 0..4 {
                            src[k] *= tc[k] as f32 / 255.0;
                        }
                    }
                    // Premultiplicado: dst = src + dst·(1 − αsrc).
                    let d = &mut img[y as usize * w + x as usize];
                    for k in 0..4 {
                        d[k] = src[k] + d[k] * (1.0 - src[3]);
                    }
                }
            }
        }
    }
    let file = std::fs::File::create(&out).expect("png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = img.iter().flat_map(|p| [p[0], p[1], p[2]].map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8)).collect();
    enc.write_header().unwrap().write_image_data(&data).unwrap();
    println!("{out}");
}
