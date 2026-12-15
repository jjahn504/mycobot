mod app;
mod error;
mod protocol;
mod robot;

use app::RobotApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MyCobot 280 M5Stack Controller")
            .with_inner_size([720.0, 680.0]),
        ..Default::default()
    };

    eframe::run_native(
        "MyCobot 280",
        options,
        Box::new(|cc| Ok(Box::new(RobotApp::new(cc)))),
    )
}
