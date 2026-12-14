#![windows_subsystem = "windows"]

mod app;
mod error;
mod protocol;
mod robot;

use app::PresetApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MyCobot 280 — 프리셋 컨트롤러(Made by JJ using rust)")
            .with_inner_size([860.0, 640.0]),
        ..Default::default()
    };

    eframe::run_native(
        "MyCobot Preset",
        options,
        Box::new(|cc| Ok(Box::new(PresetApp::new(cc)))),
    )
}
