//! The background of the window: brushed aluminium (dark, light, blue or green), with a screw in each corner.

use crate::theme::{self, Look};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2, epaint::Mesh, pos2, vec2};

/// The space left and right of the content, so that the screws lie beside it
pub const MARGIN: i8 = 24;
/// The distance of the center of a screw from both edges of the window, and its radius
const SCREW_INSET: f32 = 12.0;
const SCREW_RADIUS: f32 = 6.5;

/// The size of the texture; it repeats without a seam
const SIZE: usize = 1024;

/// The texture of one look
pub struct Metal {
    look: Look,
    texture: egui::TextureHandle,
}

impl Metal {
    pub fn new(ctx: &egui::Context, look: Look) -> Metal {
        let pixels = brushed(SIZE, SIZE).into_iter().map(|v| tone(look, v)).collect();
        let image = egui::ColorImage::new([SIZE, SIZE], pixels);
        Metal { look, texture: ctx.load_texture("metal", image, egui::TextureOptions::LINEAR_REPEAT) }
    }

    pub fn look(&self) -> Look {
        self.look
    }

    /// Fills 'rect' with the metal and puts the screws into its corners
    pub fn paint(&self, painter: &egui::Painter, rect: Rect) {
        // one pixel of the texture on one pixel of the screen, so that the brushing stays fine
        let scale = painter.pixels_per_point() / SIZE as f32;
        // the light lies in soft bands across the brushing (the vertex colors only darken)
        let bands: [(f32, u8); 7] = match self.look {
            Look::Dark | Look::Blue | Look::Green => [(0.0, 165), (0.18, 235), (0.36, 175), (0.55, 255), (0.72, 180), (0.88, 225), (1.0, 160)],
            Look::Light => [(0.0, 232), (0.18, 252), (0.36, 236), (0.55, 255), (0.72, 238), (0.88, 250), (1.0, 230)],
        };
        let slant = 60.0_f32.min(rect.width() * 0.05);
        let mut mesh = Mesh::with_texture(self.texture.id());
        for (i, (t, light)) in bands.into_iter().enumerate() {
            let x = rect.left() + rect.width() * t;
            // the bands lean a little, except at the edges of the window
            let lean = if i == 0 || i == bands.len() - 1 { 0.0 } else { slant };
            for p in [pos2(x + lean, rect.top()), pos2(x - lean, rect.bottom())] {
                let uv = ((p - rect.min) * scale).to_pos2();
                mesh.vertices.push(egui::epaint::Vertex { pos: p, uv, color: Color32::from_gray(light) });
            }
        }
        for a in (0..(bands.len() as u32 - 1) * 2).step_by(2) {
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 1, a + 3, a + 2);
        }
        painter.add(egui::Shape::mesh(mesh));

        // each screw is turned differently, as by hand
        let inner = rect.shrink(SCREW_INSET);
        for (center, angle) in [(inner.left_top(), 0.35), (inner.right_top(), 1.15), (inner.left_bottom(), 0.85), (inner.right_bottom(), 0.1)] {
            screw(painter, center, angle, self.look);
        }
    }
}

/// The color of the metal for a value 0..=1 of the brushing
pub fn tone(look: Look, v: f32) -> Color32 {
    let (low, high) = match look {
        // plain aluminium is slightly blue, the colored one is anodized
        Look::Dark => ([31.0, 32.0, 33.0], [62.0, 64.0, 65.0]),
        Look::Light => ([211.0, 216.0, 220.0], [244.0, 250.0, 255.0]),
        Look::Blue => ([13.0, 36.0, 74.0], [32.0, 72.0, 132.0]),
        Look::Green => ([9.0, 44.0, 26.0], [24.0, 82.0, 49.0]),
    };
    let [r, g, b] = [0, 1, 2].map(|i| (low[i] + (high[i] - low[i]) * v) as u8);
    Color32::from_rgb(r, g, b)
}

/// Brushed metal as values 0..=1: noise drawn out along each line, so that it repeats in both directions
fn brushed(width: usize, height: usize) -> Vec<f32> {
    let mut seed = 0x2545_f491_u32;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32 - 0.5
    };
    let mut out = Vec::with_capacity(width * height);
    for _ in 0..height {
        let line = noise() * 0.30;
        let raw: Vec<f32> = (0..width).map(|_| noise()).collect();
        // long and short scratches; the first round only warms up, so that the end meets the start
        let (mut long, mut short) = (0.0_f32, 0.0_f32);
        for round in 0..2 {
            for r in &raw {
                long = long * 0.99 + r * 0.14;
                short = short * 0.90 + r * 0.43;
                if round == 1 {
                    out.push((0.5 + line + long * 0.35 + short * 0.14).clamp(0.0, 1.0));
                }
            }
        }
    }
    out
}

/// A round disc with light from the top
fn disc(painter: &egui::Painter, center: Pos2, radius: f32, top: Color32, bottom: Color32) {
    const N: u32 = 32;
    let light = Vec2::angled(-2.0);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, top.lerp_to_gamma(bottom, 0.5));
    for i in 0..N {
        let d = Vec2::angled(std::f32::consts::TAU * i as f32 / N as f32);
        mesh.colored_vertex(center + d * radius, bottom.lerp_to_gamma(top, d.dot(light) * 0.5 + 0.5));
        mesh.add_triangle(0, i + 1, (i + 1) % N + 1);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// A countersunk cross-head screw
fn screw(painter: &egui::Painter, center: Pos2, angle: f32, look: Look) {
    let g = Color32::from_gray;
    let (hole, bright, dark, slot, edge) = match look {
        Look::Dark | Look::Blue | Look::Green => (g(8), g(176), g(62), g(14), g(150)),
        Look::Light => (g(120), g(252), g(146), g(62), g(255)),
    };
    let r = SCREW_RADIUS;
    // the hole: dark, with light on its lower edge
    painter.circle_filled(center + vec2(0.4, 0.8), r + 1.6, edge.gamma_multiply(0.45));
    painter.circle_filled(center, r + 1.4, hole);
    // the rim is lit from above, the face inside it the other way round
    disc(painter, center, r, bright, dark);
    painter.circle_stroke(center, r, Stroke::new(0.8, dark.gamma_multiply(0.8)));
    disc(painter, center, r * 0.78, dark.lerp_to_gamma(bright, 0.75), dark.lerp_to_gamma(bright, 0.35));
    for a in [angle, angle + std::f32::consts::FRAC_PI_2] {
        let d = Vec2::angled(a) * r * 0.58;
        let shift = vec2(0.5, 0.7);
        painter.line_segment([center - d + shift, center + d + shift], Stroke::new(1.7, edge.gamma_multiply(0.6)));
    }
    for a in [angle, angle + std::f32::consts::FRAC_PI_2] {
        let d = Vec2::angled(a) * r * 0.58;
        painter.line_segment([center - d, center + d], Stroke::new(1.7, slot));
    }
}

/// The frame of a panel: the metal shows through it
pub fn panel() -> egui::Frame {
    egui::Frame::new().inner_margin(egui::Margin::symmetric(MARGIN, 4))
}

/// Draws the background of the whole window; the texture is made again when the look changes
pub fn background(ui: &egui::Ui, metal: &mut Option<Metal>) {
    let look = theme::get();
    if metal.as_ref().is_none_or(|m| m.look() != look) {
        *metal = Some(Metal::new(ui.ctx(), look));
    }
    if let Some(m) = metal {
        m.paint(ui.painter(), ui.max_rect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brushed_metal_runs_along_the_lines_and_repeats() {
        let (w, h) = (256, 256);
        let v = brushed(w, h);
        assert_eq!(v.len(), w * h);
        let mean = |f: &dyn Fn(usize, usize) -> f32| (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| f(x, y)).sum::<f32>() / (w * h) as f32;
        let along = mean(&|x, y| (v[y * w + x] - v[y * w + (x + 1) % w]).abs());
        let across = mean(&|x, y| (v[y * w + x] - v[(y + 1) % h * w + x]).abs());
        assert!(across > 2.0 * along, "across {across}, along {along}");
        // the seam is no stronger than any other step
        let seam = (0..h).map(|y| (v[y * w + w - 1] - v[y * w]).abs()).sum::<f32>() / h as f32;
        assert!(seam < 1.5 * along, "seam {seam}, along {along}");
    }
}
