use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};

/// Стандартные варианты длительности сессии, минут.
pub const DURATIONS: &[u32] = &[30, 45, 50, 60, 75, 90, 120];

/// Варианты времени напоминания, минут до начала.
pub const REMINDER_OPTIONS: &[u32] = &[5, 15, 30, 60];

/// Вариант повторения серии встреч.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatKind {
    Weekly,
    Biweekly,
    Monthly,
}

impl RepeatKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Weekly => "каждую неделю",
            Self::Biweekly => "каждые 2 недели",
            Self::Monthly => "каждый месяц",
        }
    }
    pub fn all() -> [RepeatKind; 3] {
        [RepeatKind::Weekly, RepeatKind::Biweekly, RepeatKind::Monthly]
    }
}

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
    /// Идентификатор серии повторяющихся встреч (None — обычная запись).
    #[serde(default)]
    pub series: Option<u64>,
    /// Правило повторения серии (для пометки в списке).
    #[serde(default)]
    pub repeat: Option<RepeatKind>,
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

/// Тип события профессионального развития.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    Training,
    Intervision,
    Supervision,
}

impl ActivityKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Training => "Обучение",
            Self::Intervision => "Интервизия",
            Self::Supervision => "Супервизия",
        }
    }
    pub fn all() -> [ActivityKind; 3] {
        [ActivityKind::Training, ActivityKind::Intervision, ActivityKind::Supervision]
    }
}

/// Стандартные варианты длительности события развития, минут.
pub const ACTIVITY_DURATIONS: &[u32] = &[45, 60, 90, 120, 180, 240, 480];

/// Событие профессионального развития: обучение, интервизия или супервизия.
/// Может иметь время и длительность (тогда видно в сетке календаря и в дне),
/// а также стоимость — трату на это событие (курс, взнос, гонорар ведущему).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Activity {
    pub id: u64,
    pub date: NaiveDate,
    /// Время начала, если указано (None — событие на весь день).
    #[serde(default)]
    pub start: Option<NaiveTime>,
    #[serde(default)]
    pub duration_min: Option<u32>,
    pub kind: ActivityKind,
    pub title: String,
    #[serde(default)]
    pub cost: Option<f64>,
    #[serde(default)]
    pub paid: bool,
    #[serde(default)]
    pub note: String,
    /// Идентификатор серии повторяющихся событий (None — обычная запись).
    #[serde(default)]
    pub series: Option<u64>,
    /// Правило повторения серии (для пометки в списке).
    #[serde(default)]
    pub repeat: Option<RepeatKind>,
    #[serde(default = "default_reminder")]
    pub reminder_min: u32,
    #[serde(default)]
    pub reminder_sent: bool,
}

impl Activity {
    /// Время окончания, если задано время начала.
    pub fn end_time(&self) -> Option<NaiveTime> {
        self.start.map(|s| {
            s + chrono::Duration::minutes(self.duration_min.unwrap_or(0).min(24 * 60) as i64)
        })
    }

    /// Локальное время начала события, если время задано.
    pub fn start_local(&self) -> Option<DateTime<Local>> {
        let start = self.start?;
        let naive = self.date.and_time(start);
        Local.from_local_datetime(&naive).single()
    }
}

/// Черновик формы добавления/редактирования события развития.
#[derive(Clone)]
pub struct ActivityDraft {
    pub editing_id: Option<u64>,
    pub kind: ActivityKind,
    pub title: String,
    pub date: NaiveDate,
    /// Показывать ли время начала (иначе — событие на весь день).
    pub with_time: bool,
    pub time_str: String,
    pub duration_min: u32,
    pub cost_str: String,
    pub paid: bool,
    pub note: String,
    /// Напоминание: минут до начала (для событий с указанным временем).
    pub reminder_min: u32,
    /// Вариант повторения новых событий (None — не повторять).
    pub repeat: Option<RepeatKind>,
    /// Дата, до которой создаются повторяющиеся события.
    pub repeat_until: NaiveDate,
    /// Подсказка формы: редактируемое событие входит в серию из N записей.
    pub series_hint: Option<usize>,
}

impl ActivityDraft {
    pub fn new(date: NaiveDate, reminder_min: u32) -> Self {
        Self {
            editing_id: None,
            kind: ActivityKind::Training,
            title: String::new(),
            date,
            with_time: false,
            time_str: "18:00".to_owned(),
            duration_min: 90,
            cost_str: String::new(),
            paid: false,
            note: String::new(),
            reminder_min,
            repeat: None,
            repeat_until: date + chrono::Duration::days(90),
            series_hint: None,
        }
    }

    pub fn from_activity(a: &Activity) -> Self {
        Self {
            editing_id: Some(a.id),
            kind: a.kind,
            title: a.title.clone(),
            date: a.date,
            with_time: a.start.is_some(),
            time_str: a
                .start
                .map(|t| t.format("%H:%M").to_string())
                .unwrap_or_default(),
            duration_min: a.duration_min.unwrap_or(90),
            cost_str: a.cost.map(|f| trim_fee(f)).unwrap_or_default(),
            paid: a.paid,
            note: a.note.clone(),
            reminder_min: a.reminder_min,
            repeat: None,
            repeat_until: a.date + chrono::Duration::days(90),
            series_hint: None,
        }
    }

    pub fn title(&self) -> &'static str {
        if self.editing_id.is_some() {
            "Редактировать событие"
        } else {
            "Новое событие развития"
        }
    }

    pub fn build(&self, id: u64) -> Result<Activity, String> {
        self.build_for(id, self.date, None, None)
    }

    /// Собрать событие на конкретную дату (для серий повторяющихся событий).
    pub fn build_for(
        &self,
        id: u64,
        date: NaiveDate,
        series: Option<u64>,
        repeat: Option<RepeatKind>,
    ) -> Result<Activity, String> {
        let title = self.title.trim().to_string();
        if title.is_empty() {
            return Err("Укажите название".to_owned());
        }
        let start = if self.with_time {
            Some(
                NaiveTime::parse_from_str(self.time_str.trim(), "%H:%M")
                    .map_err(|_| "Время должно быть в формате ЧЧ:ММ, например 18:00".to_owned())?,
            )
        } else {
            None
        };
        let cost = if self.cost_str.trim().is_empty() {
            None
        } else {
            Some(
                self.cost_str
                    .trim()
                    .replace(',', ".")
                    .parse::<f64>()
                    .map_err(|_| "Стоимость должна быть числом".to_owned())?,
            )
        };
        Ok(Activity {
            id,
            date,
            start,
            duration_min: if self.with_time { Some(self.duration_min) } else { None },
            kind: self.kind,
            title,
            cost,
            paid: self.paid,
            note: self.note.trim().to_string(),
            series,
            repeat,
            reminder_min: self.reminder_min,
            reminder_sent: false,
        })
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
    /// Вариант повторения новых встреч (None — не повторять).
    pub repeat: Option<RepeatKind>,
    /// Дата, до которой создаются повторяющиеся встречи.
    pub repeat_until: NaiveDate,
    /// Подсказка формы: редактируемая запись входит в серию из N встреч.
    pub series_hint: Option<usize>,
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
            repeat: None,
            repeat_until: date + chrono::Duration::days(90),
            series_hint: None,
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
            repeat: None,
            repeat_until: s.date + chrono::Duration::days(90),
            series_hint: None,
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
        self.build_for(id, self.date, None, None)
    }

    /// Собрать запись на конкретную дату (для серий повторяющихся встреч).
    pub fn build_for(
        &self,
        id: u64,
        date: NaiveDate,
        series: Option<u64>,
        repeat: Option<RepeatKind>,
    ) -> Result<Session, String> {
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
            date,
            start,
            duration_min: self.duration_min,
            client,
            kind: self.kind,
            series,
            repeat,
            fee,
            paid: self.paid,
            note: self.note.trim().to_string(),
            reminder_min: self.reminder_min,
            reminder_sent: false,
        })
    }
}

/// Максимум встреч в одной серии — защита от случайной даты «до» в далёком будущем.
pub const MAX_SERIES_LEN: usize = 260;

/// Последний день месяца.
fn days_in_month(y: i32, m: u32) -> u32 {
    let first = NaiveDate::from_ymd_opt(y, m, 1).unwrap();
    let first_next = if m == 12 {
        NaiveDate::from_ymd_opt(y + 1, 1, 1).unwrap()
    } else {
        NaiveDate::from_ymd_opt(y, m + 1, 1).unwrap()
    };
    (first_next - first).num_days() as u32
}

/// Даты серии повторяющихся встреч: от даты черновика до repeat_until включительно.
/// Шаг 7/14 дней сохраняет день недели; месячный шаг держит исходное число месяца
/// (31-е в коротком месяце превращается в последний день этого месяца).
pub fn repeat_dates(d: &Draft) -> Vec<NaiveDate> {
    repeat_dates_from(d.date, d.repeat_until, d.repeat)
}

/// Даты серии повторяющихся событий: от date до until включительно с заданным шагом.
pub fn repeat_dates_from(
    date: NaiveDate,
    until: NaiveDate,
    kind: Option<RepeatKind>,
) -> Vec<NaiveDate> {
    let Some(kind) = kind else { return vec![date] };
    let anchor_day = date.day();
    let mut dates = vec![date];
    let mut cur = date;
    while dates.len() < MAX_SERIES_LEN {
        cur = match kind {
            RepeatKind::Weekly => cur + chrono::Duration::days(7),
            RepeatKind::Biweekly => cur + chrono::Duration::days(14),
            RepeatKind::Monthly => {
                let (mut y, mut m) = (cur.year(), cur.month());
                m += 1;
                if m > 12 {
                    m = 1;
                    y += 1;
                }
                match NaiveDate::from_ymd_opt(y, m, anchor_day.min(days_in_month(y, m))) {
                    Some(nd) => nd,
                    None => break,
                }
            }
        };
        if cur > until {
            break;
        }
        dates.push(cur);
    }
    dates
}

/// Применить правку встречи к записи серии.
///
/// `new` — новая версия записи из формы редактирования, `is_target` — это та запись,
/// которую редактировали. Правила:
/// - имя клиента и формат (онлайн/очно) обновляются у всех записей серии, включая прошлые;
/// - время начала, длительность, напоминание обновляются только у текущих
///   и будущих встреч — исторические остаются как прошли;
/// - стоимость обновляется только у текущих и будущих НЕоплаченных встреч:
///   у уже оплаченных цена не меняется (её можно изменить отдельно — «только эта встреча»);
/// - заметка и дата меняются только у редактируемой записи;
/// - отметка «оплачено» не затрагивается;
/// - при смене времени начала напоминание переактивируется: флаг отправленного
///   напоминания сбрасывается, чтобы напоминание пришло по новому времени.
pub fn apply_series_edit(s: &mut Session, new: &Session, is_target: bool, today: NaiveDate) {
    s.client = new.client.clone();
    s.kind = new.kind;
    if s.date >= today {
        if s.start != new.start {
            s.reminder_sent = false;
        }
        s.start = new.start;
        s.duration_min = new.duration_min;
        if !s.paid {
            s.fee = new.fee;
        }
        s.reminder_min = new.reminder_min;
    }
    if is_target {
        s.note = new.note.clone();
        s.date = new.date;
    }
}

/// Применить правку события к записи серии повторяющихся событий развития.
///
/// `new` — новая версия события из формы редактирования, `is_target` — это та запись,
/// которую редактировали. Правила (как у встреч с клиентами):
/// - название и тип события обновляются у всех записей серии, включая прошлые;
/// - время начала, длительность и напоминание обновляются только у текущих
///   и будущих записей — исторические остаются как прошли;
/// - стоимость обновляется только у текущих и будущих НЕоплаченных записей:
///   у уже оплаченных цена не меняется (её можно изменить отдельно — «только это событие»);
/// - заметка и дата меняются только у редактируемой записи;
/// - отметка «оплачено» не затрагивается;
/// - при смене времени начала напоминание переактивируется: флаг отправленного
///   напоминания сбрасывается, чтобы напоминание пришло по новому времени.
pub fn apply_activity_series_edit(a: &mut Activity, new: &Activity, is_target: bool, today: NaiveDate) {
    a.title = new.title.clone();
    a.kind = new.kind;
    if a.date >= today {
        if a.start != new.start {
            a.reminder_sent = false;
        }
        a.start = new.start;
        a.duration_min = new.duration_min;
        if !a.paid {
            a.cost = new.cost;
        }
        a.reminder_min = new.reminder_min;
    }
    if is_target {
        a.note = new.note.clone();
        a.date = new.date;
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

    fn mk_with_time(id: u64, start: NaiveTime, cost: f64) -> Activity {
        let date = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let mut d = ActivityDraft::new(date, 30);
        d.title = "Интервизия".to_owned();
        d.with_time = true;
        d.time_str = start.format("%H:%M").to_string();
        d.cost_str = format!("{cost}");
        d.build_for(id, date, Some(5), Some(RepeatKind::Weekly)).unwrap()
    }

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
    fn weekly_series_keeps_weekday() {
        let mut d = draft_with("10:00", "", "Анна");
        d.repeat = Some(RepeatKind::Weekly);
        d.repeat_until = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        let dates = repeat_dates(&d);
        assert_eq!(dates.len(), 3);
        let wd = dates[0].weekday();
        assert!(dates.iter().all(|x| x.weekday() == wd));
    }

    #[test]
    fn biweekly_series_steps_two_weeks() {
        let mut d = draft_with("10:00", "", "Анна");
        d.repeat = Some(RepeatKind::Biweekly);
        d.repeat_until = NaiveDate::from_ymd_opt(2027, 1, 7).unwrap();
        let dates = repeat_dates(&d);
        assert_eq!(dates[1] - dates[0], chrono::Duration::days(14));
        assert_eq!(dates[2] - dates[1], chrono::Duration::days(14));
    }

    #[test]
    fn monthly_series_clamps_to_short_months() {
        let mut d = draft_with("10:00", "", "Анна");
        d.date = NaiveDate::from_ymd_opt(2027, 1, 31).unwrap();
        d.repeat = Some(RepeatKind::Monthly);
        d.repeat_until = NaiveDate::from_ymd_opt(2027, 4, 30).unwrap();
        let dates = repeat_dates(&d);
        assert_eq!(
            dates,
            vec![
                NaiveDate::from_ymd_opt(2027, 1, 31).unwrap(),
                NaiveDate::from_ymd_opt(2027, 2, 28).unwrap(),
                NaiveDate::from_ymd_opt(2027, 3, 31).unwrap(),
                NaiveDate::from_ymd_opt(2027, 4, 30).unwrap(),
            ]
        );
    }

    fn sess(id: u64, date: NaiveDate, start_h: u32) -> Session {
        let mut s = draft_with("10:00", "1500", "Анна").build(id).unwrap();
        s.date = date;
        s.start = NaiveTime::from_hms_opt(start_h, 0, 0).unwrap();
        s
    }

    #[test]
    fn series_edit_updates_client_and_kind_everywhere() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let past = sess(1, NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(), 10);
        let fut = sess(2, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), 10);
        let mut new = sess(2, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), 10);
        new.client = "Анна П.".to_owned();
        new.kind = SessionKind::Offline;
        new.note = "перенос".to_owned();

        let mut p = past.clone();
        apply_series_edit(&mut p, &new, false, today);
        assert_eq!(p.client, "Анна П.");
        assert_eq!(p.kind, SessionKind::Offline);
        assert_eq!(p.start, past.start);
        assert_eq!(p.fee, past.fee);
        assert_eq!(p.note, "");

        let mut f = fut.clone();
        apply_series_edit(&mut f, &new, false, today);
        assert_eq!(f.client, "Анна П.");
        assert_eq!(f.kind, SessionKind::Offline);
        assert_eq!(f.start, new.start);
        assert_eq!(f.fee, new.fee);
        assert_eq!(f.note, "");
    }

    #[test]
    fn series_edit_moves_note_and_date_only_for_target() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let fut = sess(2, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), 10);
        let mut new = sess(2, NaiveDate::from_ymd_opt(2026, 12, 23).unwrap(), 11);
        new.note = "тема: границы".to_owned();

        let mut target = fut.clone();
        apply_series_edit(&mut target, &new, true, today);
        assert_eq!(target.date, new.date);
        assert_eq!(target.note, new.note);

        let mut other = fut.clone();
        apply_series_edit(&mut other, &new, false, today);
        assert_eq!(other.date, fut.date);
        assert_eq!(other.note, "");
    }

    #[test]
    fn series_edit_keeps_paid_and_reminder_state() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let mut fut = sess(2, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), 10);
        fut.paid = true;
        fut.reminder_sent = true;
        let new = sess(2, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), 10);

        let mut s = fut.clone();
        apply_series_edit(&mut s, &new, true, today);
        assert!(s.paid);
        assert!(s.reminder_sent);
        assert_eq!(s.reminder_min, new.reminder_min);
    }

    #[test]
    fn activity_build_validates() {
        let mut d = ActivityDraft::new(NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(), 30);
        assert!(d.build(1).is_err()); // нет названия
        d.title = "Курс КПТ".to_owned();
        let a = d.build(1).unwrap();
        assert!(a.start.is_none());
        assert!(a.duration_min.is_none());
        d.with_time = true;
        d.time_str = "bad".to_owned();
        assert!(d.build(1).is_err());
        d.time_str = "18:30".to_owned();
        d.cost_str = "5 000".to_owned();
        assert!(d.build(1).is_err());
        d.cost_str = "5000".to_owned();
        let a = d.build(2).unwrap();
        assert_eq!(a.start, Some(NaiveTime::from_hms_opt(18, 30, 0).unwrap()));
        assert_eq!(a.duration_min, Some(90));
        assert_eq!(a.cost, Some(5000.0));
    }

    #[test]
    fn activity_json_roundtrip_keeps_defaults() {
        let mut d = ActivityDraft::new(NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(), 30);
        d.title = "Интервизия".to_owned();
        d.kind = ActivityKind::Intervision;
        let a = d.build(7).unwrap();
        let json = serde_json::to_string(&a).unwrap();
        let back: Activity = serde_json::from_str(&json).unwrap();
        assert_eq!(back.kind, ActivityKind::Intervision);
        assert!(back.start.is_none());
        assert!(!back.paid);
        assert_eq!(back.note, "");
        assert_eq!(back.reminder_min, 30);
        assert!(!back.reminder_sent);
    }

    #[test]
    fn activity_start_local_needs_time() {
        let mut d = ActivityDraft::new(NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(), 30);
        d.title = "Супервизия".to_owned();
        assert!(d.build(1).unwrap().start_local().is_none());
        d.with_time = true;
        assert!(d.build(1).unwrap().start_local().is_some());
    }

    #[test]
    fn series_edit_resets_reminder_on_time_change() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let fut = sess(2, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), 10);
        let new = sess(2, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), 15);
        // Время напоминания уже было отправлено до переноса.
        let mut past_state = fut.clone();
        past_state.reminder_sent = true;

        let mut s = past_state.clone();
        apply_series_edit(&mut s, &new, false, today);
        assert!(!s.reminder_sent, "напоминание должно сработать заново после переноса");
        assert_eq!(s.start, new.start);
    }

    #[test]
    fn series_edit_keeps_sent_when_time_unchanged() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let fut = sess(2, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), 10);
        let mut fut = fut;
        fut.reminder_sent = true;
        let new = sess(2, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), 10);

        let mut s = fut.clone();
        apply_series_edit(&mut s, &new, false, today);
        assert!(s.reminder_sent, "без переноса времени напоминание не должно повторяться");
    }

    #[test]
    fn series_edit_preserves_fee_of_paid_sessions() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let mut paid_fut = sess(2, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), 10);
        paid_fut.paid = true;
        paid_fut.fee = Some(1500.0);
        let mut new = sess(2, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), 10);
        new.fee = Some(2000.0);

        let mut s = paid_fut.clone();
        apply_series_edit(&mut s, &new, false, today);
        assert_eq!(s.fee, Some(1500.0), "цена оплаченной встречи не меняется");

        let mut unpaid = sess(3, NaiveDate::from_ymd_opt(2026, 12, 28).unwrap(), 10);
        unpaid.fee = Some(1500.0);
        let mut s2 = unpaid.clone();
        apply_series_edit(&mut s2, &new, false, today);
        assert_eq!(s2.fee, Some(2000.0), "цена неоплаченной встречи обновляется");
    }

    #[test]
    fn activity_series_edit_resets_reminder_and_keeps_paid_cost() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let mk = |id: u64| mk_with_time(id, NaiveTime::from_hms_opt(18, 0, 0).unwrap(), 1000.0);
        let paid = mk(1);
        let mut paid = paid;
        paid.paid = true;
        paid.reminder_sent = true;
        let new = mk_with_time(1, NaiveTime::from_hms_opt(18, 0, 0).unwrap(), 1500.0);

        // Оплаченное событие: стоимость сохраняется.
        let mut a = paid.clone();
        apply_activity_series_edit(&mut a, &new, false, today);
        assert_eq!(a.cost, Some(1000.0), "цена оплаченного события не меняется");
        assert!(a.paid);

        // Неоплаченное: стоимость обновляется, напоминание сбрасывается (время изменилось).
        let mut moved = mk(2);
        moved.paid = false;
        moved.cost = Some(1000.0);
        moved.reminder_sent = true;
        let new2 = mk_with_time(2, NaiveTime::from_hms_opt(19, 0, 0).unwrap(), 1500.0);
        let mut a2 = moved.clone();
        apply_activity_series_edit(&mut a2, &new2, false, today);
        assert_eq!(a2.cost, Some(1500.0));
        assert!(!a2.reminder_sent);
    }

    #[test]
    fn activity_repeat_dates_from_steps() {
        let d0 = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
        let until = NaiveDate::from_ymd_opt(2027, 1, 7).unwrap();
        let dates = repeat_dates_from(d0, until, Some(RepeatKind::Biweekly));
        assert_eq!(dates.len(), 3);
        assert!(dates.windows(2).all(|w| w[1] - w[0] == chrono::Duration::days(14)));
        assert_eq!(repeat_dates_from(d0, until, None), vec![d0]);
    }

    #[test]
    fn activity_series_edit_updates_title_and_kind_everywhere() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let mk = |id: u64, date: NaiveDate| {
            let mut d = ActivityDraft::new(date, 30);
            d.title = "Интервизия".to_owned();
            d.kind = ActivityKind::Intervision;
            d.with_time = true;
            d.time_str = "18:00".to_owned();
            d.cost_str = "1000".to_owned();
            d.build_for(id, date, Some(9), Some(RepeatKind::Weekly)).unwrap()
        };
        let past = mk(1, NaiveDate::from_ymd_opt(2026, 12, 7).unwrap());
        let fut = mk(2, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap());
        let mut new = mk(2, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap());
        new.title = "Группа интервизии".to_owned();
        new.kind = ActivityKind::Supervision;
        new.note = "тема: работа с родителями".to_owned();

        let mut p = past.clone();
        apply_activity_series_edit(&mut p, &new, false, today);
        assert_eq!(p.title, "Группа интервизии");
        assert_eq!(p.kind, ActivityKind::Supervision);
        assert_eq!(p.start, past.start);
        assert_eq!(p.cost, past.cost);
        assert_eq!(p.note, "");

        let mut f = fut.clone();
        apply_activity_series_edit(&mut f, &new, false, today);
        assert_eq!(f.title, "Группа интервизии");
        assert_eq!(f.start, new.start);
        assert_eq!(f.cost, new.cost);
        assert_eq!(f.note, "");
    }

    #[test]
    fn activity_series_edit_keeps_paid_and_reminder_state() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let date = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let mut d = ActivityDraft::new(date, 30);
        d.title = "Супервизия".to_owned();
        d.with_time = true;
        let mut fut = d.build_for(2, date, Some(5), Some(RepeatKind::Weekly)).unwrap();
        fut.paid = true;
        fut.reminder_sent = true;
        let new = d.build_for(2, date, Some(5), Some(RepeatKind::Weekly)).unwrap();

        let mut s = fut.clone();
        apply_activity_series_edit(&mut s, &new, true, today);
        assert!(s.paid);
        assert!(s.reminder_sent);
        assert_eq!(s.reminder_min, new.reminder_min);
    }

    #[test]
    fn activity_json_without_series_loads() {
        // Старый activities.json до v1.6.0 не содержит полей серии — должен загрузиться.
        let json = r#"{"id":3,"date":"2026-12-10","kind":"intervision","title":"Интервизия"}"#;
        let a: Activity = serde_json::from_str(json).unwrap();
        assert_eq!(a.series, None);
        assert_eq!(a.repeat, None);
        assert_eq!(a.reminder_min, 30);
        assert_eq!(a.start, None);
        assert!(!a.paid);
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
