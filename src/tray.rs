use crossbeam_channel::Sender;
use eframe::egui;

/// Значок трея живёт на главном потоке: его скрытое окно принадлежит этому
/// потоку, и его сообщения прокачивает цикл winit/eframe. Поэтому меню и клики
/// по значку работают всегда — даже когда окно приложения скрыто.
/// События разбирает отдельный поток: он же будит окно напрямую через WinAPI
/// и завершает приложение по «Выходу».
pub struct TrayHandle {
    #[cfg(feature = "tray")]
    _tray: tray_icon::TrayIcon,
    #[cfg(feature = "tray")]
    _thread: std::thread::JoinHandle<()>,
}

/// Сообщение окна треду трея.
pub enum TrayMsg {
    /// Окно живо: тред получает свежий контекст egui и (на Windows) hwnd.
    WindowUp { ctx: egui::Context, hwnd: Option<isize> },
}

/// Команда треда трея приложению.
pub enum TrayCmd {
    /// Окно показано заново — сбросить флаг «спрятано».
    Show,
    /// Пользователь выбрал «Выход».
    Quit,
}

#[cfg(feature = "tray")]
pub fn create() -> Option<(TrayHandle, crossbeam_channel::Receiver<TrayCmd>, Sender<TrayMsg>)> {
    use crossbeam_channel::unbounded;

    let menu = tray_icon::menu::Menu::new();
    let show_item = tray_icon::menu::MenuItem::with_id("show", "Показать окно", true, None);
    let quit_item = tray_icon::menu::MenuItem::with_id("quit", "Выход", true, None);
    if menu.append_items(&[&show_item, &quit_item]).is_err() {
        return None;
    }

    let (w, h, rgba) = crate::icon::app_icon_rgba(64);
    let icon = tray_icon::Icon::from_rgba(rgba, w, h).ok()?;

    let tray = match tray_icon::TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Theraplan — расписание сессий")
        .with_icon(icon)
        // Левый клик — окно, меню остаётся на правой кнопке.
        .with_menu_on_left_click(false)
        .build()
    {
        Ok(t) => t,
        Err(_) => return None,
    };

    let (cmd_tx, cmd_rx) = unbounded::<TrayCmd>();
    let (msg_tx, msg_rx) = unbounded::<TrayMsg>();
    let menu_rx = tray_icon::menu::MenuEvent::receiver().clone();
    let icon_rx = tray_icon::TrayIconEvent::receiver().clone();

    let thread = match std::thread::Builder::new().name("tray-events".into()).spawn(move || {
        let mut state = TrayState { ctx: None, hwnd: None };
        loop {
            // Окно сообщило о себе.
            while let Ok(up) = msg_rx.try_recv() {
                let TrayMsg::WindowUp { ctx, hwnd } = up;
                state.ctx = Some(ctx);
                state.hwnd = hwnd;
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
                        quit(&state);
                    }
                    _ => {}
                }
            }
            // Клик и двойной клик по самой иконке — тоже показать окно.
            // Реагируем ТОЛЬКО на левую кнопку: правый клик открывает меню,
            // и будить окно в этот момент нельзя — SetForegroundWindow
            // вырывает фокус у всплывающего меню, и оно мгновенно закрывается
            // (баг v1.1.3: меню мелькало на миллисекунду и исчезало).
            while let Ok(ev) = icon_rx.try_recv() {
                let left = match ev {
                    tray_icon::TrayIconEvent::Click { button, .. } => {
                        button == tray_icon::MouseButton::Left
                    }
                    tray_icon::TrayIconEvent::DoubleClick { button, .. } => {
                        button == tray_icon::MouseButton::Left
                    }
                    _ => false,
                };
                if left {
                    state.wake();
                    let _ = cmd_tx.send(TrayCmd::Show);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }) {
        Ok(t) => t,
        Err(_) => return None,
    };

    Some((TrayHandle { _tray: tray, _thread: thread }, cmd_rx, msg_tx))
}

/// Завершение приложения. На Windows окно нужно сначала показать, иначе
/// egui не получит кадр и не обработает закрытие; шлём WM_CLOSE, окно
/// закрывается штатно, main роняет значок и завершает процесс. Если за 1,5 с
/// не вышло (UI-поток завис) — форсируем выход: сессии и настройки
/// сохраняются при каждом изменении, терять нечего.
#[cfg(feature = "tray")]
fn quit(state: &TrayState) {
    #[cfg(windows)]
    {
        if let Some(hwnd) = state.hwnd {
            if unsafe { win::IsWindow(hwnd) } != 0 {
                unsafe {
                    if win::IsIconic(hwnd) != 0 {
                        win::ShowWindow(hwnd, win::SW_RESTORE);
                    } else if win::IsWindowVisible(hwnd) == 0 {
                        win::ShowWindow(hwnd, win::SW_SHOW);
                    }
                    win::InvalidateRect(hwnd, std::ptr::null(), 1);
                    win::PostMessageW(hwnd, win::WM_CLOSE, 0, 0);
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(ctx) = &state.ctx {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(1500));
    std::process::exit(0);
}

#[cfg(feature = "tray")]
struct TrayState {
    ctx: Option<egui::Context>,
    hwnd: Option<isize>,
}

#[cfg(feature = "tray")]
impl TrayState {
    /// Показывает окно: на Windows — напрямую через WinAPI (работает и для
    /// скрытого окна, которому egui не может сам доставить кадр), на остальных
    /// платформах — командами egui.
    fn wake(&self) {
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
                    // Форсируем кадр: без перерисовки команды egui не применяются.
                    unsafe {
                        win::InvalidateRect(hwnd, std::ptr::null(), 1);
                    }
                }
            }
        }
        if let Some(ctx) = &self.ctx {
            // Команды применятся на ближайшем кадре: после ShowWindow он будет.
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.request_repaint();
        }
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
        pub fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    }
    pub const SW_RESTORE: i32 = 9;
    pub const SW_SHOW: i32 = 5;
    pub const WM_CLOSE: u32 = 0x0010;
}

// Без фичи `tray` — стаб: иконки нет, крестик закрывает приложение.
#[cfg(not(feature = "tray"))]
pub fn create() -> Option<(TrayHandle, crossbeam_channel::Receiver<TrayCmd>, Sender<TrayMsg>)> {
    None
}
