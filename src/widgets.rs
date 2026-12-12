use std::time::{Duration, Instant};

use egui::{
    Align2, Button, Color32, CornerRadius, CursorIcon, FontId, Frame, Id, Image, Margin, Mesh,
    Rect, RichText, Role, Sense, Stroke, StrokeKind, TextureHandle, TextureId, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};

use crate::theme::{
    BORDER, BORDER_STRONG, CARD, CARD_ALT, GRAIN_SIZE, SUCCESS, TEXT, WEAK_TEXT, accent_dark,
    accent_light,
    card_frame, current_accent, grain_texture, lerp_color,
};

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
    let (base, hover) = if accent {
        let current = current_accent(ui.ctx());
        (accent_dark(current), current)
    } else {
        (CARD_ALT, Color32::from_rgb(0x30, 0x30, 0x30))
    };
    let mut bg = lerp_color(base, hover, t);
    if enabled && response.is_pointer_button_down_on() {
        bg = lerp_color(bg, Color32::BLACK, 0.18);
    }
    if !enabled {
        bg = Color32::from_rgb(0x20, 0x20, 0x20);
    }
    let border = lerp_color(BORDER, BORDER_STRONG, t);
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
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

pub fn tool_update_button(ui: &mut Ui, text: &str, tooltip: Option<&str>, progress: Option<f32>, unpacking: bool, enabled: bool, success: bool) -> (bool, egui::Rect, egui::Response) {
    let font = FontId::proportional(13.5);
    let display = if unpacking {
        "Распаковка...".to_string()
    } else if let Some(frac) = progress {
        format!("Загрузка {}%", (frac.clamp(0.0, 1.0) * 100.0).round() as i64)
    } else {
        text.to_string()
    };
    let mut width = animated_button_width(ui, text);
    width = width.max(animated_button_width(ui, "Загрузка 100%"));
    width = width.max(animated_button_width(ui, "Распаковка..."));
    let (rect, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    let hovered = enabled && response.hovered();
    let t = ui.ctx().animate_bool(response.id, hovered);
    let accent = current_accent(ui.ctx());
    let base = if success {
        lerp_color(SUCCESS, Color32::BLACK, 0.45)
    } else {
        lerp_color(CARD_ALT, Color32::from_rgb(0x30, 0x30, 0x30), t)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), base);
    let fraction = if unpacking {
        let time = ui.ctx().input(|i| i.time as f32);
        Some(0.62 + 0.18 * (time * 2.4).sin())
    } else {
        progress.map(|value| value.clamp(0.0, 1.0))
    };
    if let Some(frac) = fraction.filter(|value| *value > 0.001) {
        let fill_rect = Rect::from_min_size(rect.min, vec2(rect.width() * frac, rect.height()));
        let clipped = painter.with_clip_rect(rect);
        let top = lerp_color(accent, Color32::WHITE, 0.18);
        let bottom = lerp_color(accent, Color32::BLACK, 0.08);
        clipped.add(egui::Shape::Mesh(std::sync::Arc::new(rounded_rect_mesh(
            fill_rect,
            8.0,
            top,
            bottom,
        ))));
    }
    let border = lerp_color(BORDER, BORDER_STRONG, t);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let fg = if success || fraction.is_some() {
        Color32::WHITE
    } else if enabled {
        TEXT
    } else {
        WEAK_TEXT.gamma_multiply(0.6)
    };
    painter.text(rect.center(), Align2::CENTER_CENTER, display, font, fg);
    let mut response = response;
    if enabled {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
    }
    if let Some(tip) = tooltip {
        response = response.on_hover_text(tip);
    }
    let clicked = enabled && response.clicked();
    (clicked, rect, response)
}

pub fn animated_color(ctx: &egui::Context, base: Id, target: Color32, duration: f32) -> Color32 {
    let [tr, tg, tb, ta] = target.to_srgba_unmultiplied();
    let r = ctx.animate_value_with_time(base.with("r"), tr as f32, duration);
    let g = ctx.animate_value_with_time(base.with("g"), tg as f32, duration);
    let b = ctx.animate_value_with_time(base.with("b"), tb as f32, duration);
    let a = ctx.animate_value_with_time(base.with("a"), ta as f32, duration);
    Color32::from_rgba_unmultiplied(
        r.round().clamp(0.0, 255.0) as u8,
        g.round().clamp(0.0, 255.0) as u8,
        b.round().clamp(0.0, 255.0) as u8,
        a.round().clamp(0.0, 255.0) as u8,
    )
}

pub fn animated_accent(ctx: &egui::Context, target: Color32) -> Color32 {
    animated_color(ctx, Id::unique("accent"), target, 0.35)
}

fn rounded_rect_mesh(rect: Rect, radius: f32, top: Color32, bottom: Color32) -> Mesh {
    let radius = radius
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5)
        .max(0.0);
    let color_at = |y: f32| {
        let t = if rect.height() > 0.0 {
            ((y - rect.top()) / rect.height()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        lerp_color(top, bottom, t)
    };
    let corners = [
        (pos2(rect.right() - radius, rect.top() + radius), -90.0f32),
        (pos2(rect.right() - radius, rect.bottom() - radius), 0.0),
        (pos2(rect.left() + radius, rect.bottom() - radius), 90.0),
        (pos2(rect.left() + radius, rect.top() + radius), 180.0),
    ];
    let mut vertices: Vec<egui::epaint::Vertex> = Vec::new();
    for (center, start) in corners {
        for step in 0..=4 {
            let angle = (start + step as f32 * 22.5).to_radians();
            let pos = pos2(
                center.x + angle.cos() * radius,
                center.y + angle.sin() * radius,
            );
            vertices.push(egui::epaint::Vertex::untextured(pos, color_at(pos.y)));
        }
    }
    let center_index = vertices.len() as u32;
    vertices.push(egui::epaint::Vertex::untextured(
        rect.center(),
        color_at(rect.center().y),
    ));
    let mut indices: Vec<u32> = Vec::new();
    let count = center_index as usize;
    for i in 0..count {
        let next = (i + 1) % count;
        indices.push(center_index);
        indices.push(i as u32);
        indices.push(next as u32);
    }
    Mesh {
        indices,
        vertices,
        texture_id: TextureId::default(),
    }
}

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, alpha.round().clamp(0.0, 255.0) as u8)
}

fn smooth01(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    value * value * (3.0 - 2.0 * value)
}

fn rounded_rect_distance(pos: egui::Pos2, rect: Rect, radius: f32) -> f32 {
    let radius = radius
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5)
        .max(0.0);
    let nearest = pos2(
        pos.x.clamp(rect.left() + radius, rect.right() - radius),
        pos.y.clamp(rect.top() + radius, rect.bottom() - radius),
    );
    (pos - nearest).length() - radius
}

fn grid_mesh(rect: Rect, nx: usize, ny: usize, color_at: impl Fn(egui::Pos2) -> Color32) -> Mesh {
    let nx = nx.max(1);
    let ny = ny.max(1);
    let mut vertices: Vec<egui::epaint::Vertex> = Vec::with_capacity((nx + 1) * (ny + 1));
    for j in 0..=ny {
        let y = rect.top() + rect.height() * j as f32 / ny as f32;
        for i in 0..=nx {
            let pos = pos2(rect.left() + rect.width() * i as f32 / nx as f32, y);
            vertices.push(egui::epaint::Vertex::untextured(pos, color_at(pos)));
        }
    }
    let row = (nx + 1) as u32;
    let mut indices: Vec<u32> = Vec::with_capacity(nx * ny * 6);
    for j in 0..ny as u32 {
        for i in 0..nx as u32 {
            let a = j * row + i;
            let b = a + 1;
            let c = a + row + 1;
            let d = a + row;
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    Mesh {
        indices,
        vertices,
        texture_id: TextureId::default(),
    }
}

fn top_edge_mesh(rect: Rect, radius: f32, source: Color32) -> Mesh {
    let strip = Rect::from_min_max(
        pos2(rect.left() + radius, rect.top() + 1.0),
        pos2(rect.right() - radius, rect.top() + 2.0),
    );
    let light = lerp_color(source, Color32::WHITE, 0.62);
    grid_mesh(strip, 32, 1, |pos| {
        let horizontal = if strip.width() > 0.0 {
            (pos.x - strip.left()) / strip.width()
        } else {
            0.5
        };
        let vertical = (pos.y - strip.top()).clamp(0.0, 1.0);
        let envelope = smooth01(horizontal / 0.2).min(smooth01((1.0 - horizontal) / 0.2));
        with_alpha(light, 18.0 * envelope * (1.0 - vertical))
    })
}

fn soft_edge_glow(base: Rect, radius: f32, margin: f32, color: Color32) -> Mesh {
    let rect = base.expand(margin);
    let peak = color.a() as f32;
    let nx = ((rect.width() / 14.0).ceil() as usize).clamp(8, 64);
    let ny = ((rect.height() / 5.0).ceil() as usize).clamp(3, 12);
    grid_mesh(rect, nx, ny, |pos| {
        let distance = rounded_rect_distance(pos, base, radius);
        let falloff = if distance <= 0.0 {
            1.0
        } else {
            smooth01(1.0 - distance / margin)
        };
        with_alpha(color, peak * falloff * falloff)
    })
}

fn perimeter_glint_mesh(rect: Rect, radius: f32, color: Color32, time: f32) -> Mesh {
    let radius = radius
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5)
        .max(0.0);
    let mut points: Vec<(egui::Pos2, Vec2)> = Vec::new();
    let push = |points: &mut Vec<(egui::Pos2, Vec2)>, pos: egui::Pos2, normal: Vec2| {
        points.push((pos, normal));
    };
    let top_n = ((rect.width() - radius * 2.0) / 26.0).ceil().max(2.0) as usize;
    let side_n = ((rect.height() - radius * 2.0) / 26.0).ceil().max(2.0) as usize;
    for i in 0..top_n {
        let t = i as f32 / top_n as f32;
        push(
            &mut points,
            pos2(rect.left() + radius + (rect.width() - radius * 2.0) * t, rect.top()),
            vec2(0.0, 1.0),
        );
    }
    let corners = [
        (pos2(rect.right() - radius, rect.top() + radius), -90.0f32),
        (pos2(rect.right() - radius, rect.bottom() - radius), 0.0),
        (pos2(rect.left() + radius, rect.bottom() - radius), 90.0),
        (pos2(rect.left() + radius, rect.top() + radius), 180.0),
    ];
    for (ci, (center, start)) in corners.iter().enumerate() {
        for step in 0..6 {
            let angle = (start + step as f32 * 15.0).to_radians();
            let radial = vec2(angle.cos(), angle.sin());
            push(&mut points, *center + radial * radius, -radial);
        }
        match ci {
            0 => {
                for i in 0..side_n {
                    let t = i as f32 / side_n as f32;
                    push(
                        &mut points,
                        pos2(rect.right(), rect.top() + radius + (rect.height() - radius * 2.0) * t),
                        vec2(-1.0, 0.0),
                    );
                }
            }
            1 => {
                for i in 0..top_n {
                    let t = i as f32 / top_n as f32;
                    push(
                        &mut points,
                        pos2(rect.right() - radius - (rect.width() - radius * 2.0) * t, rect.bottom()),
                        vec2(0.0, -1.0),
                    );
                }
            }
            2 => {
                for i in 0..side_n {
                    let t = i as f32 / side_n as f32;
                    push(
                        &mut points,
                        pos2(rect.left(), rect.bottom() - radius - (rect.height() - radius * 2.0) * t),
                        vec2(1.0, 0.0),
                    );
                }
            }
            _ => {}
        }
    }
    let count = points.len();
    if count < 3 {
        return Mesh {
            indices: Vec::new(),
            vertices: Vec::new(),
            texture_id: TextureId::default(),
        };
    }
    let mut cumulative = vec![0.0f32; count + 1];
    for i in 0..count {
        let next = points[(i + 1) % count].0;
        cumulative[i + 1] = cumulative[i] + (next - points[i].0).length();
    }
    let total = cumulative[count].max(1.0);
    let head = (time * 150.0).rem_euclid(total);
    let glow_at = |s: f32| -> f32 {
        let d_main = (s - head).abs().min(total - (s - head).abs());
        let g_main = (1.0 - d_main / 110.0).clamp(0.0, 1.0);
        let opposite = (head + total * 0.5) % total;
        let d_second = (s - opposite).abs().min(total - (s - opposite).abs());
        let g_second = (1.0 - d_second / 80.0).clamp(0.0, 1.0);
        (g_main * g_main + 0.35 * g_second * g_second).min(1.0)
    };
    let mut vertices: Vec<egui::epaint::Vertex> = Vec::with_capacity(count * 2);
    for i in 0..count {
        let (pos, normal) = points[i];
        let glow = glow_at(cumulative[i]);
        vertices.push(egui::epaint::Vertex::untextured(
            pos + normal * 0.75,
            with_alpha(color, 175.0 * glow),
        ));
        vertices.push(egui::epaint::Vertex::untextured(
            pos + normal * 2.75,
            with_alpha(color, 55.0 * glow),
        ));
    }
    let mut indices: Vec<u32> = Vec::with_capacity(count * 6);
    for i in 0..count {
        let next = (i + 1) % count;
        let a = (i * 2) as u32;
        let b = a + 1;
        let c = (next * 2) as u32;
        let d = c + 1;
        indices.extend_from_slice(&[a, b, c, b, d, c]);
    }
    Mesh {
        indices,
        vertices,
        texture_id: TextureId::default(),
    }
}

fn grain_mesh(rect: Rect, radius: f32, texture_id: TextureId) -> Mesh {
    let nx = ((rect.width() / 32.0).ceil() as usize).clamp(2, 36);
    let ny = ((rect.height() / 32.0).ceil() as usize).clamp(2, 24);
    let mut vertices: Vec<egui::epaint::Vertex> = Vec::with_capacity((nx + 1) * (ny + 1));
    for j in 0..=ny {
        let y = rect.top() + rect.height() * j as f32 / ny as f32;
        for i in 0..=nx {
            let pos = pos2(rect.left() + rect.width() * i as f32 / nx as f32, y);
            let inside = smooth01(-rounded_rect_distance(pos, rect, radius) / 3.0);
            let uv = pos2(
                (pos.x - rect.left()) / GRAIN_SIZE as f32,
                (pos.y - rect.top()) / GRAIN_SIZE as f32,
            );
            vertices.push(egui::epaint::Vertex {
                pos,
                uv,
                color: Color32::from_white_alpha((255.0 * inside).round() as u8),
            });
        }
    }
    let row = (nx + 1) as u32;
    let mut indices: Vec<u32> = Vec::with_capacity(nx * ny * 6);
    for j in 0..ny as u32 {
        for i in 0..nx as u32 {
            let a = j * row + i;
            let b = a + 1;
            let c = a + row + 1;
            let d = a + row;
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    Mesh {
        indices,
        vertices,
        texture_id,
    }
}

fn corner_spot_mesh(rect: Rect, radius: f32, color: Color32, time: f32) -> Mesh {
    let center = pos2(
        rect.left() + rect.width() * 0.08,
        rect.bottom() - rect.height() * 0.04,
    );
    let radius_x = (rect.width() * 0.55).max(30.0);
    let radius_y = (rect.height() * 0.9).max(24.0);
    let pulse = 0.85 + 0.15 * (time * 0.9).sin();
    let nx = ((rect.width() / 24.0).ceil() as usize).clamp(8, 48);
    let ny = ((rect.height() / 24.0).ceil() as usize).clamp(4, 28);
    grid_mesh(rect, nx, ny, |pos| {
        let dx = (pos.x - center.x) / radius_x;
        let dy = (pos.y - center.y) / radius_y;
        let distance = (dx * dx + dy * dy).sqrt();
        let falloff = (1.0 - distance).clamp(0.0, 1.0);
        let inside = smooth01(-rounded_rect_distance(pos, rect, radius) / 4.0);
        with_alpha(color, 42.0 * falloff * falloff * pulse * inside)
    })
}

fn inner_bevel_meshes(rect: Rect, radius: f32) -> Vec<Mesh> {
    let mut meshes = Vec::new();
    if rect.width() > radius * 2.0 + 8.0 {
        let strip = Rect::from_min_max(
            pos2(rect.left() + radius, rect.top()),
            pos2(rect.right() - radius, rect.top() + 3.0),
        );
        meshes.push(grid_mesh(strip, 32, 1, |pos| {
            let horizontal = ((pos.x - strip.left()) / strip.width().max(1.0)).clamp(0.0, 1.0);
            let envelope = smooth01(horizontal / 0.18).min(smooth01((1.0 - horizontal) / 0.18));
            let vertical = ((pos.y - strip.top()) / 3.0).clamp(0.0, 1.0);
            with_alpha(Color32::WHITE, 24.0 * envelope * (1.0 - vertical))
        }));
    }
    if rect.height() > radius * 2.0 + 8.0 {
        let strip = Rect::from_min_max(
            pos2(rect.left(), rect.top() + radius),
            pos2(rect.left() + 3.0, rect.bottom() - radius),
        );
        meshes.push(grid_mesh(strip, 1, 24, |pos| {
            let vertical = ((pos.y - strip.top()) / strip.height().max(1.0)).clamp(0.0, 1.0);
            let envelope = smooth01(vertical / 0.18).min(smooth01((1.0 - vertical) / 0.18));
            let horizontal = ((pos.x - strip.left()) / 3.0).clamp(0.0, 1.0);
            with_alpha(Color32::WHITE, 24.0 * envelope * (1.0 - horizontal))
        }));
    }
    meshes
}

fn card_surface_shape(
    rect: Rect,
    accent: Color32,
    status: Option<Color32>,
    effects: bool,
    time: f32,
    grain: Option<TextureId>,
) -> egui::Shape {
    let mut top = lerp_color(CARD, Color32::WHITE, 0.045);
    let mut bottom = lerp_color(CARD, Color32::BLACK, 0.06);
    if let Some(status) = status {
        top = lerp_color(top, status, 0.07);
        bottom = lerp_color(bottom, status, 0.05);
    }
    let border = match status {
        Some(status) => lerp_color(BORDER_STRONG, status, 0.32),
        None => BORDER,
    };
    let mut shapes: Vec<egui::Shape> = vec![
        egui::Shape::Mesh(std::sync::Arc::new(rounded_rect_mesh(
            rect,
            10.0,
            top,
            bottom,
        ))),
        egui::Shape::Rect(egui::epaint::RectShape::new(
            rect,
            CornerRadius::same(10),
            Color32::TRANSPARENT,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        )),
    ];
    if effects && rect.width() > 44.0 && rect.height() > 24.0 {
        shapes.push(egui::Shape::Mesh(std::sync::Arc::new(corner_spot_mesh(
            rect,
            10.0,
            status.unwrap_or(accent),
            time,
        ))));
        for mesh in inner_bevel_meshes(rect, 10.0) {
            shapes.push(egui::Shape::Mesh(std::sync::Arc::new(mesh)));
        }
        if let Some(texture_id) = grain {
            shapes.push(egui::Shape::Mesh(std::sync::Arc::new(grain_mesh(
                rect,
                10.0,
                texture_id,
            ))));
        }
    }
    if rect.width() > 44.0 {
        shapes.push(egui::Shape::Mesh(std::sync::Arc::new(top_edge_mesh(
            rect,
            10.0,
            status.unwrap_or(accent),
        ))));
    }
    if effects && rect.width() > 44.0 && rect.height() > 24.0 {
        shapes.push(egui::Shape::Mesh(std::sync::Arc::new(perimeter_glint_mesh(
            rect,
            10.0,
            status.unwrap_or_else(|| accent_light(accent)),
            time,
        ))));
    }
    egui::Shape::Vec(shapes)
}

pub struct Card {
    accent: Color32,
    status: Option<Color32>,
    effects: bool,
}

impl Card {
    pub fn new(accent: Color32, effects: bool) -> Self {
        Self {
            accent,
            status: None,
            effects,
        }
    }

    pub fn with_status(accent: Color32, status: Color32, effects: bool) -> Self {
        Self {
            accent,
            status: Some(status),
            effects,
        }
    }

    pub fn show<R>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<R> {
        let background = ui.painter().add(egui::Shape::Noop);
        let frame = card_frame()
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0, Color32::TRANSPARENT));
        let mut prepared = frame.begin(ui);
        let ret = add_contents(&mut prepared.content_ui);
        let rect = prepared
            .frame
            .widget_rect(prepared.content_ui.min_rect());
        if ui.is_rect_visible(rect) {
            let time = if self.effects {
                ui.ctx().input(|i| i.time as f32)
            } else {
                0.0
            };
            let grain = if self.effects {
                Some(grain_texture(ui.ctx()).id())
            } else {
                None
            };
            ui.painter().set(
                background,
                card_surface_shape(rect, self.accent, self.status, self.effects, time, grain),
            );
        }
        let response = prepared.end(ui);
        egui::InnerResponse::new(ret, response)
    }
}

pub fn card(accent: Color32, effects: bool) -> Card {
    Card::new(accent, effects)
}

pub fn card_with_status(accent: Color32, status: Color32, effects: bool) -> Card {
    Card::with_status(accent, status, effects)
}

const LIQUID_W: usize = 64;
const LIQUID_H: usize = 48;
const LIQUID_BASE: (f32, f32, f32) = (13.0, 14.0, 19.0);

fn liquid_mix(base: f32, over: f32, t: f32) -> f32 {
    base + (over - base) * t
}

fn liquid_image(primary: Color32, secondary: Color32, time: f32) -> egui::ColorImage {
    let t = time * 0.14;
    let p = (primary.r() as f32, primary.g() as f32, primary.b() as f32);
    let s = (secondary.r() as f32, secondary.g() as f32, secondary.b() as f32);
    let mut pixels: Vec<Color32> = Vec::with_capacity(LIQUID_W * LIQUID_H);
    for y in 0..LIQUID_H {
        let v = y as f32 / (LIQUID_H - 1) as f32;
        for x in 0..LIQUID_W {
            let u = x as f32 / (LIQUID_W - 1) as f32;
            let wx = u + 0.16 * (v * 9.42 + t * 1.9).sin() + 0.10 * ((u + v) * 16.0 - t * 1.3).sin();
            let wy = v + 0.16 * (u * 8.17 - t * 1.6).cos() + 0.10 * ((u - v) * 12.0 + t * 1.1).sin();
            let field1 = (wx * 12.57 + t * 2.3 + 1.7 * (wy * 9.42 - t * 1.4).sin()).sin();
            let field2 = (wy * 10.68 - t * 1.9 + 1.7 * (wx * 8.17 + t * 1.2).cos()).sin();
            let i1 = smooth01(0.5 + 0.5 * field1).powf(1.4);
            let i2 = smooth01(0.5 + 0.5 * field2).powf(1.4);
            let mut r = LIQUID_BASE.0;
            let mut g = LIQUID_BASE.1;
            let mut b = LIQUID_BASE.2;
            r = liquid_mix(r, p.0, i1 * 0.28);
            g = liquid_mix(g, p.1, i1 * 0.28);
            b = liquid_mix(b, p.2, i1 * 0.28);
            r = liquid_mix(r, s.0, i2 * 0.22);
            g = liquid_mix(g, s.1, i2 * 0.22);
            b = liquid_mix(b, s.2, i2 * 0.22);
            let dx = (u - 0.5) * 1.6;
            let dy = v - 0.5;
            let dist = (dx * dx + dy * dy).sqrt();
            let shade = 1.0 - 0.45 * smooth01((dist - 0.42) / 0.65);
            let channel = |value: f32| (value * shade).round().clamp(0.0, 255.0) as u8;
            pixels.push(Color32::from_rgb(channel(r), channel(g), channel(b)));
        }
    }
    egui::ColorImage::new([LIQUID_W, LIQUID_H], pixels)
}

pub struct LiquidBackground {
    texture: Option<TextureHandle>,
    last_update: Instant,
}

impl Default for LiquidBackground {
    fn default() -> Self {
        Self::new()
    }
}

impl LiquidBackground {
    pub fn new() -> Self {
        Self {
            texture: None,
            last_update: Instant::now(),
        }
    }

    pub fn paint(&mut self, ui: &Ui, rect: Rect, primary: Color32, secondary: Color32, effects: bool) {
        if rect.width() < 48.0 || rect.height() < 48.0 {
            return;
        }
        let painter = ui.painter();
        if effects {
            let now = Instant::now();
            if self.texture.is_none() || now.duration_since(self.last_update) >= Duration::from_millis(33) {
                let time = ui.ctx().input(|i| i.time as f32);
                let image = liquid_image(primary, secondary, time);
                match &mut self.texture {
                    Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                    None => {
                        self.texture = Some(
                            ui.ctx()
                                .load_texture("liquid", image, egui::TextureOptions::LINEAR),
                        );
                    }
                }
                self.last_update = now;
            }
            if let Some(texture) = &self.texture {
                painter.image(
                    texture.id(),
                    rect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }
    if effects {
        let grain = grain_texture(ui.ctx());
        painter.image(
            grain.id(),
            rect,
            Rect::from_min_max(
                pos2(0.0, 0.0),
                pos2(
                    rect.width() / GRAIN_SIZE as f32,
                    rect.height() / GRAIN_SIZE as f32,
                ),
            ),
            Color32::WHITE,
        );
    }
    }
}

pub fn paint_cover_backdrop(ui: &Ui, rect: Rect, texture: &TextureHandle, effects: bool) {
    if !effects || rect.width() < 48.0 || rect.height() < 48.0 {
        return;
    }
    let time = ui.ctx().input(|i| i.time as f32);
    let scale = 1.20 + 0.05 * (time * 0.11).sin();
    let drift = vec2(
        (time * 0.07).sin() * rect.width() * 0.03,
        (time * 0.09 + 1.3).cos() * rect.height() * 0.03,
    );
    let scaled_size = vec2(rect.width() * scale, rect.height() * scale);
    let img_rect = Rect::from_center_size(rect.center() + drift, scaled_size);
    ui.painter().image(
        texture.id(),
        img_rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::from_white_alpha(38),
    );
    let vignette = grid_mesh(rect, 24, 16, |pos| {
        let dx = (pos.x - rect.center().x) / rect.width().max(1.0);
        let dy = (pos.y - rect.center().y) / rect.height().max(1.0);
        let distance = (dx * dx + dy * dy).sqrt() * 2.0;
        let bottom = (pos.y - rect.top()) / rect.height().max(1.0);
        let alpha = 165.0 * smooth01((distance - 0.45) / 0.75) + 60.0 * bottom * bottom;
        with_alpha(Color32::BLACK, alpha.min(200.0))
    });
    ui.painter()
        .add(egui::Shape::Mesh(std::sync::Arc::new(vignette)));
}

fn parse_speed_value(text: &str) -> f32 {
    let token = text.split_whitespace().next().unwrap_or("");
    let num_end = token
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(token.len());
    let value: f32 = token[..num_end].parse().unwrap_or(0.0);
    let unit = &token[num_end..];
    let factor = if unit.starts_with("GiB") || unit.starts_with('\u{0413}') {
        1024.0
    } else if unit.starts_with("KiB") {
        1.0 / 1024.0
    } else if unit.starts_with('B') {
        1.0 / 1048576.0
    } else {
        1.0
    };
    value * factor
}

pub fn speed_wave(ui: &mut Ui, speed_text: &str, color: Color32, effects: bool) {
    let width = ui.available_width().max(10.0);
    let (rect, _response) = ui.allocate_exact_size(vec2(width, 18.0), Sense::hover());
    let mibps = parse_speed_value(speed_text);
    let level = if mibps > 0.0 {
        (mibps / 12.0).clamp(0.08, 1.0)
    } else {
        0.12
    };
    let time = if effects {
        ui.ctx().input(|i| i.time as f32)
    } else {
        0.0
    };
    let count = ((rect.width() / 26.0).round() as usize).clamp(36, 44);
    let capsule_w = 4.0f32;
    let span = (rect.width() - capsule_w).max(1.0);
    let pulse_speed = 2.2 + level * 5.0;
    let height_scale = 0.35 + 0.65 * level;
    let painter = ui.painter();
    for i in 0..count {
        let t = if count > 1 {
            i as f32 / (count - 1) as f32
        } else {
            0.5
        };
        let envelope = 0.30 + 0.70 * (std::f32::consts::PI * t).sin().powf(0.8);
        let wave = ((time * pulse_speed - t * 12.566).sin() * 0.5 + 0.5).powf(1.5);
        let height = (rect.height() * envelope * (0.30 + 0.70 * wave) * height_scale).clamp(3.0, rect.height());
        let x = rect.left() + t * span;
        let y = rect.center().y - height * 0.5;
        let capsule = Rect::from_min_size(pos2(x, y), vec2(capsule_w, height));
        let alpha = (90.0 + 140.0 * wave * (0.4 + 0.6 * level)).min(235.0);
        painter.rect_filled(capsule, CornerRadius::same(2), with_alpha(color, alpha));
    }
}

fn diagonal_glint_mesh(
    rect: Rect,
    radius: f32,
    time: f32,
    color: Color32,
    band_fraction: f32,
    speed: f32,
) -> Mesh {
    let shear = rect.height() * 0.6;
    let band = (rect.width() * band_fraction).max(8.0);
    let travel = rect.width() + band + shear;
    let phase = (time * speed).rem_euclid(1.0);
    let band_left = rect.left() - band - shear * 0.5 + phase * travel;
    let peak = color.a() as f32;
    let nx = ((rect.width() / 8.0).ceil() as usize).clamp(8, 56);
    let ny = ((rect.height() / 8.0).ceil() as usize).clamp(4, 36);
    grid_mesh(rect, nx, ny, |pos| {
        let vertical = if rect.height() > 0.0 {
            ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let diagonal_x = pos.x - shear * vertical;
        let u = (diagonal_x - band_left) / band;
        if !(0.0..=1.0).contains(&u) {
            return with_alpha(color, 0.0);
        }
        let profile = (std::f32::consts::PI * u).sin().powf(1.25);
        let inside = smooth01(-rounded_rect_distance(pos, rect, radius) / 4.0);
        with_alpha(color, peak * profile * inside)
    })
}

fn placeholder_base(ui: &mut Ui, size: Vec2, top: Color32, bottom: Color32) -> Rect {
    let (rect, _response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().add(egui::Shape::Mesh(std::sync::Arc::new(rounded_rect_mesh(rect, 10.0, top, bottom))));
    rect
}

pub fn shimmer_placeholder(ui: &mut Ui, size: Vec2, accent: Color32, time: f32) -> Rect {
    let base_top = lerp_color(Color32::from_rgb(0x29, 0x29, 0x29), accent, 0.16);
    let base_bottom = lerp_color(Color32::from_rgb(0x21, 0x21, 0x21), accent, 0.10);
    let rect = placeholder_base(ui, size, base_top, base_bottom);
    let painter = ui.painter();
    let light = lerp_color(accent, Color32::WHITE, 0.5);
    let glare = Color32::from_rgba_unmultiplied(light.r(), light.g(), light.b(), 58);
    let glint = diagonal_glint_mesh(rect, 10.0, time, glare, 0.55, 0.45);
    painter.add(egui::Shape::Mesh(std::sync::Arc::new(glint)));
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0, BORDER_STRONG),
        StrokeKind::Inside,
    );
    rect
}

pub fn static_placeholder(ui: &mut Ui, size: Vec2, accent: Color32) -> Rect {
    let base_top = lerp_color(CARD_ALT, accent, 0.14);
    let base_bottom = lerp_color(Color32::from_rgb(0x20, 0x20, 0x20), accent, 0.08);
    let rect = placeholder_base(ui, size, base_top, base_bottom);
    let painter = ui.painter();
    painter.add(egui::Shape::Mesh(std::sync::Arc::new(rounded_rect_mesh(
        rect.shrink(14.0),
        8.0,
        with_alpha(accent, 64.0),
        with_alpha(accent, 36.0),
    ))));
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0, BORDER),
        StrokeKind::Inside,
    );
    rect
}

pub fn cover_image(
    ui: &mut Ui,
    texture: &TextureHandle,
    size: Vec2,
    accent: Color32,
    opacity: f32,
    effects: bool,
) -> Rect {
    let (rect, _response) = ui.allocate_exact_size(size, Sense::hover());
    let opacity = opacity.clamp(0.0, 1.0);
    if opacity > 0.003 {
        let glow_rect = Rect::from_min_size(rect.min + vec2(0.0, 3.0), size);
        let pulse = if effects {
            let t = ui.ctx().input(|i| i.time as f32);
            0.82 + 0.18 * (t * 2.0).sin()
        } else {
            1.0
        };
        if effects {
            let outer = soft_edge_glow(glow_rect, 8.0, 18.0, with_alpha(accent, 44.0 * opacity * pulse));
            ui.painter()
                .add(egui::Shape::Mesh(std::sync::Arc::new(outer)));
        }
        let glow = soft_edge_glow(
            glow_rect,
            8.0,
            10.0,
            with_alpha(accent, 104.0 * opacity * pulse),
        );
        ui.painter()
            .add(egui::Shape::Mesh(std::sync::Arc::new(glow)));
    }
    let alpha = (opacity * 255.0).round() as u8;
    Image::from_texture(egui::load::SizedTexture::new(texture.id(), size))
        .corner_radius(CornerRadius::same(8))
        .tint(Color32::from_white_alpha(alpha))
        .paint_at(ui, rect);
    rect
}

pub fn placeholder_line(ui: &mut Ui, width: f32) {
    let (rect, _response) = ui.allocate_exact_size(vec2(width.max(10.0), 10.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(5), Color32::from_rgb(0x2C, 0x2C, 0x2C));
}

pub fn proxy_checkbox(ui: &mut Ui, checked: &mut bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    if response.clicked() {
        *checked = !*checked;
    }
    let value = *checked;
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, value, "Прокси"));
    let t = ui.ctx().animate_bool(response.id, response.hovered());
    let accent = current_accent(ui.ctx());
    let (fill, stroke) = if value {
        (
            lerp_color(accent, Color32::WHITE, t * 0.12),
            Stroke::new(
                1.0,
                lerp_color(accent_light(accent), Color32::WHITE, t * 0.25),
            ),
        )
    } else {
        (
            lerp_color(Color32::from_rgb(0x1A, 0x1A, 0x1A), CARD_ALT, t),
            Stroke::new(1.5, with_alpha(Color32::WHITE, 64.0 + 46.0 * t)),
        )
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(5), fill);
    painter.rect_stroke(rect, CornerRadius::same(5), stroke, StrokeKind::Inside);
    if value {
        let check_stroke = Stroke::new(2.0, Color32::WHITE);
        let elbow = pos2(rect.left() + 8.0, rect.bottom() - 5.0);
        painter.line_segment(
            [pos2(rect.left() + 4.0, rect.center().y + 0.5), elbow],
            check_stroke,
        );
        painter.line_segment(
            [elbow, pos2(rect.right() - 4.0, rect.top() + 5.0)],
            check_stroke,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn segmented_control(ui: &mut Ui, id: Id, labels: &[&str], selected: usize) -> Option<usize> {
    if labels.is_empty() {
        return None;
    }
    let count = labels.len();
    let selected = selected.min(count - 1);
    let spacing_x = ui.spacing().item_spacing.x;
    let available = ui.available_width().max(120.0);
    let avail_for_segments = (available - spacing_x * (count - 1) as f32).max(0.0);
    let height = 30.0;
    let font = FontId::proportional(12.5);
    let text_width = |ui: &Ui, text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_string(), font.clone(), TEXT)
            .size()
            .x
    };
    let full_widths: Vec<f32> = labels.iter().map(|label| text_width(ui, label)).collect();
    let total_text: f32 = full_widths.iter().sum();
    const SEGMENT_PADDING: f32 = 28.0;
    const SEGMENT_PADDING_MIN: f32 = 16.0;
    let padding =
        ((avail_for_segments - total_text) / count as f32).clamp(SEGMENT_PADDING_MIN, SEGMENT_PADDING);
    let desired: Vec<f32> = full_widths.iter().map(|width| width + padding).collect();
    let total_desired: f32 = desired.iter().sum();
    let segment_widths: Vec<f32> = desired
        .iter()
        .map(|desired_i| avail_for_segments * desired_i / total_desired)
        .collect();
    let mut displays: Vec<String> = Vec::with_capacity(count);
    for (i, label) in labels.iter().enumerate() {
        let inner_w = (segment_widths[i] - padding).max(12.0);
        let mut display = (*label).to_string();
        if full_widths[i] > inner_w {
            display.pop();
            while display.chars().count() > 1 && text_width(ui, &format!("{display}…")) > inner_w {
                display.pop();
            }
            display.push('…');
        }
        displays.push(display);
    }
    let animated = ui.ctx().animate_value_with_time(id, selected as f32, 0.28);
    let background = ui.painter().add(egui::Shape::Noop);
    let mut rects: Vec<Rect> = Vec::with_capacity(count);
    let mut clicked: Option<usize> = None;
    for (i, label) in labels.iter().enumerate() {
        let display = displays[i].clone();
        let truncated = display != *label;
        let near = (animated - i as f32).abs() < 0.5;
        let color = if near { Color32::WHITE } else { WEAK_TEXT };
        let button = Button::new(RichText::new(display).color(color).size(12.5))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .min_size(vec2(segment_widths[i], height));
        let response = ui.add(button);
        response.widget_info(|| {
            WidgetInfo::selected(Role::Button, true, i == selected, *label)
        });
        rects.push(response.rect);
        let is_clicked = response.clicked() && i != selected;
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        if truncated {
            let _response = response.on_hover_text(*label);
        }
        if is_clicked {
            clicked = Some(i);
        }
    }
    let total = Rect::from_min_max(rects[0].min, rects[count - 1].max);
    let clamped = animated.clamp(0.0, (count - 1) as f32);
    let index = clamped.floor() as usize;
    let next = (index + 1).min(count - 1);
    let frac = clamped - index as f32;
    let left = rects[index].left() + (rects[next].left() - rects[index].left()) * frac;
    let right = rects[index].right() + (rects[next].right() - rects[index].right()) * frac;
    let capsule = Rect::from_min_max(
        pos2(left, rects[index].top()),
        pos2(right, rects[index].bottom()),
    );
    let accent = current_accent(ui.ctx());
    let capsule_top = lerp_color(accent, Color32::WHITE, 0.18);
    let capsule_bottom = lerp_color(accent, Color32::BLACK, 0.08);
    let shapes = vec![
        egui::Shape::rect_filled(
            total,
            CornerRadius::same(8),
            Color32::from_rgb(0x24, 0x24, 0x24),
        ),
        egui::Shape::Mesh(std::sync::Arc::new(rounded_rect_mesh(
            capsule,
            8.0,
            capsule_top,
            capsule_bottom,
        ))),
    ];
    ui.painter().set(background, egui::Shape::Vec(shapes));
    clicked
}

pub struct ProgressBar {
    pub id: Id,
    pub fraction: f32,
    pub indeterminate: bool,
    pub fill: Color32,
    pub glow: Color32,
    pub running: bool,
    pub effects: bool,
}

fn paint_fill(painter: &egui::Painter, rect: Rect, fill: Color32, glow_color: Color32) {
    painter.add(egui::Shape::Mesh(std::sync::Arc::new(soft_edge_glow(rect, 4.0, 5.0, glow_color))));
    let fill_top = lerp_color(fill, Color32::WHITE, 0.24);
    let fill_bottom = lerp_color(fill, Color32::BLACK, 0.08);
    painter.add(egui::Shape::Mesh(std::sync::Arc::new(rounded_rect_mesh(rect, 4.0, fill_top, fill_bottom))));
}

pub fn progress_bar(ui: &mut Ui, bar: ProgressBar) {
    let ProgressBar { id, fraction, indeterminate, fill, glow, running, effects } = bar;
    let width = ui.available_width().max(10.0);
    let (rect, _response) = ui.allocate_exact_size(vec2(width, 8.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(4),
        Color32::from_rgb(0x2A, 0x2A, 0x2A),
    );
    let glow_color = Color32::from_rgba_unmultiplied(glow.r(), glow.g(), glow.b(), 44);
    if indeterminate {
        let time = ui.ctx().input(|i| i.time) as f32;
        let seg_w = rect.width() * 0.35;
        let travel = rect.width() + seg_w;
        let offset = (time * 0.7).rem_euclid(1.0) * travel - seg_w;
        let x0 = (rect.left() + offset).max(rect.left());
        let x1 = (rect.left() + offset + seg_w).min(rect.right());
        if x1 > x0 {
            let seg = Rect::from_min_max(
                pos2(x0, rect.top()),
                pos2(x1, rect.bottom()),
            );
            paint_fill(painter, seg, fill, glow_color);
        }
    } else {
        let animated = ui.ctx().animate_value_with_time(id, fraction.clamp(0.0, 1.0), 0.35);
        if animated > 0.002 {
            let fill_rect = Rect::from_min_size(
                rect.min,
                vec2(rect.width() * animated, rect.height()),
            );
            paint_fill(painter, fill_rect, fill, glow_color);
            if running && animated > 0.04 {
                let time = ui.ctx().input(|i| i.time) as f32;
                let glare = Color32::from_rgba_unmultiplied(255, 255, 255, 66);
                let glint = diagonal_glint_mesh(fill_rect, 4.0, time, glare, 0.38, 0.5);
                painter.add(egui::Shape::Mesh(std::sync::Arc::new(glint)));
                if effects {
                    let wave_color =
                        Color32::from_rgba_unmultiplied(glow.r(), glow.g(), glow.b(), 42);
                    let wave = diagonal_glint_mesh(fill_rect, 4.0, time, wave_color, 0.22, -0.35);
                    painter.add(egui::Shape::Mesh(std::sync::Arc::new(wave)));
                    let spot_w = 22.0f32.min(fill_rect.width());
                    let spot = Rect::from_min_max(
                        pos2(fill_rect.right() - spot_w, fill_rect.top()),
                        fill_rect.max,
                    );
                    let spot_glow = soft_edge_glow(
                        spot,
                        4.0,
                        7.0,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 120),
                    );
                    painter.add(egui::Shape::Mesh(std::sync::Arc::new(spot_glow)));
                }
            }
        }
    }
}

pub fn app_logo(ui: &mut Ui, size: Vec2) -> Rect {
    let (rect, _response) = ui.allocate_exact_size(size, Sense::hover());
    let accent = current_accent(ui.ctx());
    let radius = size.x.min(size.y) * 0.28;
    let top = lerp_color(Color32::from_rgb(0x1E, 0x20, 0x30), accent, 0.18);
    let bottom = Color32::from_rgb(0x10, 0x11, 0x18);
    let painter = ui.painter();
    painter.add(egui::Shape::Mesh(std::sync::Arc::new(rounded_rect_mesh(rect, radius, top, bottom))));
    let glow_center = pos2(rect.center().x, rect.top() + rect.height() * 0.38);
    painter.circle_filled(glow_center, size.x * 0.26, with_alpha(accent, 70.0));
    let arrow = lerp_color(Color32::WHITE, accent, 0.28);
    let cx = rect.center().x;
    let shaft = Rect::from_min_max(
        pos2(cx - size.x * 0.045, rect.top() + rect.height() * 0.27),
        pos2(cx + size.x * 0.045, rect.top() + rect.height() * 0.55),
    );
    painter.rect_filled(shaft, CornerRadius::same(2), arrow);
    let head = vec![
        pos2(rect.left() + rect.width() * 0.28, rect.top() + rect.height() * 0.48),
        pos2(rect.right() - rect.width() * 0.28, rect.top() + rect.height() * 0.48),
        pos2(cx, rect.top() + rect.height() * 0.74),
    ];
    painter.add(egui::Shape::convex_polygon(head, arrow, Stroke::NONE));
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius.round() as u8),
        Stroke::new(1.0, lerp_color(BORDER_STRONG, accent, 0.3)),
        StrokeKind::Inside,
    );
    rect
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

pub fn short_path(path: &str, max_chars: usize) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= max_chars {
        return path.to_string();
    }
    if max_chars == 0 {
        return String::new();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let mut start = chars.len() - (max_chars - 1);
    let is_separator = |c: char| c == '\\' || c == '/';
    if start > 0 && !is_separator(chars[start - 1]) {
        if let Some(relative) = chars[start..].iter().position(|&c| is_separator(c)) {
            let after = start + relative + 1;
            if after < chars.len() {
                start = after;
            }
        }
    }
    let suffix: String = chars[start..].iter().collect();
    format!("…{suffix}")
}
