use crossbeam_channel::{Receiver, Sender, unbounded};
use eframe::egui;

/// Команда из треда трея к приложению и главному циклу.
pub enum TrayCmd {
    Show,
    Quit,
}

/// Сообщение окна треду трея.
pub enum TrayMsg {
    /// Окно живо: тред получает свежий контекст egui и (на Windows) hwnd.
    WindowUp { ctx: egui::Context, hwnd: Option<isize> },
    /// Окно закрыто — хендлы больше не действительны.
    WindowGone,
}

/// Значок трея живёт вне окна: окно можно закрывать и открывать заново,
/// а иконка и тред событий сохраняются между пересозданиями окна.
pub struct TrayHandle {
    #[cfg(feature = "tray")]
    _tray: tray_icon::TrayIcon,
    #[cfg(feature = "tray")]
    _thread: std::thread::JoinHandle<()>,
}

#[cfg(feature = "tray")]
pub fn create() -> Option<(TrayHandle, Receiver<TrayCmd>, Sender<TrayCmd>, Sender<TrayMsg>)> {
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

    let (cmd_tx, cmd_rx) = unbounded::<TrayCmd>();
    let (msg_tx, msg_rx) = unbounded::<TrayMsg>();
    let menu_rx = tray_icon::menu::MenuEvent::receiver().clone();
    let icon_rx = tray_icon::TrayIconEvent::receiver().clone();
    let cmd_tx_out = cmd_tx.clone();

    let thread = std::thread::Builder::new()
        .name("tray-events".into())
        .spawn(move || {
            let mut state = TrayState { ctx: None, hwnd: None };
            loop {
                // Окно сообщило о себе или закрылось.
                while let Ok(msg) = msg_rx.try_recv() {
                    match msg {
                        TrayMsg::WindowUp { ctx, hwnd } => {
                            state.ctx = Some(ctx);
                            state.hwnd = hwnd;
                        }
                        TrayMsg::WindowGone => {
                            state.ctx = None;
                            state.hwnd = None;
                        }
                    }
                }
                // События меню.
                while let Ok(event) = menu_rx.try_recv() {
                    match event.id.0.as_str() {
                        "show" => {
                            state.wake();
                            let _ = cmd_tx.send(TrayCmd::Show);
                        }
                        "quit" => {
                            let _ = cmd_tx.send(TrayCmd::Quit);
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
                        state.wake();
                        let _ = cmd_tx.send(TrayCmd::Show);
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        })
        .ok()?;

    Some((
        TrayHandle { _tray: tray, _thread: thread },
        cmd_rx,
        cmd_tx_out,
        msg_tx,
    ))
}

#[cfg(feature = "tray")]
struct TrayState {
    ctx: Option<egui::Context>,
    #[allow(dead_code)]
    hwnd: Option<isize>,
}

#[cfg(feature = "tray")]
impl TrayState {
    /// Будит живое окно: на Windows — напрямую через WinAPI, на остальных
    /// платформах — командами egui. Возвращает false, если окна нет:
    /// тогда команда уходит в канал к главному циклу (самокоррекция).
    fn wake(&self) -> bool {
        #[cfg(windows)]
        {
            if let Some(hwnd) = self.hwnd {
                if unsafe { win::IsWindow(hwnd) } != 0 {
                    if unsafe { win::IsIconic(hwnd) } != 0 {
                        unsafe {
                            win::ShowWindow(hwnd, win::SW_RESTORE);
                        }
                    } else if unsafe { win::IsWindowVisible(hwnd) } == 0 {
                        unsafe {
                            win::ShowWindow(hwnd, win::SW_SHOW);
                        }
                    }
                    unsafe {
                        win::SetForegroundWindow(hwnd);
                    }
                    // Инициируем перерисовку, чтобы egui отработал команды.
                    unsafe {
                        win::InvalidateRect(0, std::ptr::null(), 1);
                    }
                    return true;
                }
                // Хендл мёртв: окно закрыто.
                return false;
            }
            // Хендла ещё нет — пробуем через контекст egui.
        }
        if let Some(ctx) = &self.ctx {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.request_repaint();
            return true;
        }
        false
    }
}

// Прямые объявления WinAPI: без новых зависимостей.
#[cfg(windows)]
mod win {
    #[link(name = "user32")]
    extern "system" {
        pub fn IsWindow(hwnd: isize) -> i32;
        pub fn IsIconic(hwnd: isize) -> i32;
        pub fn IsWindowVisible(hwnd: isize) -> i32;
        pub fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        pub fn SetForegroundWindow(hwnd: isize) -> i32;
        pub fn InvalidateRect(hwnd: isize, rect: *const core::ffi::c_void, erase: i32) -> i32;
    }
    pub const SW_RESTORE: i32 = 9;
    pub const SW_SHOW: i32 = 5;
}

// Без фичи `tray` — стаб: иконки нет, main работает с заглушкой каналов.
#[cfg(not(feature = "tray"))]
pub fn create() -> Option<(TrayHandle, Receiver<TrayCmd>, Sender<TrayCmd>, Sender<TrayMsg>)> {
    None
}
