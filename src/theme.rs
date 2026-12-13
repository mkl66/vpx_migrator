//! Colors and colored widgets: the look of VPX Optimizer (black background, pinball colors)

use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, Vec2, epaint::Mesh};

pub const CYAN: Color32 = Color32::from_rgb(0x1f, 0xe5, 0xff);
pub const ORANGE: Color32 = Color32::from_rgb(0xff, 0x9f, 0x1c);
pub const PINK: Color32 = Color32::from_rgb(0xff, 0x2f, 0x92);
pub const YELLOW: Color32 = Color32::from_rgb(0xff, 0xf0, 0x4d);
pub const GREEN: Color32 = Color32::from_rgb(0x39, 0xf2, 0x8b);
/// A migrated table with something new in its source
pub const LIGHT_GREEN: Color32 = Color32::from_rgb(0x9a, 0xf0, 0x7a);
pub const TEAL: Color32 = Color32::from_rgb(0x2e, 0xd6, 0xa8);
/// The color of every button
pub const BUTTON: Color32 = Color32::from_rgb(0x7d, 0xf5, 0x9b);
pub const RED: Color32 = Color32::from_rgb(0xff, 0x55, 0x5f);
pub const GRAY: Color32 = Color32::from_rgb(0x86, 0x98, 0x8e);
pub const TEXT: Color32 = Color32::from_rgb(0xdc, 0xe6, 0xe0);

const LOGO: &[u8] = include_bytes!("../assets/logo.png");

/// The logo as RGBA pixels: width, height, data
pub fn logo_rgba() -> (u32, u32, Vec<u8>) {
    let img = image::load_from_memory(LOGO).expect("embedded logo").to_rgba8();
    (img.width(), img.height(), img.into_raw())
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::BLACK;
    v.window_fill = Color32::from_rgb(0x07, 0x16, 0x10);
    v.extreme_bg_color = Color32::from_rgb(0x0b, 0x1d, 0x15);
    v.faint_bg_color = Color32::from_rgb(0x0d, 0x1c, 0x16);
    v.hyperlink_color = CYAN;
    v.selection.bg_fill = Color32::from_rgb(0x1f, 0x6b, 0x47);
    v.selection.stroke = Stroke::new(1.0, CYAN);
    let radius = CornerRadius::same(7);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x1f, 0x4a, 0x36));
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    for (state, fill, line) in [
        (&mut w.inactive, Color32::from_rgb(0x12, 0x35, 0x26), Color32::from_rgb(0x2f, 0x7d, 0x55)),
        (&mut w.hovered, Color32::from_rgb(0x1c, 0x52, 0x39), BUTTON),
        (&mut w.active, Color32::from_rgb(0x27, 0x70, 0x4d), BUTTON),
        (&mut w.open, Color32::from_rgb(0x12, 0x35, 0x26), BUTTON),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, line);
        state.corner_radius = radius;
    }
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(10.0, 4.0);
        // Selectable labels would catch the mouse and stop a table from being dragged
        s.interaction.selectable_labels = false;
    });
}

/// The big (stop) button
pub fn action_button(ui: &mut egui::Ui, enabled: bool, text: &str) -> bool {
    let button = egui::Button::new(RichText::new(text).size(15.0).strong().color(Color32::BLACK))
        .fill(BUTTON)
        .corner_radius(CornerRadius::same(10))
        .min_size(Vec2::new(110.0, 30.0));
    ui.add_enabled(enabled, button).clicked()
}

/// Any other button
pub fn button(ui: &mut egui::Ui, enabled: bool, text: &str) -> bool {
    ui.add_enabled(enabled, egui::Button::new(RichText::new(text).color(Color32::BLACK)).fill(BUTTON)).clicked()
}

/// A colored frame around a group
pub fn card<R>(ui: &mut egui::Ui, color: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(Color32::from_rgb(0x06, 0x10, 0x0b))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.55)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// A thin line running through the colors of the logo
pub fn rainbow_line(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 3.0), egui::Sense::hover());
    let colors = [CYAN, BUTTON, YELLOW, ORANGE, PINK];
    let mut mesh = Mesh::default();
    for (i, c) in colors.iter().enumerate() {
        let x = rect.left() + rect.width() * i as f32 / (colors.len() - 1) as f32;
        mesh.colored_vertex(egui::pos2(x, rect.top()), *c);
        mesh.colored_vertex(egui::pos2(x, rect.bottom()), *c);
    }
    for i in 0..colors.len() as u32 - 1 {
        let a = i * 2;
        mesh.add_triangle(a, a + 1, a + 2);
        mesh.add_triangle(a + 1, a + 3, a + 2);
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// The program name, bold and cyan (the built-in font has no bold face, so it is drawn several times, slightly shifted)
pub fn title(ui: &mut egui::Ui, text: &str) {
    let galley = ui.painter().layout_no_wrap(text.into(), egui::FontId::proportional(30.0), CYAN);
    let (rect, _) = ui.allocate_exact_size(galley.size() + Vec2::new(2.0, 1.0), egui::Sense::hover());
    for dx in [0.0, 0.5, 1.0, 1.5] {
        for dy in [0.0, 0.5] {
            ui.painter().galley(rect.min + Vec2::new(dx, dy), galley.clone(), CYAN);
        }
    }
}

/// Heading of a card: colored, bold
pub fn heading(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).size(16.0).strong().color(color));
}
