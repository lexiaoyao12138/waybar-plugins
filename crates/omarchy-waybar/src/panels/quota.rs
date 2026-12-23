use cpui::{Color, Style, Ui};
use waybar_backends::quota::{QuotaSnapshot, QuotaWindow, countdown_text};
use waybar_ui::theme::OmarchyTheme;
use waybar_ui::widgets::{capsule_progress_bar, panel_action_button, panel_separator};

const SECTION_GAP: u32 = 12;
const ROW_GAP: u32 = 8;
const LINE_HEIGHT: u32 = 16;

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
    let padding = 14;
    let header = 28;
    let separator = 1;
    let progress = 24;
    let mut height = 2 * padding + header + SECTION_GAP + separator;
    for (_, show_group) in quota_rows(snapshot) {
        height += SECTION_GAP + LINE_HEIGHT + ROW_GAP + progress;
        if show_group {
            height += LINE_HEIGHT + ROW_GAP;
        }
    }
    if !snapshot.panel_details.is_empty() {
        height += SECTION_GAP + LINE_HEIGHT * snapshot.panel_details.lines().count() as u32;
    }
    height.min(440)
}

pub enum QuotaUiAction {
    None,
    Refresh,
    Close,
}

fn format_remaining_pct(v: f64) -> String {
    let rounded = (v * 10.0).round() / 10.0;
    if (rounded - rounded.floor()).abs() < 1e-6 {
        format!("剩余 {:.0}%", rounded)
    } else {
        format!("剩余 {:.1}%", rounded)
    }
}

pub fn render_quota_panel(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    snapshot: &QuotaSnapshot,
    now: i64,
) -> QuotaUiAction {
    let mut action = QuotaUiAction::None;
    let fg = theme.foreground;

    ui.column().w_fill().gap(SECTION_GAP as f32).children(|ui| {
        // Header: bold title + borderless PanelActionButtons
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

        // Quota windows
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
                let fill = if win.minutes == 10080 {
                    Color::hex(0x8dbfb2)
                } else {
                    Color::hex(0xa5b4df)
                };
                let rem_text = format_remaining_pct(win.remaining);
                capsule_progress_bar(ui, fg, fill, win.remaining as f32, &rem_text);
            });
        }

        // Details footer
        if !snapshot.panel_details.is_empty() {
            ui.container(Style::column().w_fill()).children(|ui| {
                ui.text(&snapshot.panel_details)
                    .text_size(12.0)
                    .line_height(LINE_HEIGHT as f32)
                    .text_color(fg);
            });
        }
    });

    action
}
