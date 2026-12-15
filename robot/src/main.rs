#![windows_subsystem = "windows"]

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
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(RobotApp::new(cc)))
        }),
    )
}

fn setup_fonts(ctx: &egui::Context) {
    let font_path = "C:/Windows/Fonts/malgun.ttf";
    let Ok(font_data) = std::fs::read(font_path) else {
        return;
    };

    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "malgun".to_owned(),
        std::sync::Arc::new(egui::FontData::from_owned(font_data)),
    );

    fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap()
        .insert(0, "malgun".to_owned());
    fonts
        .families
        .get_mut(&egui::FontFamily::Monospace)
        .unwrap()
        .push("malgun".to_owned());

    ctx.set_fonts(fonts);
}
