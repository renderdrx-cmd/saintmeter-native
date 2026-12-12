#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use saintmeter::app::App;
use saintmeter::settings::{self, WindowState};

/// the meter opens straight into the window, no landing view.
fn main() -> eframe::Result<()> {
    // the size and the spot of the last close, when they still make sense.
    let saved = settings::load().window;
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(start_size(saved))
        .with_min_inner_size([settings::MIN_W, settings::MIN_H]);
    if let Some(spot) = start_spot(saved) {
        viewport = viewport.with_position(spot);
    }
    // the drawing the exe carries, so the title bar and the taskbar show it
    // and not the icon of the toolkit.
    if let Some(icon) = app_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "saintMeter",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

/// the size the window opens at: the one it was closed with, or the one it
/// starts with when nothing usable was saved.
fn start_size(saved: Option<WindowState>) -> [f32; 2] {
    match saved.filter(|w| w.sensible()) {
        Some(w) => [w.w as f32, w.h as f32],
        None => [settings::DEFAULT_W, settings::DEFAULT_H],
    }
}

/// the spot the window opens at, when one was saved. without one the os puts
/// it in the middle of the screen.
fn start_spot(saved: Option<WindowState>) -> Option<[f32; 2]> {
    let w = saved.filter(|w| w.sensible())?;
    Some([w.x as f32, w.y as f32])
}

/// the icon of the window, from the png the tool draws.
fn app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon-256.png");
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(egui::IconData {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    })
}
