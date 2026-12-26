use cpui::{Key, Sizing, Style, Ui};
use waybar_backends::weather::{CitySuggestion, SavedLocation, WeatherBoard};
use waybar_ui::theme::{OmarchyTheme, with_alpha};
use waybar_ui::widgets::panel_text_action_button;

use super::WeatherUiAction;

#[derive(Default)]
pub struct CityPicker {
    query: String,
    searching: bool,
    failed: bool,
    results: Vec<SavedLocation>,
    selected: usize,
}

impl CityPicker {
    pub fn finish(&mut self, query: &str, result: Result<Vec<CitySuggestion>, String>) {
        if self.query.trim() != query {
            return;
        }
        self.searching = false;
        self.failed = result.is_err();
        self.results = result
            .unwrap_or_default()
            .into_iter()
            .map(Into::into)
            .collect();
        self.selected = 0;
    }

    fn search(&mut self) -> Option<WeatherUiAction> {
        self.results.clear();
        self.selected = 0;
        self.failed = false;
        self.searching = self.query.trim().chars().count() >= 2;
        self.searching
            .then(|| WeatherUiAction::Search(self.query.trim().to_owned()))
    }

    fn shortcuts(&mut self, ui: &mut Ui<'_>, theme: &OmarchyTheme) -> Option<WeatherUiAction> {
        let mut action = None;
        ui.column().w_fill().pt(10.0).gap(10.0).children(|ui| {
            ui.text("常用城市")
                .font_bold()
                .text_size(13.0)
                .text_color(theme.fg_darker(1.25));
            for cities in [
                ["北京", "上海", "广州", "深圳"],
                ["杭州", "成都", "重庆", "西安"],
                ["武汉", "南京", "苏州", "青岛"],
                ["东京", "伦敦", "纽约", "悉尼"],
            ] {
                ui.row().w_fill().gap(10.0).children(|ui| {
                    for name in cities {
                        let (_, button) = ui
                            .container(
                                Style::row()
                                    .w(Sizing::FILL)
                                    .h(44.0)
                                    .center()
                                    .rounded(8.0)
                                    .bg(theme.normal_fill()),
                            )
                            .hover(|s| s.bg(theme.hover_fill()))
                            .children_with_response(|ui| {
                                ui.text(name).text_size(14.0).text_color(theme.foreground);
                            });
                        if button.clicked() {
                            self.query = name.into();
                            action = self.search();
                        }
                    }
                });
            }
            ui.row().w_fill().pt(14.0).justify_center().children(|ui| {
                ui.text("↑ ↓ 选择城市    回车添加    Esc 返回")
                    .text_size(12.0)
                    .text_color(theme.fg_darker(1.4));
            });
        });
        action
    }

    fn results(
        &mut self,
        ui: &mut Ui<'_>,
        theme: &OmarchyTheme,
        board: &WeatherBoard,
        submitted: bool,
        down: bool,
        up: bool,
    ) -> Option<WeatherUiAction> {
        if self.results.is_empty() {
            let status = if self.searching {
                "正在搜索…"
            } else if self.failed {
                "搜索失败，按回车重试"
            } else if self.query.trim().chars().count() < 2 {
                "请至少输入两个字符"
            } else {
                "未找到城市，请尝试拼音或英文名"
            };
            ui.container(Style::row().w_fill().h_fill().center())
                .children(|ui| {
                    ui.text(status).text_size(13.0).text_color(if self.failed {
                        theme.urgent
                    } else {
                        theme.fg_darker(1.3)
                    });
                });
            if submitted && !self.searching {
                return self.search();
            }
            return None;
        }

        if down {
            self.selected = (self.selected + 1).min(self.results.len() - 1);
        } else if up {
            self.selected = self.selected.saturating_sub(1);
        }
        if submitted {
            return Some(WeatherUiAction::Add(self.results[self.selected].clone()));
        }
        let mut action = None;
        let list = ui
            .list(self.results.len())
            .row_height(50.0)
            .fill()
            .show(|ui, i| {
                let city = &self.results[i];
                let selected = i == self.selected;
                if result_row(ui, theme, city, selected, board.index_of(city).is_some()) {
                    action = Some(WeatherUiAction::Add(city.clone()));
                }
            });
        if up || down {
            ui.scroll_to_row(&list, self.selected);
        }
        action
    }

    pub fn render(
        &mut self,
        ui: &mut Ui<'_>,
        theme: &OmarchyTheme,
        board: &WeatherBoard,
        save_error: bool,
    ) -> (Option<WeatherUiAction>, bool) {
        let mut action = None;
        let mut cancel = false;
        ui.column().w_fill().h_fill().gap(10.0).children(|ui| {
            ui.row()
                .w_fill()
                .h(32.0)
                .px(6.0)
                .items_center()
                .children(|ui| {
                    ui.text("添加城市")
                        .font_bold()
                        .text_size(16.0)
                        .text_color(theme.foreground);
                    ui.spacer();
                    if save_error {
                        ui.text("城市保存失败")
                            .text_size(12.0)
                            .text_color(theme.urgent);
                    }
                    cancel = panel_text_action_button(ui, theme, "取消", true);
                });
            let previous = self.query.clone();
            let down = ui.take_key(Key::Down);
            let up = ui.take_key(Key::Up);
            let submitted = ui
                .text_input(&mut self.query)
                .placeholder("搜索城市，支持中文、拼音或英文")
                .autofocus()
                .w_fill()
                .submitted();
            if previous != self.query {
                action = self.search();
            }
            let selection = if self.query.trim().is_empty() {
                self.shortcuts(ui, theme)
            } else {
                self.results(ui, theme, board, submitted, down, up)
            };
            action = selection.or(action.take());
        });
        (action, cancel)
    }
}

fn result_row(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    city: &SavedLocation,
    selected: bool,
    added: bool,
) -> bool {
    let bg = if selected {
        theme.selected_fill()
    } else {
        with_alpha(theme.foreground, 0.0)
    };
    let (_, row) = ui
        .container(
            Style::row()
                .w_fill()
                .h(48.0)
                .px(12.0)
                .gap(12.0)
                .items_center()
                .rounded(8.0)
                .bg(bg),
        )
        .hover(|s| s.bg(theme.hover_fill()))
        .children_with_response(|ui| {
            ui.column().w_fill().gap(2.0).children(|ui| {
                ui.text(&city.name)
                    .text_size(14.0)
                    .font_bold()
                    .truncate()
                    .text_color(theme.foreground);
                ui.text(&city.region)
                    .text_size(11.0)
                    .truncate()
                    .text_color(theme.fg_darker(1.3));
            });
            if added {
                ui.text("已添加")
                    .text_size(12.0)
                    .text_color(theme.fg_darker(1.4));
            } else {
                ui.text("+").text_size(18.0).text_color(theme.accent);
            }
        });
    row.clicked()
}
