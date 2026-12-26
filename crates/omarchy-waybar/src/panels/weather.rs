use cpui::{Key, Sizing, Style, Ui};
use waybar_backends::weather::{
    CityWeather, SavedLocation, WeatherBoard, WeatherReport, format_humidity, format_temp,
    format_wind, weekday_zh,
};
use waybar_ui::theme::{OmarchyTheme, with_alpha};
use waybar_ui::widgets::{panel_action_button, panel_separator, panel_text_action_button};

mod picker;
use picker::CityPicker;

const HEADER: u32 = 36;
const HERO: u32 = 88;
const CITY_HEADING: u32 = 42;
const CITY_ROW: u32 = 48;
const FOOTER: u32 = 28;
const VISIBLE: usize = 5;

#[derive(Default)]
pub struct WeatherUiState {
    pub picker: Option<CityPicker>,
    pub selected: usize,
    pub editing: bool,
    pub save_error: bool,
    reveal: bool,
}

impl WeatherUiState {
    pub fn cancel(&mut self) -> bool {
        let changed = self.picker.take().is_some() || self.editing;
        self.editing = false;
        self.save_error = false;
        changed
    }

    pub fn select(&mut self, index: usize) {
        self.cancel();
        self.selected = index;
        self.reveal = true;
    }

    pub fn removed(&mut self, index: usize, count: usize) {
        if self.selected == index {
            self.selected = 0;
            self.reveal = true;
        } else if self.selected > index {
            self.selected -= 1;
        }
        self.editing = count > 1;
    }
}

pub enum WeatherUiAction {
    Refresh,
    ToggleUnit,
    Search(String),
    Add(SavedLocation),
    Remove(usize),
    SetPrimary(usize),
    AutoLocate,
}

pub fn weather_panel_height(board: &WeatherBoard, state: &WeatherUiState) -> u32 {
    if let Some(picker) = &state.picker {
        return picker.height();
    }
    super::PANEL_INSETS
        + HEADER
        + HERO
        + 1
        + forecast_height(&board.cities()[state.selected].report)
        + 1
        + CITY_HEADING
        + CITY_ROW * board.cities().len().min(VISIBLE) as u32
        + FOOTER
}

fn header(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    board: &WeatherBoard,
    selected: usize,
) -> Option<WeatherUiAction> {
    let mut action = None;
    let city = &board.cities()[selected];
    ui.row()
        .w_fill()
        .h(HEADER as f32)
        .px(8.0)
        .gap(4.0)
        .items_center()
        .children(|ui| {
            ui.column().w_fill().children(|ui| {
                ui.text(&city.report.place)
                    .text_size(19.0)
                    .font_bold()
                    .truncate()
                    .text_color(theme.foreground);
            });
            if selected != 0 && panel_text_action_button(ui, theme, "设为默认", true) {
                action = Some(WeatherUiAction::SetPrimary(selected));
            }
            let unit = if board.imperial() { "°F" } else { "°C" };
            if panel_text_action_button(ui, theme, unit, false) {
                action = Some(WeatherUiAction::ToggleUnit);
            }
            if panel_action_button(ui, theme, "󰍎", board.primary().location.automatic()) {
                action = Some(WeatherUiAction::AutoLocate);
            }
            if panel_action_button(ui, theme, "󰑐", city.refreshing()) {
                action = Some(WeatherUiAction::Refresh);
            }
        });
    action
}

fn conditions(ui: &mut Ui<'_>, theme: &OmarchyTheme, city: &CityWeather, imperial: bool) {
    let report = &city.report;
    ui.row()
        .w_fill()
        .h(HERO as f32)
        .px(12.0)
        .gap(14.0)
        .items_center()
        .children(|ui| {
            ui.container(Style::row().size(66.0, 72.0).center())
                .children(|ui| {
                    ui.text(&report.icon)
                        .text_size(55.0)
                        .text_color(theme.accent);
                });
            ui.column().w_fill().children(|ui| {
                ui.text(format_temp(report.temperature_c, imperial, false))
                    .text_size(42.0)
                    .tabular_nums(true)
                    .font_bold()
                    .text_color(theme.foreground);
                let detail = if city.location.region.is_empty() {
                    report.description.clone()
                } else {
                    format!("{} · {}", report.description, city.location.region)
                };
                ui.text(detail)
                    .text_size(12.0)
                    .truncate()
                    .text_color(theme.fg_darker(1.25));
            });
            ui.column().w(126.0).gap(5.0).children(|ui| {
                for (label, value) in [
                    ("体感", format_temp(report.feels_like_c, imperial, true)),
                    ("湿度", format_humidity(report.humidity)),
                    ("风速", format_wind(report.wind_kmph, imperial)),
                ] {
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.text(label)
                            .text_size(12.0)
                            .text_color(theme.fg_darker(1.4));
                        ui.spacer();
                        ui.text(value)
                            .text_size(13.0)
                            .tabular_nums(true)
                            .text_color(theme.foreground);
                    });
                }
            });
        });
}

fn temperature_range(ui: &mut Ui<'_>, theme: &OmarchyTheme, high: f64, low: f64, imperial: bool) {
    ui.text(format!("↑{}", format_temp(high, imperial, false)))
        .tabular_nums(true)
        .text_size(13.0)
        .text_color(theme.foreground);
    ui.text(format!("↓{}", format_temp(low, imperial, false)))
        .tabular_nums(true)
        .text_size(13.0)
        .text_color(theme.fg_darker(1.55));
}

fn forecast_height(report: &WeatherReport) -> u32 {
    if report.days.is_empty() { 36 } else { 76 }
}

fn forecast(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    report: &WeatherReport,
    imperial: bool,
    loading: bool,
) {
    ui.row()
        .w_fill()
        .h(forecast_height(report) as f32)
        .center()
        .children(|ui| {
            if report.days.is_empty() {
                ui.text(if loading {
                    "正在获取预报…"
                } else {
                    "暂无预报"
                })
                .text_size(13.0)
                .text_color(theme.fg_darker(1.4));
                return;
            }
            for day in &report.days {
                ui.column().w_fill().gap(5.0).items_center().children(|ui| {
                    ui.text(format!(
                        "{}  {}",
                        weekday_zh(day.date),
                        day.date.format("%-m/%-d")
                    ))
                    .text_size(12.0)
                    .text_color(theme.fg_darker(1.25));
                    ui.row().gap(6.0).items_center().children(|ui| {
                        ui.container(Style::row().size(32.0, 30.0).center())
                            .children(|ui| {
                                ui.text(&day.icon)
                                    .text_size(24.0)
                                    .text_color(theme.foreground);
                            });
                        temperature_range(ui, theme, day.max_c, day.min_c, imperial);
                    });
                });
            }
        });
}

fn city_heading(ui: &mut Ui<'_>, theme: &OmarchyTheme, count: usize, state: &mut WeatherUiState) {
    ui.row()
        .w_fill()
        .h(CITY_HEADING as f32)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .children(|ui| {
            ui.text("我的城市")
                .text_size(15.0)
                .font_bold()
                .text_color(theme.foreground);
            ui.text(count)
                .text_size(12.0)
                .tabular_nums(true)
                .text_color(theme.fg_darker(1.35));
            ui.spacer();
            let label = if state.editing { "完成" } else { "编辑" };
            if count > 1 && panel_text_action_button(ui, theme, label, state.editing) {
                state.editing = !state.editing;
                state.save_error = false;
                ui.request_repaint();
            }
            if panel_text_action_button(ui, theme, "+ 添加城市", true) {
                state.cancel();
                state.picker = Some(CityPicker::default());
                ui.request_repaint();
            }
        });
}

fn city_summary(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    city: &CityWeather,
    primary: bool,
    selected: bool,
    imperial: bool,
) {
    let report = &city.report;
    let tone = if selected {
        theme.accent
    } else {
        theme.foreground
    };
    ui.container(Style::row().size(30.0, 36.0).center())
        .children(|ui| {
            ui.text(&report.icon).text_size(23.0).text_color(tone);
        });
    ui.column().w_fill().gap(1.0).children(|ui| {
        ui.text(&report.place)
            .font_bold()
            .truncate()
            .text_size(14.0)
            .text_color(tone);
        if !city.location.region.is_empty() {
            ui.text(&city.location.region)
                .truncate()
                .text_size(10.0)
                .text_color(theme.fg_darker(1.4));
        }
    });
    if primary {
        let tag = if city.location.automatic() {
            "自动"
        } else {
            "默认"
        };
        ui.text(tag).text_size(11.0).text_color(theme.accent);
    }
    let status = if city.failed() {
        "更新失败"
    } else {
        &report.description
    };
    ui.container(Style::row().w(54.0).center()).children(|ui| {
        ui.text(status)
            .text_size(12.0)
            .text_color(if city.failed() {
                theme.urgent
            } else {
                theme.fg_darker(1.2)
            });
    });
    ui.container(Style::row().w(90.0).gap(7.0).center())
        .children(|ui| {
            temperature_range(ui, theme, report.today_max_c, report.today_min_c, imperial);
        });
    ui.container(Style::row().w(62.0).justify_end())
        .children(|ui| {
            ui.text(format_temp(report.temperature_c, imperial, false))
                .tabular_nums(true)
                .font_bold()
                .text_size(21.0)
                .text_color(tone);
        });
}

fn city_row(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    board: &WeatherBoard,
    index: usize,
    state: &mut WeatherUiState,
) -> Option<WeatherUiAction> {
    let city = &board.cities()[index];
    let selected = index == state.selected;
    let bg = if selected {
        theme.selected_fill()
    } else {
        with_alpha(theme.foreground, 0.0)
    };
    let mut action = None;
    ui.row()
        .w_fill()
        .h(CITY_ROW as f32)
        .items_center()
        .children(|ui| {
            let (_, row) = ui
                .container(
                    Style::row()
                        .w(Sizing::FILL)
                        .h(CITY_ROW as f32 - 3.0)
                        .px(10.0)
                        .gap(9.0)
                        .items_center()
                        .rounded(9.0)
                        .bg(bg),
                )
                .hover(|s| s.bg(theme.hover_fill()))
                .children_with_response(|ui| {
                    city_summary(ui, theme, city, index == 0, selected, board.imperial());
                });
            if row.clicked() {
                state.selected = index;
                ui.request_repaint();
            }
            if state.editing && index == 0 {
                ui.container(Style::row().size(28.0, 28.0));
            } else if state.editing && panel_action_button(ui, theme, "󰅖", false) {
                action = Some(WeatherUiAction::Remove(index));
            }
        });
    action
}

fn city_list(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    board: &WeatherBoard,
    state: &mut WeatherUiState,
) -> Option<WeatherUiAction> {
    let mut action = None;
    let list = super::panel_list(ui, board.cities().len(), VISIBLE)
        .row_height(CITY_ROW as f32)
        .show(|ui, index| {
            if let Some(request) = city_row(ui, theme, board, index, state) {
                action = Some(request);
            }
        });
    if std::mem::take(&mut state.reveal) {
        ui.scroll_to_row(&list, state.selected);
    }
    action
}

fn footer(ui: &mut Ui<'_>, theme: &OmarchyTheme, city: &CityWeather, save_error: bool) {
    let message = match (city.updated, city.refreshing(), city.failed()) {
        (Some(time), _, true) => format!("更新失败，显示 {} 的天气", time.format("%H:%M")),
        (None, _, true) => "获取天气失败，请刷新重试".into(),
        (_, true, _) => "正在更新天气…".into(),
        (Some(time), _, _) => format!("{} 更新", time.format("%H:%M")),
        _ => String::new(),
    };
    ui.row()
        .w_fill()
        .h(FOOTER as f32)
        .px(8.0)
        .items_center()
        .children(|ui| {
            let muted = theme.fg_darker(1.4);
            let status = if save_error {
                "城市设置保存失败"
            } else {
                &message
            };
            ui.text(status)
                .text_size(11.0)
                .text_color(if save_error || city.failed() {
                    theme.urgent
                } else {
                    muted
                });
            ui.spacer();
            ui.text(&city.report.source)
                .text_size(11.0)
                .text_color(muted);
        });
}

pub fn render_weather_panel(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    board: &WeatherBoard,
    state: &mut WeatherUiState,
) -> Option<WeatherUiAction> {
    if let Some(picker) = &mut state.picker {
        let (action, cancel) = picker.render(ui, theme, board, state.save_error);
        if cancel {
            state.cancel();
            ui.request_repaint();
        }
        return action;
    }
    let count = board.cities().len();
    if ui.take_key(Key::Down) {
        state.selected = (state.selected + 1).min(count - 1);
        state.reveal = true;
    }
    if ui.take_key(Key::Up) {
        state.selected = state.selected.saturating_sub(1);
        state.reveal = true;
    }
    let city = &board.cities()[state.selected];
    let mut action = None;
    ui.column().w_fill().h_fill().children(|ui| {
        action = header(ui, theme, board, state.selected);
        conditions(ui, theme, city, board.imperial());
        panel_separator(ui, theme);
        forecast(ui, theme, &city.report, board.imperial(), city.refreshing());
        panel_separator(ui, theme);
        city_heading(ui, theme, count, state);
        action = city_list(ui, theme, board, state).or(action.take());
        footer(ui, theme, city, state.save_error);
    });
    action
}
