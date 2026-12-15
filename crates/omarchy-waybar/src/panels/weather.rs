use cpui::{Key, Sizing, Style, Ui};
use waybar_backends::weather::{
    CitySuggestion, WeatherReport, format_humidity, format_temp, format_wind, weekday_zh,
};
use waybar_ui::theme::OmarchyTheme;
use waybar_ui::widgets::{
    panel_action_button, panel_chip_button, panel_separator, panel_text_action_button,
};

#[derive(Default)]
pub struct WeatherUiState {
    pub editing_location: bool,
    pub search_query: String,
    pub last_searched_query: String,
    pub searching: bool,
    pub search_error: String,
    pub suggestions: Vec<CitySuggestion>,
}

pub enum WeatherUiAction {
    None,
    Refresh,
    ToggleUnit,
    Search(String),
    SelectCity(CitySuggestion),
    AutoLocate,
}

/// 1:1 replica of `plugins/weather/qml/Panel.qml`.
pub fn render_weather_panel(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    report: &WeatherReport,
    imperial: bool,
    auto_location: bool,
    state: &mut WeatherUiState,
) -> WeatherUiAction {
    let mut action = WeatherUiAction::None;
    let fg = theme.foreground;
    let muted_14 = theme.fg_darker(1.4);
    let muted_15 = theme.fg_darker(1.5);

    ui.column().w_fill().gap(16.0).children(|ui| {
        // Hero row: 64px icon + 44px bold temp on left, clickable location + 3 stats on right
        ui.row().w_fill().px(12.0).py(6.0).items_center().children(|ui| {
            ui.row().gap(12.0).items_center().children(|ui| {
                ui.text(&report.icon).text_size(64.0).text_color(fg);
                ui.column().gap(2.0).children(|ui| {
                    ui.text(format_temp(report.temperature_c, imperial, false))
                        .text_size(44.0)
                        .font_bold()
                        .text_color(fg);
                    ui.text(&report.description)
                        .text_size(12.0)
                        .text_color(muted_14);
                });
            });

            ui.spacer();

            ui.column().gap(7.0).children(|ui| {
                let (_, loc_resp) = ui
                    .container(Style::row().w(140.0))
                    .children_with_response(|ui| {
                        ui.text(&report.place)
                            .text_size(13.0)
                            .font_bold()
                            .truncate()
                            .text_color(if state.editing_location { theme.accent } else { fg });
                    });
                if loc_resp.clicked() {
                    state.editing_location = !state.editing_location;
                    if state.editing_location {
                        state.search_query.clear();
                        state.suggestions.clear();
                        state.search_error.clear();
                    }
                }

                for (label, val) in [
                    ("体感", format_temp(report.feels_like_c, imperial, true)),
                    ("风", format_wind(report.wind_kmph, imperial)),
                    ("湿度", format_humidity(report.humidity)),
                ] {
                    ui.row().gap(10.0).children(|ui| {
                        ui.container(Style::row().w(30.0)).children(|ui| {
                            ui.text(label).text_size(12.0).text_color(muted_15);
                        });
                        ui.text(val).text_size(12.0).text_color(fg);
                    });
                }
            });
        });

        // Inline city search
        if state.editing_location {
            ui.column().w_fill().gap(5.0).children(|ui| {
                ui.row().w_fill().gap(6.0).items_center().children(|ui| {
                    ui.text_input(&mut state.search_query)
                        .placeholder("搜索城市，支持中文、拼音或英文")
                        .w_fill();
                    if panel_chip_button(ui, theme, "自动定位", false) {
                        state.editing_location = false;
                        action = WeatherUiAction::AutoLocate;
                    }
                });
                if ui.key_pressed(Key::Enter) && !state.search_query.trim().is_empty() {
                    if let Some(first) = state.suggestions.first().cloned() {
                        state.editing_location = false;
                        action = WeatherUiAction::SelectCity(first);
                    } else {
                        state.last_searched_query = state.search_query.clone();
                        state.searching = true;
                        action = WeatherUiAction::Search(state.search_query.clone());
                    }
                } else if state.search_query.trim().len() >= 2
                    && state.search_query != state.last_searched_query
                {
                    state.last_searched_query = state.search_query.clone();
                    state.searching = true;
                    action = WeatherUiAction::Search(state.search_query.clone());
                }

                if state.searching {
                    ui.text("正在搜索…").text_size(11.0).text_color(muted_14);
                } else if !state.search_error.is_empty() {
                    ui.text(&state.search_error)
                        .text_size(11.0)
                        .text_color(theme.urgent);
                }

                for city in state.suggestions.clone() {
                    let (_, resp) = ui
                        .container(Style::row().w(Sizing::FILL).px(8.0).py(6.0))
                        .hover(|s| s.bg(theme.hover_fill()))
                        .children_with_response(|ui| {
                            let label = if city.description.is_empty() {
                                city.name.clone()
                            } else {
                                format!("{} · {}", city.name, city.description)
                            };
                            ui.text(label).text_size(13.0).truncate().text_color(fg);
                        });
                    if resp.clicked() {
                        state.editing_location = false;
                        action = WeatherUiAction::SelectCity(city);
                    }
                }
            });
        }

        // Separator + clean borderless 3-day forecast (high first, low second, no slash)
        if !report.days.is_empty() {
            panel_separator(ui, theme);
            ui.row().w_fill().children(|ui| {
                for day in &report.days {
                    ui.container(
                        Style::column()
                            .w(Sizing::FILL)
                            .gap(6.0)
                            .items_center(),
                    )
                    .children(|ui| {
                        ui.text(weekday_zh(day.date))
                            .text_size(11.0)
                            .text_color(muted_14);
                        ui.text(&day.icon).text_size(28.0).text_color(fg);
                        ui.row().gap(8.0).children(|ui| {
                            ui.text(format_temp(day.max_c, imperial, false))
                                .text_size(13.0)
                                .text_color(fg);
                            ui.text(format_temp(day.min_c, imperial, false))
                                .text_size(13.0)
                                .text_color(muted_15);
                        });
                    });
                }
            });
        }

        // Footer: status on left, 3 borderless PanelActionButtons (°C/°F, 󰍎, 󰑐) on right
        ui.row().w_fill().gap(6.0).items_center().children(|ui| {
            let status = if report.source.is_empty() {
                "正在获取天气…".to_string()
            } else {
                format!("数据来源：{}", report.source)
            };
            ui.text(status).text_size(11.0).text_color(muted_15);
            ui.spacer();
            let unit_label = if imperial { "°F" } else { "°C" };
            if panel_text_action_button(ui, theme, unit_label, false) {
                action = WeatherUiAction::ToggleUnit;
            }
            if panel_action_button(ui, theme, "󰍎", auto_location) {
                action = WeatherUiAction::AutoLocate;
            }
            if panel_action_button(ui, theme, "󰑐", false) {
                action = WeatherUiAction::Refresh;
            }
        });
    });

    action
}
