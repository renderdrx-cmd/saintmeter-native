// app state and the whole window layout. painted by hand so it can match the
// old app closely: same sizes, colors and positions.

use crate::ui::theme;
use eframe::egui::{self, CursorIcon, Pos2, Rect, Sense, Stroke, Vec2};

#[derive(Copy, Clone, PartialEq, Eq)]
enum Tab {
    Basic,
    Advanced,
}

pub struct App {
    tab: Tab,
    file_name: Option<String>,
    dragging: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        Self {
            tab: Tab::Basic,
            file_name: None,
            dragging: false,
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::BG.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let full = ui.max_rect();
        let painter = ui.painter_at(full);
        painter.rect_filled(full, egui::CornerRadius::ZERO, theme::BG);

        let (hovered_files, dropped) = ui
            .ctx()
            .input(|i| (i.raw.hovered_files.len(), i.raw.dropped_files.clone()));
        self.dragging = hovered_files > 0;
        if let Some(name) = dropped.iter().find_map(|f| {
            f.path()
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
        }) {
            self.file_name = Some(name);
        }

        // 26px top, 30px sides, 22px bottom, like the old window.
        let inner = Rect::from_min_max(
            full.min + Vec2::new(30.0, 26.0),
            full.max - Vec2::new(30.0, 22.0),
        );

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
            Tab::Advanced => self.advanced(&painter, content),
        }

        self.footer(&painter, inner, footer_top);
    }
}

impl App {
    fn header(&self, ui: &mut egui::Ui, painter: &egui::Painter, inner: Rect) {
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

        let name = self.file_name.as_deref().unwrap_or("no track");
        let max = inner.width() * 0.6;
        let name = theme::fit(painter, name, 12.0, max);
        let name_w = theme::text_width(painter, &name, 12.0);
        let tag = "main";
        let tag_w = theme::tracked_width(painter, tag, 9.0, theme::TRACK_LABEL);
        theme::text(
            painter,
            Pos2::new(inner.right() - name_w, brand_y),
            &name,
            12.0,
            theme::TEXT_MUTED,
        );
        theme::tracked(
            painter,
            Pos2::new(inner.right() - name_w - 12.0 - tag_w, brand_y + 1.0),
            tag,
            9.0,
            theme::TEXT_FAINT,
            theme::TRACK_LABEL,
        );
        let _ = ui;
    }

    fn tabs(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, inner: Rect, y: f32) {
        let mut x = inner.left();
        for (label, tab) in [("basic", Tab::Basic), ("advanced", Tab::Advanced)] {
            let w = theme::tracked_width(painter, label, 11.0, theme::TRACK_TAB);
            let hit = Rect::from_min_size(Pos2::new(x - 4.0, y - 6.0), Vec2::new(w + 8.0, 26.0));
            let resp = ui.interact(hit, egui::Id::new(("tab", label)), Sense::click());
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

    fn advanced(&self, painter: &egui::Painter, content: Rect) {
        let border = if self.dragging {
            theme::TEXT_GHOST
        } else {
            theme::LINE
        };
        let s = Stroke::new(1.0, border);
        painter.line_segment([content.left_top(), content.right_top()], s);
        painter.line_segment([content.right_top(), content.right_bottom()], s);
        painter.line_segment([content.right_bottom(), content.left_bottom()], s);
        painter.line_segment([content.left_bottom(), content.left_top()], s);

        theme::centered(
            painter,
            content.center().x,
            content.center().y - 14.0,
            "drop a file",
            12.0,
            theme::TEXT_FAINT,
        );
        theme::centered(
            painter,
            content.center().x,
            content.center().y + 4.0,
            "files stay on your device",
            9.0,
            theme::TEXT_GHOST,
        );
    }

    fn footer(&self, painter: &egui::Painter, inner: Rect, top: f32) {
        let center = Pos2::new(inner.left() + 19.0, top + 19.0);
        let dim = theme::TEXT_SOFT.gamma_multiply(0.35);
        painter.circle_stroke(center, 19.0, Stroke::new(1.0, theme::LINE_INPUT));
        let tri = vec![
            Pos2::new(center.x - 3.0, center.y - 5.0),
            Pos2::new(center.x + 5.0, center.y),
            Pos2::new(center.x - 3.0, center.y + 5.0),
        ];
        painter.add(egui::Shape::convex_polygon(tri, dim, Stroke::NONE));

        if self.tab == Tab::Basic {
            return;
        }

        theme::text(
            painter,
            Pos2::new(inner.left() + 56.0, top + 13.0),
            "0:00 / 0:00",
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
