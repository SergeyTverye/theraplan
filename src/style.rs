use eframe::egui::{self, Color32, Rounding, Vec2};

pub const BG: Color32 = Color32::from_rgb(15, 17, 22);
pub const PANEL: Color32 = Color32::from_rgb(23, 26, 33);
pub const SURFACE: Color32 = Color32::from_rgb(30, 34, 43);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(38, 43, 54);
/// Ячейки сетки за пределами месяца: чуть темнее SURFACE, светлее BG.
pub const OUTSIDE: Color32 = Color32::from_rgb(20, 23, 29);
pub const ACCENT: Color32 = Color32::from_rgb(139, 124, 246);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(64, 60, 108);
pub const TEXT: Color32 = Color32::from_rgb(230, 233, 240);
pub const MUTED: Color32 = Color32::from_rgb(138, 144, 160);
pub const GREEN: Color32 = Color32::from_rgb(125, 219, 138);
pub const RED: Color32 = Color32::from_rgb(244, 124, 124);
pub const AMBER: Color32 = Color32::from_rgb(240, 200, 110);

/// Цвета событий развития (мягкие фоны под чипы типа).
pub const TRAINING_SOFT: Color32 = Color32::from_rgb(40, 56, 82);
pub const INTERVISION_SOFT: Color32 = Color32::from_rgb(36, 64, 46);
pub const SUPERVISION_SOFT: Color32 = Color32::from_rgb(80, 62, 34);

/// Яркий цвет чипа/точки для типа события развития.
pub fn kind_color(kind: crate::model::ActivityKind) -> Color32 {
    match kind {
        crate::model::ActivityKind::Training => Color32::from_rgb(96, 165, 250),
        crate::model::ActivityKind::Intervision => GREEN,
        crate::model::ActivityKind::Supervision => AMBER,
    }
}

/// Мягкий фон чипа для типа события развития.
pub fn kind_soft(kind: crate::model::ActivityKind) -> Color32 {
    match kind {
        crate::model::ActivityKind::Training => TRAINING_SOFT,
        crate::model::ActivityKind::Intervision => INTERVISION_SOFT,
        crate::model::ActivityKind::Supervision => SUPERVISION_SOFT,
    }
}

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();

    style.visuals = visuals();
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(14.0, 7.0);
    style.spacing.menu_margin = egui::Margin::symmetric(8.0, 8.0);

    ctx.set_style(style);
}

fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();

    v.panel_fill = PANEL;
    v.window_fill = SURFACE;
    v.extreme_bg_color = BG;
    v.faint_bg_color = SURFACE;
    v.override_text_color = Some(TEXT);
    v.window_rounding = Rounding::same(14.0);
    v.menu_rounding = Rounding::same(12.0);
    v.selection.stroke = egui::Stroke::new(1.0_f32, ACCENT);
    v.selection.bg_fill = ACCENT_SOFT;
    v.widgets = widgets();
    v
}

fn widgets() -> egui::style::Widgets {
    use egui::style::WidgetVisuals;

    let base = |fill: Color32, stroke: egui::Stroke| WidgetVisuals {
        weak_bg_fill: fill,
        bg_fill: fill,
        bg_stroke: stroke,
        fg_stroke: egui::Stroke::new(1.0_f32, TEXT),
        rounding: Rounding::same(10.0),
        expansion: 0.0,
    };

    let mut w = egui::style::Widgets::default();
    w.noninteractive = base(PANEL, egui::Stroke::new(1.0_f32, Color32::from_rgb(44, 49, 62)));
    w.inactive = base(SURFACE, egui::Stroke::NONE);
    w.hovered = base(SURFACE_HOVER, egui::Stroke::NONE);
    w.active = base(ACCENT_SOFT, egui::Stroke::NONE);
    w
}
