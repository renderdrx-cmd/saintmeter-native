#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use saintmeter::app::App;

/// the meter opens straight into the window, no landing view.
fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1080.0, 720.0])
        .with_min_inner_size([720.0, 520.0]);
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
