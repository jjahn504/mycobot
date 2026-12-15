#![windows_subsystem = "windows"]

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
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(MotionApp::new(cc)))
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
