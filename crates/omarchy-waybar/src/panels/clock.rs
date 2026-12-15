use chrono::{Datelike, Local, Weekday};
use cpui::{Sizing, Style, Ui};
use waybar_backends::clock::{
    life_progress, month_grid, step_month, weekday_headers, year_progress,
};
use waybar_backends::config::ClockSettings;
use waybar_ui::theme::{OmarchyTheme, with_alpha};
use waybar_ui::widgets::{flat_progress_bar, panel_action_button, panel_chip_button};

pub struct ClockUiState {
    pub view_year: i32,
    pub view_month: u32,
    pub editing_life: bool,
    pub birth_year_input: String,
    pub life_exp_input: String,
}

impl Default for ClockUiState {
    fn default() -> Self {
        let today = Local::now().date_naive();
        Self {
            view_year: today.year(),
            view_month: today.month(),
            editing_life: false,
            birth_year_input: String::new(),
            life_exp_input: "90".to_string(),
        }
    }
}

pub enum ClockUiAction {
    None,
    ToggleWeekStart,
    SaveLife { birth_year: i32, life_expectancy: i32 },
}

/// 1:1 replica of `plugins/clock/qml/Panel.qml`:
/// 1. Hero (`󰃭` 48px + `12月16日` 52px bold)
/// 2. Year progress bar (`2026` — flat 6px accent bar — `96%`) + optional Memento Mori bar
/// 3. Month grid (week col + vertical hairline divider + 7×6 sharp 52×52 cells with lunar/solar terms)
/// 4. Bottom month navigation (`󰅁` — `2026年12月` — `󰅂`)
pub fn render_clock_panel(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    settings: &ClockSettings,
    state: &mut ClockUiState,
) -> ClockUiAction {
    let mut action = ClockUiAction::None;
    let today = Local::now().date_naive();
    let fg = theme.foreground;
    let muted_15 = theme.fg_darker(1.5);
    let muted_19 = theme.fg_darker(1.9);
    let muted_22 = theme.fg_darker(2.2);
    let start_sunday = settings.week_start_day.eq_ignore_ascii_case("sunday");
    let transparent = with_alpha(fg, 0.0);

    // Exact grid geometry from Panel.qml (scaled cleanly inside 560px card: 560 - 28 = 532px inner)
    let week_col_w = 32.0_f32;
    let gutter_w = 14.0_f32;
    let cell_w = 52.0_f32;
    let cell_h = 52.0_f32;
    let cell_gap = 2.0_f32;
    let grid_w = week_col_w + cell_gap + gutter_w + cell_gap + cell_w * 7.0 + cell_gap * 6.0;

    ui.column().w_fill().gap(8.0).items_center().children(|ui| {
        // 1. Hero
        let (_, hero_resp) = ui
            .container(Style::row().gap(22.0).items_center())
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

        // 2. Year progress bar (directly below Hero, matching Panel.qml)
        let yp = year_progress(today);
        if !state.editing_life {
            let (_, yr_resp) = ui
                .container(Style::row().w(grid_w).pt(6.0).gap(12.0).items_center())
                .children_with_response(|ui| {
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
            if yr_resp.clicked() {
                state.editing_life = true;
                state.birth_year_input = if settings.birth_year > 0 {
                    settings.birth_year.to_string()
                } else {
                    String::new()
                };
                state.life_exp_input = settings.life_expectancy.to_string();
            }
        } else {
            ui.row().w(grid_w).pt(4.0).gap(8.0).items_center().children(|ui| {
                ui.text("出生").text_size(12.0).text_color(muted_15);
                ui.text_input(&mut state.birth_year_input)
                    .placeholder("年份")
                    .w(72.0);
                ui.text("预期").text_size(12.0).text_color(muted_15);
                ui.text_input(&mut state.life_exp_input)
                    .placeholder("90")
                    .w(56.0);
                if panel_chip_button(ui, theme, "保存", true) {
                    let by = state.birth_year_input.trim().parse::<i32>().unwrap_or(0);
                    let le = state
                        .life_exp_input
                        .trim()
                        .parse::<i32>()
                        .unwrap_or(90)
                        .clamp(1, 150);
                    state.editing_life = false;
                    action = ClockUiAction::SaveLife {
                        birth_year: by,
                        life_expectancy: le,
                    };
                }
                if panel_chip_button(ui, theme, "取消", false) {
                    state.editing_life = false;
                }
            });
        }

        // Optional Memento Mori bar (only visible when birth_year > 0, matching Panel.qml!)
        if let Some(lp) = life_progress(settings.birth_year, settings.life_expectancy, today.year()) {
            ui.row().w(grid_w).gap(12.0).items_center().children(|ui| {
                ui.text("人生")
                    .text_size(12.0)
                    .text_color(muted_15);
                ui.container(Style::row().w(Sizing::FILL).items_center())
                    .children(|ui| {
                        flat_progress_bar(ui, fg, theme.accent, lp);
                    });
                ui.text(format!("{}%", (lp * 100.0).round() as i32))
                    .text_size(12.0)
                    .tabular_nums(true)
                    .text_color(fg);
            });
        }

        // 3. Month grid (with top margin 14px matching Panel.qml y: Style.space(18))
        let headers = weekday_headers(start_sunday);
        let weeks = month_grid(state.view_year, state.view_month, start_sunday, today);

        ui.column().w(grid_w).pt(12.0).gap(3.0).children(|ui| {
            // Weekday header row
            ui.row().w(grid_w).gap(cell_gap).items_center().children(|ui| {
                let (_, wk_resp) = ui
                    .container(
                        Style::row()
                            .size(week_col_w, 16.0)
                            .items_center()
                            .justify_center(),
                    )
                    .hover(|s| s.bg(theme.hover_fill()))
                    .children_with_response(|ui| {
                        ui.text("周")
                            .text_size(11.0)
                            .font_bold()
                            .text_color(muted_19);
                    });
                if wk_resp.clicked() {
                    action = ClockUiAction::ToggleWeekStart;
                }

                ui.container(Style::row().size(gutter_w, 16.0));

                for h in headers {
                    ui.container(
                        Style::row()
                            .size(cell_w, 16.0)
                            .items_center()
                            .justify_center(),
                    )
                    .children(|ui| {
                        ui.text(h)
                            .text_size(11.0)
                            .font_bold()
                            .text_color(muted_15);
                    });
                }
            });

            // 6 week rows with vertical hairline divider in the gutter
            for week in &weeks {
                ui.row().w(grid_w).gap(cell_gap).items_center().children(|ui| {
                    ui.container(
                        Style::row()
                            .size(week_col_w, cell_h)
                            .items_center()
                            .justify_center(),
                    )
                    .children(|ui| {
                        ui.text(format!("{}", week.iso_week))
                            .text_size(11.0)
                            .tabular_nums(true)
                            .text_color(muted_19);
                    });

                    // Gutter with centered 1px vertical hairline (opacity 0.10)
                    ui.container(
                        Style::row()
                            .size(gutter_w, cell_h)
                            .justify_center(),
                    )
                    .children(|ui| {
                        ui.container(
                            Style::column()
                                .size(1.0, cell_h)
                                .bg(with_alpha(fg, 0.10)),
                        );
                    });

                    for cell in &week.days {
                        let is_weekend = matches!(
                            cell.date.weekday(),
                            Weekday::Sat | Weekday::Sun
                        );
                        let day_color = if cell.in_month {
                            if is_weekend {
                                theme.fg_darker(1.45)
                            } else {
                                fg
                            }
                        } else {
                            muted_22
                        };
                        let sub_color = if !cell.in_month {
                            muted_22
                        } else if cell.is_solar_term {
                            theme.accent
                        } else {
                            muted_15
                        };

                        ui.container(
                            Style::column()
                                .size(cell_w, cell_h)
                                .gap(2.0)
                                .items_center()
                                .justify_center()
                                .border(
                                    if cell.is_today { 1.0 } else { 0.0 },
                                    if cell.is_today {
                                        theme.normal_border()
                                    } else {
                                        transparent
                                    },
                                ),
                        )
                        .children(|ui| {
                            if cell.is_today {
                                ui.text(format!("{}", cell.date.day()))
                                    .text_size(13.0)
                                    .font_bold()
                                    .tabular_nums(true)
                                    .text_color(day_color);
                            } else {
                                ui.text(format!("{}", cell.date.day()))
                                    .text_size(13.0)
                                    .tabular_nums(true)
                                    .text_color(day_color);
                            }
                            if !cell.lunar.is_empty() {
                                if cell.is_solar_term {
                                    ui.text(&cell.lunar)
                                        .text_size(10.0)
                                        .font_bold()
                                        .text_color(sub_color);
                                } else {
                                    ui.text(&cell.lunar)
                                        .text_size(10.0)
                                        .text_color(sub_color);
                                }
                            }
                        });
                    }
                });
            }
        });

        // 4. Bottom month navigation (`󰅁` — `2026年12月` — `󰅂`, matching Panel.qml!)
        ui.row().w(grid_w).pt(4.0).items_center().children(|ui| {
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
