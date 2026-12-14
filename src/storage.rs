use std::path::PathBuf;

use crate::model::{Activity, Session, Settings};

/// Путь к файлу данных: <локальный каталог данных>/theraplan/sessions.json
pub fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("theraplan")
}

pub fn data_path() -> PathBuf {
    data_dir().join("sessions.json")
}

fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn load_sessions() -> Vec<Session> {
    std::fs::read(data_path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save_sessions(sessions: &[Session]) {
    let path = data_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("json.tmp");
    if let Ok(bytes) = serde_json::to_vec_pretty(sessions) {
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

pub fn load_settings() -> Settings {
    std::fs::read(settings_path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save_settings(settings: &Settings) {
    let path = settings_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(settings) {
        let _ = std::fs::write(path, bytes);
    }
}

fn activities_path() -> PathBuf {
    data_dir().join("activities.json")
}

pub fn load_activities() -> Vec<Activity> {
    std::fs::read(activities_path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save_activities(activities: &[Activity]) {
    let path = activities_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("json.tmp");
    if let Ok(bytes) = serde_json::to_vec_pretty(activities) {
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Экспорт всех записей в CSV рядом с файлом данных. Возвращает путь или None.
pub fn export_csv(sessions: &[Session]) -> Option<PathBuf> {
    let mut sorted: Vec<&Session> = sessions.iter().collect();
    sorted.sort_by_key(|s| (s.date, s.start));

    let mut out = data_dir();
    std::fs::create_dir_all(&out).ok()?;
    out.push(format!(
        "sessions_{}.csv",
        chrono::Local::now().format("%Y%m%d_%H%M")
    ));

    let mut csv = String::from("Дата;Время;Окончание;Длительность (мин);Клиент;Тип;Стоимость;Оплачено;Заметка\n");
    for s in sorted {
        let fee = s
            .fee
            .map(|f| format!("{f:.2}"))
            .unwrap_or_else(|| "-".to_owned());
        let note = s.note.replace([';', '\n'], ", ");
        csv.push_str(&format!(
            "{};{};{};{};{};{};{};{};{}\n",
            s.date.format("%d.%m.%Y"),
            s.start.format("%H:%M"),
            s.end_text(),
            s.duration_min,
            s.client,
            s.kind.label(),
            fee,
            if s.paid { "да" } else { "нет" },
            note,
        ));
    }
    std::fs::write(&out, csv).ok()?;
    Some(out)
}

/// Открыть папку данных в файловом менеджере.
pub fn open_data_dir() {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let result = if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(&dir).spawn()
    } else if cfg!(target_os = "windows") {
        std::process::Command::new("explorer").arg(&dir).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(&dir).spawn()
    };
    let _ = result;
}

/// Экспорт событий развития в CSV рядом с файлом данных. Возвращает путь или None.
pub fn export_activities_csv(activities: &[Activity]) -> Option<PathBuf> {
    let mut sorted: Vec<&Activity> = activities.iter().collect();
    sorted.sort_by_key(|a| (a.date, a.start));

    let mut out = data_dir();
    std::fs::create_dir_all(&out).ok()?;
    out.push(format!(
        "development_{}.csv",
        chrono::Local::now().format("%Y%m%d_%H%M")
    ));

    let mut csv = String::from(
        "Дата;Время;Длительность (мин);Тип;Название;Стоимость;Оплачено;Заметка\n",
    );
    for a in sorted {
        let time = a
            .start
            .map(|t| t.format("%H:%M").to_string())
            .unwrap_or_else(|| "-".to_owned());
        let duration = a
            .duration_min
            .map(|d| d.to_string())
            .unwrap_or_else(|| "-".to_owned());
        let cost = a
            .cost
            .map(|f| format!("{f:.2}"))
            .unwrap_or_else(|| "-".to_owned());
        let note = a.note.replace([';', '\n'], ", ");
        csv.push_str(&format!(
            "{};{};{};{};{};{};{};{}\n",
            a.date.format("%d.%m.%Y"),
            time,
            duration,
            a.kind.label(),
            a.title,
            cost,
            if a.paid { "да" } else { "нет" },
            note,
        ));
    }
    std::fs::write(&out, csv).ok()?;
    Some(out)
}
