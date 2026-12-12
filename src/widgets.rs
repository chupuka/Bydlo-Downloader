use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Id, Margin, RichText, Sense, Stroke,
    StrokeKind, Ui, vec2,
};

use crate::theme::{ACCENT, ACCENT_DARK, ACCENT_LIGHT, BORDER, BORDER_STRONG, CARD_ALT, TEXT, WEAK_TEXT, lerp_color};

pub fn animated_button_width(ui: &Ui, text: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(13.5), TEXT)
        .size()
        .x
        + 28.0
}

pub fn animated_button(ui: &mut Ui, text: &str, accent: bool, enabled: bool) -> bool {
    animated_button_with_rect(ui, text, accent, enabled).0
}

pub fn animated_button_with_rect(ui: &mut Ui, text: &str, accent: bool, enabled: bool) -> (bool, egui::Rect) {
    let font = FontId::proportional(13.5);
    let width = animated_button_width(ui, text);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    let hovered = enabled && response.hovered();
    let t = ui.ctx().animate_bool(response.id, hovered);
    let base = if accent { ACCENT_DARK } else { CARD_ALT };
    let hover = if accent { ACCENT } else { Color32::from_rgb(0x30, 0x30, 0x30) };
    let mut bg = lerp_color(base, hover, t);
    if enabled && response.is_pointer_button_down_on() {
        bg = lerp_color(bg, Color32::BLACK, 0.18);
    }
    if !enabled {
        bg = Color32::from_rgb(0x20, 0x20, 0x20);
    }
    let border = lerp_color(BORDER, BORDER_STRONG, t);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let fg = if enabled {
        if accent && t > 0.4 { Color32::WHITE } else { TEXT }
    } else {
        WEAK_TEXT.gamma_multiply(0.6)
    };
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
    let clicked = response.clicked();
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand);
    }
    (enabled && clicked, rect)
}

pub fn progress_bar(ui: &mut Ui, id: Id, fraction: f32, indeterminate: bool) {
    let width = ui.available_width().max(10.0);
    let (rect, _response) = ui.allocate_exact_size(vec2(width, 8.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(4),
        Color32::from_rgb(0x2A, 0x2A, 0x2A),
    );
    if indeterminate {
        let time = ui.ctx().input(|i| i.time) as f32;
        let seg_w = rect.width() * 0.35;
        let travel = rect.width() + seg_w;
        let offset = (time * 0.7).rem_euclid(1.0) * travel - seg_w;
        let x0 = (rect.left() + offset).max(rect.left());
        let x1 = (rect.left() + offset + seg_w).min(rect.right());
        if x1 > x0 {
            let seg = egui::Rect::from_min_max(
                egui::pos2(x0, rect.top()),
                egui::pos2(x1, rect.bottom()),
            );
            painter.rect_filled(seg, CornerRadius::same(4), ACCENT);
        }
    } else {
        let animated = ui.ctx().animate_value_with_time(id, fraction.clamp(0.0, 1.0), 0.35);
        if animated > 0.002 {
            let fill_rect = egui::Rect::from_min_size(
                rect.min,
                vec2(rect.width() * animated, rect.height()),
            );
            painter.rect_filled(fill_rect, CornerRadius::same(4), ACCENT);
            if animated > 0.05 {
                let shine = egui::Rect::from_min_size(
                    rect.min,
                    vec2(rect.width() * animated, rect.height() * 0.45),
                );
                painter.rect_filled(shine, CornerRadius::same(4), ACCENT_LIGHT.gamma_multiply(0.35));
            }
        }
    }
}

pub fn status_dot(ui: &mut Ui, color: Color32) {
    let (rect, _response) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}

pub fn pill(ui: &mut Ui, text: &str, dot: Option<Color32>) {
    Frame::new()
        .fill(CARD_ALT)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(color) = dot {
                    status_dot(ui, color);
                }
                ui.label(RichText::new(text).monospace().size(12.0).color(WEAK_TEXT));
            });
        });
}

pub fn short_text(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let prefix: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{prefix}…")
    }
}
