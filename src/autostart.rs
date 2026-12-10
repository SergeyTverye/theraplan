//! Управление автозапуском вместе с системой:
//! Windows — раздел реестра HKCU\...\Run, Linux — ~/.config/autostart,
//! macOS — LaunchAgent в ~/Library/LaunchAgents.

#[cfg(target_os = "windows")]
const RUN_VALUE: &str = "Theraplan";

#[cfg(target_os = "macos")]
const APP_ID: &str = "com.theraplan.app";

pub fn set_enabled(enable: bool) -> Result<(), String> {
    if enable {
        add()
    } else {
        remove()
    }
}

#[cfg(target_os = "windows")]
pub fn is_enabled() -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(run) = hkcu.open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        KEY_QUERY_VALUE,
    ) else {
        return false;
    };
    run.get_value::<String, _>(RUN_VALUE).is_ok()
}

#[cfg(target_os = "windows")]
fn add() -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let run = hkcu
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            KEY_SET_VALUE | KEY_QUERY_VALUE,
        )
        .map_err(|e| format!("Не удалось открыть раздел автозапуска: {e}"))?;
    let exe = std::env::current_exe()
        .map_err(|e| format!("Не удалось определить путь к программе: {e}"))?;
    run.set_value(RUN_VALUE, &exe.to_string_lossy().to_string())
        .map_err(|e| format!("Не удалось включить автозапуск: {e}"))
}

#[cfg(target_os = "windows")]
fn remove() -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let run = hkcu
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            KEY_SET_VALUE | KEY_QUERY_VALUE,
        )
        .map_err(|e| format!("Не удалось открыть раздел автозапуска: {e}"))?;
    match run.delete_value(RUN_VALUE) {
        Ok(()) => Ok(()),
        Err(ref e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Не удалось отключить автозапуск: {e}")),
    }
}

#[cfg(target_os = "linux")]
fn entry_path() -> Option<std::path::PathBuf> {
    dirs::home_dir().map(|h| h.join(".config/autostart/theraplan.desktop"))
}

#[cfg(target_os = "linux")]
fn exe_path() -> Result<String, String> {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|e| format!("Не удалось определить путь к программе: {e}"))
}

#[cfg(target_os = "linux")]
fn add() -> Result<(), String> {
    let Some(path) = entry_path() else {
        return Err("Не найден домашний каталог".to_owned());
    };
    let dir = path.parent().unwrap_or(&path);
    std::fs::create_dir_all(dir).map_err(|e| format!("Не удалось создать папку автозапуска: {e}"))?;
    std::fs::write(
        &path,
        format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Theraplan\n\
             Comment=Расписание сессий для психолога\n\
             Exec={}\n\
             X-GNOME-Autostart-enabled=true\n",
            exe_path()?
        ),
    )
    .map_err(|e| format!("Не удалось включить автозапуск: {e}"))
}

#[cfg(target_os = "linux")]
fn remove() -> Result<(), String> {
    let Some(path) = entry_path() else {
        return Err("Не найден домашний каталог".to_owned());
    };
    if path.exists() {
        std::fs::remove_file(&path)
            .map_err(|e| format!("Не удалось отключить автозапуск: {e}"))
    } else {
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub fn is_enabled() -> bool {
    entry_path().map(|p| p.exists()).unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn agent_path() -> Option<std::path::PathBuf> {
    dirs::home_dir().map(|h| {
        h.join("Library/LaunchAgents")
            .join(format!("{APP_ID}.plist"))
    })
}

#[cfg(target_os = "macos")]
fn exe_path() -> Result<String, String> {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|e| format!("Не удалось определить путь к программе: {e}"))
}

#[cfg(target_os = "macos")]
fn add() -> Result<(), String> {
    let Some(path) = agent_path() else {
        return Err("Не найден домашний каталог".to_owned());
    };
    std::fs::create_dir_all(path.parent().unwrap_or(&path))
        .map_err(|e| format!("Не удалось создать папку автозапуска: {e}"))?;
    std::fs::write(
        &path,
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
             \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n<dict>\n\
             \x20 <key>Label</key><string>{APP_ID}</string>\n\
             \x20 <key>ProgramArguments</key><array><string>{}</string></array>\n\
             \x20 <key>RunAtLoad</key><true/>\n\
             </dict>\n</plist>\n",
            exe_path()?
        ),
    )
    .map_err(|e| format!("Не удалось включить автозапуск: {e}"))
}

#[cfg(target_os = "macos")]
fn remove() -> Result<(), String> {
    let Some(path) = agent_path() else {
        return Err("Не найден домашний каталог".to_owned());
    };
    if path.exists() {
        std::fs::remove_file(&path)
            .map_err(|e| format!("Не удалось отключить автозапуск: {e}"))
    } else {
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub fn is_enabled() -> bool {
    agent_path().map(|p| p.exists()).unwrap_or(false)
}
