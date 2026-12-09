mod app;
mod audio;
mod model;
mod ui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("saintmeter")
            .with_inner_size([1080.0, 720.0])
            .with_min_inner_size([720.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        "saintmeter",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
