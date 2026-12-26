use std::f32::consts::TAU;

use chrono::{DateTime, Local, Timelike, Utc};
use cpui::{Key, Rect, Style, Ui};
use waybar_backends::clock::format_qt_datetime;
use waybar_backends::world_clock::{Zone, available_zones, day_label};
use waybar_ui::theme::{OmarchyTheme, with_alpha};
use waybar_ui::widgets::{panel_action_button, panel_separator, panel_text_action_button};

use super::{INPUT_HEIGHT, PICKER_GAP, PICKER_HEADER, PICKER_TOP, RESULT_HEIGHT, results_height};

const HERO: u32 = 134;
const HEADING: u32 = 42;
const ROW: u32 = 56;
const VISIBLE: usize = 6;

#[derive(Default)]
pub struct ClockUiState {
    pub picker: Option<ZonePicker>,
    pub editing: bool,
    pub save_error: bool,
    pub show_latest: bool,
}

pub struct ZonePicker {
    query: String,
    results: Vec<&'static Zone>,
    selected: usize,
}

pub enum ClockAction {
    Add(&'static str),
    Remove(&'static str),
}

pub fn clock_panel_height(state: &ClockUiState, zones: &[&Zone]) -> u32 {
    if let Some(picker) = &state.picker {
        return PICKER_TOP + results_height(picker.results.len());
    }
    super::PANEL_INSETS + HERO + 1 + HEADING + ROW * zones.len().min(VISIBLE) as u32
}

fn clock_face(ui: &mut Ui<'_>, theme: &OmarchyTheme, now: DateTime<Local>) {
    let size = 118.0;
    let center = (size / 2.0, size / 2.0);
    let point = |turns: f32, length: f32| {
        let (x, y) = (turns * TAU).sin_cos();
        (center.0 + x * length, center.1 - y * length)
    };
    ui.canvas(size, size).pointer_events_none().paint(|p| {
        p.rounded(
            Rect::new(0.0, 0.0, size, size),
            size / 2.0,
            theme.normal_fill(),
        );
        p.circle(center, size / 2.0 - 0.75, 1.0, theme.normal_border());
        for i in 0..60 {
            let turn = i as f32 / 60.0;
            let (inner, width, color) = match i % 5 {
                0 => (45.0, 2.3, theme.foreground),
                _ => (50.5, 1.0, with_alpha(theme.foreground, 0.42)),
            };
            p.line(point(turn, inner), point(turn, 53.0), width, color);
        }
        let second = now.second() as f32 / 60.0;
        let minute = (now.minute() as f32 + second) / 60.0;
        let hour = ((now.hour() % 12) as f32 + minute) / 12.0;
        p.line(center, point(hour, 28.0), 4.5, theme.foreground);
        p.line(center, point(minute, 40.0), 3.0, theme.foreground);
        p.line(point(second, -10.0), point(second, 45.0), 1.5, theme.accent);
        p.circle(center, 2.5, 3.0, theme.accent);
    });
}

fn local_clock(ui: &mut Ui<'_>, theme: &OmarchyTheme, now: DateTime<Local>) {
    ui.row()
        .w_fill()
        .h(HERO as f32)
        .px(16.0)
        .gap(28.0)
        .items_center()
        .children(|ui| {
            clock_face(ui, theme, now);
            ui.column().w_fill().gap(2.0).children(|ui| {
                ui.text("本地时间")
                    .text_size(13.0)
                    .font_bold()
                    .text_color(theme.accent);
                ui.row().gap(3.0).items_center().children(|ui| {
                    ui.text(now.format("%H:%M"))
                        .text_size(46.0)
                        .font_bold()
                        .tabular_nums(true)
                        .text_color(theme.foreground);
                    ui.column().pt(16.0).children(|ui| {
                        ui.text(now.format(":%S"))
                            .text_size(23.0)
                            .tabular_nums(true)
                            .text_color(theme.accent);
                    });
                });
                ui.text(format_qt_datetime(now, "yyyy年M月d日 ddd"))
                    .text_size(13.0)
                    .text_color(theme.fg_darker(1.25));
            });
        });
}

fn zone_row(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    now: DateTime<Local>,
    zone: &Zone,
    editing: bool,
) -> Option<ClockAction> {
    let time = zone.at(now.to_utc());
    let relative = day_label(time.date_naive(), now.date_naive());
    let day = (6..18).contains(&time.hour());
    let mut action = None;
    ui.row()
        .w_fill()
        .h(ROW as f32)
        .px(10.0)
        .gap(12.0)
        .items_center()
        .children(|ui| {
            let color = if day { theme.foreground } else { theme.accent };
            ui.container(
                Style::row()
                    .size(34.0, 34.0)
                    .rounded(17.0)
                    .center()
                    .bg(with_alpha(color, 0.09)),
            )
            .children(|ui| {
                ui.text(if day { "󰖙" } else { "󰖔" })
                    .text_size(19.0)
                    .text_color(color);
            });
            ui.column().w_fill().gap(3.0).children(|ui| {
                ui.text(&zone.label)
                    .text_size(15.0)
                    .font_bold()
                    .truncate()
                    .text_color(theme.foreground);
                ui.text(time.format("%-m月%-d日 · UTC%:z"))
                    .text_size(11.0)
                    .tabular_nums(true)
                    .text_color(theme.fg_darker(1.35));
            });
            ui.text(relative)
                .text_size(12.0)
                .text_color(if relative == "今天" {
                    theme.fg_darker(1.4)
                } else {
                    theme.accent
                });
            ui.text(time.format("%H:%M"))
                .text_size(25.0)
                .tabular_nums(true)
                .font_bold()
                .text_color(theme.foreground);
            if editing && !zone.pinned() && panel_action_button(ui, theme, "󰅖", false) {
                action = Some(ClockAction::Remove(zone.id()));
            }
        });
    action
}

fn picker(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    state: &mut ZonePicker,
    extra: &[String],
    now: DateTime<Utc>,
) -> Option<ClockAction> {
    let mut action = None;
    let old_query = state.query.clone();
    let down = ui.take_key(Key::Down);
    let up = ui.take_key(Key::Up);
    let submitted = ui
        .text_input(&mut state.query)
        .placeholder("搜索城市或时区，如 Tokyo、Europe/London")
        .h(INPUT_HEIGHT as f32)
        .autofocus()
        .w_fill()
        .submitted();
    let changed = state.query != old_query;
    if changed {
        state.results = available_zones(extra, &state.query);
        state.selected = 0;
    }
    let zones = &state.results;
    if zones.is_empty() {
        ui.container(Style::row().w_fill().h_fill().center())
            .children(|ui| {
                ui.text("没有匹配的可添加时区")
                    .text_size(13.0)
                    .text_color(theme.fg_darker(1.35));
            });
        return None;
    }
    if down {
        state.selected += 1;
    } else if up {
        state.selected = state.selected.saturating_sub(1);
    }
    state.selected = state.selected.min(zones.len() - 1);
    if submitted || ui.key_pressed(Key::Enter) {
        return Some(ClockAction::Add(zones[state.selected].id()));
    }
    let results =
        super::panel_list(ui, zones.len(), super::RESULT_LIMIT).row_height(RESULT_HEIGHT as f32);
    let list = results.show(|ui, i| {
        let zone = zones[i];
        let time = zone.at(now);
        let bg = if i == state.selected {
            theme.selected_fill()
        } else {
            with_alpha(theme.foreground, 0.0)
        };
        let (_, row) = ui
            .container(
                Style::row()
                    .w_fill()
                    .h((RESULT_HEIGHT - 2) as f32)
                    .px(10.0)
                    .gap(14.0)
                    .items_center()
                    .rounded(8.0)
                    .bg(bg),
            )
            .hover(|s| s.bg(theme.hover_fill()))
            .children_with_response(|ui| {
                ui.column().w_fill().gap(1.0).children(|ui| {
                    ui.text(&zone.label)
                        .text_size(14.0)
                        .font_bold()
                        .truncate()
                        .text_color(theme.foreground);
                    ui.text(zone.id())
                        .text_size(11.0)
                        .truncate()
                        .text_color(theme.fg_darker(1.3));
                });
                ui.text(time.format("%H:%M"))
                    .text_size(15.0)
                    .tabular_nums(true)
                    .text_color(theme.foreground);
                ui.text("+").text_size(18.0).text_color(theme.accent);
            });
        if row.clicked() {
            action = Some(ClockAction::Add(zone.id()));
        }
    });
    if changed || up || down {
        ui.scroll_to_row(&list, state.selected);
    }
    action
}

pub fn render_clock_panel(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    zones: &[&Zone],
    extra: &[String],
    state: &mut ClockUiState,
) -> Option<ClockAction> {
    let now = Local::now();
    let mut action = None;
    if state.picker.is_some() {
        let panel = ui.column().w_fill().h_fill().gap(PICKER_GAP as f32);
        panel.children(|ui| {
            ui.row()
                .w_fill()
                .h(PICKER_HEADER as f32)
                .px(6.0)
                .items_center()
                .children(|ui| {
                    ui.text("添加时区")
                        .text_size(16.0)
                        .font_bold()
                        .text_color(theme.foreground);
                    ui.spacer();
                    if state.save_error {
                        ui.text("时区保存失败")
                            .text_size(12.0)
                            .text_color(theme.urgent);
                    }
                    if panel_text_action_button(ui, theme, "取消", true) {
                        state.picker = None;
                        state.save_error = false;
                        ui.request_repaint();
                    }
                });
            if let Some(query) = &mut state.picker {
                action = picker(ui, theme, query, extra, now.to_utc());
            }
        });
        return action;
    }

    ui.column().w_fill().h_fill().children(|ui| {
        local_clock(ui, theme, now);
        panel_separator(ui, theme);
        ui.row()
            .w_fill()
            .h(HEADING as f32)
            .px(8.0)
            .gap(4.0)
            .items_center()
            .children(|ui| {
                ui.text("世界时钟")
                    .text_size(15.0)
                    .font_bold()
                    .text_color(theme.foreground);
                ui.spacer();
                if state.save_error {
                    ui.text("保存失败").text_color(theme.urgent).text_size(12.0);
                }
                if !extra.is_empty() {
                    let edit = if state.editing { "完成" } else { "编辑" };
                    if panel_text_action_button(ui, theme, edit, state.editing) {
                        state.editing = !state.editing;
                        ui.request_repaint();
                    }
                }
                if panel_text_action_button(ui, theme, "+ 添加时区", true) {
                    state.picker = Some(ZonePicker {
                        query: String::new(),
                        results: available_zones(extra, ""),
                        selected: 0,
                    });
                    state.editing = false;
                    state.save_error = false;
                    ui.request_repaint();
                }
            });
        let list = super::panel_list(ui, zones.len(), VISIBLE)
            .row_height(ROW as f32)
            .show(|ui, i| {
                if let Some(request) = zone_row(ui, theme, now, zones[i], state.editing) {
                    action = Some(request);
                }
            });
        if std::mem::take(&mut state.show_latest) {
            ui.scroll_to_row(&list, zones.len() - 1);
        }
    });
    action
}
