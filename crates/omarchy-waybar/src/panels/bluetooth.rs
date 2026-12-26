use cpui::{Key, Sizing, Style, Ui};
use waybar_backends::bluetooth::{BluetoothAction, BluetoothSnapshot, Device, Group, Power, Scan};
use waybar_ui::theme::{OmarchyTheme, with_alpha};
use waybar_ui::widgets::{
    panel_action_button, panel_section_header, panel_separator, panel_text_action_button,
    panel_toggle,
};

const MAX_PANEL_HEIGHT: u32 = 460;
const HEADER_HEIGHT: u32 = 38;
const GROUP_HEIGHT: u32 = 25;
const ROW_HEIGHT: u32 = 40;
const GAP: u32 = 10;
const HINT_HEIGHT: u32 = 16;

#[derive(Default)]
pub struct BluetoothUiState {
    pending: Vec<BluetoothAction>,
    error: Option<&'static str>,
    confirm_forget: Option<String>,
    selected: Option<String>,
}

pub enum BluetoothUiAction {
    Run(BluetoothAction),
    Scan(bool),
    Settings,
}

impl BluetoothUiState {
    pub fn start(&mut self, action: &BluetoothAction) -> bool {
        if self
            .pending
            .iter()
            .any(|p| p.device_path().is_none() || p.device_path() == action.device_path())
        {
            return false;
        }
        self.pending.push(action.clone());
        self.error = None;
        self.confirm_forget = None;
        true
    }

    pub fn finish(&mut self, action: &BluetoothAction, success: bool) {
        self.pending.retain(|p| p != action);
        if !success {
            self.error = Some(match action {
                BluetoothAction::Power(true) => "开启失败，请检查无线开关",
                BluetoothAction::Power(false) => "关闭失败",
                BluetoothAction::Pair(_) => "配对失败，请在设置中重试",
                BluetoothAction::Connect(_) => "连接失败，请检查设备",
                BluetoothAction::Disconnect(_) => "断开失败",
                BluetoothAction::Forget(_) => "移除失败",
            });
        }
    }

    pub fn cancel_forget(&mut self) -> bool {
        self.confirm_forget.take().is_some()
    }

    pub fn sync_devices(&mut self, devices: &[Device]) {
        if let Some(selected) = &self.selected
            && !devices.iter().any(|device| &device.address == selected)
        {
            self.selected = None;
            self.confirm_forget = None;
        }
    }

    pub fn reset(&mut self) {
        self.selected = None;
        self.confirm_forget = None;
        self.error = None;
    }

    fn move_selection(&mut self, devices: &[Device], down: bool) {
        let index = devices
            .iter()
            .position(|d| Some(&d.address) == self.selected.as_ref());
        let next = match (index, down) {
            (Some(i), true) => devices.get(i + 1).or_else(|| devices.last()),
            (Some(i), false) => i.checked_sub(1).and_then(|j| devices.get(j)),
            (None, true) => devices.first(),
            (None, false) => None,
        };
        self.selected = next.map(|d| d.address.clone());
        self.confirm_forget = None;
    }
}

pub fn bluetooth_panel_size(snap: &BluetoothSnapshot) -> (u32, u32) {
    let width = if snap.power == Power::On { 380 } else { 280 };
    (width, content_height(snap).min(MAX_PANEL_HEIGHT))
}

fn content_height(snap: &BluetoothSnapshot) -> u32 {
    let mut height = super::PANEL_INSETS + HEADER_HEIGHT;
    if snap.power != Power::On {
        return height;
    }
    height += 2 * GAP + 1;
    if snap.devices.is_empty() {
        return height + HINT_HEIGHT;
    }
    let sections = snap.devices.chunk_by(|a, b| a.group == b.group).count();
    height + sections as u32 * GROUP_HEIGHT + snap.devices.len() as u32 * ROW_HEIGHT
}

fn status(snap: &BluetoothSnapshot, state: &BluetoothUiState) -> String {
    match state.pending.iter().find(|p| p.device_path().is_none()) {
        Some(BluetoothAction::Power(true)) => return "正在开启…".into(),
        Some(BluetoothAction::Power(false)) => return "正在关闭…".into(),
        _ => {}
    }
    if let Some(message) = state.error {
        return message.into();
    }
    match snap.power {
        Power::Unavailable => "蓝牙服务不可用".into(),
        Power::NoAdapter => "未检测到蓝牙适配器".into(),
        Power::Off => "已关闭".into(),
        Power::On if snap.scan == Scan::Failed => "扫描失败，请重试".into(),
        Power::On => {
            let count = snap.connected_count();
            match (count, snap.scan == Scan::Active) {
                (0, true) => "正在扫描附近设备…".into(),
                (0, false) => "未连接设备".into(),
                (_, true) => format!("已连接 {count} 台 · 扫描中"),
                (_, false) => format!("已连接 {count} 台设备"),
            }
        }
    }
}

fn header(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    snap: &BluetoothSnapshot,
    state: &BluetoothUiState,
) -> Option<BluetoothUiAction> {
    let mut action = None;
    let mut powered = snap.power == Power::On;
    let icon = match (powered, snap.connected_count()) {
        (false, _) => "󰂲",
        (true, 0) => "󰂯",
        _ => "󰂱",
    };
    ui.row()
        .w_fill()
        .h(HEADER_HEIGHT as f32)
        .gap(10.0)
        .items_center()
        .children(|ui| {
            ui.text(icon).text_size(26.0).text_color(theme.foreground);
            ui.column().w_fill().gap(2.0).children(|ui| {
                ui.text("蓝牙")
                    .text_size(15.0)
                    .font_bold()
                    .text_color(theme.foreground);
                let color = if state.error.is_some() || snap.scan == Scan::Failed {
                    theme.urgent
                } else {
                    theme.fg_darker(1.4)
                };
                ui.text(status(snap, state))
                    .text_size(11.0)
                    .truncate()
                    .text_color(color);
            });
            if powered {
                let scanning = snap.scan == Scan::Active;
                let label = if scanning { "停止扫描" } else { "扫描" };
                if panel_text_action_button(ui, theme, label, scanning) {
                    action = Some(BluetoothUiAction::Scan(!scanning));
                }
            }
            if panel_action_button(ui, theme, "", false) {
                action = Some(BluetoothUiAction::Settings);
            }
            if matches!(snap.power, Power::On | Power::Off) && panel_toggle(ui, &mut powered, "") {
                action = Some(BluetoothUiAction::Run(BluetoothAction::Power(powered)));
            }
        });
    action
}

fn device_row(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    device: &Device,
    duplicate: bool,
    state: &mut BluetoothUiState,
    moved: bool,
) -> Option<BluetoothAction> {
    let selected = state.selected.as_ref() == Some(&device.address);
    let confirm = state.confirm_forget.as_ref() == Some(&device.address);
    let connected = device.group == Group::Connected;
    let pending = state
        .pending
        .iter()
        .find(|a| a.device_path() == Some(device.path.as_str()));
    let bg = if selected || confirm {
        theme.hover_fill()
    } else if connected {
        theme.selected_fill()
    } else {
        with_alpha(theme.foreground, 0.0)
    };
    let muted = theme.fg_darker(1.4);
    let mut action = None;
    let (_, row) = ui
        .container(
            Style::row()
                .w(Sizing::FILL)
                .h(ROW_HEIGHT as f32)
                .px(8.0)
                .gap(6.0)
                .items_center()
                .bg(bg),
        )
        .hover(|s| s.bg(theme.hover_fill()))
        .children_with_response(|ui| {
            ui.text(if connected { "󰂱" } else { "󰂯" })
                .text_size(14.0)
                .text_color(if connected { theme.accent } else { muted });
            ui.column().w_fill().children(|ui| {
                ui.text(&device.name)
                    .text_size(12.0)
                    .truncate()
                    .text_color(theme.foreground);
                if duplicate {
                    ui.text(&device.address).text_size(10.0).text_color(muted);
                }
            });
            if let Some(pending) = pending {
                let label = match pending {
                    BluetoothAction::Pair(_) => "正在配对…",
                    BluetoothAction::Connect(_) => "正在连接…",
                    BluetoothAction::Disconnect(_) => "正在断开…",
                    BluetoothAction::Forget(_) => "正在移除…",
                    BluetoothAction::Power(_) => return,
                };
                ui.text(label).text_size(11.0).text_color(theme.accent);
                return;
            }
            if confirm {
                if panel_text_action_button(ui, theme, "确认移除", true)
                    || (selected && ui.key_pressed(Key::Enter))
                {
                    action = Some(BluetoothAction::Forget(device.path.clone()));
                }
                if panel_text_action_button(ui, theme, "取消", false) {
                    state.confirm_forget = None;
                    ui.request_repaint();
                }
                return;
            }
            if connected && let Some(battery) = device.battery {
                ui.text(format!("{battery}%"))
                    .text_size(11.0)
                    .tabular_nums(true)
                    .text_color(if battery <= 15 {
                        theme.urgent
                    } else {
                        theme.foreground
                    });
            }
            let label = match device.group {
                Group::Connected => "断开",
                Group::Known => "连接",
                Group::Nearby => "配对",
            };
            ui.text(label).text_size(11.0).text_color(muted);
            if device.group != Group::Nearby
                && (panel_action_button(ui, theme, "󰆴", false)
                    || (selected && ui.key_pressed(Key::Delete)))
            {
                state.selected = Some(device.address.clone());
                state.confirm_forget = Some(device.address.clone());
                ui.request_repaint();
            }
        });
    if selected && moved {
        ui.scroll_into_view(&row);
    }
    if !confirm
        && state.confirm_forget.is_none()
        && (row.clicked() || (selected && ui.key_pressed(Key::Enter)))
    {
        state.selected = Some(device.address.clone());
        action = Some(match device.group {
            Group::Connected => BluetoothAction::Disconnect(device.path.clone()),
            Group::Known => BluetoothAction::Connect(device.path.clone()),
            Group::Nearby => BluetoothAction::Pair(device.path.clone()),
        });
    }
    action
}

fn device_list(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    devices: &[Device],
    state: &mut BluetoothUiState,
    moved: bool,
) -> Option<BluetoothAction> {
    let mut action = None;
    for group in devices.chunk_by(|a, b| a.group == b.group) {
        let title = match group[0].group {
            Group::Connected => "已连接",
            Group::Known => "已保存",
            Group::Nearby => "附近设备",
        };
        ui.row()
            .w_fill()
            .h(GROUP_HEIGHT as f32)
            .items_center()
            .children(|ui| panel_section_header(ui, theme, title));
        for peers in group.chunk_by(|a, b| a.name.eq_ignore_ascii_case(&b.name)) {
            for device in peers {
                let request = ui.key(&device.address, |ui| {
                    device_row(ui, theme, device, peers.len() > 1, state, moved)
                });
                action = request.or(action);
            }
        }
    }
    action
}

pub fn render_bluetooth_panel(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    snap: &BluetoothSnapshot,
    state: &mut BluetoothUiState,
) -> Option<BluetoothUiAction> {
    let down = ui.key_pressed(Key::Down);
    let moved = down || ui.key_pressed(Key::Up);
    if moved {
        state.move_selection(&snap.devices, down);
    }
    let mut action = None;
    ui.column()
        .w_fill()
        .h_fill()
        .gap(GAP as f32)
        .children(|ui| {
            action = header(ui, theme, snap, state);
            if matches!(action, Some(BluetoothUiAction::Scan(_))) {
                state.error = None;
            }
            if snap.power != Power::On {
                return;
            }
            panel_separator(ui, theme);
            if snap.devices.is_empty() {
                let hint = if snap.scan == Scan::Active {
                    "请将设备设为可配对状态"
                } else {
                    "点击“扫描”查找附近设备"
                };
                ui.text(hint)
                    .line_height(HINT_HEIGHT as f32)
                    .text_size(12.0)
                    .text_color(theme.fg_darker(1.4));
                return;
            }
            let body = super::panel_scroll(ui, content_height(snap) > MAX_PANEL_HEIGHT);
            body.children(|ui| {
                if let Some(request) = device_list(ui, theme, &snap.devices, state, moved) {
                    action = Some(BluetoothUiAction::Run(request));
                }
            });
        });
    action
}
