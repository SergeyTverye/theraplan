use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{Datelike, Local, NaiveDate};
use eframe::egui::{self, pos2, Align, Align2, Color32, Layout, RichText, Rounding, Sense, Ui, Vec2};

use crate::model::{Draft, Session, SessionKind, Settings, DURATIONS, REMINDER_OPTIONS};
use crate::tray;

use crate::reminders;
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
    Edit(u64),
    NewSession,
}

pub struct TheraplanApp {
    sessions: Arc<Mutex<Vec<Session>>>,
    notify_enabled: Arc<Mutex<bool>>,
    settings: Settings,
    tab: Tab,
    view_year: i32,
    view_month: u32,
    selected: NaiveDate,
    draft: Option<Draft>,
    quit_flag: Arc<AtomicBool>,
    pending_quit: bool,
    tray: Option<tray::Tray>,
    toast: Option<(String, Option<Color32>, Instant)>,
    next_id: u64,
}

impl TheraplanApp {
    pub fn new() -> Self {
        let sessions = storage::load_sessions();
        let next_id = sessions.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let sessions = Arc::new(Mutex::new(sessions));
        let settings = storage::load_settings();

        reminders::spawn(sessions.clone(), Arc::new(Mutex::new(settings.notifications)));

        let tray = tray::create();

        let today = Local::now().date_naive();
        Self {
            sessions,
            notify_enabled: Arc::new(Mutex::new(settings.notifications)),
            settings,
            tab: Tab::Calendar,
            view_year: today.year(),
            view_month: today.month(),
            selected: today,
            draft: None,
            quit_flag: Arc::new(AtomicBool::new(false)),
            pending_quit: false,
            tray,
            toast: None,
            next_id,
        }
    }

    fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), None, Instant::now()));
    }

    fn toast_err(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Some(RED), Instant::now()));
    }
}

impl eframe::App for TheraplanApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(tray) = &self.tray {
            tray.poll(ctx, &self.quit_flag);
        }

        if self.quit_flag.load(Ordering::SeqCst) && !self.pending_quit {
            self.pending_quit = true;
            storage::save_sessions(&self.sessions.lock().unwrap());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // Крестик сворачивает окно в трей; полный выход — только из меню трея.
        if ctx.input(|i| i.viewport().close_requested()) && !self.pending_quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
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
                Tab::Overview => self.ui_overview(ui),
                Tab::Settings => self.ui_settings(ui),
            });

        self.draft_window(ctx);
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
        ui.columns(2, |cols| {
            self.ui_month_grid(&mut cols[0]);
            self.ui_day_panel(&mut cols[1]);
        });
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

    fn ui_month_grid(&mut self, ui: &mut Ui) {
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

        let mut by_day: BTreeMap<u32, Vec<(chrono::NaiveTime, u64)>> = BTreeMap::new();
        {
            let g = self.sessions.lock().unwrap();
            for s in g.iter() {
                if s.date.year() == y && s.date.month() == m {
                    by_day.entry(s.date.day()).or_default().push((s.start, s.id));
                }
            }
        }
        for (_, v) in by_day.iter_mut() {
            v.sort();
        }

        let selected = self.selected;
        let cell_w = ((ui.available_width() - 6.0 * 4.0) / 7.0).max(34.0);

        egui::Grid::new("month_grid")
            .spacing([4.0, 4.0])
            .min_col_width(cell_w)
            .show(ui, |ui| {
                for wd in WEEKDAYS {
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(wd).size(12.0).color(MUTED));
                    });
                }
                ui.end_row();

                for _ in 0..offset {
                    ui.allocate_space(Vec2::new(cell_w, 8.0));
                }

                let mut clicked: Option<NaiveDate> = None;
                for day in 1..=days {
                    let date = NaiveDate::from_ymd_opt(y, m, day).unwrap();
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(cell_w, 58.0), Sense::click());

                    let is_sel = date == selected;
                    let is_today = date == today;
                    let fill = if is_sel {
                        ACCENT
                    } else if resp.hovered() {
                        SURFACE_HOVER
                    } else {
                        SURFACE
                    };

                    let painter = ui.painter();
                    painter.rect_filled(rect, Rounding::same(10.0), fill);
                    let num_color = if is_sel { Color32::WHITE } else { TEXT };
                    painter.text(
                        rect.left_top() + Vec2::new(10.0, 7.0),
                        Align2::LEFT_TOP,
                        day.to_string(),
                        egui::FontId::proportional(14.0),
                        num_color,
                    );
                    if is_today && !is_sel {
                        painter.rect_stroke(rect, Rounding::same(10.0), egui::Stroke::new(1.5_f32, ACCENT));
                    }

                    if let Some(list) = by_day.get(&(day)) {
                        let dots = list.len().min(3);
                        let dot_color = if is_sel { Color32::WHITE } else { ACCENT };
                        let mut x = rect.left() + 11.0;
                        for _ in 0..dots {
                            painter.circle_filled(pos2(x, rect.bottom() - 10.0), 2.6, dot_color);
                            x += 8.5;
                        }
                    }

                    if resp.clicked() {
                        clicked = Some(date);
                    }
                }
                ui.end_row();

                if let Some(d) = clicked {
                    self.selected = d;
                }
            });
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

        ui.label(RichText::new(format!("{}", selected.format("%d.%m"))).size(19.0).strong());
        let rel = (selected - today).num_days();
        let rel_text = match rel {
            0 => "сегодня".to_owned(),
            1 => "завтра".to_owned(),
            n if n > 0 => format!("через {n} дн."),
            n => format!("{} дн. назад", -n),
        };
        ui.label(RichText::new(rel_text).size(12.0).color(MUTED));
        ui.add_space(10.0);

        if day_sessions.is_empty() {
            if primary_button(ui, "+  Записать клиента").clicked() {
                self.apply(Action::NewSession);
            }
            ui.add_space(36.0);
            ui.vertical_centered(|ui| {
                ui.add_space(24.0);
                ui.label(RichText::new("Свободный день").size(15.0).color(MUTED));
                ui.label(
                    RichText::new("Сессий не запланировано")
                        .size(12.0)
                        .color(MUTED.gamma_multiply(0.7)),
                );
            });
            return;
        }

        let mut actions: Vec<Action> = Vec::new();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for s in &day_sessions {
                session_card(ui, s, &mut actions);
                ui.add_space(4.0);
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

        ui.add_space(16.0);
        ui.label(RichText::new("Ближайшие сессии").size(16.0).strong());
        ui.add_space(6.0);

        let upcoming: Vec<Session> = {
            let g = self.sessions.lock().unwrap();
            let mut v: Vec<Session> = g
                .iter()
                .filter(|s| s.date >= today)
                .cloned()
                .collect();
            v.sort_by_key(|s| (s.date, s.start));
            v.truncate(10);
            v
        };

        if upcoming.is_empty() {
            ui.label(RichText::new("Пока ничего не запланировано").color(MUTED));
        } else {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for s in &upcoming {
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
                });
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
            Action::Cancel => {
                self.draft = None;
            }
            Action::Save => {
                let Some(d) = self.draft.take() else { return };
                let sid = d.editing_id.unwrap_or(self.next_id);
                match d.build(sid) {
                    Ok(s) => {
                        let is_new = d.editing_id.is_none();
                        let date = s.date;
                        self.upsert(s, is_new);
                        self.selected = date;
                        self.view_year = date.year();
                        self.view_month = date.month();
                        self.toast("Сохранено");
                    }
                    Err(e) => {
                        self.draft = Some(d);
                        self.toast_err(e);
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
                let mut g = self.sessions.lock().unwrap();
                let before = g.len();
                g.retain(|s| s.id != id);
                if g.len() != before {
                    storage::save_sessions(&g);
                }
            }
            Action::Edit(id) => {
                let g = self.sessions.lock().unwrap();
                if let Some(s) = g.iter().find(|s| s.id == id) {
                    self.draft = Some(Draft::from_session(s));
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

                ui.add_space(2.0);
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
                    c[0].label(RichText::new("Стоимость").size(12.5).color(MUTED));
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
