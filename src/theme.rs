//! Colors and colored widgets: the look of VPX Optimizer (dark brushed metal, pinball colors),
//! a light look (light brushed metal, darker pinball colors), or blue or green anodized metal, chosen at the top right.

use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, Vec2, epaint::Mesh};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The look of the user interface
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    Dark,
    Light,
    Blue,
    Green,
}

impl Look {
    pub const ALL: [Look; 4] = [Look::Dark, Look::Light, Look::Blue, Look::Green];

    pub fn code(self) -> &'static str {
        match self {
            Look::Dark => "dark",
            Look::Light => "light",
            Look::Blue => "blue",
            Look::Green => "green",
        }
    }

    pub fn from_code(code: &str) -> Option<Look> {
        let code = code.trim().to_lowercase();
        Look::ALL.into_iter().find(|l| l.code() == code)
    }

    pub fn name(self) -> &'static str {
        match self {
            Look::Dark => tr!("Dark", "Dunkel"),
            Look::Light => tr!("Light", "Hell"),
            Look::Blue => tr!("Blue", "Blau"),
            Look::Green => tr!("Green", "Grün"),
        }
    }

    fn palette(self) -> &'static Palette {
        match self {
            Look::Dark => &DARK,
            Look::Light => &LIGHT,
            Look::Blue => &BLUE,
            Look::Green => &GREEN,
        }
    }
}

/// The current look, as its place in Look::ALL
static CURRENT: AtomicUsize = AtomicUsize::new(0);

pub fn get() -> Look {
    Look::ALL[CURRENT.load(Ordering::Relaxed)]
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
    /// The background of windows and menus
    window: Color32,
    faint: Color32,
    selection: Color32,
    /// Separators and the edges of windows
    border: Color32,
    /// Background and edge of buttons and fields: at rest, hovered, pressed, open
    widgets: [(Color32, Color32); 4],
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
    window: Color32::from_rgb(0x07, 0x16, 0x10),
    faint: Color32::from_rgb(0x0d, 0x1c, 0x16),
    selection: Color32::from_rgb(0x1f, 0x6b, 0x47),
    border: Color32::from_rgb(0x1f, 0x4a, 0x36),
    widgets: [
        (Color32::from_rgb(0x12, 0x35, 0x26), Color32::from_rgb(0x2f, 0x7d, 0x55)),
        (Color32::from_rgb(0x1c, 0x52, 0x39), Color32::from_rgb(0x7d, 0xf5, 0x9b)),
        (Color32::from_rgb(0x27, 0x70, 0x4d), Color32::from_rgb(0x7d, 0xf5, 0x9b)),
        (Color32::from_rgb(0x12, 0x35, 0x26), Color32::from_rgb(0x7d, 0xf5, 0x9b)),
    ],
};

const LIGHT: Palette = Palette {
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
    window: Color32::WHITE,
    faint: Color32::from_rgb(0xe8, 0xef, 0xeb),
    selection: Color32::from_rgb(0xa6, 0xe3, 0xbe),
    border: Color32::from_rgb(0xb4, 0xd0, 0xc0),
    widgets: [
        (Color32::from_rgb(0xe2, 0xf2, 0xe8), Color32::from_rgb(0x8c, 0xc0, 0xa2)),
        (Color32::from_rgb(0xcf, 0xee, 0xdb), Color32::from_rgb(0x2f, 0x9e, 0x5c)),
        (Color32::from_rgb(0xb5, 0xe5, 0xc7), Color32::from_rgb(0x2f, 0x9e, 0x5c)),
        (Color32::from_rgb(0xe2, 0xf2, 0xe8), Color32::from_rgb(0x2f, 0x9e, 0x5c)),
    ],
};

/// Blue anodized aluminium
const BLUE: Palette = Palette {
    cyan: Color32::from_rgb(0x5f, 0xe3, 0xff),
    orange: Color32::from_rgb(0xff, 0xb3, 0x47),
    pink: Color32::from_rgb(0xff, 0x8a, 0xc0),
    yellow: Color32::from_rgb(0xff, 0xe8, 0x66),
    green: Color32::from_rgb(0x5c, 0xf2, 0xa6),
    light_green: Color32::from_rgb(0xc4, 0xf5, 0x8a),
    teal: Color32::from_rgb(0x3f, 0xb8, 0xf0),
    button: Color32::from_rgb(0x8f, 0xd0, 0xff),
    red: Color32::from_rgb(0xff, 0x8a, 0x90),
    gray: Color32::from_rgb(0xb0, 0xc3, 0xdb),
    text: Color32::from_rgb(0xe2, 0xec, 0xfa),
    strong: Color32::WHITE,
    card: Color32::from_rgba_premultiplied(0x04, 0x0e, 0x20, 0xc0),
    row: Color32::from_rgb(0x17, 0x40, 0x6f),
    field: Color32::from_rgb(0x0a, 0x1f, 0x3d),
    drag: Color32::from_rgb(0x2a, 0x0d, 0x2e),
    window: Color32::from_rgb(0x08, 0x18, 0x2f),
    faint: Color32::from_rgb(0x0f, 0x23, 0x40),
    selection: Color32::from_rgb(0x1f, 0x5a, 0x9c),
    border: Color32::from_rgb(0x2a, 0x54, 0x88),
    widgets: [
        (Color32::from_rgb(0x14, 0x35, 0x60), Color32::from_rgb(0x3a, 0x78, 0xb8)),
        (Color32::from_rgb(0x1d, 0x4c, 0x86), Color32::from_rgb(0x8f, 0xd0, 0xff)),
        (Color32::from_rgb(0x27, 0x63, 0xa8), Color32::from_rgb(0x8f, 0xd0, 0xff)),
        (Color32::from_rgb(0x14, 0x35, 0x60), Color32::from_rgb(0x8f, 0xd0, 0xff)),
    ],
};

/// Green anodized aluminium
const GREEN: Palette = Palette {
    cyan: Color32::from_rgb(0x7d, 0xea, 0xff),
    orange: Color32::from_rgb(0xff, 0xb8, 0x4d),
    pink: Color32::from_rgb(0xff, 0x9a, 0xcb),
    yellow: Color32::from_rgb(0xff, 0xf0, 0x6a),
    green: Color32::from_rgb(0x6d, 0xff, 0x9e),
    light_green: Color32::from_rgb(0xd8, 0xff, 0x6e),
    teal: Color32::from_rgb(0x35, 0xd3, 0x9a),
    button: Color32::from_rgb(0xa6, 0xf5, 0x8c),
    red: Color32::from_rgb(0xff, 0x9a, 0x90),
    gray: Color32::from_rgb(0xb0, 0xcb, 0xb8),
    text: Color32::from_rgb(0xe4, 0xf4, 0xe8),
    strong: Color32::WHITE,
    card: Color32::from_rgba_premultiplied(0x03, 0x18, 0x0c, 0xc0),
    row: Color32::from_rgb(0x15, 0x4c, 0x2c),
    field: Color32::from_rgb(0x08, 0x29, 0x1a),
    drag: Color32::from_rgb(0x2a, 0x12, 0x24),
    window: Color32::from_rgb(0x06, 0x20, 0x0f),
    faint: Color32::from_rgb(0x0d, 0x2e, 0x19),
    selection: Color32::from_rgb(0x2a, 0x8a, 0x4c),
    border: Color32::from_rgb(0x2c, 0x6a, 0x42),
    widgets: [
        (Color32::from_rgb(0x12, 0x45, 0x2a), Color32::from_rgb(0x3f, 0x9a, 0x5c)),
        (Color32::from_rgb(0x1b, 0x60, 0x39), Color32::from_rgb(0xa6, 0xf5, 0x8c)),
        (Color32::from_rgb(0x25, 0x7a, 0x4a), Color32::from_rgb(0xa6, 0xf5, 0x8c)),
        (Color32::from_rgb(0x12, 0x45, 0x2a), Color32::from_rgb(0xa6, 0xf5, 0x8c)),
    ],
};

fn pal() -> &'static Palette {
    get().palette()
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

/// A color of look 'from' in look 'to' (for the lines of the log, written before the look was switched)
pub fn convert(c: Color32, from: Look, to: Look) -> Color32 {
    let (from, to) = (from.palette(), to.palette());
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
    CURRENT.store(Look::ALL.iter().position(|l| *l == look).unwrap_or(0), Ordering::Relaxed);
    let p = pal();
    // blue and green are dark looks, too
    let light = look == Look::Light;
    ctx.set_theme(if light { egui::Theme::Light } else { egui::Theme::Dark });
    let mut v = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
    // the window itself has the metal as its background
    v.panel_fill = if light { Color32::from_rgb(0xf1, 0xf4, 0xf2) } else { Color32::BLACK };
    v.window_fill = p.window;
    v.faint_bg_color = p.faint;
    v.selection.bg_fill = p.selection;
    v.extreme_bg_color = p.field;
    v.hyperlink_color = p.cyan;
    v.selection.stroke = Stroke::new(1.0, p.cyan);
    let radius = CornerRadius::same(7);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    for (state, (fill, line)) in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open].into_iter().zip(p.widgets) {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, line);
        state.corner_radius = radius;
    }
    if light {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: [f32; 3]) -> f32 {
        let l = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
        0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]
    }

    fn rgb(c: Color32) -> [f32; 3] {
        [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0)
    }

    #[test]
    fn looks() {
        for from in Look::ALL {
            assert_eq!(Look::from_code(from.code()), Some(from));
            for to in Look::ALL {
                let (a, b) = (from.palette(), to.palette());
                for (x, y) in [(a.cyan, b.cyan), (a.orange, b.orange), (a.yellow, b.yellow), (a.green, b.green), (a.light_green, b.light_green), (a.red, b.red), (a.gray, b.gray)] {
                    assert_eq!(convert(x, from, to), y, "{from:?} -> {to:?}");
                }
            }
        }
        assert_eq!(Look::from_code("pink"), None);
    }

    #[test]
    fn colored_looks_are_readable() {
        for look in [Look::Blue, Look::Green] {
            let p = look.palette();
            // the texts lie on the metal (the log), on a card above it and in windows
            let metal = rgb(crate::metal::tone(look, 0.7));
            let through = 1.0 - p.card.a() as f32 / 255.0;
            let mut card = rgb(p.card);
            for i in 0..3 {
                card[i] += metal[i] * through;
            }
            for (place, back) in [("metal", metal), ("card", card), ("window", rgb(p.window)), ("field", rgb(p.field)), ("row", rgb(p.row))] {
                for c in [p.cyan, p.orange, p.pink, p.yellow, p.green, p.light_green, p.red, p.gray, p.text, p.strong] {
                    let contrast = (luminance(rgb(c)) + 0.05) / (luminance(back) + 0.05);
                    assert!(contrast >= 4.5, "{look:?}: {c:?} on {place}: {contrast:.1}");
                }
            }
        }
    }
}
