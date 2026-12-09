// colors, type sizes and text helpers. dark now, light comes with settings.
#![allow(dead_code)] // the palette and the dash helper are used as the views land

use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2};

pub const BG: Color32 = Color32::from_rgb(0x19, 0x19, 0x19);
pub const BG_BAR: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
pub const TEXT: Color32 = Color32::from_rgb(0xe9, 0xe9, 0xe9);
pub const TEXT_SOFT: Color32 = Color32::from_rgb(0xc4, 0xc4, 0xc4);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x8d, 0x8d, 0x8d);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x6f, 0x6f, 0x6f);
pub const TEXT_BRAND: Color32 = Color32::from_rgb(0x7d, 0x7d, 0x7d);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x5f, 0x5f, 0x5f);
pub const TEXT_GHOST: Color32 = Color32::from_rgb(0x4f, 0x4f, 0x4f);
pub const LINE: Color32 = Color32::from_rgb(0x2c, 0x2c, 0x2c);
pub const LINE_SOFT: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
pub const LINE_INPUT: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
pub const WARN: Color32 = Color32::from_rgb(0xc9, 0xa2, 0x27);
pub const WHITE: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const TEXT_GHOST_2: Color32 = Color32::from_rgb(0x5c, 0x5c, 0x5c);

pub const TRACK_BRAND: f32 = 2.4;
pub const TRACK_LABEL: f32 = 1.4;
pub const TRACK_TAB: f32 = 0.7;

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BG;
        style.visuals.window_fill = BG;
        style.visuals.override_text_color = Some(TEXT);
        style.animation_time = 0.0;
        style.spacing.item_spacing = egui::vec2(0.0, 0.0);
        style.spacing.button_padding = egui::vec2(0.0, 0.0);
        // tooltips: same gray box, thin line, no shadow, small text.
        style.visuals.window_stroke = egui::Stroke::new(1.0, LINE);
        style.visuals.window_corner_radius = egui::CornerRadius::same(2);
        style.visuals.window_shadow = egui::epaint::Shadow::NONE;
        style.visuals.popup_shadow = egui::epaint::Shadow::NONE;
        style.interaction.tooltip_delay = 0.35;
    });
}

/// a small gray tip: the button name and its key.
pub fn tip(resp: egui::Response, name: &str, key: Option<&str>) {
    resp.on_hover_ui(|ui| {
        let text = match key {
            Some(key) => format!("{name}  {key}"),
            None => name.to_string(),
        };
        ui.label(egui::RichText::new(text).size(10.0).color(TEXT_SOFT));
    });
}

fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

/// left aligned text. returns the width.
pub fn text(painter: &Painter, pos: Pos2, s: &str, size: f32, color: Color32) -> f32 {
    painter
        .text(pos, Align2::LEFT_TOP, s, font(size), color)
        .width()
}

/// left aligned text with letter spacing, like css letter-spacing.
pub fn tracked(
    painter: &Painter,
    pos: Pos2,
    s: &str,
    size: f32,
    color: Color32,
    track: f32,
) -> f32 {
    let mut x = pos.x;
    for ch in s.chars() {
        let r = painter.text(
            Pos2::new(x, pos.y),
            Align2::LEFT_TOP,
            ch.to_string(),
            font(size),
            color,
        );
        x = r.right() + track;
    }
    (x - track - pos.x).max(0.0)
}

pub fn text_width(painter: &Painter, s: &str, size: f32) -> f32 {
    painter
        .layout_no_wrap(s.to_string(), font(size), Color32::PLACEHOLDER)
        .size()
        .x
}

pub fn tracked_width(painter: &Painter, s: &str, size: f32, track: f32) -> f32 {
    let mut w = 0.0;
    for ch in s.chars() {
        w += text_width(painter, &ch.to_string(), size) + track;
    }
    (w - track).max(0.0)
}

/// cut text with a single ellipsis until it fits.
pub fn fit(painter: &Painter, s: &str, size: f32, max: f32) -> String {
    if text_width(painter, s, size) <= max {
        return s.to_string();
    }
    let mut out = String::new();
    for ch in s.chars() {
        let mut test = out.clone();
        test.push(ch);
        test.push('\u{2026}');
        if text_width(painter, &test, size) > max {
            break;
        }
        out.push(ch);
    }
    out.push('\u{2026}');
    out
}

pub fn centered(painter: &Painter, center_x: f32, y: f32, s: &str, size: f32, color: Color32) {
    painter.text(
        Pos2::new(center_x, y),
        Align2::CENTER_TOP,
        s,
        font(size),
        color,
    );
}

pub fn right(painter: &Painter, right_x: f32, y: f32, s: &str, size: f32, color: Color32) -> f32 {
    painter
        .text(
            Pos2::new(right_x, y),
            Align2::RIGHT_TOP,
            s,
            font(size),
            color,
        )
        .width()
}

pub fn dotted(painter: &Painter, a: Pos2, b: Pos2, dash: f32, gap: f32, stroke: egui::Stroke) {
    let total = (b - a).length();
    if total <= 0.0 {
        return;
    }
    let dir = (b - a) / total;
    let mut t = 0.0;
    while t < total {
        let end = (t + dash).min(total);
        painter.line_segment([a + dir * t, a + dir * end], stroke);
        t += dash + gap;
    }
}
