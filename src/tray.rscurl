use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use eframe::egui;

/// Значок в трее: меню «Показать окно» / «Выход».
/// События меню опрашиваются в update() приложения.

#[cfg(feature = "tray")]
use std::sync::atomic::Ordering;

#[cfg(feature = "tray")]
pub struct Tray {
    _tray: tray_icon::TrayIcon,
}

#[cfg(feature = "tray")]
pub fn create() -> Option<Tray> {
    let menu = tray_icon::menu::Menu::new();
    let show_item = tray_icon::menu::MenuItem::with_id("show", "Показать окно", true, None);
    let quit_item = tray_icon::menu::MenuItem::with_id("quit", "Выход", true, None);
    if menu.append_items(&[&show_item, &quit_item]).is_err() {
        return None;
    }

    let (w, h, rgba) = crate::icon::app_icon_rgba(64);
    let icon = tray_icon::Icon::from_rgba(rgba, w, h).ok()?;

    let tray = tray_icon::TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Theraplan — расписание сессий")
        .with_icon(icon)
        .with_menu_on_left_click(true)
        .build()
        .ok()?;

    Some(Tray { _tray: tray })
}

#[cfg(feature = "tray")]
impl Tray {
    pub fn poll(&self, ctx: &egui::Context, quit_flag: &Arc<AtomicBool>) {
        while let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
            match event.id.0.as_str() {
                "show" => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                "quit" => quit_flag.store(true, Ordering::SeqCst),
                _ => {}
            }
        }
    }
}

// Без фичи `tray` — стаб, приложение работает в обычном оконном режиме.
#[cfg(not(feature = "tray"))]
pub struct Tray;

#[cfg(not(feature = "tray"))]
pub fn create() -> Option<Tray> {
    None
}

#[cfg(not(feature = "tray"))]
impl Tray {
    pub fn poll(&self, _ctx: &egui::Context, _quit_flag: &Arc<AtomicBool>) {}
}
