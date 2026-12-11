#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autostart;
mod icon;
mod model;
mod reminders;
mod sound;
mod storage;
mod style;
mod tray;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let (w, h, rgba) = icon::app_icon_rgba(128);
    let icon = egui::IconData {
        width: w,
        height: h,
        rgba: rgba.into(),
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Theraplan — расписание сессий")
            .with_inner_size([1100.0, 740.0])
            .with_min_inner_size([880.0, 580.0])
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        "theraplan",
        options,
        Box::new(|cc| {
            style::apply(&cc.egui_ctx);
            Ok(Box::new(app::TheraplanApp::new(cc.egui_ctx.clone())))
        }),
    )
}
