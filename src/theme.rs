use egui::style::WidgetVisuals;
use egui::{
    Color32, ColorImage, Context, CornerRadius, Frame, Id, Margin, Stroke, TextureHandle,
    TextureOptions, Theme, Visuals,
};

pub const BG: Color32 = Color32::from_rgba_unmultiplied_const(16, 16, 20, 215);
pub const PANEL: Color32 = Color32::from_rgba_unmultiplied_const(18, 18, 23, 205);
pub const CARD: Color32 = Color32::from_rgba_unmultiplied_const(24, 24, 30, 185);
pub const CARD_ALT: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const BORDER: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 26);
pub const BORDER_STRONG: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 64);
pub const TEXT: Color32 = Color32::from_rgb(0xEB, 0xEB, 0xEB);
pub const WEAK_TEXT: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 165);
pub const ACCENT: Color32 = Color32::from_rgb(0x7C, 0x9E, 0xFF);
pub const SECONDARY_ACCENT: Color32 = Color32::from_rgb(0x4F, 0x46, 0xE5);
pub const ACCENT_LIGHT: Color32 = Color32::from_rgb(0xA8, 0xC0, 0xFF);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(0x3D, 0x55, 0x9E);
pub const DOT_OK: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);
pub const DOT_BAD: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);
pub const SUCCESS: Color32 = Color32::from_rgb(0x5E, 0xB8, 0x78);
pub const DANGER: Color32 = Color32::from_rgb(0xE8, 0x62, 0x5C);
pub const WARNING: Color32 = Color32::from_rgb(0xE8, 0xB0, 0x5C);

pub const GRAIN_SIZE: usize = 128;

fn grain_image() -> ColorImage {
    let mut state: u32 = 0x9E37_79B9;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    let mut pixels: Vec<Color32> = Vec::with_capacity(GRAIN_SIZE * GRAIN_SIZE);
    for _ in 0..GRAIN_SIZE * GRAIN_SIZE {
        let gray = (next() >> 24) as u8;
        let alpha = 8 + (next() % 4) as u8;
        pixels.push(Color32::from_rgba_unmultiplied(gray, gray, gray, alpha));
    }
    ColorImage::new([GRAIN_SIZE, GRAIN_SIZE], pixels)
}

pub fn grain_texture(ctx: &Context) -> TextureHandle {
    ctx.load_texture_cached(
        "grain",
        Id::unique("grain-texture"),
        grain_image(),
        TextureOptions::NEAREST_REPEAT,
    )
}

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
    Color32::from_rgba_premultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

fn opaque(color: Color32) -> Color32 {
    Color32::from_rgb(color.r(), color.g(), color.b())
}

fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let r = r as f32 / 255.0;
    let g = g as f32 / 255.0;
    let b = b as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if r >= g && r >= b {
        ((g - b) / delta % 6.0) * 60.0
    } else if g >= b {
        (((b - r) / delta) + 2.0) * 60.0
    } else {
        (((r - g) / delta) + 4.0) * 60.0
    };
    let hue = if hue < 0.0 { hue + 360.0 } else { hue };
    let saturation = if max == 0.0 { 0.0 } else { delta / max };
    (hue, saturation, max)
}

fn hsv_to_color(hue: f32, saturation: f32, value: f32) -> Color32 {
    let chroma = value * saturation;
    let x = chroma * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = value - chroma;
    let (r, g, b) = if hue < 60.0 {
        (chroma, x, 0.0)
    } else if hue < 120.0 {
        (x, chroma, 0.0)
    } else if hue < 180.0 {
        (0.0, chroma, x)
    } else if hue < 240.0 {
        (0.0, x, chroma)
    } else if hue < 300.0 {
        (x, 0.0, chroma)
    } else {
        (chroma, 0.0, x)
    };
    let channel = |t: f32| ((t + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(channel(r), channel(g), channel(b))
}

pub fn accent_light(accent: Color32) -> Color32 {
    let accent = opaque(accent);
    if accent == ACCENT {
        return ACCENT_LIGHT;
    }
    lerp_color(accent, Color32::WHITE, 0.35)
}

pub fn accent_dark(accent: Color32) -> Color32 {
    let accent = opaque(accent);
    if accent == ACCENT {
        return ACCENT_DARK;
    }
    lerp_color(accent, Color32::BLACK, 0.42)
}

pub fn current_accent(ctx: &Context) -> Color32 {
    let color = ctx.style_of(ctx.theme()).visuals.widgets.active.bg_fill;
    if color.a() == 0 {
        return ACCENT;
    }
    opaque(color)
}

pub fn apply_accent_if_changed(ctx: &Context, accent: Color32) -> bool {
    let accent = opaque(accent);
    if current_accent(ctx) == accent {
        return false;
    }
    let light = accent_light(accent);
    ctx.style_mut_of(ctx.theme(), |style| {
        style.visuals.hyperlink_color = light;
        style.visuals.selection.bg_fill =
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 110);
        style.visuals.widgets.active.bg_fill = accent;
        style.visuals.widgets.active.weak_bg_fill = accent_dark(accent);
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, light);
    });
    true
}

fn relative_luminance(color: Color32) -> f32 {
    let linear = |channel: u8| {
        let channel = channel as f32 / 255.0;
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
}

fn lift_to_readable(color: Color32) -> Color32 {
    const MIN_LUMINANCE: f32 = 0.20;
    const MAX_WHITE_MIX: f32 = 0.50;
    if relative_luminance(color) >= MIN_LUMINANCE {
        return color;
    }
    let mut low = 0.0;
    let mut high = MAX_WHITE_MIX;
    for _ in 0..28 {
        let mid = (low + high) * 0.5;
        if relative_luminance(lerp_color(color, Color32::WHITE, mid)) >= MIN_LUMINANCE {
            high = mid;
        } else {
            low = mid;
        }
    }
    lerp_color(color, Color32::WHITE, high)
}

fn best_accent(rgba: &[u8], exclude: Option<usize>) -> Option<Color32> {
    #[derive(Clone, Copy, Default)]
    struct Bin {
        weight: f32,
        count: u32,
        r: f32,
        g: f32,
        b: f32,
    }
    let total = rgba.len() / 4;
    if total == 0 {
        return None;
    }
    let step = total.div_ceil(4096).max(1);
    let mut bins = [Bin::default(); 24];
    let mut sampled = 0u32;
    for pixel in rgba.as_chunks::<4>().0.iter().step_by(step) {
        sampled += 1;
        if pixel[3] < 128 {
            continue;
        }
        let (hue, saturation, value) = rgb_to_hsv(pixel[0], pixel[1], pixel[2]);
        if saturation < 0.25 || value < 0.42 {
            continue;
        }
        let index = ((hue / 15.0) as usize) % 24;
        let weight = (0.25 + 0.75 * saturation) * (0.35 + 0.65 * value);
        let bin = &mut bins[index];
        bin.weight += weight;
        bin.count += 1;
        bin.r += pixel[0] as f32 * weight;
        bin.g += pixel[1] as f32 * weight;
        bin.b += pixel[2] as f32 * weight;
    }
    if sampled == 0 {
        return None;
    }
    let min_group = sampled as f32 * 0.0125;
    let mut best: Option<(usize, f32, f32)> = None;
    for index in 0..24usize {
        if let Some(excluded) = exclude {
            let distance = index.abs_diff(excluded).min(24 - index.abs_diff(excluded));
            if distance < 4 {
                continue;
            }
        }
        let center = bins[index];
        if center.weight <= 0.0 {
            continue;
        }
        let left = bins[(index + 23) % 24];
        let right = bins[(index + 1) % 24];
        if center.weight < left.weight || center.weight < right.weight {
            continue;
        }
        if ((left.count + center.count + right.count) as f32) < min_group {
            continue;
        }
        let score = center.weight + 0.6 * (left.weight + right.weight);
        let dominates = match best {
            None => true,
            Some((_, best_score, best_center)) => match score.total_cmp(&best_score) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Less => false,
                std::cmp::Ordering::Equal => center.weight.total_cmp(&best_center) == std::cmp::Ordering::Greater,
            },
        };
        if dominates {
            best = Some((index, score, center.weight));
        }
    }
    let (index, _, _) = best?;
    let center = bins[index];
    let left = bins[(index + 23) % 24];
    let right = bins[(index + 1) % 24];
    let weight = center.weight + 0.6 * (left.weight + right.weight);
    if weight <= 0.0 {
        return None;
    }
    let channel = |sum: f32| (sum / weight).round().clamp(0.0, 255.0) as u8;
    let (hue, saturation, value) = rgb_to_hsv(
        channel(center.r + 0.6 * left.r + 0.6 * right.r),
        channel(center.g + 0.6 * left.g + 0.6 * right.g),
        channel(center.b + 0.6 * left.b + 0.6 * right.b),
    );
    Some(lift_to_readable(hsv_to_color(
        hue,
        saturation.clamp(0.45, 1.0),
        value.clamp(0.55, 1.0),
    )))
}

pub fn accent_pair(rgba: &[u8]) -> (Color32, Color32) {
    let Some(primary) = best_accent(rgba, None) else {
        return (ACCENT, SECONDARY_ACCENT);
    };
    let (hue, _, _) = rgb_to_hsv(primary.r(), primary.g(), primary.b());
    let primary_bin = ((hue / 15.0) as usize) % 24;
    let secondary =
        best_accent(rgba, Some(primary_bin)).unwrap_or_else(|| complementary(primary));
    (primary, secondary)
}

pub fn complementary(accent: Color32) -> Color32 {
    let accent = opaque(accent);
    let (hue, saturation, value) = rgb_to_hsv(accent.r(), accent.g(), accent.b());
    hsv_to_color(
        (hue + 180.0) % 360.0,
        saturation.clamp(0.45, 1.0),
        value.clamp(0.5, 1.0),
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

fn segoe_font_definitions() -> Option<egui::FontDefinitions> {
    let regular = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf").ok()?;
    let bold = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf").ok()?;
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
    Some(defs)
}

pub fn apply_fonts(ctx: &Context) {
    if let Some(defs) = segoe_font_definitions() {
        ctx.set_fonts(defs);
    }
}

pub fn apply_cjk_font(ctx: &Context) -> bool {
    let bytes = [
        r"C:\Windows\Fonts\YuGothR.ttc",
        r"C:\Windows\Fonts\meiryo.ttc",
        r"C:\Windows\Fonts\msyh.ttc",
    ]
    .iter()
    .find_map(|path| std::fs::read(path).ok());
    let Some(bytes) = bytes else {
        return false;
    };
    let Some(mut defs) = segoe_font_definitions() else {
        return false;
    };
    defs.font_data.insert(
        "cjk".to_string(),
        std::sync::Arc::new(egui::FontData::from_owned(bytes)),
    );
    if let Some(family) = defs.families.get_mut(&egui::FontFamily::Proportional) {
        family.push("cjk".to_string());
    }
    ctx.set_fonts(defs);
    true
}

pub fn apply(ctx: &Context) {
    apply_fonts(ctx);
    let _grain = grain_texture(ctx);
    let mut v = Visuals::dark();
    v.dark_mode = true;
    v.override_text_color = Some(TEXT);
    v.weak_text_alpha = 0.65;
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::from_rgb(0x18, 0x18, 0x18);
    v.text_edit_bg_color = Some(Color32::from_rgb(0x16, 0x16, 0x16));
    v.faint_bg_color = Color32::from_rgb(0x1A, 0x1A, 0x1A);
    v.hyperlink_color = accent_light(ACCENT);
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
        accent_dark(ACCENT),
        Stroke::new(1.0, accent_light(ACCENT)),
        Color32::WHITE,
        8,
    );
    v.widgets.open = v.widgets.hovered;
    ctx.set_visuals_of(Theme::Dark, v);
    ctx.style_mut_of(Theme::Dark, |style| {
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(14.0, 7.0);
        style.spacing.scroll.bar_width = 4.0;
        style.spacing.scroll.floating_width = 2.0;
        style.spacing.scroll.floating_allocated_width = 4.0;
        style.spacing.scroll.handle_min_length = 28.0;
        style.spacing.scroll.dormant_handle_opacity = 0.0;
        style.spacing.scroll.active_handle_opacity = 0.8;
        style.spacing.scroll.interact_handle_opacity = 1.0;
        style.spacing.scroll.dormant_background_opacity = 0.0;
        style.spacing.scroll.active_background_opacity = 0.25;
        style.animation_time = 0.18;
    });
}
