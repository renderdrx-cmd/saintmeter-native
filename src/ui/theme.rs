// colors, type sizes and text helpers. dark and light share one layout: only
// the palette changes, nothing else.

use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2};

/// one palette for every gray the window uses.
#[derive(Copy, Clone, Debug)]
pub struct Palette {
    pub bg: Color32,
    pub bg_bar: Color32,
    pub text: Color32,
    pub text_soft: Color32,
    pub text_dim: Color32,
    pub text_muted: Color32,
    pub text_brand: Color32,
    pub text_faint: Color32,
    pub text_ghost: Color32,
    pub text_ghost_2: Color32,
    pub line: Color32,
    pub line_soft: Color32,
    pub line_input: Color32,
    pub warn: Color32,
    /// the strongest contrast against the background: white on dark, black on
    /// light.
    pub white: Color32,
}

const DARK: Palette = Palette {
    bg: Color32::from_rgb(0x19, 0x19, 0x19),
    bg_bar: Color32::from_rgb(0x14, 0x14, 0x14),
    text: Color32::from_rgb(0xe9, 0xe9, 0xe9),
    text_soft: Color32::from_rgb(0xc4, 0xc4, 0xc4),
    text_dim: Color32::from_rgb(0x8d, 0x8d, 0x8d),
    text_muted: Color32::from_rgb(0x6f, 0x6f, 0x6f),
    text_brand: Color32::from_rgb(0x7d, 0x7d, 0x7d),
    text_faint: Color32::from_rgb(0x5f, 0x5f, 0x5f),
    text_ghost: Color32::from_rgb(0x4f, 0x4f, 0x4f),
    text_ghost_2: Color32::from_rgb(0x5c, 0x5c, 0x5c),
    line: Color32::from_rgb(0x2c, 0x2c, 0x2c),
    line_soft: Color32::from_rgb(0x24, 0x24, 0x24),
    line_input: Color32::from_rgb(0x3a, 0x3a, 0x3a),
    warn: Color32::from_rgb(0xc9, 0xa2, 0x27),
    white: Color32::from_rgb(0xff, 0xff, 0xff),
};

const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(0xf5, 0xf5, 0xf5),
    bg_bar: Color32::from_rgb(0xeb, 0xeb, 0xeb),
    text: Color32::from_rgb(0x1b, 0x1b, 0x1b),
    text_soft: Color32::from_rgb(0x2e, 0x2e, 0x2e),
    text_dim: Color32::from_rgb(0x4c, 0x4c, 0x4c),
    text_muted: Color32::from_rgb(0x60, 0x60, 0x60),
    text_brand: Color32::from_rgb(0x6b, 0x6b, 0x6b),
    text_faint: Color32::from_rgb(0x86, 0x86, 0x86),
    text_ghost: Color32::from_rgb(0x9c, 0x9c, 0x9c),
    text_ghost_2: Color32::from_rgb(0x8c, 0x8c, 0x8c),
    line: Color32::from_rgb(0xd4, 0xd4, 0xd4),
    line_soft: Color32::from_rgb(0xe4, 0xe4, 0xe4),
    line_input: Color32::from_rgb(0xc2, 0xc2, 0xc2),
    warn: Color32::from_rgb(0x8f, 0x6f, 0x0a),
    white: Color32::from_rgb(0x00, 0x00, 0x00),
};

/// what the user picked. system follows the os.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

impl Theme {
    pub fn name(self) -> &'static str {
        match self {
            Theme::Dark => "dark",
            Theme::Light => "light",
            Theme::System => "system",
        }
    }

    pub fn from_name(name: &str) -> Option<Theme> {
        match name {
            "dark" => Some(Theme::Dark),
            "light" => Some(Theme::Light),
            "system" => Some(Theme::System),
            _ => None,
        }
    }
}

static PALETTE: RwLock<Palette> = RwLock::new(DARK);
static TOOLTIPS: AtomicBool = AtomicBool::new(false);

/// the colors in use. one copy per draw call, not per color.
pub fn c() -> Palette {
    match PALETTE.read() {
        Ok(palette) => *palette,
        Err(poisoned) => *poisoned.into_inner(),
    }
}

/// make a theme current. `dark` is the os choice, used by `system`.
pub fn set(theme: Theme, dark: bool) {
    let palette = match theme {
        Theme::Dark => DARK,
        Theme::Light => LIGHT,
        Theme::System => {
            if dark {
                DARK
            } else {
                LIGHT
            }
        }
    };
    if let Ok(mut current) = PALETTE.write() {
        *current = palette;
    }
}

pub fn set_tooltips(on: bool) {
    TOOLTIPS.store(on, Ordering::Relaxed);
}

pub const TRACK_BRAND: f32 = 2.4;
pub const TRACK_LABEL: f32 = 1.4;
pub const TRACK_TAB: f32 = 0.7;

pub fn apply(ctx: &egui::Context, dark: bool) {
    let p = c();
    ctx.set_theme(if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    ctx.all_styles_mut(|style| {
        style.visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        style.visuals.panel_fill = p.bg;
        style.visuals.window_fill = p.bg;
        style.visuals.override_text_color = Some(p.text);
        style.animation_time = 0.0;
        style.spacing.item_spacing = egui::vec2(0.0, 0.0);
        style.spacing.button_padding = egui::vec2(0.0, 0.0);
        // tooltips: same gray box, thin line, no shadow, small text.
        style.visuals.window_stroke = egui::Stroke::new(1.0, p.line);
        style.visuals.window_corner_radius = egui::CornerRadius::same(2);
        style.visuals.window_shadow = egui::epaint::Shadow::NONE;
        style.visuals.popup_shadow = egui::epaint::Shadow::NONE;
        style.interaction.tooltip_delay = 0.35;
    });
}

/// a small gray tip: the button name and its key. only when the setting is on.
pub fn tip(resp: egui::Response, name: &str, key: Option<&str>) {
    if !TOOLTIPS.load(Ordering::Relaxed) {
        return;
    }
    let p = c();
    resp.on_hover_ui(|ui| {
        let text = match key {
            Some(key) => format!("{name}  {key}"),
            None => name.to_string(),
        };
        ui.label(egui::RichText::new(text).size(10.0).color(p.text_soft));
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
