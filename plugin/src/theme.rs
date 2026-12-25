//! Temas de color y el grano de los fundidos (estética «Regla + Fundido», la de la familia: `DESIGN.md`). Un tema solo
//! cambia colores: cajas, reglas, letra, medidas y fundidos son los mismos.

use nih_plug_egui::egui::{
    self, Color32, ColorImage, Id, Mesh, Pos2, Rect, TextureHandle, TextureOptions, TextureWrapMode, pos2,
};
use std::cell::Cell;

pub struct Theme {
    pub name: &'static str,
    /// Fondo de la ventana.
    pub base: Color32,
    /// Texto, pulgares, contornos y lo elegido.
    pub ink: Color32,
    /// Escalas, rótulos y lo que está como de fábrica.
    pub soft: Color32,
    /// Reglas finas: surcos, filas; y lo desactivado.
    pub rule: Color32,
    /// Rejilla de los visores.
    pub grid: Color32,
    /// Fondo de listas, ayudas y hojas, que tapan lo de debajo.
    pub popup: Color32,
    /// Bloques fundidos: los golpes que están en el kit.
    pub out: Color32,
    /// Lo que suena en la toma pero no entra en el kit.
    pub gone: Color32,
    /// Lo que está sonando ahora. Nada más lleva este color.
    pub live: Color32,
    /// Texto seleccionado al escribir un valor.
    pub select: Color32,
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// El orden se guarda con el proyecto (`ui-theme`).
pub static THEMES: [Theme; 3] = [
    Theme {
        name: "Ocre",
        base: hex(0xd9a02b),
        ink: hex(0x17110a),
        soft: hex(0x4c3505),
        rule: hex(0xa4761a),
        grid: hex(0xcb9322),
        popup: hex(0xf0c767),
        out: hex(0x17110a),
        gone: hex(0xa4761a),
        live: hex(0xffffff),
        select: hex(0xd9a02b),
    },
    Theme {
        name: "Claro",
        base: hex(0xf6f6f6),
        ink: hex(0x111111),
        soft: hex(0x5e5e5e),
        rule: hex(0xa6a6a6),
        grid: hex(0xe4e4e4),
        popup: hex(0xffffff),
        out: hex(0x1c1c1c),
        gone: hex(0xb4b4b4),
        live: hex(0xd98a00),
        select: hex(0xcccccc),
    },
    Theme {
        name: "Oscuro",
        base: hex(0x060606),
        ink: hex(0xf2f2f2),
        soft: hex(0xa3a3a3),
        rule: hex(0x4c4c4c),
        grid: hex(0x1c1c1c),
        popup: hex(0x141414),
        out: hex(0xf2f2f2),
        gone: hex(0x555555),
        live: hex(0xf0b028),
        select: hex(0x4c4c4c),
    },
];

thread_local! {
    /// El tema del frame en curso: cada ventana lo pone al empezar a dibujar ([`set`]), así que dos instancias con temas
    /// distintos no se pisan.
    static CURRENT: Cell<usize> = const { Cell::new(0) };
}

pub fn set(index: usize) {
    CURRENT.set(index.min(THEMES.len() - 1));
}
pub fn index() -> usize {
    CURRENT.get()
}
/// El tema siguiente, para el botón de la barra.
pub fn other() -> usize {
    (index() + 1) % THEMES.len()
}
pub fn th() -> &'static Theme {
    &THEMES[index()]
}

// --- Fundido ------------------------------------------------------------------------------------------------------------

/// Cuánto se deshace un bloque, de arriba (0) abajo (1).
pub fn fade(t: f32) -> f32 {
    1.0 - 0.92 * t.clamp(0.0, 1.0).powf(0.7)
}

/// Grano de una celda: multiplica la opacidad (0,58–1).
fn grain(x: u64, y: u64) -> f32 {
    let mut n = x.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ y.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    n = (n ^ (n >> 31)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    1.0 - 0.42 * ((n >> 40) & 0xffff) as f32 / 65_535.0
}

/// Celdas de la textura de grano (potencias de dos: se repite).
const GRAIN: [usize; 2] = [256, 512];
/// Tramos del degradado de un bloque.
const STEPS: u32 = 6;

/// Una tanda de bloques fundidos: una sola malla con la textura de grano; el color y el degradado van en los vértices.
pub struct Fades {
    mesh: Mesh,
    ppp: f32,
    /// Celdas de grano por punto (una celda = medio punto, en píxeles enteros).
    cells: f32,
}

impl Fades {
    pub fn new(ctx: &egui::Context) -> Self {
        let id = Id::new("grano");
        let tex = ctx.data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
            let pixels = (0..GRAIN[0] * GRAIN[1])
                .map(|i| {
                    let a = (grain((i % GRAIN[0]) as u64, (i / GRAIN[0]) as u64) * 255.0).round() as u8;
                    // sin pasar por luz lineal (`from_white_alpha` la aclara y el grano desaparece)
                    Color32::from_rgba_premultiplied(a, a, a, a)
                })
                .collect();
            let opts = TextureOptions { wrap_mode: TextureWrapMode::Repeat, ..TextureOptions::NEAREST };
            let t = ctx.load_texture("grano", ColorImage { size: GRAIN, pixels }, opts);
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        });
        let ppp = ctx.pixels_per_point();
        Fades { mesh: Mesh::with_texture(tex.id()), ppp, cells: ppp / (ppp * 0.5).round().max(1.0) }
    }

    fn vertex(&mut self, x: f32, y: f32, origin: Pos2, color: Color32) {
        let uv = pos2((x - origin.x) * self.cells / GRAIN[0] as f32, (y - origin.y) * self.cells / GRAIN[1] as f32);
        self.mesh.vertices.push(egui::epaint::Vertex { pos: pos2(x, y), uv, color });
    }

    /// Una corona con grano: opacidad `outer` en el borde de fuera y `inner` en el de dentro.
    pub fn ring(&mut self, c: Pos2, r0: f32, r1: f32, color: Color32, inner: f32, outer: f32) {
        let n = ((r1 * 0.9) as u32).clamp(24, 120);
        let base = self.mesh.vertices.len() as u32;
        for k in 0..=n {
            let (s, t) = (std::f32::consts::TAU * k as f32 / n as f32).sin_cos();
            for (r, a) in [(r0, inner), (r1, outer)] {
                self.vertex(c.x + r * t, c.y + r * s, c, color.gamma_multiply(a));
            }
            if k > 0 {
                let i = base + 2 * k;
                self.mesh.add_triangle(i - 2, i - 1, i);
                self.mesh.add_triangle(i - 1, i + 1, i);
            }
        }
    }

    /// La malla, para guardarla y repetirla en otros frames.
    pub fn mesh(self) -> Mesh {
        self.mesh
    }

    /// Un bloque recto con los bordes en el píxel. El grano se queda quieto respecto a `origin`; `alpha`: opacidad de
    /// arriba (0) abajo (1).
    pub fn bar(&mut self, r: Rect, origin: Pos2, c: Color32, alpha: impl Fn(f32) -> f32) {
        let ppp = self.ppp;
        let snap = |v: f32| (v * ppp).round() / ppp;
        let (x0, x1, y0, y1) = (snap(r.left()), snap(r.right()), snap(r.top()), snap(r.bottom()));
        if y1 <= y0 || x1 <= x0 {
            return;
        }
        let o = pos2(snap(origin.x), snap(origin.y));
        let first = self.mesh.vertices.len() as u32;
        for k in 0..=STEPS {
            let t = k as f32 / STEPS as f32;
            // los tramos, en el píxel: un borde a medio píxel se pintaría dos veces
            let y = snap(y0 + (y1 - y0) * t);
            let col = c.gamma_multiply(alpha(t));
            self.vertex(x0, y, o, col);
            self.vertex(x1, y, o, col);
            if k > 0 {
                let n = first + 2 * k;
                self.mesh.add_triangle(n - 2, n - 1, n);
                self.mesh.add_triangle(n - 1, n, n + 1);
            }
        }
    }

    pub fn show(self, p: &egui::Painter) {
        p.add(egui::Shape::mesh(self.mesh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let l = |c: Color32| {
            let f = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        };
        let (a, b) = (l(a) + 0.05, l(b) + 0.05);
        (a / b).max(b / a)
    }

    #[test]
    fn text_reads_in_every_theme() {
        for t in &THEMES {
            for (what, c, bg, min) in [
                ("texto", t.ink, t.base, 4.5),
                ("texto de hojas y listas", t.ink, t.popup, 4.5),
                ("texto al escribir", t.ink, t.select, 4.5),
                ("suave", t.soft, t.base, 4.5),
                ("suave en hojas", t.soft, t.popup, 4.5),
                // bloques, no texto: se tienen que distinguir entre sí y del fondo
                ("lo que suena, del fondo", t.live, t.base, 2.2),
                ("lo que suena, de los golpes", t.live, t.out, 1.6),
                ("los golpes, de lo que no entra", t.out, t.gone, 2.0),
            ] {
                assert!(contrast(c, bg) >= min, "{}: {what} {:.2}", t.name, contrast(c, bg));
            }
        }
    }
}
