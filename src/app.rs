// app state and the whole window layout. painted by hand so it can match the
// old app closely: same sizes, colors and positions.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use crate::audio::{self, Player, Track};
use crate::loudness::{Analysis, Meter, Work};
use crate::model::{GENRES, SERVICES, Verdict, service_text};
use crate::report;
use crate::settings::{self, Action, Binding, Settings, Shortcuts, WindowState};
use crate::ui::theme::{self, Theme};
use crate::update::{self, Answer, Release, Update};
use eframe::egui::{self, Color32, CursorIcon, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};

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

/// the settings panel under the gear, and the thin lines between its groups.
const PANEL_W: f32 = 250.0;
const PANEL_H: f32 = 288.0;
const PANEL_PAD: f32 = 14.0;
const RULE_1: f32 = 84.0;
const RULE_2: f32 = 118.0;
const RULE_3: f32 = 196.0;

/// the shortcuts window: one action a line, in the middle of the app.
const SHORTCUTS_W: f32 = 320.0;
const SHORTCUTS_H: f32 = 240.0;
const SHORTCUTS_ROW: f32 = 18.0;

/// the small menu under the name in the top left.
const MENU_W: f32 = 132.0;
const MENU_H: f32 = 106.0;

/// how long the app shows a line before it acts on it.
const LEAVE_AFTER: Duration = Duration::from_secs(3);
const NOTICE_AFTER: Duration = Duration::from_secs(4);

/// the room the advanced tab keeps free at the bottom. the list that stood
/// there is gone, and the rows above it stay where they were.
const BOTTOM_ROOM: f32 = 61.0;

/// how far one press of an arrow key walks the track, in seconds.
const SEEK_STEP: f64 = 5.0;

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

/// where a track stands: the spot it left the player at, and whether it was
/// running there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    at: f64,
    playing: bool,
}

impl Place {
    /// the place a track is picked from the first time: the top, and running.
    /// a reference starts on its first switch, never paused.
    fn start() -> Self {
        Self {
            at: 0.0,
            playing: true,
        }
    }

    /// remember where the track was when the player let it go.
    fn leave(&mut self, at: f64, playing: bool) {
        self.at = if at.is_finite() { at.max(0.0) } else { 0.0 };
        self.playing = playing;
    }

    /// where the track begins again on the other side, and whether it runs. a
    /// spot past the end comes back at the end, stopped.
    fn back(&self, duration: f64) -> (f64, bool) {
        let end = if duration.is_finite() {
            duration.max(0.0)
        } else {
            0.0
        };
        let at = self.at.clamp(0.0, end);
        (at, self.playing && end > 0.0 && at < end)
    }
}

/// what a file has to show while it is still being measured: the part of the
/// curve that is done, and the numbers for that part.
struct Partial {
    duration: f64,
    line: Vec<f32>,
}

#[derive(Default)]
struct Loaded {
    track: Option<Track>,
    measure: Option<Measure>,
    /// the curve so far, while the file is still being read.
    partial: Option<Partial>,
    loading: bool,
    failed: bool,
    /// the spot this track keeps while the other one plays.
    place: Place,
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

/// a word from the thread that reads and measures a file.
enum Msg {
    /// the file is read: its length is known, the numbers are not yet.
    Length {
        duration: f64,
    },
    /// the numbers for the part measured so far, and the curve for it.
    Part {
        analysis: Analysis,
        line: Vec<f32>,
    },
    Done(Box<(Track, Measure)>),
    Failed(String),
}

struct Pending {
    slot: Slot,
    /// set when another file takes this slot: the thread stops at its next
    /// step and says nothing more.
    cancel: Arc<AtomicBool>,
    rx: Receiver<Msg>,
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
    /// what the app keeps between starts: genre, theme, tooltips.
    settings: Settings,
    settings_open: bool,
    /// the shortcuts have their own small window.
    shortcuts_open: bool,
    /// the menu under the name in the top left is open.
    menu_open: bool,
    /// the action whose row waits for a key press.
    capturing: Option<Action>,
    /// the palette in use, so a change of the os theme is noticed.
    dark: bool,
    /// the last answer of the update check, and its thread while it runs.
    update: Update,
    update_rx: Option<Receiver<Answer>>,
    /// the thread that downloads and puts the new build in place. it only
    /// speaks when the swap did not happen.
    install_rx: Option<Receiver<()>>,
    install_url: String,
    /// the check was asked for by hand, so it installs even when auto update
    /// is off.
    manual: bool,
    /// the uninstall question is open.
    asking: bool,
    /// set once the settings and history are gone: the app shows one line and
    /// then leaves.
    gone: Option<Instant>,
    /// set when a mail app could not be opened, so one line says so.
    mail_failed: Option<Instant>,
    /// the numbers on screen. none until a track is measured.
    live: Option<Analysis>,
    /// the track time the numbers were read at.
    live_at: f64,
    /// the saved window was compared with the screen once, and put back when
    /// its spot made no sense.
    window_checked: bool,
    /// the window moved or changed size, and when: the file is written once
    /// the change stops.
    window_moved: Option<Instant>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut settings = settings::load();
        settings.genre = settings.genre.min(GENRES.len() - 1);
        let dark = dark_for(&cc.egui_ctx, settings.theme);
        theme::set(settings.theme, dark);
        theme::set_tooltips(settings.tooltips);
        theme::apply(&cc.egui_ctx, dark);
        let mut app = Self {
            tab: Tab::Basic,
            main: Loaded::default(),
            reference: Loaded::default(),
            player: Player::new(),
            pending: Vec::new(),
            dragging: false,
            gear: load_gear(&cc.egui_ctx),
            genre: settings.genre,
            genre_open: false,
            settings,
            settings_open: false,
            shortcuts_open: false,
            menu_open: false,
            capturing: None,
            dark,
            update: Update::Checking,
            update_rx: None,
            install_rx: None,
            install_url: String::new(),
            manual: false,
            asking: false,
            gone: None,
            mail_failed: None,
            live: None,
            live_at: 0.0,
            window_checked: false,
            window_moved: None,
        };
        // a file of an earlier update, left next to this build.
        update::clean_up();
        // the readings of an install from before 0.1.5 are not used any more.
        settings::drop_old_history();
        // the meter never waits for this: it asks on its own thread, a moment
        // after the window is up.
        app.start_update(true);
        app
    }

    /// ask github once, on a thread, and keep the window drawing meanwhile.
    /// `wait` is for the check at start: the window goes up first.
    fn start_update(&mut self, wait: bool) {
        self.update = Update::Checking;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            if wait {
                std::thread::sleep(Duration::from_secs(2));
            }
            let _ = tx.send(update::check());
        });
        self.update_rx = Some(rx);
    }

    /// download, check and put the new build in place. this process leaves
    /// when it worked; the thread speaks only when it did not.
    fn start_install(&mut self, release: Release) {
        self.update = Update::Installing {
            version: release.version.clone(),
            url: release.page.clone(),
        };
        self.install_url = release.page.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            if update::install(&release).is_err() {
                let _ = tx.send(());
            }
        });
        self.install_rx = Some(rx);
    }

    fn poll_update(&mut self, ctx: &egui::Context) {
        if let Some(rx) = self.update_rx.as_ref() {
            match rx.try_recv() {
                Ok(answer) => {
                    self.update = answer.update;
                    self.update_rx = None;
                    // the button installs even when the setting is off.
                    let wanted = self.manual || self.settings.auto_update;
                    self.manual = false;
                    if wanted && let Some(release) = answer.release {
                        self.start_install(release);
                    }
                }
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
                Err(TryRecvError::Disconnected) => {
                    self.update = Update::Failed;
                    self.update_rx = None;
                }
            }
        }
        let Some(rx) = self.install_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            // only bad news comes back: on a good run the new build starts and
            // this process is gone.
            Ok(()) | Err(TryRecvError::Disconnected) => {
                self.update = Update::Stopped {
                    url: self.install_url.clone(),
                };
                self.install_rx = None;
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
        }
    }

    /// remember the size and the spot of the window, and put it back on the
    /// screen when the saved spot makes no sense.
    fn track_window(&mut self, ctx: &egui::Context) {
        let (outer, inner, monitor) = ctx.input(|i| {
            let view = i.viewport();
            (view.outer_rect, view.inner_rect, view.monitor_size)
        });
        // once, as soon as the backend knows where the window is.
        if !self.window_checked
            && let (Some(outer), Some(monitor)) = (outer, monitor)
        {
            self.window_checked = true;
            self.fit_window(ctx, outer, monitor);
        }
        // a box without a reported spot has nothing to remember.
        let (Some(outer), Some(inner)) = (outer, inner) else {
            return;
        };
        let state = WindowState {
            x: outer.min.x.round() as i32,
            y: outer.min.y.round() as i32,
            w: inner.width().round() as i32,
            h: inner.height().round() as i32,
        };
        if state.sensible() && self.settings.window != Some(state) {
            self.settings.window = Some(state);
            self.window_moved = Some(Instant::now());
        }
        if let Some(at) = self.window_moved {
            if at.elapsed() >= Duration::from_secs(1) {
                self.window_moved = None;
                self.save_settings();
            } else {
                ctx.request_repaint_after(Duration::from_millis(400));
            }
        }
    }

    /// a window that is bigger than the screen, or that sits a whole screen
    /// away from it, goes back to the size and the middle it starts with.
    ///
    /// egui reports the size of the monitor the window is on, not where the
    /// other monitors sit. the check therefore leaves a full screen of room on
    /// every side, so a window on a second monitor is left alone, while a
    /// number from a screen that is gone is caught.
    fn fit_window(&mut self, ctx: &egui::Context, outer: Rect, monitor: Vec2) {
        let width = outer.width();
        let height = outer.height();
        if width > monitor.x || height > monitor.y {
            let size = Vec2::new(
                (width.min(monitor.x * 0.95)).max(settings::MIN_W.min(monitor.x)),
                (height.min(monitor.y * 0.95)).max(settings::MIN_H.min(monitor.y)),
            );
            let spot = Pos2::new(
                outer.min.x.clamp(0.0, (monitor.x - size.x).max(0.0)),
                outer.min.y.clamp(0.0, (monitor.y - size.y).max(0.0)),
            );
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(spot));
            return;
        }
        let lost = outer.min.x >= monitor.x * 2.0
            || outer.min.y >= monitor.y * 2.0
            || outer.max.x <= -monitor.x
            || outer.max.y <= -monitor.y
            || width < 120.0
            || height < 80.0;
        if lost {
            self.centre_window(ctx, monitor);
        }
    }

    /// the window goes to the size it opens at, in the middle of the screen.
    fn centre_window(&mut self, ctx: &egui::Context, monitor: Vec2) {
        let size = Vec2::new(
            (settings::DEFAULT_W.min(monitor.x * 0.9)).max(settings::MIN_W.min(monitor.x)),
            (settings::DEFAULT_H.min(monitor.y * 0.9)).max(settings::MIN_H.min(monitor.y)),
        );
        let spot = Pos2::new(
            ((monitor.x - size.x) / 2.0).max(0.0),
            ((monitor.y - size.y) / 2.0).max(0.0),
        );
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(spot));
    }

    /// the settings file is written only while the app is still installed.
    fn save_settings(&self) {
        if self.gone.is_none() {
            settings::save(&self.settings);
        }
    }

    /// switch the palette and remember the choice.
    fn apply_theme(&mut self, ctx: &egui::Context, theme: Theme, dark: bool) {
        self.settings.theme = theme;
        self.dark = dark;
        theme::set(theme, dark);
        theme::apply(ctx, dark);
        self.save_settings();
    }

    /// read the file in a thread so the window keeps drawing, and show what it
    /// has as soon as it has it.
    fn begin_load(&mut self, slot: Slot, path: PathBuf) {
        // one file per slot. the old read stops at its next step, and its late
        // words are dropped, so two files never meet.
        self.cancel(slot);
        match slot {
            Slot::Main => {
                self.main.loading = true;
                self.main.failed = false;
                self.main.partial = None;
                self.live = None;
                self.live_at = 0.0;
            }
            Slot::Ref => {
                self.reference.loading = true;
                self.reference.failed = false;
                self.reference.partial = None;
            }
        }
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.pending.push(Pending {
            slot,
            cancel: cancel.clone(),
            rx,
        });
        std::thread::spawn(move || read_file(path, cancel, tx));
    }

    /// stop the read that is running for this slot, if there is one.
    fn cancel(&mut self, slot: Slot) {
        self.pending.retain(|pending| {
            if pending.slot == slot {
                pending.cancel.store(true, Ordering::Relaxed);
                false
            } else {
                true
            }
        });
    }

    /// what one shortcut does.
    fn run(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::PlayStop => self.player.toggle(),
            Action::OpenFile => self.pick(Slot::Main),
            Action::Swap => self.swap(),
            Action::Basic => self.tab = Tab::Basic,
            Action::Advanced => self.tab = Tab::Advanced,
            Action::Settings => {
                self.settings_open = !self.settings_open;
                if !self.settings_open {
                    self.capturing = None;
                }
            }
            Action::Theme => {
                let theme = match self.settings.theme {
                    Theme::Dark => Theme::Light,
                    Theme::Light => Theme::System,
                    Theme::System => Theme::Dark,
                };
                let dark = dark_for(ctx, theme);
                self.apply_theme(ctx, theme, dark);
            }
            Action::Save => self.save(),
            Action::Clear => self.clear(),
            Action::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    /// forget the loaded track and go back to the empty window.
    fn clear(&mut self) {
        // a file still being read belongs to the track that is going away.
        self.cancel(Slot::Main);
        self.main.clear();
        self.player.clear();
        self.live = None;
        self.live_at = 0.0;
    }

    /// write what the meter shows for this track to a plain text file.
    fn save(&self) {
        let (Some(track), Some(measure)) = (self.main.track.as_ref(), self.main.measure.as_ref())
        else {
            return;
        };
        let analysis = measure.full;
        let genre = &GENRES[self.genre.min(GENRES.len() - 1)];
        let reference = self
            .reference
            .track
            .as_ref()
            .zip(self.reference.measure.as_ref())
            .map(|(track, measure)| report::Reference {
                name: &track.name,
                integrated: measure.full.integrated,
                true_peak: measure.full.true_peak,
                lra: measure.full.lra,
            });
        let text = report::document(&report::Saved {
            name: &track.name,
            genre: genre.name,
            target: genre.target,
            tolerance: genre.tolerance,
            // a track without a reading has no verdict either.
            verdict: analysis
                .integrated
                .is_finite()
                .then(|| Verdict::from_diff(analysis.integrated - genre.target, genre.tolerance)),
            integrated: analysis.integrated,
            true_peak: analysis.true_peak,
            sample_peak: 20.0 * crate::loudness::peak::sample_peak(&track.samples).log10(),
            momentary_max: analysis.momentary_max,
            short_term_max: analysis.short_term_max,
            lra: analysis.lra,
            lra_low: analysis.lra_low,
            lra_high: analysis.lra_high,
            duration: analysis.duration,
            sample_rate: track.sample_rate,
            channels: track.channels,
            // the line the chart draws: integrated lufs every second.
            curve: &measure.line,
            reference,
        });
        let suggested = format!("{}.txt", stem(&track.name));
        let picked = rfd::FileDialog::new()
            .add_filter("text", &["txt"])
            .set_file_name(suggested)
            .save_file();
        if let Some(path) = picked {
            let _ = std::fs::write(path, text);
        }
    }

    /// the main track and the reference change places. the player follows the
    /// track that is now the main one.
    fn swap(&mut self) {
        // a file that is still being read belongs to its slot, so it stays put.
        if (!self.pending.is_empty())
            || (self.main.track.is_none() && self.reference.track.is_none())
        {
            return;
        }
        // the track that leaves keeps the spot it stood on, and whether it ran.
        self.main
            .place
            .leave(self.player.time(), self.player.is_playing());
        std::mem::swap(&mut self.main, &mut self.reference);
        match self.main.track.as_ref() {
            Some(track) => {
                // the track coming in takes its own spot back. a reference that
                // has never played starts at the top, running.
                let (at, playing) = self.main.place.back(track.duration());
                self.player.load(track);
                self.player.seek(at);
                if playing {
                    self.player.play();
                }
            }
            None => self.player.clear(),
        }
        self.live = self.main.measure.as_ref().map(|m| m.full);
        self.live_at = 0.0;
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
            // every word that is there now, so the newest numbers win.
            let mut finished = false;
            loop {
                match pending.rx.try_recv() {
                    Ok(Msg::Length { duration }) => {
                        let loaded = match slot {
                            Slot::Main => &mut self.main,
                            Slot::Ref => &mut self.reference,
                        };
                        loaded.partial = Some(Partial {
                            duration,
                            line: Vec::new(),
                        });
                    }
                    Ok(Msg::Part { analysis, line }) => {
                        if slot == Slot::Main {
                            // the numbers take the place of the faint line, one
                            // step at a time, and the curve fills under them.
                            self.live = Some(analysis);
                            self.live_at = 0.0;
                        }
                        let loaded = match slot {
                            Slot::Main => &mut self.main,
                            Slot::Ref => &mut self.reference,
                        };
                        if let Some(partial) = loaded.partial.as_mut() {
                            partial.line = line;
                        }
                        ctx.request_repaint();
                    }
                    Ok(Msg::Done(result)) => {
                        let (track, measure) = *result;
                        let loaded = match slot {
                            Slot::Main => &mut self.main,
                            Slot::Ref => &mut self.reference,
                        };
                        loaded.loading = false;
                        loaded.partial = None;
                        loaded.failed = false;
                        if slot == Slot::Main {
                            self.player.load(&track);
                            self.live = Some(measure.full);
                            self.live_at = 0.0;
                        }
                        loaded.track = Some(track);
                        loaded.measure = Some(measure);
                        // a new track starts at the top. a reference plays the
                        // moment it is switched to.
                        loaded.place = match slot {
                            Slot::Main => Place::default(),
                            Slot::Ref => Place::start(),
                        };
                        finished = true;
                    }
                    // the file could not be read: the window says so in plain
                    // words, and the old track is gone rather than half kept.
                    Ok(Msg::Failed(_msg)) => {
                        let loaded = match slot {
                            Slot::Main => &mut self.main,
                            Slot::Ref => &mut self.reference,
                        };
                        loaded.loading = false;
                        loaded.partial = None;
                        loaded.failed = true;
                        loaded.track = None;
                        loaded.measure = None;
                        if slot == Slot::Main {
                            self.live = None;
                            self.live_at = 0.0;
                        }
                        finished = true;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        // the thread stopped without a word: a cancel, or a
                        // crash. nothing is left to wait for.
                        let loaded = match slot {
                            Slot::Main => &mut self.main,
                            Slot::Ref => &mut self.reference,
                        };
                        loaded.loading = false;
                        loaded.partial = None;
                        finished = true;
                        break;
                    }
                }
            }
            if finished {
                let loaded = match slot {
                    Slot::Main => &mut self.main,
                    Slot::Ref => &mut self.reference,
                };
                loaded.loading = false;
                continue;
            }
            busy = true;
            still.push(pending);
        }
        self.pending = still;
        if busy {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }
}

/// read and measure one file, away from the window, and say what it has as it
/// goes: the length first, then the numbers and the curve for the part that is
/// done. `cancel` stops it at the next step when another file takes the slot.
/// the samples are moved to the window at the end, never copied for the worker.
fn read_file(path: PathBuf, cancel: Arc<AtomicBool>, tx: Sender<Msg>) {
    let track = match audio::decode::decode(&path) {
        Ok(track) => track,
        Err(msg) => {
            let _ = tx.send(Msg::Failed(msg));
            return;
        }
    };
    let duration = track.duration();
    if tx.send(Msg::Length { duration }).is_err() {
        return;
    }
    let mut work = Work::start(&track.samples, track.channels, track.sample_rate);
    // the curve grows by the whole seconds that are measured, so a step costs
    // only the points it adds.
    let mut line: Vec<f32> = Vec::new();
    let mut second = 0usize;
    while !work.done() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        work.progress(&track.samples);
        let meter = work.meter();
        let done = meter.duration();
        while (second as f64) <= done {
            let lufs = meter.upto(second as f64).integrated;
            line.push(if lufs.is_finite() {
                lufs as f32
            } else {
                f32::MIN
            });
            second += 1;
        }
        let msg = Msg::Part {
            analysis: meter.full(),
            line: line.clone(),
        };
        if tx.send(msg).is_err() {
            return;
        }
    }
    let meter = work.meter();
    let full = meter.full();
    let line = meter.line(1.0);
    let _ = tx.send(Msg::Done(Box::new((track, Measure { full, meter, line }))));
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
        theme::c().bg.to_normalized_gamma_f32()
    }

    /// the size and the spot of the window are written once more on the way
    /// out, so a close right after a move keeps them.
    fn on_exit(&mut self) {
        self.save_settings();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let c = theme::c();
        let full = ui.max_rect();
        let painter = ui.painter_at(full);
        painter.rect_filled(full, egui::CornerRadius::ZERO, c.bg);

        self.poll_pending(ui.ctx());
        self.poll_update(ui.ctx());
        self.tick_live(ui.ctx());
        self.track_window(ui.ctx());

        // after an uninstall the window shows one line, then leaves.
        if let Some(at) = self.gone {
            theme::centered(
                &painter,
                full.center().x,
                full.center().y,
                REMOVE_LINE,
                12.0,
                c.text_dim,
            );
            if at.elapsed() > LEAVE_AFTER {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
            return;
        }

        // a notice about a mail app fades on its own.
        if let Some(at) = self.mail_failed {
            if at.elapsed() > NOTICE_AFTER {
                self.mail_failed = None;
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(200));
            }
        }

        // system follows the os, also while the app runs.
        if self.settings.theme == Theme::System {
            let dark = dark_for(ui.ctx(), Theme::System);
            if dark != self.dark {
                self.apply_theme(ui.ctx(), Theme::System, dark);
            }
        }

        // a row in the settings waits for a key. that key is taken out of the
        // input, so no shortcut and no panel acts on it twice.
        let capturing = self.capturing;
        if let Some(action) = capturing
            && let Some((key, command)) = take_key(ui.ctx())
        {
            if key == egui::Key::Escape {
                self.capturing = None;
            } else if !settings::reserved(key) {
                self.settings
                    .shortcuts
                    .assign(action, Binding { key, command });
                self.save_settings();
                self.capturing = None;
            }
        }

        // no key is fixed: play has space by default and can give it away.
        if capturing.is_none() {
            // the arrows walk the track, also while the key is held. they are
            // not shortcuts, so a key bound to one of them still only seeks.
            let mut jump = 0.0;
            ui.ctx().input(|i| {
                for event in &i.events {
                    if let egui::Event::Key {
                        key, pressed: true, ..
                    } = event
                    {
                        match key {
                            egui::Key::ArrowLeft => jump -= SEEK_STEP,
                            egui::Key::ArrowRight => jump += SEEK_STEP,
                            _ => {}
                        }
                    }
                }
            });
            if jump != 0.0 {
                let at = (self.player.time() + jump).clamp(0.0, self.player.duration());
                self.player.seek(at);
            }
            for action in Action::ALL {
                if let Some(binding) = self.settings.shortcuts.get(action)
                    && !is_arrow(binding.key)
                    && binding_pressed(ui.ctx(), binding)
                {
                    self.run(action, ui.ctx());
                }
            }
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

        if self.menu_open {
            self.menu(ui, inner);
        }
        if self.settings_open {
            self.settings_panel(ui, full);
        }
        if self.shortcuts_open {
            self.shortcuts_window(ui, full, self.settings_open);
        }
    }
}

/// what to do with the binary once the data is gone.
#[cfg(target_os = "windows")]
const REMOVE_LINE: &str = "remove the app: delete saintmeter.exe";
#[cfg(target_os = "macos")]
const REMOVE_LINE: &str = "remove the app: drag saintmeter to the bin";
#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
const REMOVE_LINE: &str = "remove the app: delete the binary";

/// the gear sits in the top right corner, and the settings panel under it.
fn gear_rect(full: Rect) -> Rect {
    Rect::from_min_size(
        Pos2::new(full.right() - 11.0 - 26.0, full.top() + 11.0),
        Vec2::splat(26.0),
    )
}

/// the settings panel, under the gear.
fn panel_rect(full: Rect) -> Rect {
    let gear = gear_rect(full);
    Rect::from_min_size(
        Pos2::new(gear.right() - PANEL_W, gear.bottom() + 16.0),
        Vec2::new(PANEL_W, PANEL_H),
    )
}

/// the shortcuts window, in the middle of the app. while the settings panel is
/// open it takes the room left of the panel, so the two never cover each other.
fn shortcuts_rect(full: Rect, panel_open: bool) -> Rect {
    let right = if panel_open {
        panel_rect(full).left()
    } else {
        full.right()
    };
    let room = Rect::from_min_max(full.min, Pos2::new(right.max(full.left()), full.bottom()));
    Rect::from_center_size(room.center(), Vec2::new(SHORTCUTS_W, SHORTCUTS_H))
}

/// dark when the theme says so, or when the os does and the theme is system.
fn dark_for(ctx: &egui::Context, theme: Theme) -> bool {
    match theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::System => ctx.system_theme() != Some(egui::Theme::Light),
    }
}

impl App {
    fn gear(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, full: Rect) {
        let c = theme::c();
        let rect = gear_rect(full);
        let resp = ui.interact(rect, ui.scope_id().with("gear"), Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            self.settings_open = !self.settings_open;
            if !self.settings_open {
                self.capturing = None;
            }
        }
        let tint = if resp.hovered() { c.text } else { c.text_muted };
        let image_rect = Rect::from_center_size(rect.center(), Vec2::splat(15.0));
        // the gear is the real image. without it the corner stays empty, rather
        // than a shape drawn in its place.
        if let Some(texture) = &self.gear {
            painter.image(
                texture.id(),
                image_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                tint,
            );
        }
        let key = key_label(self.settings.shortcuts.get(Action::Settings));
        theme::tip(resp, "settings", Some(&key));
    }

    fn header(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, inner: Rect) {
        let c = theme::c();
        // version is tiny, above the logo, and always the real build version.
        let version = concat!("v", env!("CARGO_PKG_VERSION"));
        theme::tracked(
            painter,
            Pos2::new(inner.left(), inner.top()),
            version,
            9.0,
            c.text_ghost,
            1.0,
        );
        // the name in the top left opens the small menu under itself.
        let brand_y = inner.top() + 12.0;
        theme::tracked(
            painter,
            Pos2::new(inner.left(), brand_y),
            "saintmeter",
            11.0,
            c.text_brand,
            theme::TRACK_BRAND,
        );
        let brand = ui.interact(
            brand_hit(inner),
            ui.scope_id().with("brand"),
            Sense::click(),
        );
        if brand.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if brand.clicked() {
            self.menu_open = !self.menu_open;
        }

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
            c.text_muted,
        );

        let tag = "main";
        let tag_w = theme::tracked_width(painter, tag, 9.0, theme::TRACK_LABEL);
        let tag_x = right - name_w - 12.0 - tag_w;
        theme::tracked(
            painter,
            Pos2::new(tag_x, brand_y + 1.0),
            tag,
            9.0,
            c.text_faint,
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
        let color = if resp.hovered() { c.text } else { c.text_dim };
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
            Stroke::new(1.0, c.line_input),
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            self.pick(Slot::Main);
        }
        let key = self.settings.shortcuts.get(Action::OpenFile).map(key_text);
        theme::tip(resp, "open file", key.as_deref());
    }

    fn tabs(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, inner: Rect, y: f32) {
        let c = theme::c();
        let mut x = inner.left();
        for (label, tab) in [("basic", Tab::Basic), ("advanced", Tab::Advanced)] {
            let w = theme::tracked_width(painter, label, 11.0, theme::TRACK_TAB);
            let hit = Rect::from_min_size(Pos2::new(x - 4.0, y - 6.0), Vec2::new(w + 8.0, 26.0));
            let resp = ui.interact(hit, ui.scope_id().with(("tab", label)), Sense::click());
            let active = self.tab == tab;
            let color = if active {
                c.text
            } else if resp.hovered() {
                c.text_soft
            } else {
                c.text_muted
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
                    Stroke::new(1.0, c.text_muted),
                );
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.tab = tab;
            }
            let (tip, action) = match tab {
                Tab::Basic => ("basic view", Action::Basic),
                Tab::Advanced => ("advanced view", Action::Advanced),
            };
            let key = self.settings.shortcuts.get(action).map(key_text);
            theme::tip(resp, tip, key.as_deref());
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
        let c = theme::c();
        let Some(live) = self.live else {
            let cx = content.center().x;
            let cy = content.center().y;
            // a file that is still being measured says so in the same faint
            // line that "drop a file" stands in, and the numbers replace it.
            if self.main.loading {
                theme::centered(
                    painter,
                    cx,
                    cy - 18.0,
                    "analysing\u{2026}",
                    26.0,
                    c.text_dim,
                );
            } else if self.main.failed {
                // a file that cannot be read is said in one line: no crash, and
                // no empty window without a reason.
                theme::centered(
                    painter,
                    cx,
                    cy - 18.0,
                    "this file cannot be read",
                    26.0,
                    c.text_dim,
                );
                theme::centered(
                    painter,
                    cx,
                    cy + 16.0,
                    "try wav, mp3, aiff, flac, ogg or m4a",
                    9.0,
                    c.text_ghost,
                );
            } else {
                theme::centered(painter, cx, cy - 18.0, "drop a file", 26.0, c.text_dim);
                theme::centered(
                    painter,
                    cx,
                    cy + 16.0,
                    "files stay on your device",
                    9.0,
                    c.text_ghost,
                );
            }
            // the empty area is the drop area, so a left click on it opens the
            // same picker as the link in the header. it looks the same either
            // way: only the cursor tells you it can be clicked.
            let resp = ui.interact(content, ui.scope_id().with("drop area"), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.pick(Slot::Main);
            }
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
            theme::centered(painter, cx, top, value, READING, c.text);
            let kw = theme::tracked_width(painter, key, 9.0, theme::TRACK_LABEL);
            theme::tracked(
                painter,
                Pos2::new(cx - kw / 2.0, top + 36.0),
                key,
                9.0,
                c.text_faint,
                theme::TRACK_LABEL,
            );
            x += widths[i] + gap;
        }

        let genre = &GENRES[self.genre.min(GENRES.len() - 1)];
        // no reading is not a verdict: a short or silent file says so in plain
        // words instead of being called quiet.
        let verdict = live
            .integrated
            .is_finite()
            .then(|| Verdict::from_diff(live.integrated - genre.target, genre.tolerance));

        // genre row: tag, name, target and tolerance on the right.
        let genre_y = top + 68.0;
        let tag_w = theme::tracked(
            painter,
            Pos2::new(x0, genre_y + 2.0),
            "genre",
            9.0,
            c.text_faint,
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
            c.text
        } else {
            c.text_soft
        };
        theme::text(painter, Pos2::new(name_x, genre_y), &name, 12.0, color);
        theme::text(
            painter,
            Pos2::new(name_x + name_w + 6.0, genre_y + 3.0),
            "\u{25be}",
            8.0,
            c.text_faint,
        );
        theme::text(
            painter,
            Pos2::new(x0 + w - tol_w, genre_y + 3.0),
            &tol,
            9.0,
            c.text_faint,
        );
        theme::text(
            painter,
            Pos2::new(x0 + w - tol_w - 8.0 - target_w, genre_y),
            &target,
            12.0,
            c.text_soft,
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
        painter.rect_filled(band, egui::CornerRadius::ZERO, c.line_soft);
        let mid = chart.center().y;
        painter.line_segment(
            [Pos2::new(chart.left(), mid), Pos2::new(chart.right(), mid)],
            Stroke::new(1.0, c.line),
        );
        if live.integrated.is_finite() {
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(chart.left(), mid - 1.5),
                    Pos2::new(x_for(live.integrated), mid + 1.5),
                ),
                egui::CornerRadius::ZERO,
                c.text_dim,
            );
        }
        let tx = x_for(genre.target).round() + 0.5;
        theme::dotted(
            painter,
            Pos2::new(tx, chart.top()),
            Pos2::new(tx, chart.bottom()),
            3.0,
            4.0,
            Stroke::new(1.0, c.text_muted),
        );

        // one word under the chart.
        let (word, color) = match verdict {
            Some(v) if v.is_warn() => (v.word(), c.warn),
            Some(v) => (v.word(), c.text_soft),
            None if live.duration < 0.4 => ("no reading, file too short", c.text_faint),
            None => ("no reading, the file is silent", c.text_faint),
        };
        theme::centered(
            painter,
            content.center().x,
            chart.bottom() + 12.0,
            word,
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
        let c = theme::c();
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
                p.rect_filled(area, egui::CornerRadius::ZERO, c.bg_bar);
                let s = Stroke::new(1.0, c.line_input);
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
                        c.text
                    } else if resp.hovered() {
                        c.text_soft
                    } else {
                        c.text_muted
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
            self.settings.genre = i;
            self.save_settings();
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

    /// the small menu under the name: open, save, clear, then quit. save and
    /// clear are quiet until a track is loaded.
    fn menu(&mut self, ui: &mut egui::Ui, inner: Rect) {
        let c = theme::c();
        let rect = Rect::from_min_size(
            Pos2::new(inner.left() - 4.0, inner.top() + 34.0),
            Vec2::new(MENU_W, MENU_H),
        );
        let ready = self.main.track.is_some();
        let mut click = MenuClick::None;
        egui::Area::new(egui::Id::unique("menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .show(ui.ctx(), |ui| {
                let (area, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
                let p = ui.painter().clone();
                p.rect_filled(area, egui::CornerRadius::ZERO, c.bg_bar);
                let border = Stroke::new(1.0, c.line_input);
                p.line_segment([area.left_top(), area.right_top()], border);
                p.line_segment([area.right_top(), area.right_bottom()], border);
                p.line_segment([area.right_bottom(), area.left_bottom()], border);
                p.line_segment([area.left_bottom(), area.left_top()], border);
                let left = area.left() + PANEL_PAD;
                let right = area.right() - PANEL_PAD;
                if menu_row(ui, &p, area, left, 12.0, "open", true) {
                    click = MenuClick::Open;
                }
                if menu_row(ui, &p, area, left, 32.0, "save", ready) {
                    click = MenuClick::Save;
                }
                if menu_row(ui, &p, area, left, 52.0, "clear", ready) {
                    click = MenuClick::Clear;
                }
                p.line_segment(
                    [
                        Pos2::new(left, area.top() + 70.0),
                        Pos2::new(right, area.top() + 70.0),
                    ],
                    Stroke::new(1.0, c.line_soft),
                );
                if menu_row(ui, &p, area, left, 80.0, "quit", true) {
                    click = MenuClick::Quit;
                }
            });
        let ran = click != MenuClick::None;
        match click {
            MenuClick::Open => self.pick(Slot::Main),
            MenuClick::Save => self.save(),
            MenuClick::Clear => self.clear(),
            MenuClick::Quit => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
            MenuClick::None => {}
        }
        if ran {
            self.menu_open = false;
        }
        // a click anywhere else, or escape, closes it.
        let away = ui.ctx().input(|i| i.pointer.any_click());
        let inside = ui
            .ctx()
            .input(|i| i.pointer.interact_pos())
            .map(|p| rect.contains(p) || brand_hit(inner).contains(p))
            .unwrap_or(false);
        let escape = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
        if escape || (away && !inside) {
            self.menu_open = false;
        }
    }

    /// the settings, as a small panel under the gear: theme, tooltips, the
    /// update row, report and feedback, then uninstall.
    fn settings_panel(&mut self, ui: &mut egui::Ui, full: Rect) {
        let c = theme::c();
        let gear = gear_rect(full);
        let rect = panel_rect(full);
        let current = self.settings.theme;
        let tips = self.settings.tooltips;
        let auto_update = self.settings.auto_update;
        let asking = self.asking;
        // one small line for the answer of the last action: the update, or a
        // mail that did not open.
        let (line, release) = match self.mail_failed {
            Some(_) => ("could not open mail app".to_string(), None),
            None => (self.update.text(), self.update.url().map(str::to_string)),
        };
        let version = format!(
            "v{} \u{00b7} {}",
            env!("CARGO_PKG_VERSION"),
            env!("SAINTMETER_BUILD")
        );
        let mut picked_theme = None;
        let mut picked_tips = None;
        let mut picked_auto = None;
        let mut click = PanelClick::None;
        egui::Area::new(egui::Id::unique("settings panel"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .show(ui.ctx(), |ui| {
                let (area, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
                // an own painter, so the rows can still take the mouse.
                let p = ui.painter().clone();
                p.rect_filled(area, egui::CornerRadius::ZERO, c.bg_bar);
                let border = Stroke::new(1.0, c.line_input);
                p.line_segment([area.left_top(), area.right_top()], border);
                p.line_segment([area.right_top(), area.right_bottom()], border);
                p.line_segment([area.right_bottom(), area.left_bottom()], border);
                p.line_segment([area.left_bottom(), area.left_top()], border);

                let left = area.left() + PANEL_PAD;
                let right = area.right() - PANEL_PAD;
                let y = |dy: f32| area.top() + dy;
                let rule = Stroke::new(1.0, c.line_soft);
                for dy in [RULE_1, RULE_2, RULE_3] {
                    p.line_segment([Pos2::new(left, y(dy)), Pos2::new(right, y(dy))], rule);
                }

                // theme and tooltips: one small label and its choices.
                for (label, dy) in [("theme", 10.0), ("tooltips", 48.0)] {
                    theme::tracked(
                        &p,
                        Pos2::new(left, y(dy)),
                        label,
                        9.0,
                        c.text_faint,
                        theme::TRACK_LABEL,
                    );
                }
                let themes = [Theme::Dark, Theme::Light, Theme::System];
                let names: Vec<(&str, bool)> =
                    themes.iter().map(|t| (t.name(), *t == current)).collect();
                choose(ui, &p, area, left, 26.0, &names, &mut picked_theme);
                let tips_on = [("off", !tips), ("on", tips)];
                choose(ui, &p, area, left, 64.0, &tips_on, &mut picked_tips);

                // the shortcuts live in their own small window: one quiet row
                // here opens it, like the update row.
                if row(ui, &p, area, left, 94.0, "shortcuts", c.text_dim) {
                    click = PanelClick::Shortcuts;
                }
                let open_w = theme::text_width(&p, "open", 11.0);
                let open_hit = Rect::from_min_size(
                    Pos2::new(right - open_w - 3.0, y(90.0)),
                    Vec2::new(open_w + 6.0, 18.0),
                );
                let open_resp = ui.interact(
                    open_hit,
                    ui.scope_id().with("open shortcuts"),
                    Sense::click(),
                );
                let open_color = if open_resp.hovered() {
                    c.text
                } else {
                    c.text_dim
                };
                theme::text(
                    &p,
                    Pos2::new(right - open_w, y(94.0)),
                    "open",
                    11.0,
                    open_color,
                );
                p.line_segment(
                    [
                        Pos2::new(right - open_w, y(104.0)),
                        Pos2::new(right, y(104.0)),
                    ],
                    Stroke::new(1.0, c.line_input),
                );
                if open_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if open_resp.clicked() {
                    click = PanelClick::Shortcuts;
                }

                // the rows that act, one per line.
                if row(ui, &p, area, left, 130.0, "check for updates", c.text_dim) {
                    click = PanelClick::Check;
                }
                // the answer, small, under that row.
                theme::text(&p, Pos2::new(left, y(148.0)), &line, 10.0, c.text_faint);
                if let Some(url) = &release {
                    let w = theme::text_width(&p, "open", 10.0);
                    let hit = Rect::from_min_size(
                        Pos2::new(right - w - 3.0, y(144.0)),
                        Vec2::new(w + 6.0, 18.0),
                    );
                    let resp = ui.interact(hit, ui.scope_id().with("open release"), Sense::click());
                    let color = if resp.hovered() { c.text } else { c.text_dim };
                    theme::text(&p, Pos2::new(right - w, y(148.0)), "open", 10.0, color);
                    p.line_segment(
                        [Pos2::new(right - w, y(158.0)), Pos2::new(right, y(158.0))],
                        Stroke::new(1.0, c.line_input),
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        click = PanelClick::Open(url.clone());
                    }
                }

                // auto update: the quiet switch for the install above.
                theme::tracked(
                    &p,
                    Pos2::new(left, y(162.0)),
                    "auto update",
                    9.0,
                    c.text_faint,
                    theme::TRACK_LABEL,
                );
                let auto_on = [("off", !auto_update), ("on", auto_update)];
                choose(ui, &p, area, left, 178.0, &auto_on, &mut picked_auto);

                if row(ui, &p, area, left, 202.0, "report", c.text_dim) {
                    click = PanelClick::Report;
                }
                if row(ui, &p, area, left, 218.0, "feedback", c.text_dim) {
                    click = PanelClick::Feedback;
                }
                // the window comes back where it was left. this is the one
                // line that puts it back in the middle.
                if row(
                    ui,
                    &p,
                    area,
                    left,
                    234.0,
                    "reset window position",
                    c.text_dim,
                ) {
                    click = PanelClick::ResetWindow;
                }

                // uninstall is quiet, and it asks first. cancel is the default:
                // it reads first and in the brighter color.
                if asking {
                    let yes_w = theme::text_width(&p, "yes", 11.0);
                    let cancel_w = theme::text_width(&p, "cancel", 11.0);
                    let yes_x = right - yes_w;
                    let cancel_x = yes_x - 16.0 - cancel_w;
                    let room = cancel_x - left - 14.0;
                    let question = theme::fit(&p, "remove settings?", 10.0, room);
                    theme::text(&p, Pos2::new(left, y(251.0)), &question, 10.0, c.text_faint);
                    if row(ui, &p, area, cancel_x, 250.0, "cancel", c.text) {
                        click = PanelClick::Cancel;
                    }
                    if row(ui, &p, area, yes_x, 250.0, "yes", c.text_muted) {
                        click = PanelClick::Yes;
                    }
                } else if row(ui, &p, area, left, 250.0, "uninstall", c.text_muted) {
                    click = PanelClick::AskUninstall;
                }

                theme::text(&p, Pos2::new(left, y(272.0)), &version, 9.0, c.text_ghost);
            });

        match click {
            PanelClick::Check => {
                self.manual = true;
                self.start_update(false);
            }
            PanelClick::Open(url) => {
                report::open_url(&url);
            }
            PanelClick::Report => {
                let track = self.main.track.as_ref().map(|t| t.name.clone());
                let sent = report::mail(
                    "saintmeter report",
                    &report::body(self.settings.theme.name(), track.as_deref()),
                );
                self.mail_failed = (!sent).then(Instant::now);
            }
            PanelClick::Feedback => {
                let sent = report::mail("saintmeter feedback", "");
                self.mail_failed = (!sent).then(Instant::now);
            }
            PanelClick::ResetWindow => {
                // the saved spot goes, and the window goes to the middle of
                // the screen it is on. the new spot is remembered from there.
                self.settings.window = None;
                self.save_settings();
                let monitor = ui
                    .ctx()
                    .input(|i| i.viewport().monitor_size)
                    .unwrap_or(Vec2::new(settings::DEFAULT_W, settings::DEFAULT_H));
                self.centre_window(ui.ctx(), monitor);
            }
            PanelClick::AskUninstall => self.asking = true,
            PanelClick::Shortcuts => self.shortcuts_open = true,
            PanelClick::Cancel => self.asking = false,
            PanelClick::Yes => {
                settings::remove();
                self.asking = false;
                self.settings_open = false;
                self.gone = Some(Instant::now());
            }
            PanelClick::None => {}
        }
        if let Some(i) = picked_theme {
            let theme = [Theme::Dark, Theme::Light, Theme::System][i];
            let dark = dark_for(ui.ctx(), theme);
            self.apply_theme(ui.ctx(), theme, dark);
        }
        if let Some(i) = picked_tips {
            self.settings.tooltips = i == 1;
            theme::set_tooltips(self.settings.tooltips);
            self.save_settings();
        }
        if let Some(i) = picked_auto {
            self.settings.auto_update = i == 1;
            self.save_settings();
        }
        let click = ui.ctx().input(|i| i.pointer.any_click());
        let inside = ui
            .ctx()
            .input(|i| i.pointer.interact_pos())
            .map(|p| {
                rect.contains(p)
                    || gear.contains(p)
                    || (self.shortcuts_open && shortcuts_rect(full, true).contains(p))
            })
            .unwrap_or(false);
        let escape = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
        if escape || (click && !inside) {
            self.settings_open = false;
            self.asking = false;
            self.capturing = None;
        }
    }

    /// the shortcuts in their own small window: one action a line, its key on
    /// the right, and change for the next key press.
    fn shortcuts_window(&mut self, ui: &mut egui::Ui, full: Rect, panel_open: bool) {
        let c = theme::c();
        let rect = shortcuts_rect(full, panel_open);
        let capturing = self.capturing;
        let keys: Vec<(&str, String)> = Action::ALL
            .iter()
            .map(|action| {
                (
                    action.label(),
                    key_label(self.settings.shortcuts.get(*action)),
                )
            })
            .collect();
        let mut picked = None;
        let mut reset = false;
        let mut close = false;
        egui::Area::new(egui::Id::unique("shortcuts window"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .show(ui.ctx(), |ui| {
                let (area, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
                // an own painter, so the rows can still take the mouse.
                let p = ui.painter().clone();
                p.rect_filled(area, egui::CornerRadius::ZERO, c.bg_bar);
                let border = Stroke::new(1.0, c.line_input);
                p.line_segment([area.left_top(), area.right_top()], border);
                p.line_segment([area.right_top(), area.right_bottom()], border);
                p.line_segment([area.right_bottom(), area.left_bottom()], border);
                p.line_segment([area.left_bottom(), area.left_top()], border);

                let left = area.left() + PANEL_PAD;
                let right = area.right() - PANEL_PAD;
                let y = |dy: f32| area.top() + dy;
                theme::tracked(
                    &p,
                    Pos2::new(left, y(12.0)),
                    "shortcuts",
                    9.0,
                    c.text_faint,
                    theme::TRACK_LABEL,
                );
                let change_w = theme::text_width(&p, "change", 10.0);
                for (i, (label, key)) in keys.iter().enumerate() {
                    let dy = 30.0 + i as f32 * SHORTCUTS_ROW;
                    let action = Action::ALL[i];
                    let waiting = capturing == Some(action);
                    let text = if waiting { "press a key" } else { key.as_str() };
                    let text_w = theme::text_width(&p, text, 11.0);
                    // change sits at the right edge, the key just before it.
                    let key_x = right - change_w - 22.0 - text_w;
                    let room = (key_x - left - 10.0).max(20.0);
                    let name = theme::fit(&p, label, 11.0, room);
                    theme::text(&p, Pos2::new(left, y(dy)), &name, 11.0, c.text_muted);
                    let key_color = if waiting { c.text } else { c.text_dim };
                    theme::text(&p, Pos2::new(key_x, y(dy)), text, 11.0, key_color);
                    let hit = Rect::from_min_size(
                        Pos2::new(right - change_w - 4.0, y(dy) - 3.0),
                        Vec2::new(change_w + 8.0, 18.0),
                    );
                    let resp = ui.interact(hit, ui.scope_id().with(("change", i)), Sense::click());
                    let color = if waiting || resp.hovered() {
                        c.text
                    } else {
                        c.text_dim
                    };
                    theme::text(
                        &p,
                        Pos2::new(right - change_w, y(dy)),
                        "change",
                        10.0,
                        color,
                    );
                    if waiting || resp.hovered() {
                        p.line_segment(
                            [
                                Pos2::new(right - change_w, y(dy) + 11.0),
                                Pos2::new(right, y(dy) + 11.0),
                            ],
                            Stroke::new(1.0, c.line_input),
                        );
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        picked = Some(action);
                    }
                }
                let bottom = 30.0 + Action::ALL.len() as f32 * SHORTCUTS_ROW + 8.0;
                if row(ui, &p, area, left, bottom, "reset shortcuts", c.text_muted) {
                    reset = true;
                }
                let close_w = theme::text_width(&p, "close", 11.0);
                if row(ui, &p, area, right - close_w, bottom, "close", c.text_muted) {
                    close = true;
                }
            });

        if let Some(action) = picked {
            self.capturing = Some(action);
        }
        if reset {
            self.settings.shortcuts = Shortcuts::default();
            self.capturing = None;
            self.save_settings();
        }
        if close {
            self.shortcuts_open = false;
            self.capturing = None;
            return;
        }
        // a click outside, or escape, closes it without changing anything.
        let click = ui.ctx().input(|i| i.pointer.any_click());
        let inside = ui
            .ctx()
            .input(|i| i.pointer.interact_pos())
            .map(|p| {
                rect.contains(p) || panel_rect(full).contains(p) || gear_rect(full).contains(p)
            })
            .unwrap_or(false);
        let escape = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
        if escape || (click && !inside) {
            self.shortcuts_open = false;
            self.capturing = None;
        }
    }

    fn advanced(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, content: Rect) {
        let c = theme::c();
        // from the bottom up: the room the list took, the reference row, the
        // note and the streaming rows, then the loudness line on top.
        let row_y = content.bottom() - BOTTOM_ROOM;
        let ref_line = row_y - 10.0;
        let note_y = ref_line - 20.0;
        // the genre line takes one row under the streaming rows.
        let rows_bottom = note_y - 26.0;
        let rows_top = rows_bottom - SERVICES.len() as f32 * ROW;
        let genre_y = rows_bottom + 6.0;
        let tag_y = rows_top - 16.0;
        let stream_line = tag_y - 10.0;
        let chart = Rect::from_min_max(content.min, Pos2::new(content.right(), stream_line - 20.0));

        self.line_chart(ui, painter, chart);

        // streaming: one thin row per service.
        painter.line_segment(
            [
                Pos2::new(content.left(), stream_line),
                Pos2::new(content.right(), stream_line),
            ],
            Stroke::new(1.0, c.line_soft),
        );
        theme::tracked(
            painter,
            Pos2::new(content.left(), tag_y),
            "streaming",
            9.0,
            c.text_faint,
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
                c.text_muted,
            );
            let value = service_text(svc, integrated);
            let color = if value == "no change" {
                c.text_faint
            } else {
                c.text_soft
            };
            theme::right(painter, content.right(), y, &value, 12.0, color);
        }

        // one compact line under the streaming rows, in the same shape: the
        // genre the verdict is made against, its typical loudness, and where
        // this track lands against it.
        let genre = &GENRES[self.genre.min(GENRES.len() - 1)];
        theme::tracked(
            painter,
            Pos2::new(content.left(), genre_y + 2.0),
            "genre",
            9.0,
            c.text_faint,
            theme::TRACK_LABEL,
        );
        theme::text(
            painter,
            Pos2::new(content.left() + 34.0, genre_y),
            genre.name,
            12.0,
            c.text_muted,
        );
        let target = fmt_db(genre.target);
        let (landing, color) = match integrated.is_finite() {
            true => {
                let verdict = Verdict::from_diff(integrated - genre.target, genre.tolerance);
                let color = if verdict.is_warn() {
                    c.warn
                } else {
                    c.text_soft
                };
                (format!("{target} lufs \u{00b7} {}", verdict.word()), color)
            }
            false => (format!("{target} lufs \u{00b7} \u{2013}"), c.text_faint),
        };
        theme::right(painter, content.right(), genre_y, &landing, 12.0, color);

        // what three of them do with a quiet track, in one gray line.
        theme::text(
            painter,
            Pos2::new(content.left(), note_y),
            "youtube, tidal and amazon keep quiet tracks quiet",
            11.0,
            c.text_faint,
        );

        // reference row: none, add, replace or remove.
        painter.line_segment(
            [
                Pos2::new(content.left(), ref_line),
                Pos2::new(content.right(), ref_line),
            ],
            Stroke::new(1.0, c.line_soft),
        );
        theme::tracked(
            painter,
            Pos2::new(content.left(), row_y),
            "ref",
            9.0,
            c.text_faint,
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
            c.text_muted,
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
            c.text
        } else {
            c.text_dim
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
            Stroke::new(1.0, c.line_input),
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
                c.text
            } else {
                c.text_muted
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
                    c.text_faint,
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
                    c.text_muted,
                );
                right -= dw + 10.0;
                let v = fmt_db(*value);
                let vw = theme::text_width(painter, &v, 13.0);
                theme::text(
                    painter,
                    Pos2::new(right - vw, row_y - 1.0),
                    &v,
                    13.0,
                    c.text_soft,
                );
                right -= vw + 28.0;
            }
        }
    }

    /// the loudness over time: one thin line in the box, no grid, no axis. the
    /// box is also the seek bar: a click or a drag moves the play head.
    fn line_chart(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, chart: Rect) {
        let c = theme::c();
        let border = if self.dragging { c.text_ghost } else { c.line };
        let s = Stroke::new(1.0, border);
        painter.line_segment([chart.left_top(), chart.right_top()], s);
        painter.line_segment([chart.right_top(), chart.right_bottom()], s);
        painter.line_segment([chart.right_bottom(), chart.left_bottom()], s);
        painter.line_segment([chart.left_bottom(), chart.left_top()], s);

        // the curve of the measured part, while the rest still runs, and the
        // curve of the whole track once it is done.
        let Some((duration, line)) = self
            .main
            .measure
            .as_ref()
            .map(|m| (m.full.duration.max(0.1), m.line.clone()))
            .or_else(|| {
                self.main
                    .partial
                    .as_ref()
                    .map(|p| (p.duration.max(0.1), p.line.clone()))
            })
        else {
            if self.main.loading {
                theme::centered(
                    painter,
                    chart.center().x,
                    chart.center().y - 14.0,
                    "analysing\u{2026}",
                    12.0,
                    c.text_faint,
                );
                return;
            }
            if self.main.failed {
                theme::centered(
                    painter,
                    chart.center().x,
                    chart.center().y - 14.0,
                    "this file cannot be read",
                    12.0,
                    c.text_faint,
                );
                return;
            }
            theme::centered(
                painter,
                chart.center().x,
                chart.center().y - 14.0,
                "drop a file",
                12.0,
                c.text_faint,
            );
            theme::centered(
                painter,
                chart.center().x,
                chart.center().y + 4.0,
                "files stay on your device",
                9.0,
                c.text_ghost,
            );
            return;
        };

        let inner = Rect::from_min_max(
            Pos2::new(chart.left() + 14.0, chart.top() + 14.0),
            Pos2::new(chart.right() - 14.0, chart.bottom() - 22.0),
        );
        // the whole box takes the mouse, so the curve is easy to hit.
        let resp = ui.interact(chart, ui.scope_id().with("seek"), Sense::click_and_drag());
        if (resp.clicked() || resp.dragged())
            && let Some(at) = resp.interact_pointer_pos()
        {
            self.player
                .seek(seek_time(at.x, inner.left(), inner.width(), duration));
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        let x_for = |t: f64| inner.left() + ((t / duration).clamp(0.0, 1.0)) as f32 * inner.width();
        let y_for = |lufs: f64| {
            let t = ((lufs - LINE_MIN) / (LINE_MAX - LINE_MIN)).clamp(0.0, 1.0);
            inner.bottom() - t as f32 * inner.height()
        };

        let stroke = Stroke::new(1.25, c.text_muted);
        let mut previous: Option<Pos2> = None;
        for (i, lufs) in line.iter().enumerate() {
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
                Stroke::new(1.0, c.text_ghost),
            );
        }

        // where the play head stands and how long the track is, small and gray.
        theme::text(
            painter,
            Pos2::new(inner.left(), chart.bottom() - 16.0),
            "0:00",
            9.0,
            c.text_faint,
        );
        theme::right(
            painter,
            inner.right(),
            chart.bottom() - 16.0,
            &format!("{} / {}", fmt_time(pos), fmt_time(duration)),
            9.0,
            c.text_faint,
        );
    }

    fn footer(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, inner: Rect, top: f32) {
        let c = theme::c();
        let center = Pos2::new(inner.left() + 19.0, top + 19.0);
        let enabled = self.player.has_track();
        let playing = self.player.is_playing();
        let hit = Rect::from_center_size(center, Vec2::splat(44.0));
        let resp = ui.interact(hit, ui.scope_id().with("play"), Sense::click());

        let ring = if enabled && resp.hovered() {
            c.text_ghost_2
        } else {
            c.line_input
        };
        painter.circle_stroke(center, 19.0, Stroke::new(1.0, ring));

        let glyph = if !enabled {
            c.text_soft.gamma_multiply(0.35)
        } else if resp.hovered() {
            c.white
        } else {
            c.text_soft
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
            c.text_muted,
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
                c.text_faint,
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
                c.text,
            );
            right -= key_w.max(vw) + 34.0;
        }
    }
}

/// one decimal, or an en dash when there is nothing to show.
/// the name in the top left, and the click that opens the menu under it.
fn brand_hit(inner: Rect) -> Rect {
    Rect::from_min_size(
        Pos2::new(inner.left() - 4.0, inner.top() + 8.0),
        Vec2::new(78.0, 22.0),
    )
}

/// one line of the menu. false when the line is quiet, or on a click that
/// missed it.
fn menu_row(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    area: Rect,
    x: f32,
    y: f32,
    label: &str,
    on: bool,
) -> bool {
    let c = theme::c();
    let w = theme::text_width(p, label, 11.0);
    let hit = Rect::from_min_size(
        Pos2::new(x - 4.0, area.top() + y - 4.0),
        Vec2::new(w + 8.0, 20.0),
    );
    let resp = ui.interact(hit, ui.scope_id().with(("menu", label)), Sense::click());
    let color = if !on {
        c.text_ghost
    } else if resp.hovered() {
        c.text
    } else {
        c.text_muted
    };
    theme::text(p, Pos2::new(x, area.top() + y), label, 11.0, color);
    if on && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    on && resp.clicked()
}

/// the file name without its extension, for the suggested name of a save.
fn stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((base, ext)) if !base.is_empty() && !ext.is_empty() => base,
        _ => name,
    }
}

/// one thing the menu can ask for.
#[derive(Copy, Clone, PartialEq, Eq)]
enum MenuClick {
    None,
    Open,
    Save,
    Clear,
    Quit,
}

/// one thing the settings panel can ask for.
enum PanelClick {
    None,
    Check,
    Open(String),
    Report,
    Feedback,
    AskUninstall,
    Cancel,
    Yes,
    Shortcuts,
    ResetWindow,
}

/// one row of choices: the current one in the bright color, the rest muted.
fn choose(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    area: Rect,
    x: f32,
    y: f32,
    names: &[(&str, bool)],
    picked: &mut Option<usize>,
) {
    let c = theme::c();
    let mut at = x;
    for (i, (name, on)) in names.iter().enumerate() {
        let w = theme::text_width(p, name, 11.0);
        // 3px of slack each side: close, but two choices never overlap.
        let hit = Rect::from_min_size(
            Pos2::new(at - 3.0, area.top() + y - 5.0),
            Vec2::new(w + 6.0, 21.0),
        );
        let resp = ui.interact(
            hit,
            ui.scope_id().with(("pick", y as i32, i)),
            Sense::click(),
        );
        let color = if *on {
            c.text
        } else if resp.hovered() {
            c.text_soft
        } else {
            c.text_muted
        };
        theme::text(p, Pos2::new(at, area.top() + y), name, 11.0, color);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            *picked = Some(i);
        }
        at += w + 18.0;
    }
}

/// one row that acts. true on a click.
fn row(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    area: Rect,
    x: f32,
    y: f32,
    label: &str,
    color: Color32,
) -> bool {
    let c = theme::c();
    let w = theme::text_width(p, label, 11.0);
    let hit = Rect::from_min_size(
        Pos2::new(x - 3.0, area.top() + y - 4.0),
        Vec2::new(w + 6.0, 20.0),
    );
    let resp = ui.interact(hit, ui.scope_id().with(("row", label)), Sense::click());
    let color = if resp.hovered() { c.text } else { color };
    theme::text(p, Pos2::new(x, area.top() + y), label, 11.0, color);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// the first key press in this frame, taken out of the input so nothing else
/// acts on it. returns the key and whether the command key was held.
fn take_key(ctx: &egui::Context) -> Option<(egui::Key, bool)> {
    ctx.input_mut(|i| {
        let at = i
            .events
            .iter()
            .position(|e| matches!(e, egui::Event::Key { pressed: true, .. }))?;
        match i.events.remove(at) {
            egui::Event::Key { key, modifiers, .. } => Some((key, modifiers.command)),
            _ => None,
        }
    })
}

/// true when that key went down this frame, with the command key in the state
/// the binding asks for. a held key does not fire again.
fn binding_pressed(ctx: &egui::Context, binding: Binding) -> bool {
    ctx.input(|i| {
        i.events.iter().any(|e| {
            matches!(e, egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. }
                if *key == binding.key && modifiers.command == binding.command)
        })
    })
}

/// the key as the list shows it, or a dash when the action has none.
fn key_label(binding: Option<Binding>) -> String {
    binding
        .map(key_text)
        .unwrap_or_else(|| "\u{2013}".to_string())
}

/// the binding as the list and the tips show it: ctrl+o, o, down.
fn key_text(binding: Binding) -> String {
    let name = binding.key.name().to_lowercase();
    if !binding.command {
        return name;
    }
    let prefix = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    format!("{prefix}+{name}")
}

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

/// the time under the mouse on the curve. the left edge is the start and the
/// right edge is the end, so a click never leaves the track.
fn seek_time(x: f32, left: f32, width: f32, duration: f64) -> f64 {
    if width <= 0.0 || !duration.is_finite() || duration <= 0.0 {
        return 0.0;
    }
    let part = ((x - left) / width).clamp(0.0, 1.0) as f64;
    part * duration
}

/// the arrows walk the track, so no action can take them.
fn is_arrow(key: egui::Key) -> bool {
    matches!(key, egui::Key::ArrowLeft | egui::Key::ArrowRight)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_maps_a_click_to_a_time() {
        // a 3:00 track in a box of 600 px: one pixel is 0.3 s.
        assert_eq!(seek_time(100.0, 100.0, 600.0, 180.0), 0.0);
        assert!((seek_time(400.0, 100.0, 600.0, 180.0) - 90.0).abs() < 1e-9);
        assert!((seek_time(250.0, 100.0, 600.0, 180.0) - 45.0).abs() < 1e-9);
        assert_eq!(seek_time(700.0, 100.0, 600.0, 180.0), 180.0);
        // a click outside the box stays inside the track.
        assert_eq!(seek_time(0.0, 100.0, 600.0, 180.0), 0.0);
        assert_eq!(seek_time(2000.0, 100.0, 600.0, 180.0), 180.0);
        // nothing to seek in a box without width or a track without length.
        assert_eq!(seek_time(50.0, 0.0, 0.0, 10.0), 0.0);
        assert_eq!(seek_time(50.0, 0.0, 100.0, 0.0), 0.0);
    }

    #[test]
    fn a_track_keeps_its_spot_and_its_running_state() {
        let mut place = Place::start();
        // the first pick: from the top, and running.
        assert_eq!(place.back(180.0), (0.0, true));
        place.leave(84.0, false);
        assert_eq!(place.back(180.0), (84.0, false));
        place.leave(84.0, true);
        assert_eq!(place.back(180.0), (84.0, true));
    }

    #[test]
    fn a_spot_past_the_end_comes_back_at_the_end_and_stopped() {
        let mut place = Place::default();
        place.leave(400.0, true);
        assert_eq!(place.back(180.0), (180.0, false));
        // a spot at the very end does not start again.
        place.leave(180.0, true);
        assert_eq!(place.back(180.0), (180.0, false));
        // a broken time is the top.
        place.leave(f64::NAN, true);
        assert_eq!(place.back(180.0), (0.0, true));
    }

    #[test]
    fn both_tracks_keep_their_own_spot() {
        // the main stands at 0:30 and plays, the reference at 1:30, paused.
        let mut main = Place::start();
        let mut reference = Place::start();
        main.leave(30.0, true);
        reference.leave(90.0, false);
        // the switch to the reference and the switch back.
        std::mem::swap(&mut main, &mut reference);
        assert_eq!(main.back(180.0), (90.0, false));
        assert_eq!(reference.back(180.0), (30.0, true));
        std::mem::swap(&mut main, &mut reference);
        assert_eq!(main.back(180.0), (30.0, true));
    }

    #[test]
    fn the_arrows_are_not_shortcuts() {
        assert!(is_arrow(egui::Key::ArrowLeft));
        assert!(is_arrow(egui::Key::ArrowRight));
        assert!(!is_arrow(egui::Key::Num1));
        assert!(!is_arrow(egui::Key::Space));
    }
}
