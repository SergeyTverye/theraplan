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

use crossbeam_channel::unbounded;
use eframe::egui;

use tray::TrayCmd;

fn main() -> eframe::Result<()> {
    // Значок трея живёт на главном потоке всё время работы приложения:
    // его сообщения прокачивает цикл winit, поэтому меню и клики работают
    // даже когда окно скрыто. Окно одно на весь срок работы: крестик прячет
    // его в трей, полный выход — из меню значка.
    let (handle, cmd_rx, msg_tx) = match tray::create() {
        Some((handle, cmd_rx, msg_tx)) => (Some(handle), cmd_rx, Some(msg_tx)),
        None => {
            // Трея нет: заглушка. Крестик тогда закрывает приложение.
            let (_tx, cmd_rx) = unbounded::<TrayCmd>();
            (None, cmd_rx, None)
        }
    };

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

    let result = eframe::run_native(
        "theraplan",
        options,
        Box::new(move |cc| {
            style::apply(&cc.egui_ctx);
            Ok(Box::new(app::TheraplanApp::new(cmd_rx, msg_tx)))
        }),
    );

    if let Err(e) = result {
        eprintln!("eframe: {e:?}");
    }

    // Значок трея роняется здесь: drop убирает его из области уведомлений.
    drop(handle);
    Ok(())
}
