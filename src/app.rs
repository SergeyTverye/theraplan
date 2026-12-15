use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};

use chrono::{Datelike, Local, NaiveDate};
use eframe::egui::{self, pos2, Align, Align2, Color32, Layout, RichText, Rounding, Sense, Ui, Vec2};

use crate::model::{
    repeat_dates, repeat_dates_from, Activity, ActivityDraft, ActivityKind, Draft, RepeatKind,
    Session, SessionKind, Settings, SoundKind, ACTIVITY_DURATIONS, DURATIONS, REMINDER_OPTIONS,
};
use crate::tray::{TrayCmd, TrayMsg};

use crate::autostart;
use crate::reminders;
use crate::sound;
use crate::storage;
use crate::style::*;

const MONTHS: [&str; 12] = [
    "Январь", "Февраль", "Март", "Апрель", "Май", "Июнь",
    "Июль", "Август", "Сентябрь", "Октябрь", "Ноябрь", "Декабрь",
];

const WEEKDAYS: [&str; 7] = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"];

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Calendar,
    Development,
    Overview,
    Settings,
}

enum Action {
    Save,
    Cancel,
    Export,
    OpenDataDir,
    TogglePaid(u64),
    Delete(u64),
    DeleteOne(u64),
    DeleteSeries(u64),
    /// Удалить записи серии начиная с даты (включительно).
    DeleteSeriesFrom(u64, NaiveDate),
    /// Открыть подтверждение «Удалить историю».
    DeleteHistory,
    /// Удалить все записи до сегодняшнего дня.
    DeleteHistoryConfirm,
    Edit(u64),
    NewSession,
    // --- События развития (обучение, интервизия, супервизия) ---
    NewActivity,
    SaveActivity,
    ToggleActivityPaid(u64),
    EditActivity(u64),
    DeleteActivity(u64),
    /// Удалить только одно событие серии развития.
    DeleteActivityOne(u64),
    /// Удалить будущие события серии развития (история остаётся).
    DeleteActivitySeries(u64),
    /// Удалить события серии развития начиная с даты (включительно).
    DeleteActivitySeriesFrom(u64, NaiveDate),
    /// Экспорт событий развития в CSV.
    ExportActivities,
}

/// Правка записи серии: оригинал и новая версия ждут выбора области применения.
#[derive(Clone)]
struct SeriesEdit {
    id: u64,
    series_id: u64,
    orig: Session,
    new: Session,
}

/// Правка события серии развития: оригинал и новая версия ждут выбора области применения.
#[derive(Clone)]
struct ActivitySeriesEdit {
    id: u64,
    series_id: u64,
    orig: Activity,
    new: Activity,
}

pub struct TheraplanApp {
    sessions: Arc<Mutex<Vec<Session>>>,
    /// События профессионального развития: обучения, интервизии, супервизии.
    activities: Arc<Mutex<Vec<Activity>>>,
    notify_enabled: Arc<Mutex<bool>>,
    sound_kind: Arc<Mutex<SoundKind>>,
    settings: Settings,
    tab: Tab,
    view_year: i32,
    view_month: u32,
    selected: NaiveDate,
    draft: Option<Draft>,
    /// Черновик формы события развития.
    draft_activity: Option<ActivityDraft>,
    /// Фильтр списка развития: конкретный тип или все (None).
    act_filter: Option<ActivityKind>,
    cmd_rx: Receiver<TrayCmd>,
    tray_ctl: Option<Sender<TrayMsg>>,
    reported_window: bool,
    hidden: bool,
    quitting: bool,
    toast: Option<(String, Option<Color32>, Instant)>,
    next_id: u64,
    about_open: bool,
    /// Окно выбора при удалении записи из серии: (id записи, id серии).
    delete_prompt: Option<(u64, u64)>,
    /// Окно выбора области правки записи серии.
    series_edit: Option<SeriesEdit>,
    /// Окно выбора при удалении события из серии развития: (id записи, id серии).
    activity_delete_prompt: Option<(u64, u64)>,
    /// Окно выбора области правки события серии развития.
    activity_series_edit: Option<ActivitySeriesEdit>,
    /// Окно подтверждения «Удалить историю».
    history_confirm: bool,
}

/// Общее состояние, живущее дольше окна: сессии, флажки настроек и
/// фоновый поток напоминаний пересоздавать нельзя.
struct Shared {
    sessions: Arc<Mutex<Vec<Session>>>,
    activities: Arc<Mutex<Vec<Activity>>>,
    notify_enabled: Arc<Mutex<bool>>,
    sound_kind: Arc<Mutex<SoundKind>>,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

impl TheraplanApp {
    pub fn new(cmd_rx: Receiver<TrayCmd>, tray_ctl: Option<Sender<TrayMsg>>) -> Self {
        let sessions_v = storage::load_sessions();
        let activities_v = storage::load_activities();
        let next_id = sessions_v
            .iter()
            .map(|s| s.id)
            .chain(activities_v.iter().map(|a| a.id))
            .max()
            .unwrap_or(0)
            + 1;
        let mut settings = storage::load_settings();
        // Синхронизируем флажок автозапуска с реальным состоянием системы:
        // если пункт автозапуска кто-то удалил, отражаем это в настройках.
        let actual = autostart::is_enabled();
        if actual != settings.autostart {
            settings.autostart = actual;
            storage::save_settings(&settings);
        }

        let shared = SHARED.get_or_init(|| {
            let sessions = Arc::new(Mutex::new(sessions_v.clone()));
            let activities = Arc::new(Mutex::new(storage::load_activities()));
            let notify_enabled = Arc::new(Mutex::new(settings.notifications));
            let sound_kind = Arc::new(Mutex::new(settings.sound));
            reminders::spawn(
                sessions.clone(),
                activities.clone(),
                notify_enabled.clone(),
                sound_kind.clone(),
            );
            Shared {
                sessions,
                activities,
                notify_enabled,
                sound_kind,
            }
        });
        // Окно могло закрываться и открываться заново — подтягиваем настройки.
        if let Ok(mut on) = shared.notify_enabled.lock() {
            *on = settings.notifications;
        }
        if let Ok(mut sk) = shared.sound_kind.lock() {
            *sk = settings.sound;
        }

        let today = Local::now().date_naive();
        let app = Self {
            sessions: shared.sessions.clone(),
            activities: shared.activities.clone(),
            notify_enabled: shared.notify_enabled.clone(),
            sound_kind: shared.sound_kind.clone(),
            settings,
            tab: Tab::Calendar,
            view_year: today.year(),
            view_month: today.month(),
            selected: today,
            draft: None,
            draft_activity: None,
            act_filter: None,
            cmd_rx,
            tray_ctl,
            reported_window: false,
            hidden: false,
            quitting: false,
            toast: None,
            next_id,
            about_open: false,
            delete_prompt: None,
            series_edit: None,
            activity_delete_prompt: None,
            activity_series_edit: None,
            history_confirm: false,
        };
        app
    }

    fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), None, Instant::now()));
    }

    fn toast_err(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Some(RED), Instant::now()));
    }

}

impl eframe::App for TheraplanApp {
    #[cfg_attr(not(windows), allow(unused_variables))]
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Однократно сообщаем треду трея, что окно живо.
        if !self.reported_window {
            if let Some(ctl) = &self.tray_ctl {
                #[cfg(windows)]
                {
                    use raw_window_handle::{HasRawWindowHandle, HasWindowHandle, RawWindowHandle};
                    let hwnd = frame
                        .window_handle()
                        .ok()
                        .and_then(|h| h.raw_window_handle().ok())
                        .and_then(|raw| match raw {
                            RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
                            _ => None,
                        });
                    let _ = ctl.send(TrayMsg::WindowUp { ctx: ctx.clone(), hwnd });
                }
                #[cfg(not(windows))]
                {
                    let _ = ctl.send(TrayMsg::WindowUp { ctx: ctx.clone(), hwnd: None });
                }
            }
            self.reported_window = true;
        }

        // Команды трея, пока окно живо.
        while let Ok(cmd) = self.cmd_rx.try_recv() {
            match cmd {
                // Окно показано заново — крестик снова будет прятать его в трей.
                TrayCmd::Show => self.hidden = false,
                TrayCmd::Quit => self.quitting = true,
            }
        }

        // Крестик прячет окно в трей; приложение продолжает работать в фоне
        // (значок трея, напоминания). Полный выход — «Выход» в меню значка.
        if ctx.input(|i| i.viewport().close_requested()) && !self.hidden && !self.quitting {
            self.hidden = true;
            if self.tray_ctl.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }

        if let Some((_, _, at)) = &self.toast {
            if at.elapsed() > Duration::from_secs(4) {
                self.toast = None;
            }
        }

        egui::SidePanel::left("nav")
            .exact_width(210.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(PANEL))
            .show(ctx, |ui| self.ui_nav(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(22.0)))
            .show(ctx, |ui| match self.tab {
                Tab::Calendar => self.ui_calendar(ui),
                Tab::Development => self.ui_development(ui),
                Tab::Overview => self.ui_overview(ui),
                Tab::Settings => self.ui_settings(ui),
            });

        self.draft_window(ctx);
        self.draft_activity_window(ctx);
        self.about_window(ctx);
        self.delete_series_window(ctx);
        self.series_edit_window(ctx);
        self.delete_activity_series_window(ctx);
        self.activity_series_edit_window(ctx);
        self.delete_history_window(ctx);
        self.toast_bar(ctx);
    }
}

impl TheraplanApp {
    fn ui_nav(&mut self, ui: &mut Ui) {
        ui.add_space(20.0);
        ui.add_sized(
            [ui.available_width(), 34.0],
            egui::Label::new(RichText::new("Theraplan").size(24.0).strong().color(TEXT)),
        );
        ui.add_sized(
            [ui.available_width(), 18.0],
            egui::Label::new(RichText::new("расписание сессий").size(12.0).color(MUTED)),
        );
        ui.add_space(26.0);

        let tabs = [
            (Tab::Calendar, "Календарь"),
            (Tab::Development, "Развитие"),
            (Tab::Overview, "Обзор"),
            (Tab::Settings, "Настройки"),
        ];
        for (tab, label) in tabs {
            let selected = self.tab == tab;
            if nav_button(ui, label, selected).clicked() {
                self.tab = tab;
            }
        }

        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            ui.add_space(18.0);
            {
                let acts = self.activities.lock().map(|a| a.len()).unwrap_or(0);
                ui.horizontal(|ui| {
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new(format!("Событий развития: {acts}"))
                            .size(12.0)
                            .color(MUTED),
                    );
                });
                ui.add_space(2.0);
            }
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                let n = self.sessions.lock().map(|s| s.len()).unwrap_or(0);
                let today = Local::now().date_naive();
                let today_n = self
                    .sessions
                    .lock()
                    .map(|s| s.iter().filter(|x| x.date == today).count())
                    .unwrap_or(0);
                ui.label(
                    RichText::new(format!("Записей: {n} · сегодня: {today_n}"))
                        .size(12.0)
                        .color(MUTED),
                );
                // Малозаметный «?» в углу: окно о программе, авторе и лицензии.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(10.0);
                    let resp = ui.add(
                        egui::Button::new(RichText::new("?").size(13.0).color(MUTED))
                            .fill(PANEL)
                            .rounding(Rounding::same(8.0))
                            .min_size(Vec2::new(26.0, 24.0)),
                    );
                    let want_about = resp.clicked();
                    resp.on_hover_text("О Theraplan");
                    if want_about {
                        self.about_open = true;
                    }
                });
            });
        });
    }

    fn ui_calendar(&mut self, ui: &mut Ui) {
        let today = Local::now().date_naive();
        let month_title = format!("{} {}", MONTHS[(self.view_month - 1) as usize], self.view_year);

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(month_title).size(24.0).strong());
                let count = {
                    let g = self.sessions.lock().unwrap();
                    g.iter()
                        .filter(|s| s.date.year() == self.view_year && s.date.month() == self.view_month)
                        .count()
                };
                let sub = if count == 0 {
                    "нет сессий в этом месяце".to_owned()
                } else {
                    format!("сессий в этом месяце: {count}")
                };
                ui.label(RichText::new(sub).size(12.5).color(MUTED));
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut action: Option<Action> = None;
                if primary_button(ui, "+  Записать клиента").clicked() {
                    action = Some(Action::NewSession);
                }
                if small_button(ui, "+ Обучение").clicked() {
                    action = Some(Action::NewActivity);
                }
                if small_button(ui, "Сегодня").clicked() {
                    self.selected = today;
                    self.view_year = today.year();
                    self.view_month = today.month();
                }
                if small_button(ui, "›").clicked() {
                    self.shift_month(1);
                }
                if small_button(ui, "‹").clicked() {
                    self.shift_month(-1);
                }
                if let Some(a) = action {
                    self.apply(a);
                }
            });
        });

        ui.add_space(14.0);

        // Весь месяц сразу: сетка на всю ширину, панель выбранного дня — под ней.
        let first = NaiveDate::from_ymd_opt(self.view_year, self.view_month, 1).unwrap();
        let offset = first.weekday().num_days_from_monday() as usize;
        let days = Self::days_in_month(self.view_year, self.view_month);
        let rows = (offset + days as usize + 6) / 7;

        // Панель дня занимает минимум ~230 точек, остальное уходит сетке.
        let cell_h = ((ui.available_height() - 44.0 - 230.0) / rows as f32 - 5.0).clamp(56.0, 96.0);

        self.ui_month_grid_full(ui, rows, cell_h);
        ui.add_space(12.0);
        self.ui_day_panel(ui);
    }

    /// Количество дней в месяце.
    fn days_in_month(y: i32, m: u32) -> u32 {
        let first = NaiveDate::from_ymd_opt(y, m, 1).unwrap();
        let first_next = if m == 12 {
            NaiveDate::from_ymd_opt(y + 1, 1, 1).unwrap()
        } else {
            NaiveDate::from_ymd_opt(y, m + 1, 1).unwrap()
        };
        (first_next - first).num_days() as u32
    }

    fn shift_month(&mut self, delta: i32) {
        let (mut y, mut m) = (self.view_year, self.view_month as i32);
        m += delta;
        if m < 1 {
            m = 12;
            y -= 1;
        } else if m > 12 {
            m = 1;
            y += 1;
        }
        self.view_year = y;
        self.view_month = m as u32;
    }

    /// Сетка месяца на всю ширину: каждый день — ячейка с числом
    /// и списком записей; «сегодня» и выбранный день выделены.
    fn ui_month_grid_full(&mut self, ui: &mut Ui, rows: usize, cell_h: f32) {
        use std::collections::BTreeMap;

        let today = Local::now().date_naive();
        let (y, m) = (self.view_year, self.view_month);
        let first = NaiveDate::from_ymd_opt(y, m, 1).unwrap();
        let first_next = if m == 12 {
            NaiveDate::from_ymd_opt(y + 1, 1, 1).unwrap()
        } else {
            NaiveDate::from_ymd_opt(y, m + 1, 1).unwrap()
        };
        let days = (first_next - first).num_days() as u32;
        let offset = first.weekday().num_days_from_monday() as usize;

        // Элемент дня: сессия или событие развития (с цветной точкой).
        // Событие без времени попадает в начало дня.
        let mut by_day: BTreeMap<u32, Vec<(chrono::NaiveTime, String, Option<ActivityKind>)>> =
            BTreeMap::new();
        {
            let g = self.sessions.lock().unwrap();
            for s in g.iter() {
                if s.date.year() == y && s.date.month() == m {
                    by_day
                        .entry(s.date.day())
                        .or_default()
                        .push((s.start, s.client.clone(), None));
                }
            }
            let a = self.activities.lock().unwrap();
            for x in a.iter() {
                if x.date.year() == y && x.date.month() == m {
                    let t = x.start.unwrap_or(chrono::NaiveTime::MIN);
                    by_day
                        .entry(x.date.day())
                        .or_default()
                        .push((t, x.title.clone(), Some(x.kind)));
                }
            }
        }
        for (_, v) in by_day.iter_mut() {
            v.sort_by(|p, q| {
                (p.2.is_some(), p.0, p.1.clone()).cmp(&(q.2.is_some(), q.0, q.1.clone()))
            });
        }

        let selected = self.selected;
        let gap = 6.0;
        let cell_w = ((ui.available_width() - 6.0 * gap) / 7.0).max(40.0);
        // Примерная ёмкость ячейки для обрезки имён (11.5px шрифт, ~6.3 px на символ).
        let max_chars = ((cell_w - 42.0) / 6.3).max(3.0) as usize;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for wd in WEEKDAYS {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(cell_w, 18.0), Sense::hover());
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    wd,
                    egui::FontId::proportional(12.5),
                    MUTED,
                );
            }
        });
        ui.add_space(4.0);

        let mut clicked: Option<NaiveDate> = None;
        for row in 0..rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for col in 0..7 {
                    let idx = row * 7 + col;
                    let date = if idx < offset || idx >= offset + days as usize {
                        None
                    } else {
                        Some(first + chrono::Duration::days((idx - offset) as i64))
                    };

                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(cell_w, cell_h), Sense::click());
                    let is_sel = date == Some(selected);
                    let is_today = date == Some(today);
                    let weekend = matches!(col, 5 | 6);

                    let fill = if is_sel {
                        ACCENT
                    } else if is_today {
                        ACCENT_SOFT
                    } else if date.is_none() {
                        OUTSIDE
                    } else if resp.hovered() {
                        SURFACE_HOVER
                    } else {
                        SURFACE
                    };
                    let painter = ui.painter();
                    painter.rect_filled(rect, Rounding::same(9.0), fill);

                    let stroke = if is_sel {
                        egui::Stroke::new(2.0_f32, Color32::WHITE)
                    } else if is_today {
                        egui::Stroke::new(1.5_f32, ACCENT)
                    } else {
                        egui::Stroke::NONE
                    };
                    if stroke.width > 0.0 {
                        painter.rect_stroke(rect, Rounding::same(9.0), stroke);
                    }

                    let Some(date) = date else { continue };
                    let day = date.day();

                    if is_today && !is_sel {
                        // «Сегодня» — подсветка числом в круге на приглушённом фоне.
                        let c = pos2(rect.left() + 15.0, rect.top() + 13.0);
                        painter.circle_filled(c, 10.0, ACCENT);
                        painter.text(
                            c,
                            Align2::CENTER_CENTER,
                            day.to_string(),
                            egui::FontId::proportional(12.0),
                            Color32::WHITE,
                        );
                    } else {
                        painter.text(
                            rect.left_top() + Vec2::new(8.0, 6.0),
                            Align2::LEFT_TOP,
                            day.to_string(),
                            egui::FontId::proportional(13.5),
                            if is_sel {
                                Color32::WHITE
                            } else if weekend {
                                MUTED
                            } else {
                                TEXT
                            },
                        );
                    }

                    if let Some(list) = by_day.get(&day) {
                        let mut yy = rect.top() + 28.0;
                        let mut shown = 0;
                        for (time, label, kind) in list {
                            if yy + 14.0 > rect.bottom() - 6.0 {
                                let rest = list.len() - shown;
                                painter.text(
                                    pos2(rect.left() + 8.0, yy),
                                    Align2::LEFT_TOP,
                                    format!("+{rest} ещё"),
                                    egui::FontId::proportional(10.5),
                                    MUTED,
                                );
                                break;
                            }
                            let (text_x, text) = match kind {
                                Some(k) => {
                                    // Точка в цвет типа события: обучение, интервизия, супервизия.
                                    painter.circle_filled(
                                        pos2(rect.left() + 11.0, yy + 6.0),
                                        2.5,
                                        kind_color(*k),
                                    );
                                    let t = if *time == chrono::NaiveTime::MIN {
                                        truncate_str(label, max_chars)
                                    } else {
                                        format!(
                                            "{} {}",
                                            time.format("%H:%M"),
                                            truncate_str(label, max_chars.saturating_sub(6))
                                        )
                                    };
                                    (rect.left() + 17.0, t)
                                }
                                None => (
                                    rect.left() + 8.0,
                                    format!("{} {}", time.format("%H:%M"), truncate_str(label, max_chars)),
                                ),
                            };
                            painter.text(
                                pos2(text_x, yy),
                                Align2::LEFT_TOP,
                                text,
                                egui::FontId::proportional(11.5),
                                if is_sel {
                                    Color32::WHITE
                                } else {
                                    match kind {
                                        Some(k) => kind_color(*k).gamma_multiply(0.9),
                                        None => TEXT.gamma_multiply(0.85),
                                    }
                                },
                            );
                            yy += 14.0;
                            shown += 1;
                        }
                    }

                    if resp.clicked() {
                        clicked = Some(date);
                    }
                }
            });
            ui.add_space(5.0);
        }

        if let Some(d) = clicked {
            self.selected = d;
        }
    }

    fn ui_day_panel(&mut self, ui: &mut Ui) {
        let today = Local::now().date_naive();
        let selected = self.selected;

        let day_sessions: Vec<Session> = {
            let g = self.sessions.lock().unwrap();
            let mut v: Vec<Session> = g
                .iter()
                .filter(|s| s.date == selected)
                .cloned()
                .collect();
            v.sort_by_key(|s| s.start);
            v
        };
        let day_activities: Vec<Activity> = {
            let a = self.activities.lock().unwrap();
            let mut v: Vec<Activity> = a
                .iter()
                .filter(|x| x.date == selected)
                .cloned()
                .collect();
            v.sort_by_key(|x| (x.start, x.title.clone()));
            v
        };

        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}", selected.format("%d.%m"))).size(19.0).strong());
            let rel = (selected - today).num_days();
            let rel_text: String = match rel {
                0 => "сегодня".to_owned(),
                1 => "завтра".to_owned(),
                n if n > 0 => format!("через {n} дн."),
                n => format!("{} дн. назад", -n),
            };
            ui.label(RichText::new(rel_text).size(12.5).color(MUTED));
        });
        ui.add_space(8.0);

        if day_sessions.is_empty() && day_activities.is_empty() {
            ui.horizontal(|ui| {
                if primary_button(ui, "+  Записать клиента").clicked() {
                    self.apply(Action::NewSession);
                }
                if small_button(ui, "+ Обучение").clicked() {
                    self.apply(Action::NewActivity);
                }
            });
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Свободный день").size(15.0).color(MUTED));
                ui.label(
                    RichText::new("Сессий и событий не запланировано")
                        .size(12.0)
                        .color(MUTED.gamma_multiply(0.7)),
                );
            });
            return;
        }

        let mut actions: Vec<Action> = Vec::new();
        let has_act = !day_activities.is_empty();
        // Если есть и сессии, и события — делим высоту между двумя группами.
        let max_h = if has_act {
            ui.available_height().clamp(90.0, 210.0)
        } else {
            ui.available_height().clamp(90.0, 300.0)
        };
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .max_height(max_h)
            .show(ui, |ui| {
                for s in &day_sessions {
                    session_card(ui, s, &mut actions);
                    ui.add_space(4.0);
                }
                if has_act {
                    if !day_sessions.is_empty() {
                        ui.add_space(10.0);
                    }
                    ui.label(RichText::new("Развитие").size(13.0).strong().color(MUTED));
                    ui.add_space(2.0);
                    for x in &day_activities {
                        activity_card(ui, x, &mut actions);
                        ui.add_space(4.0);
                    }
                }
            });
        for a in actions {
            self.apply(a);
        }
    }

    /// Вкладка «Развитие»: обучения, интервизии и супервизии с тратами на них.
    fn ui_development(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Развитие").size(24.0).strong());
        ui.label(RichText::new("обучения, интервизии и супервизии").size(12.5).color(MUTED));
        ui.add_space(6.0);

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if primary_button(ui, "+  Добавить событие").clicked() {
                self.apply(Action::NewActivity);
            }
        });
        ui.add_space(6.0);

        let today = Local::now().date_naive();
        let month_start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap();
        let month_end = if today.month() == 12 {
            NaiveDate::from_ymd_opt(today.year() + 1, 1, 1).unwrap()
        } else {
            NaiveDate::from_ymd_opt(today.year(), today.month() + 1, 1).unwrap()
        } - chrono::Duration::days(1);

        let (month_n, month_spent, month_total_cost) = {
            let a = self.activities.lock().unwrap();
            let month: Vec<&Activity> = a
                .iter()
                .filter(|x| x.date >= month_start && x.date <= month_end)
                .collect();
            let spent: f64 = month.iter().filter(|x| x.paid).filter_map(|x| x.cost).sum();
            let total: f64 = month.iter().filter_map(|x| x.cost).sum();
            (month.len(), spent, total)
        };

        let (all_n, all_spent) = {
            let a = self.activities.lock().unwrap();
            let spent: f64 = a.iter().filter(|x| x.paid).filter_map(|x| x.cost).sum();
            (a.len(), spent)
        };
        let month_due = month_total_cost - month_spent;

        ui.columns(3, |c| {
            stat_card(
                &mut c[0],
                "За месяц",
                &format!("{month_n} событий · потрачено {:.0}", month_spent),
            );
            let due_text = if month_total_cost <= 0.005 {
                "нет трат".to_owned()
            } else if month_due > 0.005 {
                format!("{:.0} из {:.0}", month_due, month_total_cost)
            } else {
                "всё оплачено".to_owned()
            };
            stat_card(&mut c[1], "Ждёт оплаты", &due_text);
            stat_card(
                &mut c[2],
                "Всего",
                &format!("{all_n} событий · потрачено {:.0}", all_spent),
            );
        });
        ui.add_space(16.0);

        // Фильтр по типу события.
        ui.horizontal(|ui| {
            ui.label(RichText::new("Показать:").size(12.5).color(MUTED));
            if filter_chip(ui, "Все", self.act_filter.is_none()).clicked() {
                self.act_filter = None;
            }
            for k in ActivityKind::all() {
                if filter_chip(ui, k.label(), self.act_filter == Some(k)).clicked() {
                    self.act_filter = Some(k);
                }
            }
        });
        ui.add_space(10.0);

        let wanted = self.act_filter;
        let upcoming: Vec<Activity> = {
            let a = self.activities.lock().unwrap();
            let mut v: Vec<Activity> = a
                .iter()
                .filter(|x| x.date >= today && wanted.map_or(true, |k| x.kind == k))
                .cloned()
                .collect();
            v.sort_by_key(|x| (x.date, x.start, x.title.clone()));
            v
        };
        let past: Vec<Activity> = {
            let a = self.activities.lock().unwrap();
            let mut v: Vec<Activity> = a
                .iter()
                .filter(|x| x.date < today && wanted.map_or(true, |k| x.kind == k))
                .cloned()
                .collect();
            v.sort_by_key(|x| std::cmp::Reverse((x.date, x.start)));
            v
        };

        if wanted.is_none() && upcoming.is_empty() && past.is_empty() {
            if primary_button(ui, "+  Добавить событие").clicked() {
                self.apply(Action::NewActivity);
            }
            ui.add_space(14.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Пока пусто").size(15.0).color(MUTED));
                ui.label(
                    RichText::new(
                        "Добавьте обучение, интервизию или супервизию — они появятся и в календаре",
                    )
                    .size(12.0)
                    .color(MUTED.gamma_multiply(0.7)),
                );
            });
            return;
        }

        let mut actions: Vec<Action> = Vec::new();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if !upcoming.is_empty() {
                ui.label(RichText::new("Предстоящие").size(15.0).strong());
                ui.add_space(4.0);
                for x in &upcoming {
                    activity_card(ui, x, &mut actions);
                    ui.add_space(4.0);
                }
                ui.add_space(10.0);
            }
            if !past.is_empty() {
                ui.label(RichText::new("Прошедшие").size(15.0).strong());
                ui.add_space(4.0);
                for x in &past {
                    activity_card(ui, x, &mut actions);
                    ui.add_space(4.0);
                }
            }
        });
        for a in actions {
            self.apply(a);
        }
    }

    fn session_count_range(&self, from: NaiveDate, to: NaiveDate) -> (usize, u32) {
        let g = self.sessions.lock().unwrap();
        let selected: Vec<&Session> = g
            .iter()
            .filter(|s| s.date >= from && s.date <= to)
            .collect();
        let count = selected.len();
        let minutes: u32 = selected.iter().map(|s| s.duration_min).sum();
        (count, minutes)
    }

    fn ui_overview(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Обзор").size(24.0).strong());
        ui.label(RichText::new("что происходит в практике").size(12.5).color(MUTED));
        ui.add_space(16.0);

        let today = Local::now().date_naive();
        let week_start = today - chrono::Duration::days(today.weekday().num_days_from_monday() as i64);
        let week_end = week_start + chrono::Duration::days(6);

        let month_start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap();
        let month_end = if today.month() == 12 {
            NaiveDate::from_ymd_opt(today.year() + 1, 1, 1).unwrap()
        } else {
            NaiveDate::from_ymd_opt(today.year(), today.month() + 1, 1).unwrap()
        } - chrono::Duration::days(1);

        let (today_n, today_min) = self.session_count_range(today, today);
        let (week_n, week_min) = self.session_count_range(week_start, week_end);
        let (month_n, month_min) = self.session_count_range(month_start, month_end);
        let (month_paid, month_total_fee, month_earned) = {
            let g = self.sessions.lock().unwrap();
            let month: Vec<&Session> = g
                .iter()
                .filter(|s| s.date >= month_start && s.date <= month_end)
                .collect();
            let paid = month.iter().filter(|s| s.paid).count();
            let total: f64 = month.iter().filter_map(|s| s.fee).sum();
            let earned: f64 = month.iter().filter(|s| s.paid).filter_map(|s| s.fee).sum();
            (paid, total, earned)
        };

        stat_card(ui, "Сегодня", &sessions_text(today_n, today_min));
        stat_card(ui, "На этой неделе", &sessions_text(week_n, week_min));
        stat_card(
            ui,
            "За месяц",
            &format!(
                "{} · оплачено {}/{}",
                sessions_text(month_n, month_min),
                month_paid,
                month_n
            ),
        );
        if month_total_fee > 0.0 {
            stat_card(
                ui,
                "Доход за месяц",
                &format!("{:.0} получено из {:.0}", month_earned, month_total_fee),
            );
        }

        let act_month_spent = {
            let a = self.activities.lock().unwrap();
            let n = a
                .iter()
                .filter(|x| x.date >= month_start && x.date <= month_end)
                .count();
            let spent: f64 = a
                .iter()
                .filter(|x| x.date >= month_start && x.date <= month_end && x.paid)
                .filter_map(|x| x.cost)
                .sum();
            (n, spent)
        };
        if act_month_spent.0 > 0 {
            stat_card(
                ui,
                "Развитие за месяц",
                &format!(
                    "{} событий · потрачено {:.0}",
                    act_month_spent.0, act_month_spent.1
                ),
            );
        }
        if month_total_fee > 0.0 || act_month_spent.1 > 0.0 {
            stat_card(
                ui,
                "Итог за месяц",
                &format!(
                    "{:.0} доход − {:.0} расходы = {:.0}",
                    month_earned,
                    act_month_spent.1,
                    month_earned - act_month_spent.1
                ),
            );
        }

        ui.add_space(16.0);
        ui.label(RichText::new("Ближайшие сессии").size(16.0).strong());
        ui.add_space(6.0);

        /// Элемент списка ближайших событий: сессия или событие развития.
        enum Upcoming {
            Sess(Session),
            Act(Activity),
        }

        let upcoming: Vec<(NaiveDate, Option<chrono::NaiveTime>, Upcoming)> = {
            let g = self.sessions.lock().unwrap();
            let a = self.activities.lock().unwrap();
            let mut v: Vec<_> = g
                .iter()
                .filter(|s| s.date >= today)
                .map(|s| (s.date, Some(s.start), Upcoming::Sess(s.clone())))
                .chain(
                    a.iter()
                        .filter(|x| x.date >= today)
                        .map(|x| (x.date, x.start, Upcoming::Act(x.clone()))),
                )
                .collect();
            v.sort_by_key(|(d, t, _)| (*d, *t));
            v.truncate(12);
            v
        };

        if upcoming.is_empty() {
            ui.label(RichText::new("Пока ничего не запланировано").color(MUTED));
        } else {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for (_, _, item) in &upcoming {
                    match item {
                        Upcoming::Sess(s) => {
                            ui.horizontal(|ui| {
                                let d = (s.date - today).num_days();
                                let day_label = match d {
                                    0 => "сегодня".to_owned(),
                                    1 => "завтра".to_owned(),
                                    _ => format!(
                                        "{} ({})",
                                        s.date.format("%d.%m"),
                                        WEEKDAYS[s.date.weekday().num_days_from_monday() as usize]
                                    ),
                                };
                                ui.label(
                                    RichText::new(format!("{} {}", s.start.format("%H:%M"), day_label))
                                        .size(14.0)
                                        .strong()
                                        .color(ACCENT),
                                );
                                ui.label(RichText::new(&s.client).size(14.0));
                                ui.label(RichText::new(s.kind.label()).size(12.0).color(MUTED));
                            });
                            ui.add_space(2.0);
                        }
                        Upcoming::Act(x) => {
                            ui.horizontal(|ui| {
                                let d = (x.date - today).num_days();
                                let day_label = match d {
                                    0 => "сегодня".to_owned(),
                                    1 => "завтра".to_owned(),
                                    _ => format!(
                                        "{} ({})",
                                        x.date.format("%d.%m"),
                                        WEEKDAYS[x.date.weekday().num_days_from_monday() as usize]
                                    ),
                                };
                                let time_label = x
                                    .start
                                    .map(|t| t.format("%H:%M").to_string())
                                    .unwrap_or_else(|| "весь день".to_owned());
                                ui.label(
                                    RichText::new(format!("{} {}", time_label, day_label))
                                        .size(14.0)
                                        .strong()
                                        .color(kind_color(x.kind)),
                                );
                                ui.label(RichText::new(&x.title).size(14.0));
                                ui.label(RichText::new(x.kind.label()).size(12.0).color(MUTED));
                            });
                            ui.add_space(2.0);
                        }
                    }
                }
            });
        }
    }

    fn ui_settings(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Настройки").size(24.0).strong());
        ui.add_space(16.0);

        let mut actions: Vec<Action> = Vec::new();

        egui::Frame::none()
            .fill(SURFACE)
            .rounding(Rounding::same(14.0))
            .inner_margin(egui::Margin::same(18.0))
            .outer_margin(egui::Margin::same(14.0))
            .show(ui, |ui| {
                ui.label(RichText::new("Напоминания").strong());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("По умолчанию напоминать за");
                    egui::ComboBox::from_id_salt("def_rem")
                        .selected_text(format!("{} мин", self.settings.default_reminder_min))
                        .show_ui(ui, |ui| {
                            for r in REMINDER_OPTIONS {
                                ui.selectable_value(
                                    &mut self.settings.default_reminder_min,
                                    *r,
                                    format!("{} мин", r),
                                );
                            }
                        });
                    ui.label("минут до сессии");
                });
                if ui
                    .checkbox(&mut self.settings.notifications, "Показывать системные уведомления")
                    .changed()
                {
                    storage::save_settings(&self.settings);
                    if let Ok(mut on) = self.notify_enabled.lock() {
                        *on = self.settings.notifications;
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Звук напоминания:");
                    let mut new_sound = self.settings.sound;
                    egui::ComboBox::from_id_salt("sound_kind")
                        .selected_text(new_sound.label())
                        .show_ui(ui, |ui| {
                            for k in SoundKind::all() {
                                ui.selectable_value(&mut new_sound, k, k.label());
                            }
                        });
                    if new_sound != self.settings.sound {
                        self.settings.sound = new_sound;
                        storage::save_settings(&self.settings);
                        if let Ok(mut s) = self.sound_kind.lock() {
                            *s = new_sound;
                        }
                    }
                    if small_button(ui, "Прослушать").clicked() {
                        sound::play(new_sound);
                    }
                });
                ui.label(
                    RichText::new("Фоновый режим: окно можно закрыть — Theraplan останется в трее и напомнит о сессии.")
                        .size(12.0)
                        .color(MUTED),
                );
            });

        egui::Frame::none()
            .fill(SURFACE)
            .rounding(Rounding::same(14.0))
            .inner_margin(egui::Margin::same(18.0))
            .outer_margin(egui::Margin::same(14.0))
            .show(ui, |ui| {
                ui.label(RichText::new("Запуск").strong());
                ui.add_space(6.0);
                let mut wanted = self.settings.autostart;
                if ui
                    .checkbox(&mut wanted, "Запускать Theraplan при входе в систему")
                    .changed()
                {
                    match autostart::set_enabled(wanted) {
                        Ok(()) => {
                            self.settings.autostart = wanted;
                            storage::save_settings(&self.settings);
                        }
                        Err(e) => {
                            // Не изменилось — оставляем прежнее значение.
                            self.toast_err(e);
                        }
                    }
                }
                ui.label(
                    RichText::new("Приложение будет стартовать вместе с системой и ждать напоминаний в трее.")
                        .size(12.0)
                        .color(MUTED),
                );
            });

        egui::Frame::none()
            .fill(SURFACE)
            .rounding(Rounding::same(14.0))
            .inner_margin(egui::Margin::same(18.0))
            .outer_margin(egui::Margin::same(14.0))
            .show(ui, |ui| {
                ui.label(RichText::new("Данные").strong());
                ui.add_space(6.0);
                ui.label(
                    RichText::new(storage::data_path().to_string_lossy().to_string())
                        .size(12.0)
                        .color(MUTED),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if small_button(ui, "Открыть папку с данными").clicked() {
                        actions.push(Action::OpenDataDir);
                    }
                    if small_button(ui, "Экспорт в CSV").clicked() {
                        actions.push(Action::Export);
                    }
                    if small_button(ui, "Экспорт CSV развития").clicked() {
                        actions.push(Action::ExportActivities);
                    }
                });
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Удалить историю: уберёт все записи до сегодняшнего дня,                                    включая прошедшие встречи серий. Будущие встречи не затрагиваются.")
                        .size(12.0)
                        .color(MUTED),
                );
                ui.add_space(6.0);
                if small_button(ui, "Удалить историю…").clicked() {
                    actions.push(Action::DeleteHistory);
                }
            });

        egui::Frame::none()
            .fill(SURFACE)
            .rounding(Rounding::same(14.0))
            .inner_margin(egui::Margin::same(18.0))
            .show(ui, |ui| {
                ui.label(RichText::new("О приложении").strong());
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("Theraplan v{}", env!("CARGO_PKG_VERSION")))
                        .size(12.0)
                        .color(MUTED),
                );
                ui.label(
                    RichText::new("Локальное расписание сессий: календарь, напоминания, трей. Данные хранятся только на вашем компьютере.")
                        .size(12.0)
                        .color(MUTED),
                );
            });

        for a in actions {
            self.apply(a);
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::NewSession => {
                self.draft = Some(Draft::new(self.selected, self.settings.default_reminder_min));
            }
            Action::Save => {
                let Some(d) = self.draft.take() else { return };
                let is_new = d.editing_id.is_none();
                if is_new && d.repeat.is_some() {
                    self.save_series(d);
                } else {
                    let sid = d.editing_id.unwrap_or(self.next_id);
                    match d.build(sid) {
                        Ok(s) => {
                            // Редактирование существующей записи: сохраняем привязку к серии.
                            let orig = if is_new {
                                None
                            } else {
                                self.sessions.lock().unwrap().iter().find(|x| x.id == sid).cloned()
                            };
                            let mut s = s;
                            if let Some(orig) = &orig {
                                s.series = orig.series;
                                s.repeat = orig.repeat;
                                if s.date == orig.date && s.start == orig.start {
                                    // Без переноса времени напоминание не повторяется.
                                    s.reminder_sent = orig.reminder_sent;
                                }
                            }
                            match orig {
                                Some(orig) if orig.series.is_some() => {
                                    let series_id = orig.series.unwrap();
                                    let count = self
                                        .sessions
                                        .lock()
                                        .unwrap()
                                        .iter()
                                        .filter(|x| x.series == Some(series_id))
                                        .count();
                                    if count <= 1 {
                                        // От серии осталась одна запись — правим как обычную.
                                        let date = s.date;
                                        self.upsert(s, is_new);
                                        self.selected = date;
                                        self.view_year = date.year();
                                        self.view_month = date.month();
                                        self.toast("Сохранено");
                                    } else {
                                        // Запись остаётся в серии: выбираем область правки.
                                        self.series_edit = Some(SeriesEdit {
                                            id: sid,
                                            series_id,
                                            orig,
                                            new: s,
                                        });
                                    }
                                }
                                _ => {
                                    let date = s.date;
                                    self.upsert(s, is_new);
                                    self.selected = date;
                                    self.view_year = date.year();
                                    self.view_month = date.month();
                                    self.toast("Сохранено");
                                }
                            }
                        }
                        Err(e) => {
                            self.draft = Some(d);
                            self.toast_err(e);
                        }
                    }
                }
            }
            Action::TogglePaid(id) => {
                let mut g = self.sessions.lock().unwrap();
                if let Some(s) = g.iter_mut().find(|s| s.id == id) {
                    s.paid = !s.paid;
                    storage::save_sessions(&g);
                }
            }
            Action::Delete(id) => {
                // Запись из серии: предлагаем выбрать — одна или вся серия.
                let (series, count) = {
                    let g = self.sessions.lock().unwrap();
                    match g.iter().find(|s| s.id == id) {
                        Some(s) => {
                            let n = s.series.unwrap_or(0);
                            let cnt = if n == 0 {
                                0
                            } else {
                                g.iter().filter(|x| x.series == Some(n)).count()
                            };
                            (s.series, cnt)
                        }
                        None => (None, 0),
                    }
                };
                if let Some(sid) = series.filter(|_| count > 1) {
                    self.delete_prompt = Some((id, sid));
                    return;
                }
                let mut g = self.sessions.lock().unwrap();
                let before = g.len();
                g.retain(|s| s.id != id);
                if g.len() != before {
                    storage::save_sessions(&g);
                }
            }
            Action::DeleteOne(id) => {
                let removed = {
                    let mut g = self.sessions.lock().unwrap();
                    let before = g.len();
                    g.retain(|s| s.id != id);
                    if g.len() != before {
                        storage::save_sessions(&g);
                    }
                    before - g.len()
                };
                if removed > 0 {
                    self.toast("Запись удалена");
                }
            }
            Action::DeleteSeries(sid) => {
                // Исторические записи серии (дата в прошлом) не трогаем:
                // их удаляют по одной или через «Удалить историю» в настройках.
                let today = Local::now().date_naive();
                let removed = {
                    let mut g = self.sessions.lock().unwrap();
                    let before = g.len();
                    g.retain(|s| !(s.series == Some(sid) && s.date >= today));
                    if g.len() != before {
                        storage::save_sessions(&g);
                    }
                    before - g.len()
                };
                if removed > 0 {
                    self.toast(format!("Удалено записей: {removed} (история серии сохранена)"));
                }
            }
            Action::DeleteSeriesFrom(sid, from) => {
                let removed = {
                    let mut g = self.sessions.lock().unwrap();
                    let before = g.len();
                    g.retain(|s| !(s.series == Some(sid) && s.date >= from));
                    if g.len() != before {
                        storage::save_sessions(&g);
                    }
                    before - g.len()
                };
                if removed > 0 {
                    self.toast(format!("Удалено записей: {removed}"));
                }
            }
            Action::DeleteHistory => {
                self.history_confirm = true;
            }
            Action::DeleteHistoryConfirm => {
                self.history_confirm = false;
                let today = Local::now().date_naive();
                let removed = {
                    let mut g = self.sessions.lock().unwrap();
                    let before = g.len();
                    g.retain(|s| s.date >= today);
                    if g.len() != before {
                        storage::save_sessions(&g);
                    }
                    before - g.len()
                };
                if removed > 0 {
                    self.toast(format!("История удалена: записей {removed}"));
                } else {
                    self.toast("Исторических записей нет");
                }
            }
            Action::Edit(id) => {
                let g = self.sessions.lock().unwrap();
                if let Some(s) = g.iter().find(|s| s.id == id) {
                    let mut d = Draft::from_session(s);
                    if let Some(series_id) = s.series {
                        let count = g.iter().filter(|x| x.series == Some(series_id)).count();
                        if count > 1 {
                            d.series_hint = Some(count);
                        }
                    }
                    self.draft = Some(d);
                }
            }
            Action::NewActivity => {
                self.draft_activity = Some(ActivityDraft::new(
                    self.selected,
                    self.settings.default_reminder_min,
                ));
            }
            Action::Cancel => {
                self.draft = None;
                self.draft_activity = None;
            }
            Action::SaveActivity => {
                let Some(d) = self.draft_activity.take() else { return };
                let was_new = d.editing_id.is_none();
                if was_new && d.repeat.is_some() {
                    self.save_activity_series(d);
                    return;
                }
                let id = d.editing_id.unwrap_or(self.next_id);
                match d.build(id) {
                    Ok(x) => {
                        // Редактирование существующего события: сохраняем привязку к серии.
                        let orig = if was_new {
                            None
                        } else {
                            self.activities.lock().unwrap().iter().find(|a| a.id == id).cloned()
                        };
                        let mut x = x;
                        if let Some(orig) = &orig {
                            x.series = orig.series;
                            x.repeat = orig.repeat;
                            if x.date == orig.date && x.start == orig.start {
                                // Без переноса времени напоминание не повторяется.
                                x.reminder_sent = orig.reminder_sent;
                            }
                        }
                        match orig {
                            Some(orig) if orig.series.is_some() => {
                                let series_id = orig.series.unwrap();
                                let count = self
                                    .activities
                                    .lock()
                                    .unwrap()
                                    .iter()
                                    .filter(|a| a.series == Some(series_id))
                                    .count();
                                if count <= 1 {
                                    // От серии осталась одна запись — правим как обычную.
                                    let date = x.date;
                                    self.upsert_activity(x, was_new);
                                    self.selected = date;
                                    self.view_year = date.year();
                                    self.view_month = date.month();
                                    self.toast("Сохранено");
                                } else {
                                    // Запись остаётся в серии: выбираем область правки.
                                    self.activity_series_edit = Some(ActivitySeriesEdit {
                                        id,
                                        series_id,
                                        orig,
                                        new: x,
                                    });
                                }
                            }
                            _ => {
                                let date = x.date;
                                self.upsert_activity(x, was_new);
                                self.selected = date;
                                self.view_year = date.year();
                                self.view_month = date.month();
                                self.toast("Сохранено");
                            }
                        }
                    }
                    Err(e) => {
                        self.draft_activity = Some(d);
                        self.toast_err(e);
                    }
                }
            }
            Action::ToggleActivityPaid(id) => {
                let mut a = self.activities.lock().unwrap();
                if let Some(x) = a.iter_mut().find(|x| x.id == id) {
                    x.paid = !x.paid;
                    storage::save_activities(&a);
                }
            }
            Action::EditActivity(id) => {
                let g = self.activities.lock().unwrap();
                if let Some(x) = g.iter().find(|x| x.id == id) {
                    let mut d = ActivityDraft::from_activity(x);
                    if let Some(series_id) = x.series {
                        let count = g.iter().filter(|a| a.series == Some(series_id)).count();
                        if count > 1 {
                            d.series_hint = Some(count);
                        }
                    }
                    self.draft_activity = Some(d);
                }
            }
            Action::DeleteActivity(id) => {
                // Событие из серии: предлагаем выбрать — одно или вся серия.
                let (series, count) = {
                    let a = self.activities.lock().unwrap();
                    match a.iter().find(|x| x.id == id) {
                        Some(x) => {
                            let n = x.series.unwrap_or(0);
                            let cnt = if n == 0 {
                                0
                            } else {
                                a.iter().filter(|y| y.series == Some(n)).count()
                            };
                            (x.series, cnt)
                        }
                        None => (None, 0),
                    }
                };
                if let Some(sid) = series.filter(|_| count > 1) {
                    self.activity_delete_prompt = Some((id, sid));
                    return;
                }
                let removed = {
                    let mut a = self.activities.lock().unwrap();
                    let before = a.len();
                    a.retain(|x| x.id != id);
                    if a.len() != before {
                        storage::save_activities(&a);
                    }
                    before - a.len()
                };
                if removed > 0 {
                    self.toast("Событие удалено");
                }
            }
            Action::DeleteActivityOne(id) => {
                let removed = {
                    let mut a = self.activities.lock().unwrap();
                    let before = a.len();
                    a.retain(|x| x.id != id);
                    if a.len() != before {
                        storage::save_activities(&a);
                    }
                    before - a.len()
                };
                if removed > 0 {
                    self.toast("Событие удалено");
                }
            }
            Action::DeleteActivitySeries(sid) => {
                // Исторические события серии (дата в прошлом) не трогаем.
                let today = Local::now().date_naive();
                let removed = {
                    let mut a = self.activities.lock().unwrap();
                    let before = a.len();
                    a.retain(|x| !(x.series == Some(sid) && x.date >= today));
                    if a.len() != before {
                        storage::save_activities(&a);
                    }
                    before - a.len()
                };
                if removed > 0 {
                    self.toast(format!("Удалено событий: {removed} (история серии сохранена)"));
                }
            }
            Action::DeleteActivitySeriesFrom(sid, from) => {
                let removed = {
                    let mut a = self.activities.lock().unwrap();
                    let before = a.len();
                    a.retain(|x| !(x.series == Some(sid) && x.date >= from));
                    if a.len() != before {
                        storage::save_activities(&a);
                    }
                    before - a.len()
                };
                if removed > 0 {
                    self.toast(format!("Удалено событий: {removed}"));
                }
            }
            Action::ExportActivities => {
                let csv_path = storage::export_activities_csv(&self.activities.lock().unwrap());
                match csv_path {
                    Some(p) => self.toast(format!("Экспортировано: {}", p.display())),
                    None => self.toast_err("Не удалось записать CSV"),
                }
            }
            Action::Export => {
                let csv_path = storage::export_csv(&self.sessions.lock().unwrap());
                match csv_path {
                    Some(p) => self.toast(format!("Экспортировано: {}", p.display())),
                    None => self.toast_err("Не удалось записать CSV"),
                }
            }
            Action::OpenDataDir => storage::open_data_dir(),
        }
    }

    fn upsert(&mut self, s: Session, was_new: bool) {
        {
            let mut g = self.sessions.lock().unwrap();
            if let Some(pos) = g.iter().position(|x| x.id == s.id) {
                g[pos] = s;
            } else {
                g.push(s);
            }
            g.sort_by_key(|x| (x.date, x.start));
            storage::save_sessions(&g);
        }
        if was_new {
            self.next_id += 1;
        }
    }

    /// Добавить или заменить событие развития и сохранить на диск.
    fn upsert_activity(&mut self, x: Activity, was_new: bool) {
        {
            let mut a = self.activities.lock().unwrap();
            if let Some(pos) = a.iter().position(|y| y.id == x.id) {
                a[pos] = x;
            } else {
                a.push(x);
            }
            a.sort_by_key(|y| (y.date, y.start, y.title.clone()));
            storage::save_activities(&a);
        }
        if was_new {
            self.next_id += 1;
        }
    }

    /// Создать серию повторяющихся встреч из черновика: отдельные записи
    /// с общим идентификатором серии на каждую дату до repeat_until.
    fn save_series(&mut self, d: Draft) {
        if d.repeat_until < d.date {
            self.draft = Some(d);
            self.toast_err("Дата окончания повторения раньше первой встречи");
            return;
        }
        let series_id = self.next_id;
        self.next_id += 1;
        // Валидность черновика проверяем на первой встрече.
        let probe = match d.build_for(series_id, d.date, Some(series_id), d.repeat) {
            Ok(p) => p,
            Err(e) => {
                self.draft = Some(d);
                self.toast_err(e);
                return;
            }
        };
        let dates = repeat_dates(&d);
        let start = probe.start;
        let client_key = d.client.trim().to_lowercase();
        let mut created = 0usize;
        let mut skipped = 0usize;
        {
            let mut g = self.sessions.lock().unwrap();
            for dt in dates {
                // Не дублируем уже существующую встречу того же клиента на то же время.
                let dup = g
                    .iter()
                    .any(|s| s.date == dt && s.start == start && s.client.to_lowercase() == client_key);
                if dup {
                    skipped += 1;
                    continue;
                }
                let s = match d.build_for(self.next_id, dt, Some(series_id), d.repeat) {
                    Ok(s) => s,
                    Err(_) => break,
                };
                g.push(s);
                self.next_id += 1;
                created += 1;
            }
            g.sort_by_key(|x| (x.date, x.start));
            storage::save_sessions(&g);
        }
        self.draft = None;
        self.selected = d.date;
        self.view_year = d.date.year();
        self.view_month = d.date.month();
        let mut msg = format!("Добавлено встреч: {created}");
        if skipped > 0 {
            msg.push_str(&format!(", пропущено: {skipped} (уже были)"));
        }
        self.toast(msg);
    }

    /// Создать серию повторяющихся событий развития из черновика: отдельные записи
    /// с общим идентификатором серии на каждую дату до repeat_until.
    fn save_activity_series(&mut self, d: ActivityDraft) {
        if d.repeat_until < d.date {
            self.draft_activity = Some(d);
            self.toast_err("Дата окончания повторения раньше первого события");
            return;
        }
        let series_id = self.next_id;
        self.next_id += 1;
        // Валидность черновика проверяем на первом событии.
        let probe = match d.build_for(series_id, d.date, Some(series_id), d.repeat) {
            Ok(p) => p,
            Err(e) => {
                self.draft_activity = Some(d);
                self.toast_err(e);
                return;
            }
        };
        let dates = repeat_dates_from(d.date, d.repeat_until, d.repeat);
        let probe_start = probe.start;
        let title_key = d.title.trim().to_lowercase();
        let mut created = 0usize;
        let mut skipped = 0usize;
        {
            let mut a = self.activities.lock().unwrap();
            for dt in dates {
                // Не дублируем уже существующее событие с тем же названием и временем.
                let dup = a.iter().any(|x| {
                    x.date == dt && x.start == probe_start && x.title.to_lowercase() == title_key
                });
                if dup {
                    skipped += 1;
                    continue;
                }
                let x = match d.build_for(self.next_id, dt, Some(series_id), d.repeat) {
                    Ok(x) => x,
                    Err(_) => break,
                };
                a.push(x);
                self.next_id += 1;
                created += 1;
            }
            a.sort_by_key(|y| (y.date, y.start, y.title.clone()));
            storage::save_activities(&a);
        }
        self.draft_activity = None;
        self.selected = d.date;
        self.view_year = d.date.year();
        self.view_month = d.date.month();
        let mut msg = format!("Добавлено событий: {created}");
        if skipped > 0 {
            msg.push_str(&format!(", пропущено: {skipped} (уже были)"));
        }
        self.toast(msg);
    }

    /// Выбор области правки события серии развития: только это событие или вся серия.
    /// Правка никогда не отвязывает запись от серии — серия сохраняет свою структуру.
    fn activity_series_edit_window(&mut self, ctx: &egui::Context) {
        let Some(se) = self.activity_series_edit.clone() else { return };
        let series_id = se.series_id;
        let count = self
            .activities
            .lock()
            .unwrap()
            .iter()
            .filter(|a| a.series == Some(series_id))
            .count();
        let mut apply_one = false;
        let mut apply_all = false;
        let mut cancel = false;
        let mut open = true;

        egui::Window::new(RichText::new("Изменить повторяющееся событие").size(16.0).strong())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(400.0)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.label(format!(
                        "Это событие входит в серию повторяющихся записей (всего {count})."
                    ));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Название, время и длительность применяются ко всей серии; \
                             заметка — только к этому событию. Стоимость меняется только \
                             у неоплаченных записей. При переносе времени напоминание \
                             сработает заново по новому времени.",
                        )
                        .size(12.0)
                        .color(MUTED),
                    );
                    ui.add_space(10.0);
                    if ui
                        .add_sized(
                            [ui.available_width(), 32.0],
                            egui::Button::new("Изменить всю серию"),
                        )
                        .clicked()
                    {
                        apply_all = true;
                    }
                    ui.add_space(4.0);
                    if ui
                        .add_sized(
                            [ui.available_width(), 32.0],
                            egui::Button::new("Изменить только это событие"),
                        )
                        .clicked()
                    {
                        apply_one = true;
                    }
                    ui.add_space(4.0);
                    if ui
                        .add_sized([ui.available_width(), 26.0], egui::Button::new("Отмена"))
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });

        if !open || cancel {
            self.activity_series_edit = None;
            return;
        }
        self.activity_series_edit = None;
        let today = Local::now().date_naive();
        // Если дата и время не менялись — сохраняем состояние напоминания,
        // чтобы уже отправленное напоминание не сработало повторно.
        let changed_when = se.new.date != se.orig.date || se.new.start != se.orig.start;
        let mut new_version = se.new.clone();
        if !changed_when {
            new_version.reminder_sent = se.orig.reminder_sent;
        }
        {
            let mut a = self.activities.lock().unwrap();
            if apply_one {
                if let Some(pos) = a.iter().position(|x| x.id == se.id) {
                    a[pos] = new_version;
                }
            } else {
                // Сдвиг даты: только если редактировали будущую запись и дата поменялась.
                let delta = if se.new.date != se.orig.date && se.orig.date >= today {
                    Some(se.new.date - se.orig.date)
                } else {
                    None
                };
                for x in a.iter_mut() {
                    if x.series != Some(series_id) {
                        continue;
                    }
                    if x.id == se.id {
                        // Редактируемая запись получает новую версию целиком.
                        *x = new_version.clone();
                        continue;
                    }
                    let old_date = x.date;
                    crate::model::apply_activity_series_edit(x, &se.new, false, today);
                    if let Some(d) = delta {
                        if old_date >= se.orig.date {
                            x.date = x.date + d;
                            // Перенос даты — напоминание сработает заново.
                            x.reminder_sent = false;
                        }
                    }
                }
            }
            a.sort_by_key(|y| (y.date, y.start, y.title.clone()));
            storage::save_activities(&a);
        }
        let nd = se.new.date;
        self.selected = nd;
        self.view_year = nd.year();
        self.view_month = nd.month();
        if apply_one {
            self.toast("Событие обновлено");
        } else {
            self.toast(format!("Серия обновлена: записей {count}"));
        }
    }

    /// Выбор объёма удаления события серии развития: одно, эти и последующие или будущие серии целиком.
    fn delete_activity_series_window(&mut self, ctx: &egui::Context) {
        let Some((id, series_id)) = self.activity_delete_prompt else { return };
        let today = Local::now().date_naive();
        let clicked_date = self
            .activities
            .lock()
            .unwrap()
            .iter()
            .find(|x| x.id == id)
            .map(|x| x.date);
        let (count, future_count, from_count, hist_from_count) = {
            let a = self.activities.lock().unwrap();
            let c = a.iter().filter(|x| x.series == Some(series_id)).count();
            let f = a
                .iter()
                .filter(|x| x.series == Some(series_id) && x.date >= today)
                .count();
            let m = clicked_date
                .map(|d| a.iter().filter(|x| x.series == Some(series_id) && x.date >= d).count())
                .unwrap_or(0);
            let h = clicked_date
                .map(|d| {
                    a.iter()
                        .filter(|x| x.series == Some(series_id) && x.date >= d && x.date < today)
                        .count()
                })
                .unwrap_or(0);
            (c, f, m, h)
        };
        let mut action: Option<Action> = None;
        let mut cancel = false;
        let mut open = true;

        egui::Window::new(RichText::new("Удалить повторяющееся событие").size(16.0).strong())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(380.0)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    let hist = count - future_count;
                    ui.label(format!(
                        "Это событие входит в серию повторяющихся записей (всего {count})."
                    ));
                    ui.label(RichText::new("Что удалить?").size(13.0));
                    ui.add_space(8.0);
                    if ui
                        .add_sized(
                            [ui.available_width(), 32.0],
                            egui::Button::new("Удалить только это событие"),
                        )
                        .clicked()
                    {
                        action = Some(Action::DeleteActivityOne(id));
                    }
                    ui.add_space(4.0);
                    if let Some(d) = clicked_date {
                        if from_count > 1 {
                            let btn = if hist_from_count > 0 {
                                format!(
                                    "Удалить записи с этой даты: {from_count} (в т.ч. {hist_from_count} прошедших)"
                                )
                            } else {
                                format!("Удалить эти и последующие ({from_count})")
                            };
                            if ui
                                .add_sized([ui.available_width(), 32.0], egui::Button::new(btn))
                                .clicked()
                            {
                                action = Some(Action::DeleteActivitySeriesFrom(series_id, d));
                            }
                            if hist_from_count > 0 {
                                ui.label(
                                    RichText::new(
                                        "В удаление попадают прошедшие записи — вернуть их будет нельзя.",
                                    )
                                    .size(12.0)
                                    .color(MUTED),
                                );
                            }
                        }
                    }
                    ui.add_space(4.0);
                    // «Вся серия» не удаляет историю: она останется, когда клик по прошлой записи.
                    if future_count > 0 && clicked_date.map_or(true, |d| d < today)
                        && ui
                            .add_sized(
                                [ui.available_width(), 32.0],
                                egui::Button::new(format!(
                                    "Удалить серию ({future_count} будущих{})",
                                    if hist > 0 { ", история останется" } else { "" }
                                )),
                            )
                            .clicked()
                    {
                        action = Some(Action::DeleteActivitySeries(series_id));
                    }
                    ui.add_space(4.0);
                    if ui
                        .add_sized([ui.available_width(), 26.0], egui::Button::new("Отмена"))
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });

        if !open || cancel {
            self.activity_delete_prompt = None;
            return;
        }
        if let Some(a) = action {
            self.activity_delete_prompt = None;
            self.apply(a);
        }
    }

    /// Выбор области правки записи серии: только эта встреча или вся серия.
    /// Правка никогда не отвязывает запись от серии — серия сохраняет свою структуру.
    fn series_edit_window(&mut self, ctx: &egui::Context) {
        let Some(se) = self.series_edit.clone() else { return };
        let series_id = se.series_id;
        let count = self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.series == Some(series_id))
            .count();
        let mut apply_one = false;
        let mut apply_all = false;
        let mut cancel = false;
        let mut open = true;

        egui::Window::new(RichText::new("Изменить повторяющуюся запись").size(16.0).strong())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(400.0)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.label(format!(
                        "Эта запись входит в серию повторяющихся встреч (всего {count})."
                    ));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Клиент, время и длительность применяются ко всей серии; \
                             заметка — только к этой встрече. Стоимость меняется только \
                             у неоплаченных встреч. При переносе времени напоминание \
                             сработает заново по новому времени.",
                        )
                        .size(12.0)
                        .color(MUTED),
                    );
                    ui.add_space(10.0);
                    if ui
                        .add_sized(
                            [ui.available_width(), 32.0],
                            egui::Button::new("Изменить всю серию"),
                        )
                        .clicked()
                    {
                        apply_all = true;
                    }
                    ui.add_space(4.0);
                    if ui
                        .add_sized(
                            [ui.available_width(), 32.0],
                            egui::Button::new("Изменить только эту встречу"),
                        )
                        .clicked()
                    {
                        apply_one = true;
                    }
                    ui.add_space(4.0);
                    if ui
                        .add_sized([ui.available_width(), 26.0], egui::Button::new("Отмена"))
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });

        if !open || cancel {
            self.series_edit = None;
            return;
        }
        self.series_edit = None;
        let today = Local::now().date_naive();
        // Если дата и время не менялись — сохраняем состояние напоминания,
        // чтобы уже отправленное напоминание не сработало повторно.
        let changed_when = se.new.date != se.orig.date || se.new.start != se.orig.start;
        let mut new_version = se.new.clone();
        if !changed_when {
            new_version.reminder_sent = se.orig.reminder_sent;
        }
        {
            let mut g = self.sessions.lock().unwrap();
            if apply_one {
                if let Some(pos) = g.iter().position(|x| x.id == se.id) {
                    g[pos] = new_version;
                }
            } else {
                // Сдвиг даты: только если редактировали будущую запись и дата поменялась.
                let delta = if se.new.date != se.orig.date && se.orig.date >= today {
                    Some(se.new.date - se.orig.date)
                } else {
                    None
                };
                for s in g.iter_mut() {
                    if s.series != Some(series_id) {
                        continue;
                    }
                    if s.id == se.id {
                        // Редактируемая встреча получает новую версию целиком.
                        *s = new_version.clone();
                        continue;
                    }
                    let old_date = s.date;
                    crate::model::apply_series_edit(s, &se.new, false, today);
                    if let Some(d) = delta {
                        if old_date >= se.orig.date {
                            s.date = s.date + d;
                            // Перенос даты — напоминание сработает заново.
                            s.reminder_sent = false;
                        }
                    }
                }
            }
            g.sort_by_key(|x| (x.date, x.start));
            storage::save_sessions(&g);
        }
        let nd = se.new.date;
        self.selected = nd;
        self.view_year = nd.year();
        self.view_month = nd.month();
        if apply_one {
            self.toast("Запись обновлена");
        } else {
            self.toast(format!("Серия обновлена: встреч {count}"));
        }
    }

    /// Подтверждение «Удалить историю»: все записи до сегодняшнего дня.
    fn delete_history_window(&mut self, ctx: &egui::Context) {
        if !self.history_confirm {
            return;
        }
        let today = Local::now().date_naive();
        let n = self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.date < today)
            .count();
        let mut action: Option<Action> = None;
        let mut open = true;

        egui::Window::new(RichText::new("Удалить историю").size(16.0).strong())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(380.0)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    if n == 0 {
                        ui.label("Записей до сегодняшнего дня нет.");
                    } else {
                        ui.label(format!(
                            "Удалить все записи до сегодняшнего дня (всего {n})?"
                        ));
                        ui.label(
                            RichText::new("Будущие встречи и записи на сегодня не затрагиваются.")
                                .size(12.0)
                                .color(MUTED),
                        );
                    }
                    ui.add_space(8.0);
                    if n > 0
                        && ui
                            .add_sized(
                                [ui.available_width(), 32.0],
                                egui::Button::new(format!("Удалить записи: {n}")),
                            )
                            .clicked()
                    {
                        action = Some(Action::DeleteHistoryConfirm);
                    }
                    ui.add_space(4.0);
                    if ui
                        .add_sized([ui.available_width(), 26.0], egui::Button::new("Отмена"))
                        .clicked()
                    {
                        self.history_confirm = false;
                    }
                });
            });

        if !open {
            self.history_confirm = false;
            return;
        }
        if let Some(a) = action {
            self.apply(a);
        }
    }

    /// Выбор объёма удаления: одна запись серии, эта и последующие или будущие серии целиком.
    fn delete_series_window(&mut self, ctx: &egui::Context) {
        let Some((id, series_id)) = self.delete_prompt else { return };
        let today = Local::now().date_naive();
        let clicked_date = self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.date);
        let (count, future_count, from_count, hist_from_count) = {
            let g = self.sessions.lock().unwrap();
            let c = g.iter().filter(|s| s.series == Some(series_id)).count();
            let f = g
                .iter()
                .filter(|s| s.series == Some(series_id) && s.date >= today)
                .count();
            let m = clicked_date
                .map(|d| g.iter().filter(|s| s.series == Some(series_id) && s.date >= d).count())
                .unwrap_or(0);
            let h = clicked_date
                .map(|d| {
                    g.iter()
                        .filter(|s| s.series == Some(series_id) && s.date >= d && s.date < today)
                        .count()
                })
                .unwrap_or(0);
            (c, f, m, h)
        };
        let mut action: Option<Action> = None;
        let mut cancel = false;
        let mut open = true;

        egui::Window::new(RichText::new("Удалить повторяющуюся запись").size(16.0).strong())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(380.0)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    let hist = count - future_count;
                    ui.label(format!(
                        "Эта запись входит в серию повторяющихся встреч (всего {count})."
                    ));
                    ui.label(RichText::new("Что удалить?").size(13.0));
                    ui.add_space(8.0);
                    if ui
                        .add_sized(
                            [ui.available_width(), 32.0],
                            egui::Button::new("Удалить только эту запись"),
                        )
                        .clicked()
                    {
                        action = Some(Action::DeleteOne(id));
                    }
                    ui.add_space(4.0);
                    if let Some(d) = clicked_date {
                        if from_count > 1 {
                            let btn = if hist_from_count > 0 {
                                format!(
                                    "Удалить записи с этой даты: {from_count} (в т.ч. {hist_from_count} прошедших)"
                                )
                            } else {
                                format!("Удалить эту и последующие ({from_count})")
                            };
                            if ui
                                .add_sized([ui.available_width(), 32.0], egui::Button::new(btn))
                                .clicked()
                            {
                                action = Some(Action::DeleteSeriesFrom(series_id, d));
                            }
                            if hist_from_count > 0 {
                                ui.label(
                                    RichText::new(
                                        "В удаление попадают прошедшие записи — вернуть их будет нельзя.",
                                    )
                                    .size(12.0)
                                    .color(MUTED),
                                );
                            }
                        }
                    }
                    ui.add_space(4.0);
                    // «Вся серия» не удаляет историю: она останется, когда клик по прошлой записи.
                    if future_count > 0 && clicked_date.map_or(true, |d| d < today)
                        && ui
                            .add_sized(
                                [ui.available_width(), 32.0],
                                egui::Button::new(format!(
                                    "Удалить серию ({future_count} будущих{})",
                                    if hist > 0 { ", история останется" } else { "" }
                                )),
                            )
                            .clicked()
                    {
                        action = Some(Action::DeleteSeries(series_id));
                    }
                    ui.add_space(4.0);
                    if ui
                        .add_sized([ui.available_width(), 26.0], egui::Button::new("Отмена"))
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });

        if !open || cancel {
            self.delete_prompt = None;
            return;
        }
        if let Some(a) = action {
            self.delete_prompt = None;
            self.apply(a);
        }
    }

    fn draft_window(&mut self, ctx: &egui::Context) {
        if self.draft.is_none() {
            return;
        }
        let title = self.draft.as_ref().unwrap().title().to_owned();
        let mut open = true;
        let mut action: Option<Action> = None;

        egui::Window::new(RichText::new(title).size(18.0).strong())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(440.0)
            .show(ctx, |ui| {
                let d = self.draft.as_mut().unwrap();

                if let Some(n) = d.series_hint {
                    egui::Frame::none()
                        .fill(ACCENT_SOFT)
                        .rounding(Rounding::same(8.0))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Запись входит в серию из {n} встреч. \
                                     После сохранения можно применить изменения ко всей серии \
                                     или только к этой встрече."
                                ))
                                .size(12.0)
                                .color(ACCENT),
                            );
                        });
                    ui.add_space(8.0);
                }
                ui.label(RichText::new("Клиент").size(12.5).color(MUTED));
                ui.add(
                    egui::TextEdit::singleline(&mut d.client)
                        .hint_text("Имя клиента")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.0);

                ui.columns(2, |c| {
                    c[0].label(RichText::new("Дата").size(12.5).color(MUTED));
                    c[0].horizontal(|ui| {
                        if small_button(ui, "‹").clicked() {
                            d.date -= chrono::Duration::days(1);
                        }
                        ui.label(d.date.format("%d.%m.%Y").to_string());
                        if small_button(ui, "›").clicked() {
                            d.date += chrono::Duration::days(1);
                        }
                    });

                    c[1].label(RichText::new("Время начала").size(12.5).color(MUTED));
                    c[1].add(
                        egui::TextEdit::singleline(&mut d.time_str)
                            .hint_text("ЧЧ:ММ")
                            .desired_width(110.0),
                    );
                });
                ui.add_space(8.0);

                if d.editing_id.is_none() {
                    ui.columns(2, |c| {
                        c[0].label(RichText::new("Повторение").size(12.5).color(MUTED));
                        egui::ComboBox::from_id_salt("draft_repeat")
                            .selected_text(d.repeat.map(|r| r.label()).unwrap_or("не повторять"))
                            .show_ui(&mut c[0], |ui| {
                                ui.selectable_value(&mut d.repeat, None, "не повторять");
                                for r in RepeatKind::all() {
                                    ui.selectable_value(&mut d.repeat, Some(r), r.label());
                                }
                            });

                        c[1].label(RichText::new("Повторять до").size(12.5).color(MUTED));
                        if d.repeat.is_some() {
                            c[1].horizontal(|ui| {
                                if small_button(ui, "‹").clicked() {
                                    d.repeat_until -= chrono::Duration::days(7);
                                }
                                ui.label(d.repeat_until.format("%d.%m.%Y").to_string());
                                if small_button(ui, "›").clicked() {
                                    d.repeat_until += chrono::Duration::days(7);
                                }
                            });
                        } else {
                            c[1].label(RichText::new("—").size(12.5).color(MUTED));
                        }
                    });
                    ui.add_space(8.0);
                }

                ui.columns(2, |c| {
                    c[0].label(RichText::new("Длительность").size(12.5).color(MUTED));
                    egui::ComboBox::from_id_salt("draft_dur")
                        .selected_text(format!("{} мин", d.duration_min))
                        .show_ui(&mut c[0], |ui| {
                            for x in DURATIONS {
                                ui.selectable_value(&mut d.duration_min, *x, format!("{} мин", x));
                            }
                        });

                    c[1].label(RichText::new("Формат").size(12.5).color(MUTED));
                    egui::ComboBox::from_id_salt("draft_kind")
                        .selected_text(d.kind.label().to_owned())
                        .show_ui(&mut c[1], |ui| {
                            for k in SessionKind::all() {
                                ui.selectable_value(&mut d.kind, k, k.label().to_owned());
                            }
                        });
                });
                ui.add_space(8.0);

                ui.columns(2, |c| {
                    c[0].label(RichText::new("Стоимость за одну встречу").size(12.5).color(MUTED));
                    c[0].add(
                        egui::TextEdit::singleline(&mut d.fee_str)
                            .hint_text("не указана")
                            .desired_width(110.0),
                    );

                    c[1].label(RichText::new("Напоминание").size(12.5).color(MUTED));
                    egui::ComboBox::from_id_salt("draft_rem")
                        .selected_text(reminder_text(d.reminder_min))
                        .show_ui(&mut c[1], |ui| {
                            for r in [0, 5, 15, 30, 60] {
                                ui.selectable_value(&mut d.reminder_min, r, reminder_text(r));
                            }
                        });
                });
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.add(egui::Checkbox::new(&mut d.paid, "Оплачено"));
                    ui.separator();
                    ui.label(RichText::new("Время напоминания можно изменить для каждой записи отдельно").size(12.0).color(MUTED));
                });
                ui.add_space(8.0);

                ui.label(RichText::new("Заметка").size(12.5).color(MUTED));
                ui.add(
                    egui::TextEdit::multiline(&mut d.note)
                        .hint_text("Запрос, тема, ссылка на звонок…")
                        .desired_width(f32::INFINITY)
                        .desired_rows(2),
                );

                ui.add_space(12.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_button(ui, "Сохранить").clicked() {
                        action = Some(Action::Save);
                    }
                    if small_button(ui, "Отмена").clicked() {
                        action = Some(Action::Cancel);
                    }
                });
            });

        if !open {
            self.draft = None;
            return;
        }
        if let Some(a) = action {
            self.apply(a);
        }
    }

    /// Окно формы события развития: обучение, интервизия или супервизия.
    fn draft_activity_window(&mut self, ctx: &egui::Context) {
        if self.draft_activity.is_none() {
            return;
        }
        let title = self.draft_activity.as_ref().unwrap().title().to_owned();
        let mut open = true;
        let mut action: Option<Action> = None;

        egui::Window::new(RichText::new(title).size(18.0).strong())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(440.0)
            .show(ctx, |ui| {
                let d = self.draft_activity.as_mut().unwrap();

                if let Some(n) = d.series_hint {
                    egui::Frame::none()
                        .fill(ACCENT_SOFT)
                        .rounding(Rounding::same(8.0))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Событие входит в серию из {n} записей. \
                                     После сохранения можно применить изменения ко всей серии \
                                     или только к этому событию."
                                ))
                                .size(12.0)
                                .color(ACCENT),
                            );
                        });
                    ui.add_space(8.0);
                }
                ui.columns(2, |c| {
                    c[0].label(RichText::new("Тип события").size(12.5).color(MUTED));
                    egui::ComboBox::from_id_salt("act_kind")
                        .selected_text(d.kind.label().to_owned())
                        .show_ui(&mut c[0], |ui| {
                            for k in ActivityKind::all() {
                                ui.selectable_value(&mut d.kind, k, k.label().to_owned());
                            }
                        });

                    c[1].label(RichText::new("Дата").size(12.5).color(MUTED));
                    c[1].horizontal(|ui| {
                        if small_button(ui, "‹").clicked() {
                            d.date -= chrono::Duration::days(1);
                        }
                        ui.label(d.date.format("%d.%m.%Y").to_string());
                        if small_button(ui, "›").clicked() {
                            d.date += chrono::Duration::days(1);
                        }
                    });
                });
                ui.add_space(8.0);

                if d.editing_id.is_none() {
                    ui.columns(2, |c| {
                        c[0].label(RichText::new("Повторение").size(12.5).color(MUTED));
                        egui::ComboBox::from_id_salt("act_repeat")
                            .selected_text(d.repeat.map(|r| r.label()).unwrap_or("не повторять"))
                            .show_ui(&mut c[0], |ui| {
                                ui.selectable_value(&mut d.repeat, None, "не повторять");
                                for r in RepeatKind::all() {
                                    ui.selectable_value(&mut d.repeat, Some(r), r.label());
                                }
                            });

                        c[1].label(RichText::new("Повторять до").size(12.5).color(MUTED));
                        if d.repeat.is_some() {
                            c[1].horizontal(|ui| {
                                if small_button(ui, "‹").clicked() {
                                    d.repeat_until -= chrono::Duration::days(7);
                                }
                                ui.label(d.repeat_until.format("%d.%m.%Y").to_string());
                                if small_button(ui, "›").clicked() {
                                    d.repeat_until += chrono::Duration::days(7);
                                }
                            });
                        } else {
                            c[1].label(RichText::new("—").size(12.5).color(MUTED));
                        }
                    });
                    ui.add_space(8.0);
                }

                ui.label(RichText::new("Название").size(12.5).color(MUTED));
                ui.add(
                    egui::TextEdit::singleline(&mut d.title)
                        .hint_text("Например: курс КПТ, группа интервизии, супервизия у И. И.")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.0);

                ui.columns(2, |c| {
                    c[0].horizontal(|ui| {
                        if ui.checkbox(&mut d.with_time, "Указать время").changed() {
                            if d.with_time && d.time_str.trim().is_empty() {
                                d.time_str = "18:00".to_owned();
                            }
                        }
                    });
                    c[1].vertical(|ui| {
                        if d.with_time {
                            ui.label(RichText::new("Начало и длительность").size(12.5).color(MUTED));
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut d.time_str)
                                        .hint_text("ЧЧ:ММ")
                                        .desired_width(70.0),
                                );
                                egui::ComboBox::from_id_salt("act_dur")
                                    .selected_text(format!("{} мин", d.duration_min))
                                    .show_ui(ui, |ui| {
                                        for x in ACTIVITY_DURATIONS {
                                            ui.selectable_value(
                                                &mut d.duration_min,
                                                *x,
                                                format!("{} мин", x),
                                            );
                                        }
                                    });
                            });
                        } else {
                            ui.label(RichText::new("Событие на весь день").size(12.5).color(MUTED));
                        }
                    });
                });
                ui.add_space(8.0);

                ui.columns(2, |c| {
                    c[0].label(RichText::new("Стоимость за одно событие").size(12.5).color(MUTED));
                    c[0].add(
                        egui::TextEdit::singleline(&mut d.cost_str)
                            .hint_text("не указана")
                            .desired_width(110.0),
                    );

                    c[1].label(RichText::new("Оплата").size(12.5).color(MUTED));
                    c[1].add(egui::Checkbox::new(&mut d.paid, "Оплачено"));
                });
                ui.add_space(8.0);

                if d.with_time {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Напоминание").size(12.5).color(MUTED));
                        egui::ComboBox::from_id_salt("act_rem")
                            .selected_text(reminder_text(d.reminder_min))
                            .show_ui(ui, |ui| {
                                for r in [0, 5, 15, 30, 60] {
                                    ui.selectable_value(
                                        &mut d.reminder_min,
                                        r,
                                        reminder_text(r),
                                    );
                                }
                            });
                        ui.label(
                            RichText::new(
                                "Напоминание приходит до начала события, как у сессий",
                            )
                            .size(12.0)
                            .color(MUTED),
                        );
                    });
                    ui.add_space(8.0);
                }

                ui.label(RichText::new("Заметка").size(12.5).color(MUTED));
                ui.add(
                    egui::TextEdit::multiline(&mut d.note)
                        .hint_text("Тема, организатор, ссылка на материалы…")
                        .desired_width(f32::INFINITY)
                        .desired_rows(2),
                );

                ui.add_space(12.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_button(ui, "Сохранить").clicked() {
                        action = Some(Action::SaveActivity);
                    }
                    if small_button(ui, "Отмена").clicked() {
                        action = Some(Action::Cancel);
                    }
                });
            });

        if !open {
            self.draft_activity = None;
            return;
        }
        if let Some(a) = action {
            self.apply(a);
        }
    }

    /// Небольшое окно о программе: автор, сайт и лицензия с атрибуцией.
    fn about_window(&mut self, ctx: &egui::Context) {
        if !self.about_open {
            return;
        }
        let version = env!("CARGO_PKG_VERSION");
        egui::Window::new(RichText::new("О Theraplan").size(16.0).strong())
            .open(&mut self.about_open)
            .collapsible(false)
            .resizable(false)
            .min_width(360.0)
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Theraplan").size(22.0).strong().color(TEXT));
                    ui.label(
                        RichText::new(format!("расписание сессий · версия {version}"))
                            .size(12.0)
                            .color(MUTED),
                    );
                });
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Автор: Тверье Сергей, психолог")
                        .size(14.0)
                        .strong(),
                );
                ui.hyperlink_to("b17.ru/stverye", "https://www.b17.ru/stverye/");
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Исходный код и обновления:")
                        .size(12.5)
                        .color(MUTED),
                );
                ui.hyperlink_to(
                    "github.com/SergeyTverye/theraplan",
                    "https://github.com/SergeyTverye/theraplan/",
                );
                ui.add_space(10.0);
                ui.label(RichText::new("Лицензия: CC BY 4.0").size(13.0).strong());
                ui.label(
                    RichText::new(
                        "Свободное использование, изменение и распространение — \
                         с обязательным указанием авторства: «Тверье Сергей» и \
                         ссылка на источник.",
                    )
                    .size(12.5)
                    .color(MUTED),
                );
                ui.hyperlink_to(
                    "Текст лицензии (Creative Commons Attribution 4.0)",
                    "https://creativecommons.org/licenses/by/4.0/",
                );
            });
    }

    fn toast_bar(&self, ctx: &egui::Context) {
        let Some((msg, color, _)) = &self.toast else { return };
        let color = color.unwrap_or(GREEN);
        egui::Area::new(egui::Id::new("toast_area"))
            .anchor(Align2::CENTER_BOTTOM, [0.0, -26.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(SURFACE)
                    .rounding(Rounding::same(12.0))
                    .inner_margin(egui::Margin::symmetric(18.0, 12.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new(msg).color(color).size(14.0));
                    });
            });
    }
}

fn sessions_text(count: usize, minutes: u32) -> String {
    let hours = minutes / 60;
    let mins = minutes % 60;
    let time = if hours > 0 {
        if mins > 0 {
            format!("{hours} ч {mins} мин")
        } else {
            format!("{hours} ч")
        }
    } else {
        format!("{mins} мин")
    };
    let n = count;
    let plural = if n % 10 == 1 && n % 100 != 11 {
        "сессия"
    } else if (2..=4).contains(&(n % 10)) && !(11..=14).contains(&n) {
        "сессии"
    } else {
        "сессий"
    };
    format!("{n} {plural} · {time}")
}

/// Обрезать строку до N символов, добавив многоточие при усечении.
fn truncate_str(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        let head: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

fn reminder_text(min: u32) -> String {
    if min == 0 {
        "не напоминать".to_owned()
    } else {
        format!("за {min} мин")
    }
}

fn session_card(ui: &mut Ui, s: &Session, actions: &mut Vec<Action>) {
    egui::Frame::none()
        .fill(SURFACE)
        .rounding(Rounding::same(12.0))
        .inner_margin(egui::Margin::same(14.0))
        .outer_margin(egui::Margin::symmetric(0.0, 6.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(s.start.format("%H:%M").to_string()).size(18.0).strong());
                ui.label(
                    RichText::new(format!("– {}", s.end_text()))
                        .size(13.0)
                        .color(MUTED),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(r) = s.repeat {
                        chip(ui, r.label());
                    }
                    if let Some(fee) = s.fee {
                        ui.label(
                            RichText::new(format!("{:.0}", fee))
                                .size(13.0)
                                .color(if s.paid { GREEN } else { AMBER }),
                        );
                    }
                    chip(ui, s.kind.label());
                });
            });
            ui.add_space(2.0);
            ui.label(RichText::new(&s.client).size(15.0).strong());
            if !s.note.is_empty() {
                ui.label(RichText::new(&s.note).size(12.5).color(MUTED));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let paid_label = if s.paid { "Оплачено ✓" } else { "Оплата" };
                if small_button(ui, paid_label).clicked() {
                    actions.push(Action::TogglePaid(s.id));
                }
                if small_button(ui, "Изменить").clicked() {
                    actions.push(Action::Edit(s.id));
                }
                if small_button(ui, "Удалить").clicked() {
                    actions.push(Action::Delete(s.id));
                }
            });
        });
}

fn activity_card(ui: &mut Ui, a: &Activity, actions: &mut Vec<Action>) {
    egui::Frame::none()
        .fill(SURFACE)
        .rounding(Rounding::same(12.0))
        .inner_margin(egui::Margin::same(14.0))
        .outer_margin(egui::Margin::symmetric(0.0, 6.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(a.date.format("%d.%m").to_string()).size(18.0).strong());
                match (a.start, a.end_time()) {
                    (Some(start), Some(end)) => {
                        ui.label(
                            RichText::new(format!(
                                "{}–{}",
                                start.format("%H:%M"),
                                end.format("%H:%M")
                            ))
                            .size(13.0)
                            .color(MUTED),
                        );
                    }
                    (Some(start), None) => {
                        ui.label(
                            RichText::new(format!("с {}", start.format("%H:%M")))
                                .size(13.0)
                                .color(MUTED),
                        );
                    }
                    _ => {
                        ui.label(RichText::new("весь день").size(13.0).color(MUTED));
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(r) = a.repeat {
                        chip(ui, r.label());
                    }
                    if let Some(cost) = a.cost {
                        ui.label(
                            RichText::new(format!("{:.0}", cost))
                                .size(13.0)
                                .color(if a.paid { GREEN } else { AMBER }),
                        );
                    }
                    kind_chip(ui, a.kind);
                });
            });
            ui.add_space(2.0);
            ui.label(RichText::new(&a.title).size(15.0).strong());
            if !a.note.is_empty() {
                ui.label(RichText::new(&a.note).size(12.5).color(MUTED));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let paid_label = if a.paid { "Оплачено ✓" } else { "Оплата" };
                if small_button(ui, paid_label).clicked() {
                    actions.push(Action::ToggleActivityPaid(a.id));
                }
                if small_button(ui, "Изменить").clicked() {
                    actions.push(Action::EditActivity(a.id));
                }
                if small_button(ui, "Удалить").clicked() {
                    actions.push(Action::DeleteActivity(a.id));
                }
            });
        });
}

/// Чип типа события развития в цвете этого типа.
fn kind_chip(ui: &mut Ui, kind: ActivityKind) {
    egui::Frame::none()
        .fill(kind_soft(kind))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(8.0, 3.0))
        .show(ui, |ui| {
            ui.label(RichText::new(kind.label()).size(11.5).color(kind_color(kind)));
        });
}

/// Капсула-фильтр списка развития.
fn filter_chip(ui: &mut Ui, text: &str, selected: bool) -> egui::Response {
    let fill = if selected { ACCENT_SOFT } else { SURFACE };
    ui.add(
        egui::Button::new(
            RichText::new(text).size(12.0).color(if selected {
                Color32::WHITE
            } else {
                MUTED
            }),
        )
        .fill(fill)
        .rounding(Rounding::same(16.0))
        .min_size(Vec2::new(0.0, 26.0)),
    )
}

fn chip(ui: &mut Ui, text: &str) {
    egui::Frame::none()
        .fill(ACCENT_SOFT)
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(8.0, 3.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).color(ACCENT));
        });
}

fn nav_button(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
    let fill = if selected {
        ACCENT_SOFT
    } else if resp.hovered() {
        SURFACE
    } else {
        PANEL
    };
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(10.0), fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label.to_owned(),
        egui::FontId::proportional(15.0),
        if selected { Color32::WHITE } else { TEXT },
    );
    resp
}

fn primary_button(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .color(Color32::WHITE)
                .size(14.0)
                .strong(),
        )
        .fill(ACCENT)
        .rounding(Rounding::same(10.0))
        .min_size(Vec2::new(0.0, 34.0)),
    )
}

fn small_button(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(TEXT).size(12.5))
            .fill(SURFACE)
            .rounding(Rounding::same(8.0))
            .min_size(Vec2::new(0.0, 26.0)),
    )
}

fn stat_card(ui: &mut Ui, title: &str, value: &str) {
    egui::Frame::none()
        .fill(SURFACE)
        .rounding(Rounding::same(14.0))
        .inner_margin(egui::Margin::symmetric(16.0, 14.0))
        .outer_margin(10.0)
        .show(ui, |ui| {
            ui.label(RichText::new(title).size(12.0).color(MUTED));
            ui.label(RichText::new(value).size(17.0).strong());
        });
}
