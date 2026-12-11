use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use eframe::egui;

/// Значок в трее: левый клик показывает окно, правый открывает меню
/// («Показать окно» / «Выход»).
///
/// События трея читаются в фоновом потоке: когда окно скрыто,
/// egui не вызывает update(), и опрашивать очередь в update() нельзя —
/// события копились бы и никогда не обрабатывались. Поток держит клон
/// контекста egui и будит event loop при каждом событии, поэтому и меню,
/// и клик по иконке работают и при скрытом окне.

#[cfg(feature = "tray")]
use std::sync::atomic::Ordering;

#[cfg(feature = "tray")]
pub struct Tray {
    _tray: tray_icon::TrayIcon,
    _thread: std::thread::JoinHandle<()>,
}

#[cfg(feature = "tray")]
pub fn create(ctx: egui::Context, quit_flag: Arc<AtomicBool>) -> Option<Tray> {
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
        // Левый клик — окно, меню остаётся на правой кнопке.
        .with_menu_on_left_click(false)
        .build()
        .ok()?;

    let menu_rx = tray_icon::menu::MenuEvent::receiver().clone();
    let icon_rx = tray_icon::TrayIconEvent::receiver().clone();
    let quit_flag = quit_flag.clone();
    let thread = std::thread::Builder::new()
        .name("tray-events".into())
        .spawn(move || loop {
            // События меню.
            while let Ok(event) = menu_rx.try_recv() {
                match event.id.0.as_str() {
                    "show" => show_main_window(&ctx),
                    "quit" => {
                        quit_flag.store(true, Ordering::SeqCst);
                        ctx.request_repaint();
                    }
                    _ => {}
                }
            }
            // Клик и двойной клик по самой иконке — тоже показать окно.
            while let Ok(ev) = icon_rx.try_recv() {
                if matches!(
                    ev,
                    tray_icon::TrayIconEvent::Click { .. }
                        | tray_icon::TrayIconEvent::DoubleClick { .. }
                ) {
                    show_main_window(&ctx);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        })
        .ok()?;

    Some(Tray { _tray: tray, _thread: thread })
}

#[cfg(feature = "tray")]
fn show_main_window(ctx: &egui::Context) {
    // Порядок важен: сначала снять свернутость, потом показать и забрать фокус.
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    // Окно скрыто — egui спит; без будильки команды не выполнятся.
    ctx.request_repaint();
}

// Без фичи `tray` — стаб, приложение работает в обычном оконном режиме.
#[cfg(not(feature = "tray"))]
pub struct Tray;

#[cfg(not(feature = "tray"))]
pub fn create(_ctx: egui::Context, _quit_flag: Arc<AtomicBool>) -> Option<Tray> {
    None
}
