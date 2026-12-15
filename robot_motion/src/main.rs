mod app;
mod error;
mod motions;
mod protocol;
mod robot;

use app::MotionApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MyCobot Motion")
            .with_inner_size([520.0, 480.0]),
        ..Default::default()
    };

    eframe::run_native(
        "MyCobot Motion",
        options,
        Box::new(|cc| Ok(Box::new(MotionApp::new(cc)))),
    )
}
