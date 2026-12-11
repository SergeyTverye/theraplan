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

use tray::{TrayCmd, TrayMsg};

fn main() -> eframe::Result<()> {
    // Значок трея создаётся один раз и живёт вне окна: после закрытия окна
    // run_native возвращается, а цикл ниже может открыть окно заново.
    let (handle, cmd_rx, cmd_tx, msg_tx) = match tray::create() {
        Some((handle, rx, tx, msg_tx)) => (Some(handle), rx, Some(tx), Some(msg_tx)),
        None => {
            // Трея нет: заглушка. Канал команд остаётся без отправителя,
            // поэтому после первого закрытия окна приложение завершится.
            let (_tx, rx) = unbounded::<TrayCmd>();
            (None, rx, None, None)
        }
    };

    loop {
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

        let app_cmd_rx = cmd_rx.clone();
        let app_cmd_tx = cmd_tx.clone();
        let app_msg_tx = msg_tx.clone();
        let result = eframe::run_native(
            "theraplan",
            options,
            Box::new(move |cc| {
                style::apply(&cc.egui_ctx);
                Ok(Box::new(app::TheraplanApp::new(
                    app_cmd_rx,
                    app_cmd_tx,
                    app_msg_tx,
                )))
            }),
        );

        if let Err(e) = result {
            eprintln!("eframe: {e:?}");
            break;
        }

        match cmd_rx.recv() {
            Ok(TrayCmd::Show) => continue, // открываем окно заново
            Ok(TrayCmd::Quit) | Err(_) => break,
        }
    }

    let _ = handle; // держим иконку трея до выхода из приложения
    Ok(())
}
