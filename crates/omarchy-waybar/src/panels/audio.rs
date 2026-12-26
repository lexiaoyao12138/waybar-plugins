use cpui::{Sizing, Style, Ui};
use waybar_backends::audio::AudioSnapshot;
use waybar_backends::media::{Player, stream_titles};
use waybar_ui::theme::{OmarchyTheme, with_alpha};
use waybar_ui::widgets::{
    SECTION_HEADER_HEIGHT, panel_section_header, panel_separator, panel_slider, panel_toggle,
};

pub enum AudioUiAction {
    None,
    ToggleAllMuted,
    ToggleOutputMute,
    SetOutputVolume(f32),
    SetDefaultSink(String),
    ToggleInputMute,
    SetInputVolume(f32),
    SetDefaultSource(String),
    ToggleStreamMute(u32),
    SetStreamVolume(u32, f32),
}

fn volume_status_label(volume: f32, muted: bool) -> &'static str {
    if muted || volume <= 0.001 {
        "已静音"
    } else if volume < 0.34 {
        "低音量"
    } else if volume < 0.70 {
        "中等音量"
    } else {
        "高音量"
    }
}

const MAX_PANEL_HEIGHT: u32 = 560;
const HEADER: u32 = 36;
const SECTION_GAP: u32 = 12;
const DEVICE_GAP: u32 = 6;
const DEVICE_HEIGHT: u32 = 28;
const SLIDER: u32 = 16;
const STREAM_GAP: u32 = 8;
const STREAM_LABEL: u32 = 16;
const LABEL_GAP: u32 = 4;

fn show_input(snap: &AudioSnapshot) -> bool {
    snap.has_input || !snap.sources.is_empty()
}

pub fn audio_panel_height(snap: &AudioSnapshot) -> u32 {
    content_height(snap).min(MAX_PANEL_HEIGHT)
}

fn content_height(snap: &AudioSnapshot) -> u32 {
    let section = 2 * SECTION_GAP + 1 + SECTION_HEADER_HEIGHT;
    let devices =
        |count: usize| section + DEVICE_GAP + SLIDER + count as u32 * (DEVICE_GAP + DEVICE_HEIGHT);
    let mut height = super::PANEL_INSETS + HEADER + devices(snap.sinks.len());
    if show_input(snap) {
        height += devices(snap.sources.len());
    }
    if !snap.streams.is_empty() {
        let stream = STREAM_GAP + STREAM_LABEL + LABEL_GAP + SLIDER;
        height += section + snap.streams.len() as u32 * stream;
    }
    height
}

pub fn render_audio_panel(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    snap: &mut AudioSnapshot,
    players: &[Player],
) -> AudioUiAction {
    let mut action = AudioUiAction::None;
    let fg = theme.foreground;
    let muted_14 = theme.fg_darker(1.4);

    let body = super::panel_scroll(ui, content_height(snap) > MAX_PANEL_HEIGHT);
    body.children(|ui| {
        ui.column().w_fill().gap(SECTION_GAP as f32).children(|ui| {
            let header = ui.row().w_fill().h(HEADER as f32).gap(12.0);
            header.items_center().children(|ui| {
                ui.row().w(30.0).items_center().children(|ui| {
                    ui.text(snap.output_icon())
                        .text_size(26.0)
                        .text_color(if snap.output_muted {
                            with_alpha(fg, 0.5)
                        } else {
                            fg
                        });
                });
                ui.column().gap(2.0).children(|ui| {
                    ui.text("音频").text_size(15.0).font_bold().text_color(fg);
                    ui.text(volume_status_label(snap.output_volume, snap.output_muted))
                        .text_size(11.0)
                        .font_bold()
                        .text_color(muted_14);
                });
                ui.spacer();
                let mut audible = snap.any_audible();
                if panel_toggle(ui, &mut audible, "") {
                    action = AudioUiAction::ToggleAllMuted;
                }
            });

            panel_separator(ui, theme);

            // Output section: header + right-aligned percentage, full-width slider, sharp sink rows
            ui.column().w_fill().gap(DEVICE_GAP as f32).children(|ui| {
                ui.row().w_fill().items_center().children(|ui| {
                    panel_section_header(ui, theme, "输出");
                    ui.spacer();
                    let (_, pct_resp) = ui
                        .container(Style::row().px(4.0))
                        .hover(|s| s.bg(theme.hover_fill()))
                        .children_with_response(|ui| {
                            ui.text(format!("{}%", (snap.output_volume * 100.0).round() as i32))
                                .text_size(11.0)
                                .font_bold()
                                .tabular_nums(true)
                                .text_color(if snap.output_muted {
                                    with_alpha(muted_14, 0.5)
                                } else {
                                    muted_14
                                });
                        });
                    if pct_resp.clicked() {
                        action = AudioUiAction::ToggleOutputMute;
                    }
                });

                let max_out = snap.output_volume.max(1.0);
                let mut v = snap.output_volume;
                if panel_slider(ui, &mut v, 0.0, max_out) {
                    snap.output_volume = v;
                    action = AudioUiAction::SetOutputVolume(v);
                }

                for sink in &snap.sinks {
                    let bg = if sink.is_default {
                        theme.selected_fill()
                    } else {
                        with_alpha(fg, 0.0)
                    };
                    let (_, resp) = ui
                        .container(
                            Style::row()
                                .w(Sizing::FILL)
                                .px(10.0)
                                .h(DEVICE_HEIGHT as f32)
                                .gap(8.0)
                                .items_center()
                                .bg(bg),
                        )
                        .hover(|s| s.bg(theme.hover_fill()))
                        .children_with_response(|ui| {
                            ui.text(if sink.is_default { "󰄬" } else { " " })
                                .text_size(12.0)
                                .text_color(theme.accent);
                            ui.text(&sink.description)
                                .text_size(12.0)
                                .truncate()
                                .text_color(fg);
                        });
                    if resp.clicked() && !sink.is_default {
                        action = AudioUiAction::SetDefaultSink(sink.name.clone());
                    }
                }
            });

            // Input section
            if show_input(snap) {
                panel_separator(ui, theme);
                ui.column().w_fill().gap(DEVICE_GAP as f32).children(|ui| {
                    ui.row().w_fill().items_center().children(|ui| {
                        panel_section_header(ui, theme, "输入");
                        ui.spacer();
                        let (_, pct_resp) = ui
                            .container(Style::row().px(4.0))
                            .hover(|s| s.bg(theme.hover_fill()))
                            .children_with_response(|ui| {
                                ui.text(format!("{}%", (snap.input_volume * 100.0).round() as i32))
                                    .text_size(11.0)
                                    .font_bold()
                                    .tabular_nums(true)
                                    .text_color(if snap.input_muted {
                                        with_alpha(muted_14, 0.5)
                                    } else {
                                        muted_14
                                    });
                            });
                        if pct_resp.clicked() {
                            action = AudioUiAction::ToggleInputMute;
                        }
                    });

                    let max_in = snap.input_volume.max(1.0);
                    let mut v = snap.input_volume;
                    if panel_slider(ui, &mut v, 0.0, max_in) {
                        snap.input_volume = v;
                        action = AudioUiAction::SetInputVolume(v);
                    }

                    for src in &snap.sources {
                        let bg = if src.is_default {
                            theme.selected_fill()
                        } else {
                            with_alpha(fg, 0.0)
                        };
                        let (_, resp) = ui
                            .container(
                                Style::row()
                                    .w(Sizing::FILL)
                                    .px(10.0)
                                    .h(DEVICE_HEIGHT as f32)
                                    .gap(8.0)
                                    .items_center()
                                    .bg(bg),
                            )
                            .hover(|s| s.bg(theme.hover_fill()))
                            .children_with_response(|ui| {
                                ui.text(if src.is_default { "󰄬" } else { " " })
                                    .text_size(12.0)
                                    .text_color(theme.accent);
                                ui.text(&src.description)
                                    .text_size(12.0)
                                    .truncate()
                                    .text_color(fg);
                            });
                        if resp.clicked() && !src.is_default {
                            action = AudioUiAction::SetDefaultSource(src.name.clone());
                        }
                    }
                });
            }

            // Per-app streams
            if !snap.streams.is_empty() {
                panel_separator(ui, theme);
                ui.column().w_fill().gap(STREAM_GAP as f32).children(|ui| {
                    panel_section_header(ui, theme, "应用");
                    let titles = stream_titles(players, &snap.streams);
                    for (st, title) in snap.streams.iter_mut().zip(titles) {
                        ui.column().w_fill().gap(LABEL_GAP as f32).children(|ui| {
                            let label = ui.row().w_fill().h(STREAM_LABEL as f32);
                            label.items_center().children(|ui| {
                                ui.row()
                                    .w_fill()
                                    .pr(6.0)
                                    .items_center()
                                    .gap(6.0)
                                    .children(|ui| {
                                        ui.text(&st.name)
                                            .text_size(12.0)
                                            .font_medium()
                                            .truncate()
                                            .text_color(fg);
                                        if !title.is_empty() {
                                            ui.text("·").text_size(12.0).text_color(muted_14);
                                            super::media_title(
                                                ui,
                                                &title,
                                                12.0,
                                                cpui::FontWeight::NORMAL,
                                                theme.fg_darker(1.12),
                                            );
                                        }
                                    });
                                let (_, pct_resp) = ui
                                    .container(Style::row().px(4.0))
                                    .hover(|s| s.bg(theme.hover_fill()))
                                    .children_with_response(|ui| {
                                        ui.text(format!("{}%", (st.volume * 100.0).round() as i32))
                                            .text_size(11.0)
                                            .font_bold()
                                            .tabular_nums(true)
                                            .text_color(if st.muted {
                                                with_alpha(muted_14, 0.5)
                                            } else {
                                                muted_14
                                            });
                                    });
                                if pct_resp.clicked() {
                                    action = AudioUiAction::ToggleStreamMute(st.id);
                                }
                            });
                            let max_st = st.volume.max(1.0);
                            let mut v = st.volume;
                            if panel_slider(ui, &mut v, 0.0, max_st) {
                                st.volume = v;
                                action = AudioUiAction::SetStreamVolume(st.id, v);
                            }
                        });
                    }
                });
            }
        });
    });

    action
}
