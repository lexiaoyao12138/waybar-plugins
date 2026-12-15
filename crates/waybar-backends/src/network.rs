use std::fs;
use std::process::{Command, Stdio};

use waybar_ipc::make_bar_line;

#[derive(Debug, Clone)]
pub struct WifiNetwork {
    pub ssid: String,
    pub strength: i32,
    pub secured: bool,
    pub connected: bool,
    pub known: bool,
}

#[derive(Debug, Clone, Default)]
pub struct NetworkSnapshot {
    pub nm_available: bool,
    pub wifi_station_available: bool,
    pub wifi_enabled: bool,
    pub kind: String, // "wifi" | "ethernet" | "disconnected"
    pub connected_ssid: String,
    pub signal_strength: i32,
    pub ip_address: String,
    pub gateway: String,
    pub interface_name: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub download_bps: f64,
    pub upload_bps: f64,
    pub wifi_networks: Vec<WifiNetwork>,
    pub scanning: bool,
    pub status_message: String,
}

pub fn wifi_level(strength: i32) -> usize {
    (((strength as f64 / 20.0).ceil() as i32) - 1).clamp(0, 4) as usize
}

pub fn wifi_icon_for(strength: i32) -> &'static str {
    const ICONS: [&str; 5] = ["󰤯", "󰤟", "󰤢", "󰤥", "󰤨"];
    ICONS[wifi_level(strength)]
}

impl NetworkSnapshot {
    pub fn icon(&self) -> &'static str {
        match self.kind.as_str() {
            "ethernet" => "󰈀",
            "wifi" => wifi_icon_for(self.signal_strength),
            _ => {
                if self.wifi_enabled {
                    "󰤯"
                } else {
                    "󰤮"
                }
            }
        }
    }

    pub fn to_bar_line(&self, panel_open: bool) -> String {
        let mut classes: Vec<String> = Vec::new();
        if panel_open {
            classes.push("active".to_string());
        }
        let bar_icon: &str;
        let tooltip: String;
        if self.kind == "wifi" {
            bar_icon = "\u{F1EB}";
            classes.push("wifi".to_string());
            classes.push(format!("signal-{}", wifi_level(self.signal_strength)));
            tooltip = format!("Wi-Fi: {} ({}%)", self.connected_ssid, self.signal_strength);
        } else if self.kind == "ethernet" {
            bar_icon = "󰈀";
            tooltip = if self.ip_address.is_empty() {
                "有线网络已连接".to_string()
            } else {
                format!("有线网络 ({})", self.ip_address)
            };
        } else {
            bar_icon = self.icon();
            tooltip = "未连接网络".to_string();
        }
        let cls_refs: Vec<&str> = classes.iter().map(String::as_str).collect();
        make_bar_line(bar_icon, &tooltip, &cls_refs, None)
    }
}

fn run_nmcli(args: &[&str]) -> Option<String> {
    let out = Command::new("nmcli")
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

pub fn query_network_snapshot(include_wifi_list: bool) -> NetworkSnapshot {
    let mut snap = NetworkSnapshot {
        kind: "disconnected".to_string(),
        ..Default::default()
    };

    let Some(radio) = run_nmcli(&["radio", "wifi"]) else {
        return snap;
    };
    snap.nm_available = true;
    snap.wifi_enabled = radio.trim().eq_ignore_ascii_case("enabled");

    if let Some(devs) = run_nmcli(&["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device"]) {
        for line in devs.lines() {
            let parts: Vec<&str> = line.split(':').collect();
            if parts.len() < 4 {
                continue;
            }
            let (dev, kind, state, conn) = (parts[0], parts[1], parts[2], parts[3]);
            if kind == "wifi" {
                snap.wifi_station_available = true;
            }
            if state != "connected" {
                continue;
            }
            if kind == "ethernet" {
                snap.kind = "ethernet".to_string();
                snap.interface_name = dev.to_string();
                snap.connected_ssid = conn.to_string();
            } else if kind == "wifi" && snap.kind != "ethernet" {
                snap.kind = "wifi".to_string();
                snap.interface_name = dev.to_string();
                snap.connected_ssid = conn.to_string();
            }
        }
    }

    if !snap.interface_name.is_empty() {
        if let Some(ip_out) = run_nmcli(&["-g", "IP4.ADDRESS", "device", "show", &snap.interface_name]) {
            if let Some(first) = ip_out.lines().next() {
                snap.ip_address = first.split('/').next().unwrap_or("").trim().to_string();
            }
        }
        if let Some(gw_out) = run_nmcli(&["-g", "IP4.GATEWAY", "device", "show", &snap.interface_name]) {
            if let Some(first) = gw_out.lines().next() {
                let gw = first.trim();
                if gw != "--" {
                    snap.gateway = gw.to_string();
                }
            }
        }
        if let Some((rx, tx)) = read_interface_bytes(&snap.interface_name) {
            snap.rx_bytes = rx;
            snap.tx_bytes = tx;
        }
    }

    if snap.wifi_station_available && (include_wifi_list || snap.kind == "wifi") {
        let known_set: std::collections::HashSet<String> =
            run_nmcli(&["-t", "-f", "NAME,TYPE", "connection", "show"])
                .map(|s| {
                    s.lines()
                        .filter_map(|l| {
                            let (name, ty) = l.rsplit_once(':')?;
                            if ty.contains("wireless") {
                                Some(name.to_string())
                            } else {
                                None
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();

        if let Some(list) = run_nmcli(&[
            "-t",
            "-f",
            "IN-USE,SSID,SIGNAL,SECURITY",
            "device",
            "wifi",
            "list",
            "--rescan",
            "no",
        ]) {
            let mut seen = std::collections::HashSet::new();
            for line in list.lines() {
                let parts: Vec<&str> = line.split(':').collect();
                if parts.len() < 4 {
                    continue;
                }
                let in_use = parts[0].trim() == "*";
                let ssid = parts[1].trim().to_string();
                if ssid.is_empty() || !seen.insert(ssid.clone()) {
                    continue;
                }
                let strength = parts[2].trim().parse::<i32>().unwrap_or(0);
                let secured = !parts[3].trim().is_empty() && parts[3].trim() != "--";
                if in_use {
                    snap.signal_strength = strength;
                    if snap.connected_ssid.is_empty() {
                        snap.connected_ssid = ssid.clone();
                    }
                }
                let known = known_set.contains(&ssid);
                snap.wifi_networks.push(WifiNetwork {
                    ssid,
                    strength,
                    secured,
                    connected: in_use,
                    known,
                });
            }
            snap.wifi_networks.sort_by(|a, b| {
                b.connected
                    .cmp(&a.connected)
                    .then_with(|| b.known.cmp(&a.known))
                    .then_with(|| b.strength.cmp(&a.strength))
            });
        }
    }

    snap
}

pub fn read_interface_bytes(iface: &str) -> Option<(u64, u64)> {
    let text = fs::read_to_string("/proc/net/dev").ok()?;
    for line in text.lines().skip(2) {
        let Some((name, rest)) = line.split_once(':') else {
            continue;
        };
        if name.trim() == iface {
            let nums: Vec<u64> = rest
                .split_whitespace()
                .filter_map(|t| t.parse().ok())
                .collect();
            if nums.len() >= 9 {
                return Some((nums[0], nums[8]));
            }
        }
    }
    None
}

pub fn format_rate(bps: f64) -> String {
    if bps >= 1_000_000.0 {
        format!("{:.1} MB/s", bps / 1_000_000.0)
    } else if bps >= 1_000.0 {
        format!("{:.0} KB/s", bps / 1_000.0)
    } else {
        format!("{:.0} B/s", bps.max(0.0))
    }
}

pub fn format_bytes(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1_073_741_824.0 {
        format!("{:.1} GB", b / 1_073_741_824.0)
    } else if b >= 1_048_576.0 {
        format!("{:.1} MB", b / 1_048_576.0)
    } else if b >= 1_024.0 {
        format!("{:.0} KB", b / 1_024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn toggle_wifi(currently_enabled: bool) {
    let target = if currently_enabled { "off" } else { "on" };
    let _ = run_nmcli(&["radio", "wifi", target]);
}

pub fn rescan_wifi() {
    let _ = run_nmcli(&["device", "wifi", "rescan"]);
}

pub fn connect_wifi(ssid: &str, password: Option<&str>) -> Result<(), String> {
    let mut args = vec!["device", "wifi", "connect", ssid];
    if let Some(pw) = password.filter(|s| !s.is_empty()) {
        args.push("password");
        args.push(pw);
    }
    let out = Command::new("nmcli")
        .args(&args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("nmcli 启动失败: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            "连接失败".to_string()
        } else {
            err
        })
    }
}

pub fn disconnect_wifi(iface: &str) {
    if !iface.is_empty() {
        let _ = run_nmcli(&["device", "disconnect", iface]);
    }
}

pub fn forget_network(ssid: &str) {
    let _ = run_nmcli(&["connection", "delete", "id", ssid]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wifi_bar_line_emits_icon_and_signal_classes() {
        let snap = NetworkSnapshot {
            nm_available: true,
            wifi_enabled: true,
            kind: "wifi".to_string(),
            connected_ssid: "HomeWiFi".to_string(),
            signal_strength: 85,
            ..Default::default()
        };
        let line = snap.to_bar_line(false);
        let val: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(val["text"], "\u{F1EB}");
        let classes = val["class"].as_array().unwrap();
        assert!(classes.iter().any(|c| c == "wifi"));
        assert!(classes.iter().any(|c| c == "signal-4"));
    }
}
