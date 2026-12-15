use cpui::{Key, Sizing, Style, Ui};
use waybar_backends::network::{NetworkSnapshot, format_bytes, format_rate, wifi_icon_for};
use waybar_ui::theme::{OmarchyTheme, with_alpha};
use waybar_ui::widgets::{
    panel_action_button, panel_chip_button, panel_section_header, panel_separator, panel_toggle,
};

#[derive(Default)]
pub struct NetworkUiState {
    pub password_ssid: Option<String>,
    pub password_input: String,
}

pub enum NetworkUiAction {
    None,
    ToggleWifi,
    Rescan,
    Connect { ssid: String, password: Option<String> },
    Disconnect,
    Forget(String),
    CopyText(String),
}

/// 1:1 replica of `plugins/network/qml/Panel.qml`:
/// 1. Hero (26px icon + title + subtitle + Wi-Fi switch ONLY when wifi_station_available)
/// 2. 2×4 Connection Details Grid (Ping/Loss, Receiving/Sending, Downloaded/Uploaded, IP/Gateway)
/// 3. Wi-Fi list ONLY when wifi_station_available
pub fn render_network_panel(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    snap: &NetworkSnapshot,
    state: &mut NetworkUiState,
) -> NetworkUiAction {
    let mut action = NetworkUiAction::None;
    let fg = theme.foreground;
    let muted_14 = theme.fg_darker(1.4);
    let muted_15 = theme.fg_darker(1.5);

    ui.scroll().w_fill().h_fill().children(|ui| {
        ui.column().w_fill().gap(12.0).children(|ui| {
            // 1. Hero
            ui.row().w_fill().gap(14.0).items_center().children(|ui| {
                ui.text(snap.icon()).text_size(26.0).text_color(fg);
                ui.column().gap(2.0).children(|ui| {
                    let title = if snap.kind == "wifi" {
                        if snap.connected_ssid.is_empty() {
                            "Wi-Fi"
                        } else {
                            snap.connected_ssid.as_str()
                        }
                    } else if snap.kind == "ethernet" {
                        "以太网"
                    } else {
                        "未连接"
                    };
                    let subtitle = if snap.kind == "wifi" || snap.kind == "ethernet" {
                        "已连接"
                    } else {
                        "未连接"
                    };
                    ui.text(title).text_size(15.0).font_bold().text_color(fg);
                    ui.text(subtitle)
                        .text_size(11.0)
                        .font_bold()
                        .text_color(muted_14);
                });
                ui.spacer();
                if snap.wifi_station_available {
                    if panel_action_button(ui, theme, "󰑐", snap.scanning) {
                        action = NetworkUiAction::Rescan;
                    }
                    let mut wifi_on = snap.wifi_enabled;
                    if panel_toggle(ui, &mut wifi_on, "") {
                        action = NetworkUiAction::ToggleWifi;
                    }
                }
            });

            // 2. 2×4 Connection Details Grid (matching Panel.qml)
            if !snap.interface_name.is_empty() {
                let ip_val = if snap.ip_address.is_empty() {
                    "--".to_string()
                } else {
                    snap.ip_address.clone()
                };
                let gw_val = if snap.gateway.is_empty() {
                    "--".to_string()
                } else {
                    snap.gateway.clone()
                };

                ui.column().w_fill().gap(4.0).children(|ui| {
                    detail_pair_row(
                        ui,
                        muted_15,
                        fg,
                        "接收",
                        &format_rate(snap.download_bps),
                        "发送",
                        &format_rate(snap.upload_bps),
                    );
                    detail_pair_row(
                        ui,
                        muted_15,
                        fg,
                        "已下载",
                        &format_bytes(snap.rx_bytes),
                        "已上传",
                        &format_bytes(snap.tx_bytes),
                    );
                    // IP & Gateway (clickable to copy)
                    ui.row().w_fill().gap(12.0).children(|ui| {
                        ui.row().w_fill().gap(6.0).children(|ui| {
                            ui.text("IP").text_size(11.0).text_color(muted_15);
                            ui.spacer();
                            let (_, r) = ui
                                .container(Style::row())
                                .hover(|s| s.bg(theme.hover_fill()))
                                .children_with_response(|ui| {
                                    ui.text(&ip_val)
                                        .text_size(11.0)
                                        .tabular_nums(true)
                                        .text_color(fg);
                                });
                            if r.clicked() && !snap.ip_address.is_empty() {
                                action = NetworkUiAction::CopyText(snap.ip_address.clone());
                            }
                        });
                        ui.row().w_fill().gap(6.0).children(|ui| {
                            ui.text("网关").text_size(11.0).text_color(muted_15);
                            ui.spacer();
                            let (_, r) = ui
                                .container(Style::row())
                                .hover(|s| s.bg(theme.hover_fill()))
                                .children_with_response(|ui| {
                                    ui.text(&gw_val)
                                        .text_size(11.0)
                                        .tabular_nums(true)
                                        .text_color(fg);
                                });
                            if r.clicked() && !snap.gateway.is_empty() {
                                action = NetworkUiAction::CopyText(snap.gateway.clone());
                            }
                        });
                    });
                });
            }

            if !snap.status_message.is_empty() {
                ui.text(&snap.status_message)
                    .text_size(11.0)
                    .text_color(theme.urgent);
            }

            // 3. Wi-Fi section ONLY when a Wi-Fi device is present (matching Panel.qml!)
            if snap.wifi_station_available {
                if let Some(ssid) = state.password_ssid.clone() {
                    panel_separator(ui, theme);
                    ui.column().w_fill().gap(8.0).children(|ui| {
                        ui.text(format!("输入 {ssid} 的密码"))
                            .text_size(12.0)
                            .font_semibold()
                            .text_color(fg);
                        ui.text_input(&mut state.password_input)
                            .placeholder("Wi-Fi 密码")
                            .w_fill();
                        if ui.key_pressed(Key::Enter) {
                            let pw = std::mem::take(&mut state.password_input);
                            state.password_ssid = None;
                            action = NetworkUiAction::Connect {
                                ssid: ssid.clone(),
                                password: Some(pw),
                            };
                        }
                        ui.row().w_fill().gap(8.0).children(|ui| {
                            if panel_chip_button(ui, theme, "连接", true) {
                                let pw = std::mem::take(&mut state.password_input);
                                state.password_ssid = None;
                                action = NetworkUiAction::Connect {
                                    ssid: ssid.clone(),
                                    password: Some(pw),
                                };
                            }
                            if panel_chip_button(ui, theme, "取消", false) {
                                state.password_ssid = None;
                                state.password_input.clear();
                            }
                        });
                    });
                }

                panel_separator(ui, theme);
                panel_section_header(ui, theme, "WI-FI");

                if !snap.wifi_enabled {
                    ui.text("Wi-Fi 已关闭").text_size(12.0).text_color(muted_15);
                } else if snap.wifi_networks.is_empty() {
                    ui.text("正在扫描附近网络…")
                        .text_size(12.0)
                        .text_color(muted_15);
                } else {
                    for net in &snap.wifi_networks {
                        let bg = if net.connected {
                            theme.selected_fill()
                        } else {
                            with_alpha(fg, 0.0)
                        };
                        ui.container(
                            Style::row()
                                .w(Sizing::FILL)
                                .px(10.0)
                                .py(6.0)
                                .gap(8.0)
                                .items_center()
                                .bg(bg),
                        )
                        .hover(|s| s.bg(theme.hover_fill()))
                        .children(|ui| {
                            let (_, row_resp) = ui
                                .container(Style::row().w(Sizing::FILL).gap(8.0).items_center())
                                .children_with_response(|ui| {
                                    ui.text(wifi_icon_for(net.strength))
                                        .text_size(14.0)
                                        .text_color(if net.connected { theme.accent } else { fg });
                                    ui.text(&net.ssid)
                                        .text_size(12.0)
                                        .truncate()
                                        .text_color(fg);
                                    ui.spacer();
                                    if net.secured {
                                        ui.text("󰌾").text_size(11.0).text_color(muted_15);
                                    }
                                    ui.text(format!("{}%", net.strength))
                                        .text_size(11.0)
                                        .tabular_nums(true)
                                        .text_color(muted_15);
                                });
                            if row_resp.clicked() {
                                if net.connected {
                                    action = NetworkUiAction::Disconnect;
                                } else if net.secured && !net.known {
                                    state.password_ssid = Some(net.ssid.clone());
                                    state.password_input.clear();
                                } else {
                                    action = NetworkUiAction::Connect {
                                        ssid: net.ssid.clone(),
                                        password: None,
                                    };
                                }
                            }
                            if net.known && panel_action_button(ui, theme, "󰆴", false) {
                                action = NetworkUiAction::Forget(net.ssid.clone());
                            }
                        });
                    }
                }
            }
        });
    });

    action
}

fn detail_pair_row(
    ui: &mut Ui<'_>,
    label_color: cpui::Color,
    val_color: cpui::Color,
    l1: &str,
    v1: &str,
    l2: &str,
    v2: &str,
) {
    ui.row().w_fill().gap(12.0).children(|ui| {
        ui.row().w_fill().gap(6.0).children(|ui| {
            ui.text(l1).text_size(11.0).text_color(label_color);
            ui.spacer();
            ui.text(v1)
                .text_size(11.0)
                .tabular_nums(true)
                .text_color(val_color);
        });
        ui.row().w_fill().gap(6.0).children(|ui| {
            ui.text(l2).text_size(11.0).text_color(label_color);
            ui.spacer();
            ui.text(v2)
                .text_size(11.0)
                .tabular_nums(true)
                .text_color(val_color);
        });
    });
}
