use chrono::{DateTime, Local, NaiveDate, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};

/// Стандартные варианты длительности сессии, минут.
pub const DURATIONS: &[u32] = &[30, 45, 50, 60, 75, 90, 120];

/// Варианты времени напоминания, минут до начала.
pub const REMINDER_OPTIONS: &[u32] = &[5, 15, 30, 60];

fn default_reminder() -> u32 {
    30
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    Online,
    Offline,
}

impl SessionKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Online => "Онлайн",
            Self::Offline => "Очно",
        }
    }
    pub fn all() -> [SessionKind; 2] {
        [SessionKind::Online, SessionKind::Offline]
    }
}

/// Вариант звукового сигнала напоминания.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundKind {
    Off,
    Soft,
    Bell,
}

impl SoundKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Без звука",
            Self::Soft => "Мягкий сигнал",
            Self::Bell => "Звонкий сигнал",
        }
    }
    pub fn all() -> [SoundKind; 3] {
        [SoundKind::Off, SoundKind::Soft, SoundKind::Bell]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub id: u64,
    pub date: NaiveDate,
    pub start: NaiveTime,
    pub duration_min: u32,
    pub client: String,
    pub kind: SessionKind,
    #[serde(default)]
    pub fee: Option<f64>,
    #[serde(default)]
    pub paid: bool,
    #[serde(default)]
    pub note: String,
    #[serde(default = "default_reminder")]
    pub reminder_min: u32,
    #[serde(default)]
    pub reminder_sent: bool,
}

impl Session {
    /// Локальное время начала сессии.
    pub fn start_local(&self) -> Option<DateTime<Local>> {
        let naive = self.date.and_time(self.start);
        Local.from_local_datetime(&naive).single()
    }

    /// Конец сессии (может наступить на следующий день).
    pub fn end_time(&self) -> NaiveTime {
        self.start
            + chrono::Duration::minutes(self.duration_min.min(24 * 60) as i64)
    }

    pub fn end_text(&self) -> String {
        let end = self.end_time();
        let crosses_midnight = end < self.start;
        let prefix = if crosses_midnight { "+1д " } else { "" };
        format!("{}{}", prefix, end.format("%H:%M"))
    }
}

/// Черновик формы добавления/редактирования записи.
#[derive(Clone)]
pub struct Draft {
    pub editing_id: Option<u64>,
    pub client: String,
    pub date: NaiveDate,
    pub time_str: String,
    pub duration_min: u32,
    pub kind: SessionKind,
    pub fee_str: String,
    pub paid: bool,
    pub note: String,
    pub reminder_min: u32,
}

impl Draft {
    pub fn new(date: NaiveDate, reminder_min: u32) -> Self {
        Self {
            editing_id: None,
            client: String::new(),
            date,
            time_str: "10:00".to_owned(),
            duration_min: 60,
            kind: SessionKind::Online,
            fee_str: String::new(),
            paid: false,
            note: String::new(),
            reminder_min,
        }
    }

    pub fn from_session(s: &Session) -> Self {
        Self {
            editing_id: Some(s.id),
            client: s.client.clone(),
            date: s.date,
            time_str: s.start.format("%H:%M").to_string(),
            duration_min: s.duration_min,
            kind: s.kind,
            fee_str: s.fee.map(|f| trim_fee(f)).unwrap_or_default(),
            paid: s.paid,
            note: s.note.clone(),
            reminder_min: s.reminder_min,
        }
    }

    pub fn title(&self) -> &'static str {
        if self.editing_id.is_some() {
            "Редактировать запись"
        } else {
            "Новая запись"
        }
    }

    pub fn build(&self, id: u64) -> Result<Session, String> {
        let client = self.client.trim().to_string();
        if client.is_empty() {
            return Err("Укажите имя клиента".to_owned());
        }
        let start = NaiveTime::parse_from_str(self.time_str.trim(), "%H:%M")
            .map_err(|_| "Время должно быть в формате ЧЧ:ММ, например 14:30".to_owned())?;
        let fee = if self.fee_str.trim().is_empty() {
            None
        } else {
            Some(
                self.fee_str
                    .trim()
                    .replace(',', ".")
                    .parse::<f64>()
                    .map_err(|_| "Стоимость должна быть числом".to_owned())?,
            )
        };
        Ok(Session {
            id,
            date: self.date,
            start,
            duration_min: self.duration_min,
            client,
            kind: self.kind,
            fee,
            paid: self.paid,
            note: self.note.trim().to_string(),
            reminder_min: self.reminder_min,
            reminder_sent: false,
        })
    }
}

fn trim_fee(f: f64) -> String {
    if (f - f.round()).abs() < 0.005 {
        format!("{}", f.round() as i64)
    } else {
        format!("{f:.2}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft_with(time_str: &str, fee_str: &str, client: &str) -> Draft {
        let mut d = Draft::new(NaiveDate::from_ymd_opt(2026, 12, 10).unwrap(), 30);
        d.time_str = time_str.to_owned();
        d.fee_str = fee_str.to_owned();
        d.client = client.to_owned();
        d
    }

    #[test]
    fn parses_time_and_fee() {
        let s = draft_with("14:30", "1500,50", "Анна").build(1).unwrap();
        assert_eq!(s.start, NaiveTime::from_hms_opt(14, 30, 0).unwrap());
        assert_eq!(s.fee, Some(1500.5));
    }

    #[test]
    fn rejects_empty_client() {
        assert!(draft_with("10:00", "", "  ").build(1).is_err());
    }

    #[test]
    fn rejects_bad_time() {
        assert!(draft_with("25:99", "", "Анна").build(1).is_err());
        assert!(draft_with("текам", "", "Анна").build(1).is_err());
    }

    #[test]
    fn empty_fee_is_none() {
        assert_eq!(draft_with("10:00", "", "Анна").build(1).unwrap().fee, None);
    }

    #[test]
    fn session_json_roundtrip_keeps_defaults() {
        let s = draft_with("09:15", "2000", "Борис").build(2).unwrap();
        let json = serde_json::to_string(&s).unwrap();
        let back: Session = serde_json::from_str(&json).unwrap();
        assert_eq!(back.reminder_min, 30);
        assert_eq!(back.date, s.date);
        assert_eq!(back.duration_min, 60);
    }
}  

/// Настройки приложения.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_reminder")]
    pub default_reminder_min: u32,
    #[serde(default = "default_true")]
    pub notifications: bool,
    #[serde(default = "default_sound")]
    pub sound: SoundKind,
    #[serde(default)]
    pub autostart: bool,
}

fn default_true() -> bool {
    true
}

fn default_sound() -> SoundKind {
    SoundKind::Soft
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            default_reminder_min: default_reminder(),
            notifications: true,
            sound: default_sound(),
            autostart: false,
        }
    }
}
