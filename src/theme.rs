use egui::style::WidgetVisuals;
use egui::{Color32, Context, CornerRadius, Frame, Margin, Stroke, Theme, Visuals};

pub const BG: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
pub const PANEL: Color32 = Color32::from_rgb(0x17, 0x17, 0x17);
pub const CARD: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x1E);
pub const CARD_ALT: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const BORDER: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 26);
pub const BORDER_STRONG: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 64);
pub const TEXT: Color32 = Color32::from_rgb(0xEB, 0xEB, 0xEB);
pub const WEAK_TEXT: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 165);
pub const ACCENT: Color32 = Color32::from_rgb(0x7C, 0x9E, 0xFF);
pub const ACCENT_LIGHT: Color32 = Color32::from_rgb(0xA8, 0xC0, 0xFF);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(0x3D, 0x55, 0x9E);
pub const DOT_OK: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);
pub const DOT_BAD: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);
pub const SUCCESS: Color32 = Color32::from_rgb(0x5E, 0xB8, 0x78);
pub const DANGER: Color32 = Color32::from_rgb(0xE8, 0x62, 0x5C);
pub const WARNING: Color32 = Color32::from_rgb(0xE8, 0xB0, 0x5C);

pub fn card_frame() -> Frame {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(16, 14))
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8 };
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

fn widget_visuals(
    bg_fill: Color32,
    weak_bg_fill: Color32,
    bg_stroke: Stroke,
    fg: Color32,
    radius: u8,
) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill,
        weak_bg_fill,
        bg_stroke,
        corner_radius: CornerRadius::same(radius),
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    }
}

pub fn apply_fonts(ctx: &Context) {
    let regular = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf");
    let bold = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf");
    if let (Ok(regular), Ok(bold)) = (regular, bold) {
        let mut defs = egui::FontDefinitions::default();
        defs.font_data.insert(
            "segoe".to_string(),
            std::sync::Arc::new(egui::FontData::from_owned(regular)),
        );
        defs.font_data.insert(
            "segoe-bold".to_string(),
            std::sync::Arc::new(egui::FontData::from_owned(bold)),
        );
        defs.families.insert(
            egui::FontFamily::Proportional,
            vec!["segoe".to_string(), "segoe-bold".to_string()],
        );
        defs.families.insert(
            egui::FontFamily::Monospace,
            vec!["segoe".to_string(), "segoe-bold".to_string()],
        );
        ctx.set_fonts(defs);
    }
}

pub fn apply(ctx: &Context) {
    apply_fonts(ctx);
    let mut v = Visuals::dark();
    v.dark_mode = true;
    v.override_text_color = Some(TEXT);
    v.weak_text_alpha = 0.65;
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::from_rgb(0x18, 0x18, 0x18);
    v.text_edit_bg_color = Some(Color32::from_rgb(0x16, 0x16, 0x16));
    v.faint_bg_color = Color32::from_rgb(0x1A, 0x1A, 0x1A);
    v.hyperlink_color = ACCENT_LIGHT;
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(124, 158, 255, 110);
    v.selection.stroke = Stroke::new(1.0, TEXT);
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(10);
    v.warn_fg_color = WARNING;
    v.error_fg_color = DANGER;
    v.disabled_alpha = 0.45;
    v.widgets.noninteractive = widget_visuals(
        CARD,
        CARD,
        Stroke::new(1.0, BORDER),
        WEAK_TEXT,
        10,
    );
    v.widgets.inactive = widget_visuals(
        Color32::from_rgb(0x2A, 0x2A, 0x2A),
        CARD_ALT,
        Stroke::new(1.0, BORDER),
        TEXT,
        8,
    );
    v.widgets.hovered = widget_visuals(
        Color32::from_rgb(0x33, 0x33, 0x33),
        Color32::from_rgb(0x30, 0x30, 0x30),
        Stroke::new(1.0, BORDER_STRONG),
        Color32::WHITE,
        8,
    );
    v.widgets.active = widget_visuals(
        ACCENT,
        ACCENT_DARK,
        Stroke::new(1.0, ACCENT_LIGHT),
        Color32::WHITE,
        8,
    );
    v.widgets.open = v.widgets.hovered;
    ctx.set_visuals_of(Theme::Dark, v);
    ctx.style_mut_of(Theme::Dark, |style| {
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(14.0, 7.0);
        style.animation_time = 0.18;
    });
}
