use std::time::{Duration, Instant};

use cpui::{Color, FillRule, Key, Painter, Path, Rect, Sizing, Style, Ui};
use waybar_backends::media::{MediaAction, MediaKind, Source, Target, Transport};
use waybar_ui::theme::{OmarchyTheme, with_alpha};
use waybar_ui::widgets::panel_separator;

const SIDE: f32 = 40.0;
const INSET: f32 = 12.0;
const HEADER: u32 = 38;
const ROW: u32 = 82;
const COMPACT_ROW: u32 = 60;
const LIST_GAP: u32 = 6;
const VISIBLE: usize = 5;

#[derive(Default)]
pub struct MediaUiState {
    selected: Option<Target>,
    pending: Vec<Target>,
    failed: bool,
}

fn row_height(source: Source<'_>) -> u32 {
    match source {
        Source::Player(player) if player.has_progress() => ROW,
        _ => COMPACT_ROW,
    }
}

pub fn media_panel_size(items: &[Source<'_>]) -> (u32, u32) {
    let top = super::PANEL_INSETS + HEADER + 1 + LIST_GAP;
    if items.is_empty() {
        return (280, top + 36);
    }
    let rows: u32 = items.iter().copied().take(VISIBLE).map(row_height).sum();
    (510, top + rows)
}

impl MediaUiState {
    pub fn start(&mut self, target: Target) -> bool {
        if self.pending.contains(&target) {
            return false;
        }
        self.selected = Some(target.clone());
        self.failed = false;
        self.pending.push(target);
        true
    }

    pub fn finish(&mut self, target: &Target, success: bool) {
        self.pending.retain(|item| item != target);
        if self.selected.as_ref() == Some(target) {
            self.failed = !success;
        }
    }

    fn selection(&self, items: &[Source<'_>]) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        items.iter().position(|source| source.target() == *selected)
    }
}

fn time_label(value: Duration) -> String {
    let seconds = value.as_secs();
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

fn play_symbol(p: &mut Painter<'_>, color: Color, command: Transport, playing: bool) {
    if command == Transport::PlayPause && playing {
        for x in [4.0, 11.75] {
            p.rounded(Rect::new(x, 3.0, 4.25, 14.0), 1.35, color);
        }
        return;
    }
    let skip = command != Transport::PlayPause;
    let x = |v: f32| {
        if command == Transport::Previous {
            20.0 - v
        } else {
            v
        }
    };
    let left = if skip { 2.6 } else { 4.8 };
    let right = if skip { 15.2 } else { 18.8 };
    let mut path = Path::new();
    path.move_to(x(left), 4.1)
        .quad_to(x(left), 1.65, x(left + 2.2), 2.9)
        .line_to(x(right - 1.35), 8.65)
        .quad_to(x(right + 0.9), 10.0, x(right - 1.35), 11.35)
        .line_to(x(left + 2.2), 17.1)
        .quad_to(x(left), 18.35, x(left), 15.9)
        .close();
    p.fill_path(&path, FillRule::NonZero, color);
    if skip {
        p.rounded(Rect::new(x(16.25) - 1.3, 3.0, 2.6, 14.0), 1.15, color);
    }
}

fn transport_button(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    source: Source<'_>,
    command: Transport,
    pending: bool,
) -> Option<MediaAction> {
    let action = source.action(command);
    let enabled = action.is_some();
    let color = if enabled {
        theme.foreground
    } else {
        with_alpha(theme.foreground, 0.3)
    };
    let mut control = ui.container(Style::row().size(SIDE, SIDE).rounded(SIDE / 2.0).center());
    if enabled {
        control = control.hover(|s| s.bg(theme.hover_fill()));
    }
    let (_, button) = control.children_with_response(|ui| {
        ui.canvas(20.0, 20.0)
            .pointer_events_none()
            .paint(|p| play_symbol(p, color, command, source.playing()));
    });
    if !pending && button.clicked() {
        action
    } else {
        None
    }
}

fn controls(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    source: Source<'_>,
    pending: bool,
) -> Option<MediaAction> {
    let mut action = None;
    let group = Style::row()
        .size(SIDE * 3.0, SIDE)
        .rounded(SIDE / 2.0)
        .center()
        .bg(with_alpha(theme.foreground, 0.085));
    if let Source::Stream(stream) = source {
        let color = if stream.muted {
            theme.fg_darker(1.25)
        } else {
            theme.foreground
        };
        let (_, mute) = ui
            .container(group.gap(9.0))
            .hover(|s| s.bg(theme.selected_fill()))
            .children_with_response(|ui| {
                ui.text(if stream.muted { "󰝟" } else { "󰕾" })
                    .text_size(18.0)
                    .text_color(color);
                ui.text(format!("{:.0}%", stream.volume * 100.0))
                    .text_size(13.0)
                    .font_medium()
                    .tabular_nums(true)
                    .text_color(color);
            });
        if mute.clicked() && !pending {
            return Some(MediaAction::Mute(stream.id));
        }
        return None;
    }
    ui.container(group).children(|ui| {
        for command in [Transport::Previous, Transport::PlayPause, Transport::Next] {
            if let Some(cmd) = transport_button(ui, theme, source, command, pending) {
                action = Some(cmd);
            }
        }
    });
    action
}

fn source_icon(ui: &mut Ui<'_>, theme: &OmarchyTheme, source: Source<'_>) {
    let color = if source.playing() {
        theme.accent
    } else {
        theme.foreground
    };
    ui.container(
        Style::row()
            .size(SIDE, SIDE)
            .rounded(11.0)
            .bg(with_alpha(color, 0.12))
            .center(),
    )
    .children(|ui| {
        match source.kind() {
            MediaKind::Video => {
                ui.canvas(20.0, 20.0).pointer_events_none().paint(|p| {
                    p.rounded(Rect::new(0.5, 4.0, 13.0, 12.0), 2.3, color);
                    let mut lens = Path::new();
                    lens.move_to(14.75, 8.0)
                        .line_to(18.0, 5.5)
                        .quad_to(19.5, 4.4, 19.5, 6.0)
                        .line_to(19.5, 14.0)
                        .quad_to(19.5, 15.6, 18.0, 14.5)
                        .line_to(14.75, 12.0)
                        .close();
                    p.fill_path(&lens, FillRule::NonZero, color);
                });
            }
            MediaKind::Audio => {
                ui.text("󰝚").text_size(23.0).text_color(color);
            }
            MediaKind::Media => {
                ui.canvas(20.0, 20.0).pointer_events_none().paint(|p| {
                    for (i, h) in [6.0, 12.0, 18.0, 10.0, 6.0].into_iter().enumerate() {
                        p.rounded(
                            Rect::new(0.75 + i as f32 * 4.0, 10.0 - h / 2.0, 2.5, h),
                            1.25,
                            color,
                        );
                    }
                });
            }
        };
    });
}

fn source_info(ui: &mut Ui<'_>, theme: &OmarchyTheme, source: Source<'_>) -> bool {
    let (status, color) = match source {
        Source::Stream(s) if s.muted => ("已静音", theme.fg_darker(1.25)),
        _ if source.playing() => ("播放中", theme.accent),
        _ => ("已暂停", theme.fg_darker(1.25)),
    };
    let mut selected = false;
    ui.column().w_fill().gap(4.0).children(|ui| {
        selected = super::media_title(
            ui,
            &source.title(),
            14.5,
            cpui::FontWeight::SEMIBOLD,
            theme.foreground,
        );
        ui.row().w_fill().items_center().gap(7.0).children(|ui| {
            ui.text(status).text_size(12.0).text_color(color);
            ui.text("·")
                .text_size(12.0)
                .text_color(theme.fg_darker(1.4));
            ui.text(source.description())
                .text_size(12.0)
                .truncate()
                .text_color(theme.fg_darker(1.18));
        });
    });
    selected
}

fn progress(ui: &mut Ui<'_>, theme: &OmarchyTheme, source: Source<'_>, now: Instant) {
    let Source::Player(player) = source else {
        return;
    };
    let (Some(position), Some(length)) = (player.position_at(now), player.length) else {
        return;
    };
    let time_width = if length.as_secs() >= 3600 { 54.0 } else { 34.0 };
    let fraction = (position.as_secs_f32() / length.as_secs_f32()).clamp(0.0, 1.0);
    let muted = theme.fg_darker(1.2);
    let fill = if player.playing { theme.accent } else { muted };
    ui.row().w_fill().gap(10.0).items_center().children(|ui| {
        ui.row().w(time_width).children(|ui| {
            ui.text(time_label(position))
                .text_size(11.0)
                .tabular_nums(true)
                .text_color(muted);
        });
        ui.canvas(Sizing::FILL, 4.0)
            .pointer_events_none()
            .paint(|p| {
                let (w, h) = p.size();
                p.rounded(
                    Rect::new(0.0, 0.0, w, h),
                    h / 2.0,
                    with_alpha(theme.foreground, 0.16),
                );
                if fraction > 0.0 {
                    p.rounded(
                        Rect::new(0.0, 0.0, (w * fraction).max(h).min(w), h),
                        h / 2.0,
                        fill,
                    );
                }
            });
        ui.row().w(time_width).justify_end().children(|ui| {
            ui.text(time_label(length))
                .text_size(11.0)
                .tabular_nums(true)
                .text_color(muted);
        });
    });
}

fn media_row(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    source: Source<'_>,
    state: &mut MediaUiState,
    now: Instant,
) -> Option<MediaAction> {
    let height = row_height(source) as f32;
    let target = source.target();
    let pending = state.pending.contains(&target);
    let selected = state.selected.as_ref() == Some(&target);
    let bg = if selected {
        with_alpha(theme.accent, 0.10)
    } else {
        with_alpha(theme.foreground, 0.0)
    };
    let mut action = None;
    let mut title_clicked = false;
    ui.row().w_fill().h(height).items_center().children(|ui| {
        let (_, body) = ui
            .container(
                Style::column()
                    .w_fill()
                    .h(height - 4.0)
                    .gap(9.0)
                    .px(INSET)
                    .justify_center()
                    .rounded(14.0)
                    .bg(bg),
            )
            .hover(|s| s.bg(with_alpha(theme.foreground, 0.065)))
            .children_with_response(|ui| {
                ui.row().w_fill().items_center().gap(12.0).children(|ui| {
                    source_icon(ui, theme, source);
                    title_clicked = source_info(ui, theme, source);
                    action = controls(ui, theme, source, pending);
                });
                progress(ui, theme, source, now);
            });
        if (body.clicked() || title_clicked) && action.is_none() {
            state.selected = Some(target);
            state.failed = false;
            ui.request_repaint();
        }
    });
    action
}

fn header(ui: &mut Ui<'_>, theme: &OmarchyTheme, items: &[Source<'_>], failed: bool) {
    let playing = items.iter().filter(|s| s.playing()).count();
    ui.row()
        .w_fill()
        .h(HEADER as f32)
        .px(INSET)
        .items_center()
        .children(|ui| {
            ui.text("媒体播放")
                .text_size(15.0)
                .font_semibold()
                .text_color(theme.foreground);
            ui.spacer();
            if failed {
                ui.text("控制失败，请重试")
                    .text_size(12.0)
                    .text_color(theme.urgent);
            } else if !items.is_empty() {
                ui.text(format!("{} 个来源 · {playing} 个播放中", items.len()))
                    .text_size(12.0)
                    .tabular_nums(true)
                    .text_color(theme.fg_darker(1.2));
            }
        });
}

fn keyboard(
    ui: &mut Ui<'_>,
    items: &[Source<'_>],
    state: &mut MediaUiState,
) -> (Option<MediaAction>, Option<usize>) {
    let current = state.selection(items);
    let changed = if ui.take_key(Key::Down) {
        Some(current.map_or(0, |i| (i + 1).min(items.len() - 1)))
    } else if ui.take_key(Key::Up) {
        Some(current.map_or(items.len() - 1, |i| i.saturating_sub(1)))
    } else {
        None
    };
    if let Some(index) = changed {
        state.selected = Some(items[index].target());
        state.failed = false;
    }
    let item = items[changed.or(current).unwrap_or(0)];
    let action = if ui.take_key(Key::Space) || ui.take_key(Key::Enter) {
        item.action(Transport::PlayPause)
    } else if ui.take_key(Key::Left) {
        item.action(Transport::Previous)
    } else if ui.take_key(Key::Right) {
        item.action(Transport::Next)
    } else {
        None
    };
    (action, changed)
}

pub fn render_media_panel(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    items: &[Source<'_>],
    state: &mut MediaUiState,
) -> Option<MediaAction> {
    let mut request = None;
    if state.selected.is_some() && state.selection(items).is_none() {
        state.selected = None;
        state.failed = false;
    }
    ui.column().w_fill().h_fill().children(|ui| {
        header(ui, theme, items, state.failed);
        panel_separator(ui, theme);
        ui.row().h(LIST_GAP as f32).children(|_| {});
        if items.is_empty() {
            ui.container(Style::row().w_fill().h_fill().center())
                .children(|ui| {
                    ui.text("暂无媒体源")
                        .text_size(14.0)
                        .text_color(theme.fg_darker(1.3));
                });
            return;
        }
        let (action, scroll) = keyboard(ui, items, state);
        if let Some(action) = action {
            request = Some(action);
        }
        let now = Instant::now();
        let list = super::panel_list(ui, items.len(), VISIBLE)
            .estimated_row_height(ROW as f32)
            .row_key(|index| items[index].target())
            .show(|ui, index| {
                if let Some(action) = media_row(ui, theme, items[index], state, now) {
                    request = Some(action);
                }
            });
        if let Some(index) = scroll {
            ui.scroll_to_row(&list, index);
        }
    });
    request
}
