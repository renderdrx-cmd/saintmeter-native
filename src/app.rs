// app state and the whole window layout. painted by hand so it can match the
// old app closely: same sizes, colors and positions.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use crate::audio::{self, Player, Track};
use crate::ui::theme;
use eframe::egui::{self, CursorIcon, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};

#[derive(Copy, Clone, PartialEq, Eq)]
enum Tab {
    Basic,
    Advanced,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Slot {
    Main,
    Ref,
}

#[derive(Default)]
struct Loaded {
    track: Option<Track>,
    loading: bool,
    failed: bool,
}

impl Loaded {
    fn label(&self) -> Option<&str> {
        if self.loading {
            Some("loading")
        } else if self.failed {
            Some("file not readable")
        } else {
            self.track.as_ref().map(|t| t.name.as_str())
        }
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

struct Pending {
    slot: Slot,
    rx: Receiver<Result<Track, String>>,
}

pub struct App {
    tab: Tab,
    main: Loaded,
    reference: Loaded,
    player: Player,
    pending: Option<Pending>,
    dragging: bool,
    gear: Option<TextureHandle>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        Self {
            tab: Tab::Basic,
            main: Loaded::default(),
            reference: Loaded::default(),
            player: Player::new(),
            pending: None,
            dragging: false,
            gear: load_gear(&cc.egui_ctx),
        }
    }

    /// read the file in a thread so the window keeps drawing.
    fn begin_load(&mut self, slot: Slot, path: PathBuf) {
        match slot {
            Slot::Main => {
                self.main.loading = true;
                self.main.failed = false;
            }
            Slot::Ref => {
                self.reference.loading = true;
                self.reference.failed = false;
            }
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(audio::decode::decode(&path));
        });
        self.pending = Some(Pending { slot, rx });
    }

    fn pick(&mut self, slot: Slot) {
        let picked = rfd::FileDialog::new()
            .add_filter("audio", audio::decode::EXTENSIONS)
            .pick_file();
        if let Some(path) = picked {
            self.begin_load(slot, path);
        }
    }

    fn poll_pending(&mut self, ctx: &egui::Context) {
        let Some(pending) = &self.pending else {
            return;
        };
        let slot = pending.slot;
        match pending.rx.try_recv() {
            Ok(result) => {
                self.pending = None;
                let loaded = match slot {
                    Slot::Main => &mut self.main,
                    Slot::Ref => &mut self.reference,
                };
                loaded.loading = false;
                match result {
                    Ok(track) => {
                        if slot == Slot::Main {
                            self.player.load(&track);
                        }
                        loaded.track = Some(track);
                        loaded.failed = false;
                    }
                    Err(msg) => {
                        eprintln!("load failed: {msg}");
                        loaded.failed = true;
                        loaded.track = None;
                    }
                }
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(50)),
            Err(TryRecvError::Disconnected) => {
                self.pending = None;
            }
        }
    }
}

fn load_gear(ctx: &egui::Context) -> Option<TextureHandle> {
    let bytes = include_bytes!("../assets/gear.png");
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    Some(ctx.load_texture("gear", color, egui::TextureOptions::LINEAR))
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::BG.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let full = ui.max_rect();
        let painter = ui.painter_at(full);
        painter.rect_filled(full, egui::CornerRadius::ZERO, theme::BG);

        self.poll_pending(ui.ctx());

        let (space, open_key) = ui.ctx().input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.modifiers.command && i.key_pressed(egui::Key::O),
            )
        });
        if space {
            self.player.toggle();
        }
        if open_key {
            self.pick(Slot::Main);
        }

        let (hovered_files, dropped) = ui
            .ctx()
            .input(|i| (i.raw.hovered_files.len(), i.raw.dropped_files.clone()));
        self.dragging = hovered_files > 0;
        if let Some(path) = dropped.first().map(|f| f.path().to_path_buf()) {
            self.begin_load(Slot::Main, path);
        }

        // 26px top, 30px sides, 22px bottom, like the old window.
        let inner = Rect::from_min_max(
            full.min + Vec2::new(30.0, 26.0),
            full.max - Vec2::new(30.0, 22.0),
        );

        self.gear(ui, &painter, full);
        self.header(ui, &painter, inner);
        let tabs_y = inner.top() + 40.0;
        self.tabs(ui, &painter, inner, tabs_y);

        let footer_top = inner.bottom() - 38.0;
        let content = Rect::from_min_max(
            Pos2::new(inner.left(), tabs_y + 34.0),
            Pos2::new(inner.right(), footer_top - 22.0),
        );

        match self.tab {
            Tab::Basic => self.basic(&painter, content),
            Tab::Advanced => self.advanced(ui, &painter, content),
        }

        self.footer(ui, &painter, inner, footer_top);
    }
}

impl App {
    fn gear(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, full: Rect) {
        let rect = Rect::from_min_size(
            Pos2::new(full.right() - 11.0 - 26.0, full.top() + 11.0),
            Vec2::splat(26.0),
        );
        let resp = ui.interact(rect, ui.scope_id().with("gear"), Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let tint = if resp.hovered() {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        };
        let image_rect = Rect::from_center_size(rect.center(), Vec2::splat(15.0));
        let _ = match &self.gear {
            Some(texture) => painter.image(
                texture.id(),
                image_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                tint,
            ),
            None => painter.circle_stroke(rect.center(), 6.0, Stroke::new(1.0, tint)),
        };
        theme::tip(resp, "settings", None);
    }

    fn header(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, inner: Rect) {
        // version is tiny, above the logo, and always the real build version.
        let version = concat!("v", env!("CARGO_PKG_VERSION"));
        theme::tracked(
            painter,
            Pos2::new(inner.left(), inner.top()),
            version,
            9.0,
            theme::TEXT_GHOST,
            1.0,
        );
        let brand_y = inner.top() + 12.0;
        theme::tracked(
            painter,
            Pos2::new(inner.left(), brand_y),
            "saintmeter",
            11.0,
            theme::TEXT_BRAND,
            theme::TRACK_BRAND,
        );

        // right side keeps clear of the gear in the top right corner.
        let right = inner.right() - 34.0;
        let name = self.main.label().unwrap_or("no track");
        let max = inner.width() * 0.5;
        let name = theme::fit(painter, name, 12.0, max);
        let name_w = theme::text_width(painter, &name, 12.0);
        theme::text(
            painter,
            Pos2::new(right - name_w, brand_y),
            &name,
            12.0,
            theme::TEXT_MUTED,
        );

        let tag = "main";
        let tag_w = theme::tracked_width(painter, tag, 9.0, theme::TRACK_LABEL);
        let tag_x = right - name_w - 12.0 - tag_w;
        theme::tracked(
            painter,
            Pos2::new(tag_x, brand_y + 1.0),
            tag,
            9.0,
            theme::TEXT_FAINT,
            theme::TRACK_LABEL,
        );

        let link = "open file";
        let link_w = theme::text_width(painter, link, 11.0);
        let link_x = tag_x - 18.0 - link_w;
        let hit = Rect::from_min_size(
            Pos2::new(link_x - 4.0, brand_y - 6.0),
            Vec2::new(link_w + 8.0, 24.0),
        );
        let resp = ui.interact(hit, ui.scope_id().with("open file"), Sense::click());
        let color = if resp.hovered() {
            theme::TEXT
        } else {
            theme::TEXT_DIM
        };
        painter.text(
            Pos2::new(link_x, brand_y - 1.0),
            egui::Align2::LEFT_TOP,
            link,
            egui::FontId::proportional(11.0),
            color,
        );
        painter.line_segment(
            [
                Pos2::new(link_x, brand_y + 13.0),
                Pos2::new(link_x + link_w, brand_y + 13.0),
            ],
            Stroke::new(1.0, theme::LINE_INPUT),
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            self.pick(Slot::Main);
        }
        theme::tip(resp, "open file", Some("ctrl+o"));
    }

    fn tabs(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, inner: Rect, y: f32) {
        let mut x = inner.left();
        for (label, tab) in [("basic", Tab::Basic), ("advanced", Tab::Advanced)] {
            let w = theme::tracked_width(painter, label, 11.0, theme::TRACK_TAB);
            let hit = Rect::from_min_size(Pos2::new(x - 4.0, y - 6.0), Vec2::new(w + 8.0, 26.0));
            let resp = ui.interact(hit, ui.scope_id().with(("tab", label)), Sense::click());
            let active = self.tab == tab;
            let color = if active {
                theme::TEXT
            } else if resp.hovered() {
                theme::TEXT_SOFT
            } else {
                theme::TEXT_MUTED
            };
            theme::tracked(
                painter,
                Pos2::new(x, y),
                label,
                11.0,
                color,
                theme::TRACK_TAB,
            );
            if active {
                painter.line_segment(
                    [Pos2::new(x, y + 16.0), Pos2::new(x + w, y + 16.0)],
                    Stroke::new(1.0, theme::TEXT_MUTED),
                );
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.tab = tab;
            }
            x += w + 18.0;
        }
    }

    fn basic(&self, painter: &egui::Painter, content: Rect) {
        let cx = content.center().x;
        let cy = content.center().y;
        theme::centered(painter, cx, cy - 18.0, "drop a file", 26.0, theme::TEXT_DIM);
        theme::centered(
            painter,
            cx,
            cy + 16.0,
            "files stay on your device",
            9.0,
            theme::TEXT_GHOST,
        );
    }

    fn advanced(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, content: Rect) {
        let row_y = content.bottom() - 14.0;
        let chart = Rect::from_min_max(content.min, Pos2::new(content.right(), row_y - 18.0));

        let border = if self.dragging {
            theme::TEXT_GHOST
        } else {
            theme::LINE
        };
        let s = Stroke::new(1.0, border);
        painter.line_segment([chart.left_top(), chart.right_top()], s);
        painter.line_segment([chart.right_top(), chart.right_bottom()], s);
        painter.line_segment([chart.right_bottom(), chart.left_bottom()], s);
        painter.line_segment([chart.left_bottom(), chart.left_top()], s);

        theme::centered(
            painter,
            chart.center().x,
            chart.center().y - 14.0,
            "drop a file",
            12.0,
            theme::TEXT_FAINT,
        );
        theme::centered(
            painter,
            chart.center().x,
            chart.center().y + 4.0,
            "files stay on your device",
            9.0,
            theme::TEXT_GHOST,
        );

        // reference row: none, add, replace or remove.
        painter.line_segment(
            [
                Pos2::new(content.left(), row_y - 14.0),
                Pos2::new(content.right(), row_y - 14.0),
            ],
            Stroke::new(1.0, theme::LINE_SOFT),
        );
        theme::tracked(
            painter,
            Pos2::new(content.left(), row_y),
            "ref",
            9.0,
            theme::TEXT_FAINT,
            theme::TRACK_LABEL,
        );
        let mut x = content.left() + 34.0;
        let ref_name = self.reference.label().unwrap_or("none");
        let ref_name = theme::fit(painter, ref_name, 12.0, content.width() * 0.45);
        let name_w = theme::text(
            painter,
            Pos2::new(x, row_y - 1.0),
            &ref_name,
            12.0,
            theme::TEXT_MUTED,
        );
        x += name_w + 14.0;

        let has_ref = self.reference.track.is_some();
        let link_label = if has_ref { "replace" } else { "+ reference" };
        let link_w = theme::text_width(painter, link_label, 11.0);
        let link_hit = Rect::from_min_size(
            Pos2::new(x - 4.0, row_y - 6.0),
            Vec2::new(link_w + 8.0, 24.0),
        );
        let link_resp = ui.interact(link_hit, ui.scope_id().with("ref link"), Sense::click());
        let link_color = if link_resp.hovered() {
            theme::TEXT
        } else {
            theme::TEXT_DIM
        };
        painter.text(
            Pos2::new(x, row_y - 1.0),
            egui::Align2::LEFT_TOP,
            link_label,
            egui::FontId::proportional(11.0),
            link_color,
        );
        painter.line_segment(
            [
                Pos2::new(x, row_y + 13.0),
                Pos2::new(x + link_w, row_y + 13.0),
            ],
            Stroke::new(1.0, theme::LINE_INPUT),
        );
        if link_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if link_resp.clicked() {
            self.pick(Slot::Ref);
        }
        let link_tip = if has_ref {
            "replace reference"
        } else {
            "add reference"
        };
        theme::tip(link_resp, link_tip, None);

        if has_ref {
            x += link_w + 14.0;
            let remove_w = theme::text_width(painter, "\u{00d7}", 13.0);
            let remove_hit = Rect::from_min_size(
                Pos2::new(x - 5.0, row_y - 7.0),
                Vec2::new(remove_w + 10.0, 24.0),
            );
            let remove_resp =
                ui.interact(remove_hit, ui.scope_id().with("ref remove"), Sense::click());
            let color = if remove_resp.hovered() {
                theme::TEXT
            } else {
                theme::TEXT_MUTED
            };
            painter.text(
                Pos2::new(x, row_y - 1.0),
                egui::Align2::LEFT_TOP,
                "\u{00d7}",
                egui::FontId::proportional(13.0),
                color,
            );
            if remove_resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if remove_resp.clicked() {
                self.reference.clear();
            }
            theme::tip(remove_resp, "remove reference", None);
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, inner: Rect, top: f32) {
        let center = Pos2::new(inner.left() + 19.0, top + 19.0);
        let enabled = self.player.has_track();
        let playing = self.player.is_playing();
        let hit = Rect::from_center_size(center, Vec2::splat(44.0));
        let resp = ui.interact(hit, ui.scope_id().with("play"), Sense::click());

        let ring = if enabled && resp.hovered() {
            theme::TEXT_GHOST_2
        } else {
            theme::LINE_INPUT
        };
        painter.circle_stroke(center, 19.0, Stroke::new(1.0, ring));

        let glyph = if !enabled {
            theme::TEXT_SOFT.gamma_multiply(0.35)
        } else if resp.hovered() {
            theme::WHITE
        } else {
            theme::TEXT_SOFT
        };
        if playing {
            let w = 3.0;
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(center.x - w - 2.0, center.y - 5.0),
                    Vec2::new(w, 10.0),
                ),
                egui::CornerRadius::ZERO,
                glyph,
            );
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(center.x + 2.0, center.y - 5.0),
                    Vec2::new(w, 10.0),
                ),
                egui::CornerRadius::ZERO,
                glyph,
            );
        } else {
            let tri = vec![
                Pos2::new(center.x - 3.0, center.y - 5.0),
                Pos2::new(center.x + 5.0, center.y),
                Pos2::new(center.x - 3.0, center.y + 5.0),
            ];
            painter.add(egui::Shape::convex_polygon(tri, glyph, Stroke::NONE));
        }

        if enabled && resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() && enabled {
            self.player.toggle();
        }
        if playing {
            theme::tip(resp, "stop", Some("space"));
        } else {
            theme::tip(resp, "play", Some("space"));
        }

        if self.tab == Tab::Basic {
            return;
        }

        let time = format!(
            "{} / {}",
            fmt_time(self.player.time()),
            fmt_time(self.player.duration())
        );
        theme::text(
            painter,
            Pos2::new(inner.left() + 56.0, top + 13.0),
            &time,
            12.0,
            theme::TEXT_MUTED,
        );

        let keys = ["lufs", "dbtp", "lra"];
        let mut right = inner.right();
        for key in keys.iter().rev() {
            let key_w = theme::tracked_width(painter, key, 9.0, theme::TRACK_LABEL);
            theme::tracked(
                painter,
                Pos2::new(right - key_w, top + 24.0),
                key,
                9.0,
                theme::TEXT_FAINT,
                theme::TRACK_LABEL,
            );
            let value = "\u{2013}";
            let vw = theme::text_width(painter, value, 19.0);
            let gap = if vw > key_w { (vw - key_w) / 2.0 } else { 0.0 };
            theme::text(
                painter,
                Pos2::new(right - key_w - gap, top + 2.0),
                value,
                19.0,
                theme::TEXT,
            );
            right -= key_w.max(vw) + 34.0;
        }
    }
}

fn fmt_time(secs: f64) -> String {
    let s = if secs.is_finite() && secs > 0.0 {
        secs
    } else {
        0.0
    };
    let m = (s / 60.0).floor() as i64;
    let r = (s % 60.0).floor() as i64;
    format!("{m}:{r:02}")
}
