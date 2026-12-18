//! Colors and colored widgets: the look of VPX Optimizer (dark brushed metal, pinball colors),
//! or a light look (light brushed metal, darker pinball colors), chosen at the top right.

use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, Vec2, epaint::Mesh};
use std::sync::atomic::{AtomicBool, Ordering};

/// The look of the user interface
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    Dark,
    Light,
}

impl Look {
    pub fn code(self) -> &'static str {
        match self {
            Look::Dark => "dark",
            Look::Light => "light",
        }
    }

    pub fn from_code(code: &str) -> Option<Look> {
        match code.trim().to_lowercase().as_str() {
            "dark" => Some(Look::Dark),
            "light" => Some(Look::Light),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Look::Dark => tr!("Dark", "Dunkel"),
            Look::Light => tr!("Light", "Hell"),
        }
    }
}

static LIGHT: AtomicBool = AtomicBool::new(false);

pub fn get() -> Look {
    if LIGHT.load(Ordering::Relaxed) { Look::Light } else { Look::Dark }
}

pub fn light() -> bool {
    get() == Look::Light
}

/// The colors of one look
struct Palette {
    cyan: Color32,
    orange: Color32,
    pink: Color32,
    yellow: Color32,
    green: Color32,
    light_green: Color32,
    teal: Color32,
    button: Color32,
    red: Color32,
    gray: Color32,
    text: Color32,
    /// Names (tables, folders): white on dark, nearly black on light
    strong: Color32,
    /// The background of a card
    card: Color32,
    /// The background of a selected or hovered row
    row: Color32,
    /// The background of an input field, of the drop zone
    field: Color32,
    /// The background of the label at the mouse while dragging
    drag: Color32,
}

const DARK: Palette = Palette {
    cyan: Color32::from_rgb(0x1f, 0xe5, 0xff),
    orange: Color32::from_rgb(0xff, 0x9f, 0x1c),
    pink: Color32::from_rgb(0xff, 0x2f, 0x92),
    yellow: Color32::from_rgb(0xff, 0xf0, 0x4d),
    green: Color32::from_rgb(0x39, 0xf2, 0x8b),
    light_green: Color32::from_rgb(0x9a, 0xf0, 0x7a),
    teal: Color32::from_rgb(0x2e, 0xd6, 0xa8),
    button: Color32::from_rgb(0x7d, 0xf5, 0x9b),
    red: Color32::from_rgb(0xff, 0x55, 0x5f),
    gray: Color32::from_rgb(0x9c, 0xac, 0xa3),
    text: Color32::from_rgb(0xdc, 0xe6, 0xe0),
    strong: Color32::WHITE,
    // the metal shines through a little (premultiplied)
    card: Color32::from_rgba_premultiplied(0x05, 0x0c, 0x08, 0xc8),
    row: Color32::from_rgb(0x12, 0x35, 0x26),
    field: Color32::from_rgb(0x0b, 0x1d, 0x15),
    drag: Color32::from_rgb(0x2a, 0x08, 0x1a),
};

const LIGHT_PALETTE: Palette = Palette {
    cyan: Color32::from_rgb(0x00, 0x6f, 0x9e),
    orange: Color32::from_rgb(0xb8, 0x55, 0x00),
    pink: Color32::from_rgb(0xc0, 0x12, 0x6a),
    yellow: Color32::from_rgb(0x7a, 0x60, 0x00),
    green: Color32::from_rgb(0x0f, 0x7a, 0x3e),
    light_green: Color32::from_rgb(0x4d, 0x7f, 0x00),
    teal: Color32::from_rgb(0x2b, 0xb8, 0x90),
    button: Color32::from_rgb(0x7d, 0xe0, 0x98),
    red: Color32::from_rgb(0xc6, 0x28, 0x28),
    gray: Color32::from_rgb(0x4c, 0x58, 0x52),
    text: Color32::from_rgb(0x1e, 0x28, 0x23),
    strong: Color32::from_rgb(0x0a, 0x0f, 0x0c),
    card: Color32::from_rgb(0xfb, 0xfd, 0xfc),
    row: Color32::from_rgb(0xcf, 0xee, 0xdb),
    field: Color32::from_rgb(0xee, 0xf5, 0xf1),
    drag: Color32::from_rgb(0xfd, 0xe4, 0xf0),
};

fn pal() -> &'static Palette {
    if light() { &LIGHT_PALETTE } else { &DARK }
}

pub fn cyan() -> Color32 { pal().cyan }
pub fn orange() -> Color32 { pal().orange }
pub fn pink() -> Color32 { pal().pink }
pub fn yellow() -> Color32 { pal().yellow }
pub fn green() -> Color32 { pal().green }
/// A migrated table with something new in its source
pub fn light_green() -> Color32 { pal().light_green }
pub fn teal() -> Color32 { pal().teal }
/// The color of every button
pub fn button_color() -> Color32 { pal().button }
pub fn red() -> Color32 { pal().red }
pub fn gray() -> Color32 { pal().gray }
pub fn text() -> Color32 { pal().text }
/// Names of tables and folders
pub fn strong() -> Color32 { pal().strong }
/// The background of a selected or hovered row
pub fn row() -> Color32 { pal().row }
/// The background of an input field or the drop zone
pub fn field() -> Color32 { pal().field }
/// The background of the label at the mouse while dragging
pub fn drag() -> Color32 { pal().drag }

/// A color of one look in the other (for the lines of the log, written before the look was switched)
pub fn convert(c: Color32, to: Look) -> Color32 {
    let (from, to) = match to {
        Look::Light => (&DARK, &LIGHT_PALETTE),
        Look::Dark => (&LIGHT_PALETTE, &DARK),
    };
    let pairs = [
        (from.cyan, to.cyan),
        (from.orange, to.orange),
        (from.pink, to.pink),
        (from.yellow, to.yellow),
        (from.green, to.green),
        (from.light_green, to.light_green),
        (from.teal, to.teal),
        (from.button, to.button),
        (from.red, to.red),
        (from.gray, to.gray),
        (from.text, to.text),
        (from.strong, to.strong),
    ];
    pairs.iter().find(|(f, _)| *f == c).map_or(c, |(_, t)| *t)
}

const LOGO: &[u8] = include_bytes!("../assets/logo.png");

/// The logo as RGBA pixels: width, height, data
pub fn logo_rgba() -> (u32, u32, Vec<u8>) {
    let img = image::load_from_memory(LOGO).expect("embedded logo").to_rgba8();
    (img.width(), img.height(), img.into_raw())
}

/// Sets the look of the whole program
pub fn apply(ctx: &egui::Context, look: Look) {
    LIGHT.store(look == Look::Light, Ordering::Relaxed);
    let p = pal();
    let mut v = match look {
        Look::Dark => {
            ctx.set_theme(egui::Theme::Dark);
            let mut v = egui::Visuals::dark();
            v.panel_fill = Color32::BLACK;
            v.window_fill = Color32::from_rgb(0x07, 0x16, 0x10);
            v.faint_bg_color = Color32::from_rgb(0x0d, 0x1c, 0x16);
            v.selection.bg_fill = Color32::from_rgb(0x1f, 0x6b, 0x47);
            v
        }
        Look::Light => {
            ctx.set_theme(egui::Theme::Light);
            let mut v = egui::Visuals::light();
            v.panel_fill = Color32::from_rgb(0xf1, 0xf4, 0xf2);
            v.window_fill = Color32::WHITE;
            v.faint_bg_color = Color32::from_rgb(0xe8, 0xef, 0xeb);
            v.selection.bg_fill = Color32::from_rgb(0xa6, 0xe3, 0xbe);
            v
        }
    };
    v.extreme_bg_color = p.field;
    v.hyperlink_color = p.cyan;
    v.selection.stroke = Stroke::new(1.0, p.cyan);
    let radius = CornerRadius::same(7);
    let w = &mut v.widgets;
    let (border, states) = match look {
        Look::Dark => (
            Color32::from_rgb(0x1f, 0x4a, 0x36),
            [
                (Color32::from_rgb(0x12, 0x35, 0x26), Color32::from_rgb(0x2f, 0x7d, 0x55)),
                (Color32::from_rgb(0x1c, 0x52, 0x39), p.button),
                (Color32::from_rgb(0x27, 0x70, 0x4d), p.button),
                (Color32::from_rgb(0x12, 0x35, 0x26), p.button),
            ],
        ),
        Look::Light => (
            Color32::from_rgb(0xb4, 0xd0, 0xc0),
            [
                (Color32::from_rgb(0xe2, 0xf2, 0xe8), Color32::from_rgb(0x8c, 0xc0, 0xa2)),
                (Color32::from_rgb(0xcf, 0xee, 0xdb), Color32::from_rgb(0x2f, 0x9e, 0x5c)),
                (Color32::from_rgb(0xb5, 0xe5, 0xc7), Color32::from_rgb(0x2f, 0x9e, 0x5c)),
                (Color32::from_rgb(0xe2, 0xf2, 0xe8), Color32::from_rgb(0x2f, 0x9e, 0x5c)),
            ],
        ),
    };
    w.noninteractive.bg_stroke = Stroke::new(1.0, border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    for (state, (fill, line)) in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open].into_iter().zip(states) {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, line);
        state.corner_radius = radius;
    }
    if look == Look::Light {
        w.inactive.fg_stroke = Stroke::new(1.0, p.text);
        w.hovered.fg_stroke = Stroke::new(1.5, p.strong);
        w.active.fg_stroke = Stroke::new(1.5, p.strong);
        w.open.fg_stroke = Stroke::new(1.0, p.strong);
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
        .fill(button_color())
        .corner_radius(CornerRadius::same(10))
        .min_size(Vec2::new(110.0, 30.0));
    ui.add_enabled(enabled, button).clicked()
}

/// Any other button
pub fn button(ui: &mut egui::Ui, enabled: bool, text: &str) -> bool {
    ui.add_enabled(enabled, egui::Button::new(RichText::new(text).color(Color32::BLACK)).fill(button_color())).clicked()
}

/// A colored frame around a group
pub fn card<R>(ui: &mut egui::Ui, color: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(pal().card)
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
    let colors = [cyan(), button_color(), yellow(), orange(), pink()];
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
    let galley = ui.painter().layout_no_wrap(text.into(), egui::FontId::proportional(30.0), cyan());
    let (rect, _) = ui.allocate_exact_size(galley.size() + Vec2::new(2.0, 1.0), egui::Sense::hover());
    for dx in [0.0, 0.5, 1.0, 1.5] {
        for dy in [0.0, 0.5] {
            ui.painter().galley(rect.min + Vec2::new(dx, dy), galley.clone(), cyan());
        }
    }
}

/// Heading of a card: colored, bold
pub fn heading(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).size(16.0).strong().color(color));
}
