use eframe::egui::*;

pub const PAGE: Color32 = Color32::from_rgb(0x0b, 0x0b, 0x0b);
pub const SURFACE: Color32 = Color32::from_rgb(0x19, 0x19, 0x19);
pub const RAISED: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const INK: Color32 = Color32::from_rgb(0xef, 0xef, 0xef);
pub const INK2: Color32 = Color32::from_rgb(0x9c, 0x9c, 0x9c);
pub const GRID: Color32 = Color32::from_rgb(0x30, 0x30, 0x30);

/// A cor da referência em todo o app.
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

pub fn dim(s: impl Into<String>) -> RichText {
    RichText::new(s).color(INK2)
}
