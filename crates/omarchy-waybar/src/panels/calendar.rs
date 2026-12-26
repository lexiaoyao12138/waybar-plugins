use chrono::{Datelike, Local, Weekday};
use cpui::{FontWeight, Sizing, Style, Ui};
use waybar_backends::clock::{
    CalendarCell, CalendarWeek, MONTH_GRID_ROWS, month_grid, step_month, weekday_headers,
    year_progress,
};
use waybar_backends::config::ClockSettings;
use waybar_ui::theme::{OmarchyTheme, with_alpha};
use waybar_ui::widgets::{ACTION_SIZE, flat_progress_bar, panel_action_button};

const WEEK_W: f32 = 32.0;
const GUTTER: f32 = 14.0;
const CELL: f32 = 52.0;
const CELL_GAP: f32 = 2.0;
const ROW_GAP: f32 = 3.0;
const DAYS_LEFT: f32 = WEEK_W + GUTTER + 2.0 * CELL_GAP;
const GRID_W: f32 = DAYS_LEFT + CELL * 7.0 + CELL_GAP * 6.0;

const GAP: u32 = 8;
const HERO: u32 = 64;
const LINE: u32 = 16;
const YEAR_TOP: u32 = 6;
const GRID_TOP: u32 = 12;
const FOOTER_TOP: u32 = 4;
pub const CALENDAR_WIDTH: u32 = super::PANEL_INSETS + GRID_W as u32;
const GRID_HEIGHT: u32 = GRID_TOP + LINE + MONTH_GRID_ROWS as u32 * (CELL + ROW_GAP) as u32;
pub const CALENDAR_HEIGHT: u32 =
    super::PANEL_INSETS + HERO + 3 * GAP + YEAR_TOP + LINE + GRID_HEIGHT + FOOTER_TOP + ACTION_SIZE;

pub struct CalendarUiState {
    pub view_year: i32,
    pub view_month: u32,
}

impl Default for CalendarUiState {
    fn default() -> Self {
        let today = Local::now().date_naive();
        Self {
            view_year: today.year(),
            view_month: today.month(),
        }
    }
}

pub enum CalendarUiAction {
    None,
    ToggleWeekStart,
}

fn weekday_row(ui: &mut Ui<'_>, theme: &OmarchyTheme, start_sunday: bool) -> bool {
    let mut toggle = false;
    ui.row()
        .w(GRID_W)
        .gap(CELL_GAP)
        .items_center()
        .children(|ui| {
            let (_, week) = ui
                .container(Style::row().size(WEEK_W, LINE as f32).center())
                .hover(|s| s.bg(theme.hover_fill()))
                .children_with_response(|ui| {
                    ui.text("周")
                        .text_size(11.0)
                        .font_bold()
                        .text_color(theme.fg_darker(1.9));
                });
            toggle = week.clicked();
            ui.container(Style::row().size(GUTTER, LINE as f32));
            for title in weekday_headers(start_sunday) {
                ui.container(Style::row().size(CELL, LINE as f32).center())
                    .children(|ui| {
                        ui.text(title)
                            .text_size(11.0)
                            .font_bold()
                            .text_color(theme.fg_darker(1.5));
                    });
            }
        });
    toggle
}

fn calendar_day(ui: &mut Ui<'_>, theme: &OmarchyTheme, cell: &CalendarCell) {
    let day_color = if cell.is_today {
        theme.accent
    } else if !cell.in_month {
        theme.fg_darker(2.2)
    } else if matches!(cell.date.weekday(), Weekday::Sat | Weekday::Sun) {
        theme.fg_darker(1.45)
    } else {
        theme.foreground
    };
    let sub_color = if !cell.in_month {
        theme.fg_darker(2.2)
    } else if cell.is_solar_term {
        theme.accent
    } else {
        theme.fg_darker(1.5)
    };
    let weight = |bold| {
        if bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        }
    };
    let mut style = Style::column().size(CELL, CELL).gap(2.0).center();
    if cell.is_today {
        style = style.border(1.0, with_alpha(theme.accent, 0.7));
    }
    ui.container(style).children(|ui| {
        ui.text(cell.date.day())
            .text_size(14.0)
            .tabular_nums(true)
            .font_weight(weight(cell.is_today))
            .text_color(day_color);
        if !cell.lunar.is_empty() {
            ui.text(&cell.lunar)
                .text_size(11.0)
                .font_weight(weight(cell.is_solar_term))
                .text_color(sub_color);
        }
    });
}

fn calendar_week(ui: &mut Ui<'_>, theme: &OmarchyTheme, week: &CalendarWeek) {
    ui.row()
        .w(GRID_W)
        .gap(CELL_GAP)
        .items_center()
        .children(|ui| {
            ui.container(Style::row().size(WEEK_W, CELL).center())
                .children(|ui| {
                    ui.text(week.iso_week)
                        .text_size(11.0)
                        .tabular_nums(true)
                        .text_color(theme.fg_darker(1.9));
                });
            ui.container(Style::row().size(GUTTER, CELL).justify_center())
                .children(|ui| {
                    ui.container(
                        Style::column()
                            .size(1.0, CELL)
                            .bg(with_alpha(theme.foreground, 0.10)),
                    );
                });
            for cell in &week.days {
                calendar_day(ui, theme, cell);
            }
        });
}

fn calendar_grid(ui: &mut Ui<'_>, theme: &OmarchyTheme, month: u32, weeks: &[CalendarWeek]) {
    let height = (CELL + ROW_GAP) * weeks.len() as f32 - ROW_GAP;
    ui.container(Style::stack().size(GRID_W, height))
        .children(|ui| {
            ui.container(Style::row().size(GRID_W, height).pl(DAYS_LEFT).center())
                .children(|ui| {
                    ui.text(month)
                        .text_size(height * 0.76)
                        .line_height(height)
                        .font_bold()
                        .text_color(with_alpha(theme.foreground, 0.065));
                });
            ui.column().w(GRID_W).gap(ROW_GAP).children(|ui| {
                for week in weeks {
                    calendar_week(ui, theme, week);
                }
            });
        });
}

pub fn render_calendar_panel(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    settings: &ClockSettings,
    state: &mut CalendarUiState,
) -> CalendarUiAction {
    let mut action = CalendarUiAction::None;
    let today = Local::now().date_naive();
    let fg = theme.foreground;
    let muted_15 = theme.fg_darker(1.5);
    let start_sunday = settings.week_start_day.eq_ignore_ascii_case("sunday");

    let panel = ui.column().w_fill().gap(GAP as f32);
    panel.items_center().children(|ui| {
        let (_, hero_resp) = ui
            .container(Style::row().h(HERO as f32).gap(22.0).items_center())
            .children_with_response(|ui| {
                ui.text("󰃭").text_size(48.0).text_color(fg);
                ui.text(format!("{}月{}日", today.month(), today.day()))
                    .text_size(52.0)
                    .font_bold()
                    .text_color(fg);
            });
        if hero_resp.clicked() {
            state.view_year = today.year();
            state.view_month = today.month();
        }

        let yp = year_progress(today);
        ui.row()
            .w(GRID_W)
            .h((YEAR_TOP + LINE) as f32)
            .pt(YEAR_TOP as f32)
            .gap(12.0)
            .items_center()
            .children(|ui| {
                ui.text(format!("{}", today.year()))
                    .text_size(12.0)
                    .text_color(muted_15);
                ui.container(Style::row().w(Sizing::FILL).items_center())
                    .children(|ui| {
                        flat_progress_bar(ui, fg, theme.accent, yp);
                    });
                ui.text(format!("{}%", (yp * 100.0).round() as i32))
                    .text_size(12.0)
                    .tabular_nums(true)
                    .text_color(fg);
            });

        let weeks = month_grid(state.view_year, state.view_month, start_sunday, today);
        let grid = ui.column().w(GRID_W).pt(GRID_TOP as f32).gap(ROW_GAP);
        grid.children(|ui| {
            if weekday_row(ui, theme, start_sunday) {
                action = CalendarUiAction::ToggleWeekStart;
            }
            calendar_grid(ui, theme, state.view_month, &weeks);
        });

        let footer = ui.row().w(GRID_W).pt(FOOTER_TOP as f32);
        footer.items_center().children(|ui| {
            if panel_action_button(ui, theme, "󰅁", false) {
                let (y, m) = step_month(state.view_year, state.view_month, -1);
                state.view_year = y;
                state.view_month = m;
            }
            ui.spacer();
            ui.text(format!("{}年{}月", state.view_year, state.view_month))
                .text_size(13.0)
                .text_color(theme.fg_darker(1.4));
            ui.spacer();
            if panel_action_button(ui, theme, "󰅂", false) {
                let (y, m) = step_month(state.view_year, state.view_month, 1);
                state.view_year = y;
                state.view_month = m;
            }
        });
    });

    action
}
