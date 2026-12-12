#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use saintmeter::app::App;

/// the meter opens straight into the window, no landing view.
fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 720.0])
            .with_min_inner_size([720.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "saintMeter",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
