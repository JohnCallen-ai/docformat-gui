#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1380.0, 900.0])
            .with_min_inner_size([1040.0, 700.0])
            .with_title("公文排版助手（Rust 版）"),
        ..Default::default()
    };
    eframe::run_native(
        "公文排版助手",
        options,
        Box::new(|cc| Ok(Box::new(docfmt::app::App::new(cc)))),
    )
}
