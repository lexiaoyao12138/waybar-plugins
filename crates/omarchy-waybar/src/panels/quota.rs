use cpui::{Color, Style, Ui};
use waybar_backends::quota::{QuotaSnapshot, QuotaWindow, countdown_text};
use waybar_ui::theme::OmarchyTheme;
use waybar_ui::widgets::{ACTION_SIZE, capsule_progress_bar, panel_action_button, panel_separator};

const SECTION_GAP: u32 = 12;
const ROW_GAP: u32 = 8;
const LINE_HEIGHT: u32 = 16;
const PROGRESS_ROW_HEIGHT: u32 = 18;
const MAX_PANEL_HEIGHT: u32 = 440;

fn quota_rows(snapshot: &QuotaSnapshot) -> impl Iterator<Item = (&QuotaWindow, bool)> {
    let mut last_group = "";
    snapshot.windows.iter().map(move |win| {
        let show_group = !win.group.is_empty() && win.group != last_group;
        if show_group {
            last_group = &win.group;
        }
        (win, show_group)
    })
}

pub fn quota_panel_height(snapshot: &QuotaSnapshot) -> u32 {
    content_height(snapshot).min(MAX_PANEL_HEIGHT)
}

fn content_height(snapshot: &QuotaSnapshot) -> u32 {
    let mut height = super::PANEL_INSETS + ACTION_SIZE + SECTION_GAP + 1;
    for (_, show_group) in quota_rows(snapshot) {
        height += SECTION_GAP + LINE_HEIGHT + ROW_GAP + PROGRESS_ROW_HEIGHT;
        if show_group {
            height += LINE_HEIGHT + ROW_GAP;
        }
    }
    if !snapshot.panel_details.is_empty() {
        height += SECTION_GAP + LINE_HEIGHT * snapshot.panel_details.lines().count() as u32;
    }
    height
}

pub enum QuotaUiAction {
    None,
    Refresh,
    Close,
}

fn quota_color(percent: f64) -> Color {
    if percent >= 50.0 {
        Color::hex(0x73daca)
    } else if percent >= 25.0 {
        Color::hex(0xe0c56c)
    } else if percent >= 10.0 {
        Color::hex(0xff9e64)
    } else {
        Color::hex(0xf7768e)
    }
}

fn quota_progress(ui: &mut Ui<'_>, theme: &OmarchyTheme, remaining: f64) {
    let percent = (remaining * 10.0).round() / 10.0;
    let fraction = (percent / 100.0) as f32;
    ui.row()
        .w_fill()
        .h(PROGRESS_ROW_HEIGHT as f32)
        .gap(12.0)
        .items_center()
        .children(|ui| {
            capsule_progress_bar(ui, theme.separator_color(), quota_color(percent), fraction);
            ui.row()
                .w(80.0)
                .justify_end()
                .items_center()
                .gap(5.0)
                .children(|ui| {
                    ui.text("剩余").text_size(12.0).text_color(theme.foreground);
                    ui.text(format!("{percent}%"))
                        .text_size(14.0)
                        .font_bold()
                        .tabular_nums(true)
                        .text_color(theme.foreground);
                });
        });
}

pub fn render_quota_panel(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    snapshot: &QuotaSnapshot,
    now: i64,
) -> QuotaUiAction {
    let mut action = QuotaUiAction::None;
    let fg = theme.foreground;

    ui.column()
        .w_fill()
        .h_fill()
        .gap(SECTION_GAP as f32)
        .children(|ui| {
            ui.row().w_fill().gap(8.0).items_center().children(|ui| {
                ui.text(&snapshot.title)
                    .text_size(13.0)
                    .font_bold()
                    .text_color(fg);
                ui.spacer();
                if panel_action_button(ui, theme, "󰑐", false) {
                    action = QuotaUiAction::Refresh;
                }
                if panel_action_button(ui, theme, "󰅖", false) {
                    action = QuotaUiAction::Close;
                }
            });

            panel_separator(ui, theme);

            let body = super::panel_scroll(ui, content_height(snapshot) > MAX_PANEL_HEIGHT)
                .gap(SECTION_GAP as f32);
            body.children(|ui| quota_body(ui, theme, snapshot, now));
        });

    action
}

fn quota_body(ui: &mut Ui<'_>, theme: &OmarchyTheme, snapshot: &QuotaSnapshot, now: i64) {
    let fg = theme.foreground;
    for (win, show_group) in quota_rows(snapshot) {
        ui.column().w_fill().gap(ROW_GAP as f32).children(|ui| {
            if show_group {
                ui.text(&win.group)
                    .text_size(12.0)
                    .line_height(LINE_HEIGHT as f32)
                    .text_color(fg);
            }
            let label = if win.minutes == 10080 {
                "周额度"
            } else {
                win.label.as_str()
            };
            let reset = format!("重置 {}", countdown_text(win.resets_at, win.minutes, now));
            ui.row().w_fill().children(|ui| {
                ui.text(label)
                    .text_size(12.0)
                    .line_height(LINE_HEIGHT as f32)
                    .text_color(fg);
                ui.spacer();
                ui.text(&reset)
                    .text_size(12.0)
                    .line_height(LINE_HEIGHT as f32)
                    .tabular_nums(true)
                    .text_color(fg);
            });
            quota_progress(ui, theme, win.remaining);
        });
    }

    if !snapshot.panel_details.is_empty() {
        ui.container(Style::column().w_fill()).children(|ui| {
            ui.text(&snapshot.panel_details)
                .text_size(12.0)
                .line_height(LINE_HEIGHT as f32)
                .text_color(fg);
        });
    }
}
