use eframe::egui::*;

pub const PAGE: Color32 = Color32::from_rgb(0x0b, 0x0b, 0x0b);
pub const SURFACE: Color32 = Color32::from_rgb(0x19, 0x19, 0x19);
pub const RAISED: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const INK: Color32 = Color32::from_rgb(0xef, 0xef, 0xef);
pub const INK2: Color32 = Color32::from_rgb(0x9c, 0x9c, 0x9c);
pub const GRID: Color32 = Color32::from_rgb(0x30, 0x30, 0x30);
pub const AXIS: Color32 = Color32::from_rgb(0x47, 0x47, 0x47);

/// A volta do piloto e a referência têm sempre estas cores, em todo o app.
pub const MINE: Color32 = Color32::from_rgb(0xf0, 0x8c, 0x1a);
pub const REF: Color32 = Color32::from_rgb(0x33, 0x8c, 0xed);

/// Destaques e botões de ação.
pub const ACCENT: Color32 = REF;

pub const GOOD: Color32 = Color32::from_rgb(0x0a, 0xac, 0x23);
pub const GOOD_TEXT: Color32 = Color32::from_rgb(0x53, 0xc5, 0x56);
pub const WARN: Color32 = Color32::from_rgb(0xfb, 0xb3, 0x15);
pub const BAD: Color32 = Color32::from_rgb(0xdc, 0x3c, 0x3d);
pub const BAD_TEXT: Color32 = Color32::from_rgb(0xeb, 0x62, 0x63);

pub fn apply(ctx: &Context) {
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        *v = Visuals::dark();
        v.panel_fill = PAGE;
        v.window_fill = SURFACE;
        v.extreme_bg_color = Color32::from_rgb(0x10, 0x10, 0x10);
        v.faint_bg_color = Color32::from_rgb(0x1f, 0x1f, 0x1f);
        v.override_text_color = Some(INK);
        v.selection.bg_fill = Color32::from_rgb(0x17, 0x57, 0xac);
        v.selection.stroke = Stroke::new(1.0, INK);
        v.hyperlink_color = ACCENT;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(6);
        }
        v.widgets.inactive.weak_bg_fill = RAISED;
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        for (k, size) in [
            (TextStyle::Body, 14.0),
            (TextStyle::Button, 14.0),
            (TextStyle::Small, 12.0),
            (TextStyle::Heading, 22.0),
        ] {
            s.text_styles.insert(k, FontId::proportional(size));
        }
    });
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(SURFACE)
        .corner_radius(8)
        .inner_margin(14)
        .show(ui, add)
        .inner
}

pub fn dim(s: impl Into<String>) -> RichText {
    RichText::new(s).color(INK2)
}

pub fn title(ui: &mut Ui, s: &str, sub: &str) {
    ui.heading(RichText::new(s).strong());
    if !sub.is_empty() {
        ui.label(dim(sub));
    }
    ui.add_space(4.0);
}

pub fn section(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).size(16.0).strong());
}

/// Número em destaque com rótulo.
pub fn tile(ui: &mut Ui, label: &str, value: &str, note: &str) {
    card(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_min_width(130.0);
            ui.label(dim(label).small());
            ui.label(RichText::new(value).size(24.0).strong());
            ui.label(dim(if note.is_empty() { " " } else { note }).small());
        });
    });
}

pub fn gap_color(d: f32) -> Color32 {
    match d {
        d if d.abs() < 0.0005 => INK2,
        d if d < 0.0 => GOOD_TEXT,
        _ => BAD_TEXT,
    }
}

/// Diferença de tempo com sinal. Verde = mais rápido.
pub fn gap(d: f32) -> RichText {
    RichText::new(format!("{d:+.3}")).color(gap_color(d))
}

pub fn empty(ui: &mut Ui, title: &str, hint: &str) {
    ui.add_space(60.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(title).size(18.0).strong());
        ui.label(dim(hint));
    });
}
