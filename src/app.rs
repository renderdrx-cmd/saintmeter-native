// app state and the whole window layout. painted by hand so it can match the
// old app closely: same sizes, colors and positions.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use crate::audio::{self, Player, Track};
use crate::loudness::{Analysis, Meter};
use crate::model::{GENRES, SERVICES, Verdict, service_text};
use crate::settings;
use crate::ui::theme;
use eframe::egui::{self, CursorIcon, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};

/// the bar axis in the basic view, in lufs. every genre target and its band
/// sit inside.
const CHART_MIN: f64 = -22.0;
const CHART_MAX: f64 = -4.0;

/// the axis of the loudness line in the advanced view, the same as the site.
const LINE_MIN: f64 = -36.0;
const LINE_MAX: f64 = 0.0;

/// one row in the streaming list.
const ROW: f32 = 18.0;

/// the reading numbers, and the room the whole meter block takes.
const READING: f32 = 30.0;
const BLOCK: f32 = 148.0;

/// the genre list: one thin row per genre.
const LIST_ROW: f32 = 18.0;
const LIST_W: f32 = 200.0;
const LIST_FONT: f32 = 11.0;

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

/// a decoded track measured once, ready to read at any point.
struct Measure {
    full: Analysis,
    meter: Meter,
    /// integrated lufs every second, for the chart.
    line: Vec<f32>,
}

#[derive(Default)]
struct Loaded {
    track: Option<Track>,
    measure: Option<Measure>,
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
    rx: Receiver<Result<(Track, Measure), String>>,
}

pub struct App {
    tab: Tab,
    main: Loaded,
    reference: Loaded,
    player: Player,
    /// one entry per file still being read, so the main track and a reference
    /// can load at the same time.
    pending: Vec<Pending>,
    dragging: bool,
    gear: Option<TextureHandle>,
    genre: usize,
    genre_open: bool,
    /// the numbers on screen. none until a track is measured.
    live: Option<Analysis>,
    /// the track time the numbers were read at.
    live_at: f64,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        Self {
            tab: Tab::Basic,
            main: Loaded::default(),
            reference: Loaded::default(),
            player: Player::new(),
            pending: Vec::new(),
            dragging: false,
            gear: load_gear(&cc.egui_ctx),
            genre: settings::genre()
                .unwrap_or(crate::model::DEFAULT_GENRE)
                .min(GENRES.len() - 1),
            genre_open: false,
            live: None,
            live_at: 0.0,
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
            // decode and measure away from the window, so it keeps drawing.
            let result = audio::decode::decode(&path).map(|track| {
                let meter = Meter::new(&track.samples, track.channels, track.sample_rate);
                let full = meter.full();
                let line = meter.line(1.0);
                (track, Measure { full, meter, line })
            });
            let _ = tx.send(result);
        });
        self.pending.push(Pending { slot, rx });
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
        if self.pending.is_empty() {
            return;
        }
        let waiting = std::mem::take(&mut self.pending);
        let mut still = Vec::with_capacity(waiting.len());
        let mut busy = false;
        for pending in waiting {
            let slot = pending.slot;
            match pending.rx.try_recv() {
                Ok(result) => {
                    let loaded = match slot {
                        Slot::Main => &mut self.main,
                        Slot::Ref => &mut self.reference,
                    };
                    loaded.loading = false;
                    match result {
                        Ok((track, measure)) => {
                            if slot == Slot::Main {
                                self.player.load(&track);
                                self.live = Some(measure.full);
                                self.live_at = 0.0;
                            }
                            loaded.track = Some(track);
                            loaded.measure = Some(measure);
                            loaded.failed = false;
                        }
                        Err(msg) => {
                            eprintln!("load failed: {msg}");
                            loaded.failed = true;
                            loaded.track = None;
                            loaded.measure = None;
                            if slot == Slot::Main {
                                self.live = None;
                                self.live_at = 0.0;
                            }
                        }
                    }
                }
                Err(TryRecvError::Empty) => {
                    busy = true;
                    still.push(pending);
                }
                Err(TryRecvError::Disconnected) => {}
            }
        }
        self.pending = still;
        if busy {
            ctx.request_repaint_after(Duration::from_millis(50));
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
        self.tick_live(ui.ctx());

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
            Tab::Basic => self.basic(ui, &painter, content),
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

    /// the readings follow the played part of the track, then stay where they
    /// stopped.
    fn tick_live(&mut self, ctx: &egui::Context) {
        if !self.player.is_playing() {
            return;
        }
        let t = self.player.time();
        if (t - self.live_at).abs() >= 0.1 {
            self.live_at = t;
            if let Some(measure) = self.main.measure.as_ref() {
                self.live = Some(measure.meter.upto(t));
            }
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn basic(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, content: Rect) {
        let Some(live) = self.live else {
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
            return;
        };

        let w = (content.width() * 0.62).clamp(320.0, 620.0);
        let x0 = content.center().x - w / 2.0;
        let top = content.center().y - BLOCK / 2.0;

        // lufs, dbtp, lra: large numbers, small keys under them.
        let rows = [
            ("lufs", live_value(self.live, "lufs")),
            ("dbtp", live_value(self.live, "dbtp")),
            ("lra", live_value(self.live, "lra")),
        ];
        let mut widths = [0.0f32; 3];
        for (i, (key, value)) in rows.iter().enumerate() {
            widths[i] = theme::text_width(painter, value, READING).max(theme::tracked_width(
                painter,
                key,
                9.0,
                theme::TRACK_LABEL,
            ));
        }
        let gap = 54.0;
        let mut x = content.center().x - (widths[0] + widths[1] + widths[2] + gap * 2.0) / 2.0;
        for (i, (key, value)) in rows.iter().enumerate() {
            let cx = x + widths[i] / 2.0;
            theme::centered(painter, cx, top, value, READING, theme::TEXT);
            let kw = theme::tracked_width(painter, key, 9.0, theme::TRACK_LABEL);
            theme::tracked(
                painter,
                Pos2::new(cx - kw / 2.0, top + 36.0),
                key,
                9.0,
                theme::TEXT_FAINT,
                theme::TRACK_LABEL,
            );
            x += widths[i] + gap;
        }

        let genre = &GENRES[self.genre.min(GENRES.len() - 1)];
        let verdict = Verdict::from_diff(live.integrated - genre.target, genre.tolerance);

        // genre row: tag, name, target and tolerance on the right.
        let genre_y = top + 68.0;
        let tag_w = theme::tracked(
            painter,
            Pos2::new(x0, genre_y + 2.0),
            "genre",
            9.0,
            theme::TEXT_FAINT,
            theme::TRACK_LABEL,
        );
        let tol = format!("\u{00b1}{:.1}", genre.tolerance);
        let tol_w = theme::text_width(painter, &tol, 9.0);
        let target = fmt_db(genre.target);
        let target_w = theme::text_width(painter, &target, 12.0);
        let name_x = x0 + tag_w + 14.0;
        let name_max = x0 + w - tol_w - 8.0 - target_w - 14.0 - name_x;
        let name = theme::fit(painter, genre.name, 12.0, name_max.max(40.0));
        let name_w = theme::text_width(painter, &name, 12.0);
        let hit = Rect::from_min_size(
            Pos2::new(name_x - 6.0, genre_y - 5.0),
            Vec2::new(name_w + 26.0, 24.0),
        );
        let resp = ui.interact(hit, ui.scope_id().with("genre"), Sense::click());
        let color = if resp.hovered() || self.genre_open {
            theme::TEXT
        } else {
            theme::TEXT_SOFT
        };
        theme::text(painter, Pos2::new(name_x, genre_y), &name, 12.0, color);
        theme::text(
            painter,
            Pos2::new(name_x + name_w + 6.0, genre_y + 3.0),
            "\u{25be}",
            8.0,
            theme::TEXT_FAINT,
        );
        theme::text(
            painter,
            Pos2::new(x0 + w - tol_w, genre_y + 3.0),
            &tol,
            9.0,
            theme::TEXT_FAINT,
        );
        theme::text(
            painter,
            Pos2::new(x0 + w - tol_w - 8.0 - target_w, genre_y),
            &target,
            12.0,
            theme::TEXT_SOFT,
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            self.genre_open = !self.genre_open;
        }
        theme::tip(resp, "change genre", None);

        // one bar for the track, a soft band for the tolerance and a dashed
        // line for the target.
        let chart = Rect::from_min_size(Pos2::new(x0, genre_y + 22.0), Vec2::new(w, 24.0));
        let x_for = |v: f64| -> f32 {
            let t = ((v - CHART_MIN) / (CHART_MAX - CHART_MIN)).clamp(0.0, 1.0);
            chart.left() + t as f32 * chart.width()
        };
        let band = Rect::from_min_max(
            Pos2::new(x_for(genre.target - genre.tolerance), chart.top()),
            Pos2::new(x_for(genre.target + genre.tolerance), chart.bottom()),
        );
        painter.rect_filled(band, egui::CornerRadius::ZERO, theme::LINE_SOFT);
        let mid = chart.center().y;
        painter.line_segment(
            [Pos2::new(chart.left(), mid), Pos2::new(chart.right(), mid)],
            Stroke::new(1.0, theme::LINE),
        );
        if live.integrated.is_finite() {
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(chart.left(), mid - 1.5),
                    Pos2::new(x_for(live.integrated), mid + 1.5),
                ),
                egui::CornerRadius::ZERO,
                theme::TEXT_DIM,
            );
        }
        let tx = x_for(genre.target).round() + 0.5;
        theme::dotted(
            painter,
            Pos2::new(tx, chart.top()),
            Pos2::new(tx, chart.bottom()),
            3.0,
            4.0,
            Stroke::new(1.0, theme::TEXT_MUTED),
        );

        // one word under the chart.
        let color = if verdict.is_warn() {
            theme::WARN
        } else {
            theme::TEXT_SOFT
        };
        theme::centered(
            painter,
            content.center().x,
            chart.bottom() + 12.0,
            verdict.word(),
            13.0,
            color,
        );

        if self.genre_open {
            self.genre_list(ui, Pos2::new(name_x - 8.0, genre_y + 20.0), hit);
        }
    }

    /// the 17 genres as a small list of thin rows, drawn over everything else.
    /// a click on the label itself is not an outside click: the label opened
    /// the list in this same frame.
    fn genre_list(&mut self, ui: &mut egui::Ui, pos: Pos2, label: Rect) {
        let height = GENRES.len() as f32 * LIST_ROW + 12.0;
        let screen = ui.ctx().content_rect();
        let x = pos.x.clamp(
            screen.left() + 8.0,
            (screen.right() - 8.0 - LIST_W).max(0.0),
        );
        let y = if pos.y + height > screen.bottom() - 8.0 {
            (pos.y - height - 22.0).max(screen.top() + 8.0)
        } else {
            pos.y
        };
        let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(LIST_W, height));
        let mut picked = None;
        let current = self.genre;
        egui::Area::new(egui::Id::unique("genre list"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .show(ui.ctx(), |ui| {
                let (area, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
                let p = ui.painter();
                p.rect_filled(area, egui::CornerRadius::ZERO, theme::BG_BAR);
                let s = Stroke::new(1.0, theme::LINE_INPUT);
                p.line_segment([area.left_top(), area.right_top()], s);
                p.line_segment([area.right_top(), area.right_bottom()], s);
                p.line_segment([area.right_bottom(), area.left_bottom()], s);
                p.line_segment([area.left_bottom(), area.left_top()], s);
                for (i, g) in GENRES.iter().enumerate() {
                    let row = Rect::from_min_size(
                        Pos2::new(area.left() + 1.0, area.top() + 6.0 + i as f32 * LIST_ROW),
                        Vec2::new(area.width() - 2.0, LIST_ROW),
                    );
                    let resp =
                        ui.interact(row, ui.scope_id().with(("genre row", i)), Sense::click());
                    let color = if i == current {
                        theme::TEXT
                    } else if resp.hovered() {
                        theme::TEXT_SOFT
                    } else {
                        theme::TEXT_MUTED
                    };
                    let name = theme::fit(p, g.name, LIST_FONT, row.width() - 20.0);
                    theme::text(
                        p,
                        Pos2::new(row.left() + 10.0, row.top() + 4.0),
                        &name,
                        LIST_FONT,
                        color,
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        picked = Some(i);
                    }
                }
            });
        if let Some(i) = picked {
            self.genre = i;
            self.genre_open = false;
            settings::save_genre(i);
            return;
        }
        let click = ui.ctx().input(|i| i.pointer.any_click());
        let inside = ui
            .ctx()
            .input(|i| i.pointer.interact_pos())
            .map(|p| rect.contains(p) || label.contains(p))
            .unwrap_or(false);
        let escape = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
        if escape || (click && !inside) {
            self.genre_open = false;
        }
    }

    fn advanced(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, content: Rect) {
        // from the bottom up: the reference row, the streaming rows, the line.
        let row_y = content.bottom() - 20.0;
        let ref_line = row_y - 10.0;
        let rows_bottom = ref_line - 14.0;
        let rows_top = rows_bottom - SERVICES.len() as f32 * ROW;
        let tag_y = rows_top - 16.0;
        let stream_line = tag_y - 10.0;
        let chart = Rect::from_min_max(content.min, Pos2::new(content.right(), stream_line - 20.0));

        self.line_chart(painter, chart);

        // streaming: one thin row per service.
        painter.line_segment(
            [
                Pos2::new(content.left(), stream_line),
                Pos2::new(content.right(), stream_line),
            ],
            Stroke::new(1.0, theme::LINE_SOFT),
        );
        theme::tracked(
            painter,
            Pos2::new(content.left(), tag_y),
            "streaming",
            9.0,
            theme::TEXT_FAINT,
            theme::TRACK_LABEL,
        );
        let integrated = self.live.map(|a| a.integrated).unwrap_or(f64::NEG_INFINITY);
        for (i, svc) in SERVICES.iter().enumerate() {
            let y = rows_top + i as f32 * ROW;
            theme::text(
                painter,
                Pos2::new(content.left(), y),
                svc.name,
                12.0,
                theme::TEXT_MUTED,
            );
            let value = service_text(svc, integrated);
            let color = if value == "no change" {
                theme::TEXT_FAINT
            } else {
                theme::TEXT_SOFT
            };
            theme::right(painter, content.right(), y, &value, 12.0, color);
        }

        // reference row: none, add, replace or remove.
        painter.line_segment(
            [
                Pos2::new(content.left(), ref_line),
                Pos2::new(content.right(), ref_line),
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
        let ref_name = theme::fit(painter, ref_name, 12.0, content.width() * 0.34);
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

        // the reference numbers, and how far the track is from them.
        if let Some(reference) = self.reference.measure.as_ref().map(|m| m.full) {
            let mine = self.live;
            let stats = [
                ("lufs", reference.integrated, mine.map(|a| a.integrated)),
                ("dbtp", reference.true_peak, mine.map(|a| a.true_peak)),
                ("lra", reference.lra, mine.map(|a| a.lra)),
            ];
            let mut right = content.right();
            for (key, value, ours) in stats.iter().rev() {
                let kw = theme::tracked_width(painter, key, 9.0, theme::TRACK_LABEL);
                theme::tracked(
                    painter,
                    Pos2::new(right - kw, row_y + 3.0),
                    key,
                    9.0,
                    theme::TEXT_FAINT,
                    theme::TRACK_LABEL,
                );
                right -= kw + 10.0;
                let diff = fmt_diff(*ours, *value);
                let dw = theme::text_width(painter, &diff, 11.0);
                theme::text(
                    painter,
                    Pos2::new(right - dw, row_y + 2.0),
                    &diff,
                    11.0,
                    theme::TEXT_MUTED,
                );
                right -= dw + 10.0;
                let v = fmt_db(*value);
                let vw = theme::text_width(painter, &v, 13.0);
                theme::text(
                    painter,
                    Pos2::new(right - vw, row_y - 1.0),
                    &v,
                    13.0,
                    theme::TEXT_SOFT,
                );
                right -= vw + 28.0;
            }
        }
    }

    /// the loudness over time: one thin line in the box, no grid, no axis.
    fn line_chart(&self, painter: &egui::Painter, chart: Rect) {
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

        let Some(measure) = self.main.measure.as_ref() else {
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
            return;
        };

        let inner = Rect::from_min_max(
            Pos2::new(chart.left() + 14.0, chart.top() + 14.0),
            Pos2::new(chart.right() - 14.0, chart.bottom() - 22.0),
        );
        let duration = measure.full.duration.max(0.1);
        let x_for = |t: f64| inner.left() + ((t / duration).clamp(0.0, 1.0)) as f32 * inner.width();
        let y_for = |lufs: f64| {
            let t = ((lufs - LINE_MIN) / (LINE_MAX - LINE_MIN)).clamp(0.0, 1.0);
            inner.bottom() - t as f32 * inner.height()
        };

        let stroke = Stroke::new(1.25, theme::TEXT_MUTED);
        let mut previous: Option<Pos2> = None;
        for (i, lufs) in measure.line.iter().enumerate() {
            let point = Pos2::new(x_for(i as f64), y_for(*lufs as f64));
            if let Some(from) = previous {
                painter.line_segment([from, point], stroke);
            }
            previous = Some(point);
        }

        // where the play head is, once the track has started.
        let pos = self.player.time();
        if pos > 0.0 {
            let x = x_for(pos).round() + 0.5;
            painter.line_segment(
                [Pos2::new(x, inner.top()), Pos2::new(x, inner.bottom())],
                Stroke::new(1.0, theme::TEXT_GHOST),
            );
        }

        // start and end time, small and gray.
        theme::text(
            painter,
            Pos2::new(inner.left(), chart.bottom() - 16.0),
            "0:00",
            9.0,
            theme::TEXT_FAINT,
        );
        theme::right(
            painter,
            inner.right(),
            chart.bottom() - 16.0,
            &fmt_time(duration),
            9.0,
            theme::TEXT_FAINT,
        );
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
            let value = live_value(self.live, key);
            let vw = theme::text_width(painter, &value, 19.0);
            let gap = if vw > key_w { (vw - key_w) / 2.0 } else { 0.0 };
            theme::text(
                painter,
                Pos2::new(right - key_w - gap, top + 2.0),
                &value,
                19.0,
                theme::TEXT,
            );
            right -= key_w.max(vw) + 34.0;
        }
    }
}

/// one decimal, or an en dash when there is nothing to show.
fn fmt_db(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.1}")
    } else {
        "\u{2013}".to_string()
    }
}

/// a signed difference to the reference, or an en dash when one side is
/// missing.
fn fmt_diff(mine: Option<f64>, reference: f64) -> String {
    match mine {
        Some(v) if v.is_finite() && reference.is_finite() => format!("{:+.1}", v - reference),
        _ => "\u{2013}".to_string(),
    }
}

fn live_value(live: Option<Analysis>, key: &str) -> String {
    match (live, key) {
        (Some(a), "lufs") => fmt_db(a.integrated),
        (Some(a), "dbtp") => fmt_db(a.true_peak),
        (Some(a), "lra") => fmt_db(a.lra),
        _ => "\u{2013}".to_string(),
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
