use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Local;

use crate::model::{Activity, Session, SoundKind};
use crate::sound;
use crate::storage;

/// Фоновый поток напоминаний: раз в 20 секунд проверяет записи,
/// у которых наступило время напоминания, и отправляет системное уведомление.
pub fn spawn(
    sessions: Arc<Mutex<Vec<Session>>>,
    activities: Arc<Mutex<Vec<Activity>>>,
    notifications_enabled: Arc<Mutex<bool>>,
    sound_kind: Arc<Mutex<SoundKind>>,
) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(20));

        let now = Local::now();
        let mut to_send: Vec<String> = Vec::new();

        {
            let mut guard = match sessions.lock() {
                Ok(g) => g,
                Err(_) => return, // мьютекс отравлен, выходим
            };
            let mut changed = false;
            for s in guard.iter_mut() {
                if s.reminder_sent {
                    continue;
                }
                let Some(start) = s.start_local() else { continue };
                if now >= start {
                    // Окно напоминания упущено — не будим человека задним числом.
                    s.reminder_sent = true;
                    changed = true;
                    continue;
                }
                let remind_at = start - chrono::Duration::minutes(s.reminder_min as i64);
                if now >= remind_at {
                    to_send.push(format!(
                        "{}: {} в {}. Не забудьте подготовиться!",
                        s.client,
                        s.date.format("%d.%m"),
                        s.start.format("%H:%M"),
                    ));
                    s.reminder_sent = true;
                    changed = true;
                }
            }
            if changed {
                storage::save_sessions(&guard);
            }
        }

        // События развития: напоминание только для записей с указанным временем.
        {
            let mut guard = match activities.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            let mut changed = false;
            for a in guard.iter_mut() {
                if a.reminder_sent || a.reminder_min == 0 {
                    continue;
                }
                let Some(start) = a.start_local() else { continue };
                if now >= start {
                    // Окно напоминания упущено — не будим человека задним числом.
                    a.reminder_sent = true;
                    changed = true;
                    continue;
                }
                let remind_at = start - chrono::Duration::minutes(a.reminder_min as i64);
                if now >= remind_at {
                    to_send.push(format!(
                        "{}: {} в {}. Не забудьте подготовиться!",
                        a.title,
                        a.date.format("%d.%m"),
                        a.start.unwrap().format("%H:%M"),
                    ));
                    a.reminder_sent = true;
                    changed = true;
                }
            }
            if changed {
                storage::save_activities(&guard);
            }
        }

        if to_send.is_empty() {
            continue;
        }
        // Звук играет при срабатывании напоминания независимо от уведомлений:
        // «Без звука» отключает его отдельным выбором в настройках.
        let kind = sound_kind.lock().map(|g| *g).unwrap_or(SoundKind::Soft);
        sound::play(kind);

        let enabled = notifications_enabled.lock().map(|g| *g).unwrap_or(true);
        if !enabled {
            continue;
        }
        for msg in to_send {
            #[cfg(feature = "notify")]
            {
                let _ = notify_rust::Notification::new()
                    .summary("Скоро сессия")
                    .body(&msg)
                    .timeout(notify_rust::Timeout::Milliseconds(10000))
                    .show();
            }
            #[cfg(not(feature = "notify"))]
            {
                let _ = msg;
            }
        }
    });
}
