use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use calloop::channel::Sender;
use chrono::{Datelike, Local};
use cpui::{App, Key, Sizing, Style, Ui};
use waybar_backends::audio::{
    AudioSnapshot, query_audio_snapshot, set_default_sink, set_default_source, set_input_volume,
    set_output_volume, set_stream_volume, step_output_volume, toggle_all_muted, toggle_input_mute,
    toggle_output_mute, toggle_stream_mute,
};
use waybar_backends::bluetooth::{BluetoothAction, BluetoothMonitor, BluetoothSnapshot, Power};
use waybar_backends::clock::{
    ClockLines, clock_lines, cycle_clock_format, cycle_date_format, step_month,
};
use waybar_backends::config::{
    AppConfig, ClockSettings, copy_to_clipboard, exec_detached, load_config, save_config,
};
use waybar_backends::media::{
    self, MediaAction, MediaLinks, MediaMonitor, Player, Source, Target, Transport,
};
use waybar_backends::network::{
    NetworkSnapshot, connect_wifi, disconnect_wifi, forget_network, query_network_snapshot,
    read_interface_bytes, rescan_wifi, toggle_wifi,
};
use waybar_backends::quota::{
    QuotaSnapshot, fetch_antigravity_quotas, fetch_codex_quota, now_unix_secs,
};
use waybar_backends::weather::{
    self, CitySuggestion, WeatherBoard, WeatherReport, fetch_weather, notify_weather_status,
    search_cities, weather_bar_line,
};
use waybar_backends::world_clock::{Zone, selected_zones};
use waybar_ipc::{BAR_BUTTONS, make_bar_line};
use waybar_ui::{DaemonApp, OmarchyTheme, PopupAlign, PopupGeometry};

use crate::panels::audio::{AudioUiAction, render_audio_panel};
use crate::panels::bluetooth::{
    BluetoothUiAction, BluetoothUiState, bluetooth_panel_height, render_bluetooth_panel,
};
use crate::panels::calendar::{CalendarUiAction, CalendarUiState, render_calendar_panel};
use crate::panels::clock::{ClockAction, ClockUiState, clock_panel_height, render_clock_panel};
use crate::panels::media::{MediaUiState, media_panel_height, render_media_panel};
use crate::panels::network::{NetworkUiAction, NetworkUiState, render_network_panel};
use crate::panels::quota::{QuotaUiAction, quota_panel_height, render_quota_panel};
use crate::panels::weather::{
    WeatherUiAction, WeatherUiState, render_weather_panel, weather_panel_height,
};

pub enum BackendEvent {
    Codex(Result<QuotaSnapshot, String>),
    Antigravity(Result<HashMap<String, QuotaSnapshot>, String>),
    Weather(u64, Result<WeatherReport, String>),
    WeatherBarChanged,
    WeatherSearch(String, Result<Vec<CitySuggestion>, String>),
    Media(Vec<Player>),
    MediaDone(Target, bool),
    Audio(AudioSnapshot),
    Bluetooth(BluetoothSnapshot),
    BluetoothDone(BluetoothAction, bool),
    Network(NetworkSnapshot),
    NetworkError(String),
}

pub struct OmarchyDaemonApp {
    theme: OmarchyTheme,
    config: AppConfig,
    active_panel: Option<String>,
    pressed_button: Option<String>,
    tx: Sender<BackendEvent>,

    // Plugin states
    clock_bar: ClockLines,
    calendar_ui: CalendarUiState,
    clock_ui: ClockUiState,
    zones: Vec<&'static Zone>,

    codex: QuotaSnapshot,
    antigravity_gemini: QuotaSnapshot,
    antigravity_claude: QuotaSnapshot,
    quota_render_time: i64,
    last_codex_refresh: Instant,
    last_agy_refresh: Instant,

    weather: WeatherBoard,
    weather_search: mpsc::Sender<String>,
    weather_ui: WeatherUiState,
    last_weather_refresh: Instant,

    players: Vec<Player>,
    media_links: MediaLinks,
    media_ui: MediaUiState,
    media_monitor: MediaMonitor,
    audio: AudioSnapshot,
    bluetooth: BluetoothSnapshot,
    bluetooth_ui: BluetoothUiState,
    bluetooth_monitor: BluetoothMonitor,
    network: NetworkSnapshot,
    network_ui: NetworkUiState,
    last_net_bytes: Option<(String, u64, u64, Instant)>,
}

impl OmarchyDaemonApp {
    pub fn new(theme: OmarchyTheme, tx: Sender<BackendEvent>) -> Self {
        let config = load_config();
        let clock_bar = clock_lines(&config.clock, None, Local::now());
        let zones = selected_zones(&config.clock.world_time_zones);
        let weather = WeatherBoard::open(weather::location_file_path(), weather::config_file_path());
        let weather_search = city_search_worker(tx.clone());
        let now = Instant::now();
        let media_tx = tx.clone();
        let media_monitor =
            MediaMonitor::start(move |players| media_tx.send(BackendEvent::Media(players)).is_ok());
        let bt_tx = tx.clone();
        let bluetooth_monitor = BluetoothMonitor::start(move |snapshot| {
            bt_tx.send(BackendEvent::Bluetooth(snapshot)).is_ok()
        });

        let mut app = Self {
            theme,
            config,
            active_panel: None,
            pressed_button: None,
            tx,
            clock_bar,
            calendar_ui: CalendarUiState::default(),
            clock_ui: ClockUiState::default(),
            zones,
            codex: QuotaSnapshot::waiting("OpenAI · Codex", "Codex --"),
            antigravity_gemini: QuotaSnapshot::waiting("Antigravity · Gemini", "Gemini --"),
            antigravity_claude: QuotaSnapshot::waiting("Antigravity · Claude / GPT", "Claude --"),
            quota_render_time: 0,
            last_codex_refresh: now,
            last_agy_refresh: now,
            weather,
            weather_search,
            weather_ui: WeatherUiState::default(),
            last_weather_refresh: now,
            players: Vec::new(),
            media_links: MediaLinks::default(),
            media_ui: MediaUiState::default(),
            media_monitor,
            audio: AudioSnapshot::default(),
            bluetooth: BluetoothSnapshot::default(),
            bluetooth_ui: BluetoothUiState::default(),
            bluetooth_monitor,
            network: NetworkSnapshot::default(),
            network_ui: NetworkUiState::default(),
            last_net_bytes: None,
        };

        app.spawn_initial_workers();
        app
    }

    fn spawn_initial_workers(&mut self) {
        self.trigger_codex_refresh();
        self.trigger_antigravity_refresh();
        self.trigger_weather_refresh();
        self.trigger_audio_refresh();
        self.trigger_network_refresh(false);

        // Background `pactl subscribe` watcher for instant audio updates
        let audio_tx = self.tx.clone();
        thread::spawn(move || loop {
            if let Ok(mut child) = Command::new("pactl")
                .arg("subscribe")
                .env("LC_ALL", "C")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(stdout) = child.stdout.take() {
                    let reader = BufReader::new(stdout);
                    for line in reader.lines().map_while(Result::ok) {
                        if line.contains("sink")
                            || line.contains("source")
                            || line.contains("server")
                        {
                            let _ = audio_tx.send(BackendEvent::Audio(query_audio_snapshot()));
                        }
                    }
                }
                let _ = child.wait();
            }
            thread::sleep(Duration::from_secs(3));
        });

        // Background `nmcli monitor` watcher for instant network updates
        let net_tx = self.tx.clone();
        thread::spawn(move || loop {
            if let Ok(mut child) = Command::new("nmcli")
                .arg("monitor")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(stdout) = child.stdout.take() {
                    let reader = BufReader::new(stdout);
                    for _line in reader.lines().map_while(Result::ok) {
                        let _ = net_tx.send(BackendEvent::Network(query_network_snapshot(false)));
                    }
                }
                let _ = child.wait();
            }
            thread::sleep(Duration::from_secs(5));
        });
    }

    fn trigger_codex_refresh(&self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(BackendEvent::Codex(fetch_codex_quota()));
        });
    }

    fn trigger_antigravity_refresh(&self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(BackendEvent::Antigravity(fetch_antigravity_quotas()));
        });
    }

    fn trigger_weather_refresh(&mut self) {
        self.last_weather_refresh = Instant::now();
        self.weather.refresh_all();
        self.fetch_pending_cities();
    }

    fn fetch_pending_cities(&mut self) {
        while let Some(request) = self.weather.next_request() {
            let tx = self.tx.clone();
            thread::spawn(move || {
                let result = fetch_weather(&request.location);
                let _ = tx.send(BackendEvent::Weather(request.id, result));
            });
        }
    }

    fn weather_line(&self) -> String {
        weather_bar_line(
            &self.weather.primary().report,
            self.weather.imperial(),
            self.active_panel.as_deref() == Some("weather"),
        )
    }

    fn handle_weather_action(&mut self, action: WeatherUiAction) -> std::io::Result<()> {
        use WeatherUiAction::*;
        let update_bar = matches!(action, ToggleUnit | SetPrimary(_) | AutoLocate);
        match action {
            Refresh => self.trigger_weather_refresh(),
            ToggleUnit => self.weather.toggle_unit()?,
            Search(query) => {
                let _ = self.weather_search.send(query);
            }
            Add(location) => {
                let index = self.weather.add(location)?;
                self.weather_ui.select(index);
                self.fetch_pending_cities();
            }
            Remove(index) => {
                self.weather.remove(index)?;
                self.weather_ui.removed(index, self.weather.cities().len());
            }
            SetPrimary(index) => {
                self.weather.set_primary(index)?;
                self.weather_ui.select(0);
            }
            AutoLocate => {
                self.weather.auto_locate()?;
                self.weather_ui.select(0);
                self.fetch_pending_cities();
            }
        }
        if update_bar {
            let _ = self.tx.send(BackendEvent::WeatherBarChanged);
        }
        Ok(())
    }

    fn media_sources(&self) -> Vec<Source<'_>> {
        self.media_links.sources(&self.players, &self.audio.streams)
    }

    fn media_line(&self) -> String {
        media::media_bar_line(
            &self.media_sources(),
            self.active_panel.as_deref() == Some("media"),
        )
    }

    fn refresh_media(&self) {
        self.media_monitor.refresh();
        self.trigger_audio_refresh();
    }

    fn handle_media_action(&mut self, action: MediaAction) {
        let target = action.target();
        if !self.media_ui.start(target.clone()) {
            return;
        }
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(BackendEvent::MediaDone(target, action.run()));
        });
    }

    fn trigger_audio_refresh(&self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(BackendEvent::Audio(query_audio_snapshot()));
        });
    }

    fn trigger_network_refresh(&self, include_wifi_list: bool) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(BackendEvent::Network(query_network_snapshot(include_wifi_list)));
        });
    }

    fn run_bluetooth_action(&mut self, action: BluetoothAction) {
        if !self.bluetooth_ui.start(&action) {
            return;
        }
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = action.run();
            if let Err(err) = &result {
                eprintln!("蓝牙操作失败：{err}");
            }
            let _ = tx.send(BackendEvent::BluetoothDone(action, result.is_ok()));
        });
    }

    fn open_bluetooth_settings(&mut self) -> Vec<(String, String)> {
        let updates = self.close_panel();
        exec_detached("blueman-manager", &[]);
        updates
    }

    fn save_clock_change(&mut self, edit: impl FnOnce(&mut ClockSettings)) -> bool {
        let mut updated = self.config.clone();
        edit(&mut updated.clock);
        if let Err(err) = save_config(&updated) {
            eprintln!("时钟设置保存失败 {err}");
            return false;
        }
        self.config = updated;
        true
    }

    fn change_world_clock(&mut self, action: ClockAction) {
        let saved = self.save_clock_change(|settings| match action {
            ClockAction::Add(id) => settings.world_time_zones.push(id.to_owned()),
            ClockAction::Remove(id) => settings.world_time_zones.retain(|entry| entry != id),
        });
        self.clock_ui.save_error = !saved;
        if saved {
            self.zones = selected_zones(&self.config.clock.world_time_zones);
            self.clock_ui.show_latest = self.clock_ui.picker.is_some();
            self.clock_ui.picker = None;
            self.clock_ui.editing &= !self.config.clock.world_time_zones.is_empty();
        }
    }

    fn set_active_panel(&mut self, panel: Option<&str>) -> Vec<(String, String)> {
        if self.active_panel.as_deref() == panel {
            return Vec::new();
        }
        self.clock_ui = ClockUiState::default();
        self.weather_ui = WeatherUiState::default();
        self.media_ui = MediaUiState::default();
        self.calendar_ui.editing_life = false;
        let bluetooth_open = panel == Some("bluetooth");
        if bluetooth_open != (self.active_panel.as_deref() == Some("bluetooth")) {
            self.bluetooth_ui.reset();
            self.bluetooth_monitor.set_scanning(bluetooth_open);
        }
        let previous = std::mem::replace(&mut self.active_panel, panel.map(str::to_owned));
        let mut updates = self.time_bar_updates();
        for name in [previous.as_deref(), panel].into_iter().flatten() {
            if !matches!(name, "date" | "clock")
                && let Some(line) = self.current_bar_line(name)
            {
                updates.push((name.to_owned(), line));
            }
        }
        updates
    }

    fn geometry_for(&self, panel: &str) -> PopupGeometry {
        match panel {
            "clock" => PopupGeometry {
                card_width: 418,
                card_height: clock_panel_height(&self.clock_ui, &self.zones),
                align: PopupAlign::Center,
            },
            "date" => {
                let extra_life = if self.config.clock.birth_year > 0 { 26 } else { 0 };
                PopupGeometry {
                    card_width: 560,
                    card_height: 540 + extra_life,
                    align: PopupAlign::Center,
                }
            }
            "weather" => PopupGeometry {
                card_width: 472,
                card_height: weather_panel_height(&self.weather, &self.weather_ui),
                align: PopupAlign::Center,
            },
            "media" => PopupGeometry {
                card_width: 510,
                card_height: media_panel_height(&self.media_sources()),
                align: PopupAlign::Center,
            },
            "audio" => {
                let mut h: u32 = 150 + (self.audio.sinks.len() as u32 * 32);
                if self.audio.has_input || !self.audio.sources.is_empty() {
                    h += 75 + (self.audio.sources.len() as u32 * 32);
                }
                if !self.audio.streams.is_empty() {
                    h += 42 + (self.audio.streams.len() as u32 * 52);
                }
                PopupGeometry {
                    card_width: 380,
                    card_height: h.clamp(220, 560),
                    align: PopupAlign::Right,
                }
            }
            "bluetooth" => PopupGeometry {
                card_width: 380,
                card_height: bluetooth_panel_height(&self.bluetooth),
                align: PopupAlign::Right,
            },
            "network" => {
                let h = if !self.network.wifi_station_available {
                    if self.network.interface_name.is_empty() { 96 } else { 156 }
                } else {
                    let rows = self.network.wifi_networks.len().clamp(1, 7) as u32;
                    let pw = if self.network_ui.password_ssid.is_some() { 95 } else { 0 };
                    210 + rows * 32 + pw
                };
                PopupGeometry {
                    card_width: 380,
                    card_height: h.clamp(96, 520),
                    align: PopupAlign::Right,
                }
            }
            _ => {
                let snap = match panel {
                    "codex" => &self.codex,
                    "antigravity-claude" => &self.antigravity_claude,
                    _ => &self.antigravity_gemini,
                };
                PopupGeometry {
                    card_width: 380,
                    card_height: quota_panel_height(snap),
                    align: PopupAlign::Center,
                }
            }
        }
    }

    fn open_or_toggle_panel(&mut self, name: &str, toggle: bool) -> Vec<(String, String)> {
        if !waybar_ipc::VALID_MODULES.contains(&name) {
            return Vec::new();
        }
        if toggle && self.active_panel.as_deref() == Some(name) {
            return self.close_panel();
        }
        let updates = self.set_active_panel(Some(name));
        match name {
            "date" => {
                let today = Local::now().date_naive();
                self.calendar_ui.view_year = today.year();
                self.calendar_ui.view_month = today.month();
                self.calendar_ui.editing_life = false;
            }
            "media" | "audio" => self.refresh_media(),
            "network" => self.trigger_network_refresh(true),
            _ => {}
        }
        updates
    }

    fn switch_panel(&mut self, dir: i32) {
        const ORDER: &[&str] = &[
            "date",
            "clock",
            "weather",
            "media",
            "bluetooth",
            "network",
            "audio",
        ];
        let next = match self
            .active_panel
            .as_deref()
            .and_then(|cur| ORDER.iter().position(|&p| p == cur))
        {
            Some(idx) => {
                let len = ORDER.len() as i32;
                let n = (idx as i32 + if dir < 0 { -1 } else { 1 }).rem_euclid(len) as usize;
                ORDER[n]
            }
            None => ORDER[0],
        };
        let _ = self.open_or_toggle_panel(next, false);
    }

    fn time_bar_updates(&mut self) -> Vec<(String, String)> {
        let next = clock_lines(&self.config.clock, self.active_panel.as_deref(), Local::now());
        let mut updates = Vec::new();
        if self.clock_bar.date != next.date {
            updates.push(("date".to_string(), next.date.clone()));
        }
        if self.clock_bar.clock != next.clock {
            updates.push(("clock".to_string(), next.clock.clone()));
        }
        self.clock_bar = next;
        updates
    }

    fn bar_updates(&self, names: &[&str]) -> Vec<(String, String)> {
        names
            .iter()
            .filter_map(|name| {
                self.current_bar_line(name)
                    .map(|line| ((*name).to_owned(), line))
            })
            .collect()
    }
}

impl DaemonApp for OmarchyDaemonApp {
    type Event = BackendEvent;

    fn handle_command(&mut self, action: &str, arg: &str) -> Vec<(String, String)> {
        match action {
            "press" | "release" if BAR_BUTTONS.contains(&arg) => {
                if action == "press" {
                    self.pressed_button = Some(arg.to_owned());
                } else if self.pressed_button.as_deref() == Some(arg) {
                    self.pressed_button = None;
                }
                self.bar_updates(BAR_BUTTONS)
            }
            "quota-toggle" | "toggle" => self.open_or_toggle_panel(arg, true),
            "open" => self.open_or_toggle_panel(arg, false),
            "close" => self.close_panel(),
            "media-previous" | "media-next" => {
                let transport = if action == "media-previous" {
                    Transport::Previous
                } else {
                    Transport::Next
                };
                if let Some(command) = media::media_bar_action(&self.players, transport) {
                    self.handle_media_action(command);
                }
                Vec::new()
            }
            "date-cycle-format" => {
                self.save_clock_change(cycle_date_format);
                self.time_bar_updates()
            }
            "clock-cycle-format" => {
                self.save_clock_change(cycle_clock_format);
                self.time_bar_updates()
            }
            "clock-timezone" => {
                exec_detached("omarchy-menu-timezone", &[]);
                Vec::new()
            }
            "audio-mute-all" => {
                let audible = self.audio.any_audible();
                let tx = self.tx.clone();
                thread::spawn(move || {
                    toggle_all_muted(audible);
                    let _ = tx.send(BackendEvent::Audio(query_audio_snapshot()));
                });
                Vec::new()
            }
            "audio-volume-step" => {
                let delta = arg.parse::<f32>().unwrap_or(0.05);
                let cur = self.audio.output_volume;
                let tx = self.tx.clone();
                thread::spawn(move || {
                    step_output_volume(cur, delta);
                    let _ = tx.send(BackendEvent::Audio(query_audio_snapshot()));
                });
                Vec::new()
            }
            "bluetooth-settings" => self.open_bluetooth_settings(),
            "bluetooth-toggle-power" => {
                if matches!(self.bluetooth.power, Power::On | Power::Off) {
                    let enabled = self.bluetooth.power == Power::Off;
                    self.run_bluetooth_action(BluetoothAction::Power(enabled));
                }
                Vec::new()
            }
            "network-toggle-wifi" => {
                let enabled = self.network.wifi_enabled;
                let tx = self.tx.clone();
                thread::spawn(move || {
                    toggle_wifi(enabled);
                    let _ = tx.send(BackendEvent::Network(query_network_snapshot(false)));
                });
                Vec::new()
            }
            "codex-refresh" => {
                self.last_codex_refresh = Instant::now();
                self.trigger_codex_refresh();
                Vec::new()
            }
            "antigravity-refresh" => {
                self.last_agy_refresh = Instant::now();
                self.trigger_antigravity_refresh();
                Vec::new()
            }
            "weather-refresh" => {
                self.trigger_weather_refresh();
                Vec::new()
            }
            "weather-status" => {
                notify_weather_status(&self.weather.primary().report, self.weather.imperial());
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn handle_event(&mut self, event: Self::Event) -> Vec<(String, String)> {
        match event {
            BackendEvent::Codex(Ok(snap)) => {
                self.codex = snap;
                self.bar_updates(&["codex"])
            }
            BackendEvent::Codex(Err(err)) => {
                self.codex.stale = true;
                self.codex.panel_details = format!("刷新失败：{err}");
                self.bar_updates(&["codex"])
            }
            BackendEvent::Antigravity(Ok(mut map)) => {
                if let Some(g) = map.remove("gemini") {
                    self.antigravity_gemini = g;
                }
                if let Some(c) = map.remove("claude") {
                    self.antigravity_claude = c;
                }
                self.bar_updates(&["antigravity-gemini", "antigravity-claude"])
            }
            BackendEvent::Antigravity(Err(err)) => {
                self.antigravity_gemini.stale = true;
                self.antigravity_gemini.panel_details = format!("刷新失败：{err}");
                self.antigravity_claude.stale = true;
                self.antigravity_claude.panel_details = format!("刷新失败：{err}");
                self.bar_updates(&["antigravity-gemini", "antigravity-claude"])
            }
            BackendEvent::Weather(id, result) => {
                let primary_changed = self.weather.finish(id, result);
                self.fetch_pending_cities();
                if primary_changed {
                    vec![("weather".into(), self.weather_line())]
                } else {
                    Vec::new()
                }
            }
            BackendEvent::WeatherBarChanged => vec![("weather".into(), self.weather_line())],
            BackendEvent::WeatherSearch(query, result) => {
                if let Some(picker) = &mut self.weather_ui.picker {
                    picker.finish(&query, result);
                }
                Vec::new()
            }
            BackendEvent::Media(players) => {
                let previous = self.media_line();
                self.players = players;
                self.media_links.update(&self.players, &self.audio.streams);
                let line = self.media_line();
                if line == previous {
                    return Vec::new();
                }
                vec![("media".into(), line)]
            }
            BackendEvent::MediaDone(target, success) => {
                self.media_ui.finish(&target, success);
                match target {
                    Target::Player(_) => self.media_monitor.refresh(),
                    Target::Stream(_) => self.trigger_audio_refresh(),
                }
                Vec::new()
            }
            BackendEvent::Audio(snap) => {
                let previous = self.media_line();
                self.audio = snap;
                self.media_links.update(&self.players, &self.audio.streams);
                let mut updates = vec![(
                    "audio".to_string(),
                    self.audio
                        .to_bar_line(self.active_panel.as_deref() == Some("audio")),
                )];
                let line = self.media_line();
                if line != previous {
                    updates.push(("media".into(), line));
                }
                updates
            }
            BackendEvent::Bluetooth(snap) => {
                let changed = self.bluetooth.power != snap.power
                    || self.bluetooth.connected_count() != snap.connected_count();
                self.bluetooth_ui.sync_devices(&snap.devices);
                self.bluetooth = snap;
                if !changed {
                    return Vec::new();
                }
                let active = self.active_panel.as_deref() == Some("bluetooth");
                vec![("bluetooth".to_string(), self.bluetooth.to_bar_line(active))]
            }
            BackendEvent::BluetoothDone(action, success) => {
                self.bluetooth_ui.finish(&action, success);
                self.bluetooth_monitor.refresh();
                Vec::new()
            }
            BackendEvent::Network(mut snap) => {
                snap.download_bps = self.network.download_bps;
                snap.upload_bps = self.network.upload_bps;
                self.network = snap;
                vec![(
                    "network".to_string(),
                    self.network
                        .to_bar_line(self.active_panel.as_deref() == Some("network")),
                )]
            }
            BackendEvent::NetworkError(msg) => {
                self.network.status_message = msg;
                Vec::new()
            }
        }
    }

    fn popup_needs_redraw(&self, event: Option<&Self::Event>) -> bool {
        let active = self.active_panel.as_deref();
        if matches!(
            event,
            Some(BackendEvent::Media(_) | BackendEvent::MediaDone(..))
        ) {
            return matches!(active, Some("media" | "audio"));
        }
        if active == Some("media") {
            return matches!(event, Some(BackendEvent::Audio(_)))
                || (event.is_none()
                    && self.players.iter().any(|p| p.playing && p.length.is_some()));
        }
        if matches!(event, Some(BackendEvent::Weather(..) | BackendEvent::WeatherSearch(..) | BackendEvent::WeatherBarChanged)) {
            return active == Some("weather");
        }
        if active == Some("weather") {
            return false;
        }
        if matches!(active, Some("date" | "clock")) {
            return event.is_none();
        }
        if matches!(event, Some(BackendEvent::Bluetooth(_) | BackendEvent::BluetoothDone(..))) {
            return active == Some("bluetooth");
        }
        if active == Some("bluetooth") {
            return false;
        }
        if active != Some("codex") {
            return true;
        }
        if let Some(event) = event {
            return matches!(event, BackendEvent::Codex(_));
        }
        let now = now_unix_secs();
        self.codex
            .windows
            .iter()
            .any(|win| win.countdown_changed(self.quota_render_time, now))
    }

    fn on_tick(&mut self) -> Vec<(String, String)> {
        let updates = self.time_bar_updates();

        // Periodic background refreshes
        if self.last_codex_refresh.elapsed() >= Duration::from_secs(300) {
            self.last_codex_refresh = Instant::now();
            self.trigger_codex_refresh();
        }
        if self.last_agy_refresh.elapsed() >= Duration::from_secs(300) {
            self.last_agy_refresh = Instant::now();
            self.trigger_antigravity_refresh();
        }
        if self.last_weather_refresh.elapsed() >= self.weather.refresh_interval() {
            self.trigger_weather_refresh();
        }

        // Sample live network transfer rates when Network panel is open
        if self.active_panel.as_deref() == Some("network") && !self.network.interface_name.is_empty()
        {
            if let Some((rx, tx)) = read_interface_bytes(&self.network.interface_name) {
                self.network.rx_bytes = rx;
                self.network.tx_bytes = tx;
                let now = Instant::now();
                if let Some((ref prev_if, prx, ptx, prev_t)) = self.last_net_bytes {
                    if prev_if == &self.network.interface_name {
                        let dt = now.duration_since(prev_t).as_secs_f64().max(0.1);
                        self.network.download_bps = rx.saturating_sub(prx) as f64 / dt;
                        self.network.upload_bps = tx.saturating_sub(ptx) as f64 / dt;
                    }
                }
                self.last_net_bytes = Some((self.network.interface_name.clone(), rx, tx, now));
            }
        }

        updates
    }

    fn current_bar_line(&self, module: &str) -> Option<String> {
        let active = self.active_panel.as_deref();
        match module {
            name if BAR_BUTTONS.contains(&name) => {
                let classes = if self.pressed_button.as_deref() == Some(name) {
                    &["active"][..]
                } else {
                    &[]
                };
                Some(make_bar_line("", "", classes, None))
            }
            "date" => Some(self.clock_bar.date.clone()),
            "clock" => Some(self.clock_bar.clock.clone()),
            "weather" => Some(self.weather_line()),
            "media" => Some(self.media_line()),
            "audio" => Some(self.audio.to_bar_line(active == Some("audio"))),
            "bluetooth" => Some(self.bluetooth.to_bar_line(active == Some("bluetooth"))),
            "network" => Some(self.network.to_bar_line(active == Some("network"))),
            "codex" => Some(self.codex.to_bar_line(active == Some(module))),
            "antigravity-gemini" => {
                Some(self.antigravity_gemini.to_bar_line(active == Some(module)))
            }
            "antigravity-claude" => {
                Some(self.antigravity_claude.to_bar_line(active == Some(module)))
            }
            _ => None,
        }
    }

    fn active_panel(&self) -> Option<(String, PopupGeometry)> {
        self.active_panel
            .as_ref()
            .map(|id| (id.clone(), self.geometry_for(id)))
    }

    fn close_panel(&mut self) -> Vec<(String, String)> {
        if self.active_panel.is_none() {
            return Vec::new();
        }
        self.calendar_ui.editing_life = false;
        self.network_ui.password_ssid = None;
        self.network_ui.password_input.clear();
        self.set_active_panel(None)
    }
}

impl App for OmarchyDaemonApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let Some(panel_id) = self.active_panel.clone() else {
            return;
        };

        let editing_text = self.clock_ui.picker.is_some()
            || self.weather_ui.picker.is_some()
            || self.calendar_ui.editing_life
            || self.network_ui.password_ssid.is_some();

        if ui.key_pressed(Key::Escape) {
            if self.clock_ui.picker.is_some() || self.clock_ui.editing {
                self.clock_ui = ClockUiState::default();
                ui.request_repaint();
                return;
            }
            if self.weather_ui.cancel() || self.bluetooth_ui.cancel_forget() {
                ui.request_repaint();
                return;
            }
            if editing_text {
                self.calendar_ui.editing_life = false;
                self.network_ui.password_ssid = None;
            } else {
                let _ = self.close_panel();
            }
            return;
        }
        if !editing_text && ui.key_pressed(Key::Tab) {
            self.switch_panel(1);
            return;
        }

        if panel_id == "date" && !editing_text {
            let delta = i32::from(ui.key_pressed(Key::Right)) - i32::from(ui.key_pressed(Key::Left));
            if delta != 0 {
                let calendar = &mut self.calendar_ui;
                (calendar.view_year, calendar.view_month) =
                    step_month(calendar.view_year, calendar.view_month, delta);
            }
        }

        self.quota_render_time = now_unix_secs();
        let geom = self.geometry_for(&panel_id);
        let shadow_ext = self.theme.popup_shadow_extent() as f32;
        let shadow_top = self.theme.popup_shadow_top().max(0) as f32;
        let (pad_left, pad_right) = match geom.align {
            PopupAlign::Center => (shadow_ext, shadow_ext),
            PopupAlign::Right => (shadow_ext, self.theme.gaps_out),
        };
        let radius = self.theme.window_corner_radius;
        let shadow_color = self.theme.popup_shadow_color;
        let theme = self.theme.clone();
        let card_w = geom.card_width as f32;
        let card_h = geom.card_height as f32;

        let (card_hovered, outer_resp) = ui
            .container(
                Style::column()
                    .w(Sizing::FILL)
                    .h(Sizing::FILL)
                    .pt(shadow_top)
                    .pl(pad_left)
                    .pr(pad_right),
            )
            .children_with_response(|ui| {
                let (_, card_resp) = ui
                    .container(
                        Style::stack()
                            .w(card_w)
                            .h(card_h)
                            .rounded(radius)
                            .shadow(
                                theme.popup_shadow_softness,
                                theme.popup_shadow_offset_y,
                                shadow_color,
                            ),
                    )
                    .children_with_response(|ui| {
                        // Layer 1: Exact 4th-order superellipse fill + 1px accent border
                        waybar_ui::widgets::paint_superellipse_card(ui, card_w, card_h, &theme);

                        // Layer 2: Panel content on top
                        ui.container(Style::column().w(card_w).h(card_h).p(14.0))
                            .children(|ui| match panel_id.as_str() {
                        "codex" => match render_quota_panel(ui, &theme, &self.codex, self.quota_render_time) {
                            QuotaUiAction::Refresh => self.trigger_codex_refresh(),
                            QuotaUiAction::Close => {
                                let _ = self.close_panel();
                            }
                            QuotaUiAction::None => {}
                        },
                        "antigravity-gemini" => {
                            match render_quota_panel(ui, &theme, &self.antigravity_gemini, self.quota_render_time) {
                                QuotaUiAction::Refresh => self.trigger_antigravity_refresh(),
                                QuotaUiAction::Close => {
                                    let _ = self.close_panel();
                                }
                                QuotaUiAction::None => {}
                            }
                        }
                        "antigravity-claude" => {
                            match render_quota_panel(ui, &theme, &self.antigravity_claude, self.quota_render_time) {
                                QuotaUiAction::Refresh => self.trigger_antigravity_refresh(),
                                QuotaUiAction::Close => {
                                    let _ = self.close_panel();
                                }
                                QuotaUiAction::None => {}
                            }
                        }
                        "weather" => {
                            if let Some(action) = render_weather_panel(
                                ui,
                                &theme,
                                &self.weather,
                                &mut self.weather_ui,
                            ) {
                                self.weather_ui.save_error = false;
                                if let Err(error) = self.handle_weather_action(action) {
                                    eprintln!("天气设置保存失败 {error}");
                                    self.weather_ui.save_error = true;
                                }
                                ui.request_repaint();
                            }
                        }
                        "date" => {
                            match render_calendar_panel(
                                ui,
                                &theme,
                                &self.config.clock,
                                &mut self.calendar_ui,
                            ) {
                                CalendarUiAction::ToggleWeekStart => {
                                    self.save_clock_change(|s| {
                                        s.week_start_day = if s.week_start_day.eq_ignore_ascii_case("sunday") {
                                            "monday".to_owned()
                                        } else {
                                            "sunday".to_owned()
                                        };
                                    });
                                }
                                CalendarUiAction::SaveLife { birth_year, life_expectancy } => {
                                    self.save_clock_change(|s| {
                                        s.birth_year = birth_year;
                                        s.life_expectancy = life_expectancy;
                                    });
                                }
                                CalendarUiAction::None => {}
                            }
                        }
                        "clock" => {
                            if let Some(action) = render_clock_panel(
                                ui,
                                &theme,
                                &self.zones,
                                &self.config.clock.world_time_zones,
                                &mut self.clock_ui,
                            ) {
                                self.change_world_clock(action);
                                ui.request_repaint();
                            }
                        }
                        "media" => {
                            let items = self.media_links.sources(&self.players, &self.audio.streams);
                            if let Some(action) = render_media_panel(ui, &theme, &items, &mut self.media_ui) {
                                self.handle_media_action(action);
                                ui.request_repaint();
                            }
                        }
                        "audio" => match render_audio_panel(ui, &theme, &mut self.audio, &self.players) {
                            AudioUiAction::ToggleAllMuted => {
                                let audible = self.audio.any_audible();
                                let tx = self.tx.clone();
                                thread::spawn(move || {
                                    toggle_all_muted(audible);
                                    let _ = tx.send(BackendEvent::Audio(query_audio_snapshot()));
                                });
                            }
                            AudioUiAction::ToggleOutputMute => {
                                let tx = self.tx.clone();
                                thread::spawn(move || {
                                    toggle_output_mute();
                                    let _ = tx.send(BackendEvent::Audio(query_audio_snapshot()));
                                });
                            }
                            AudioUiAction::SetOutputVolume(v) => {
                                thread::spawn(move || set_output_volume(v));
                            }
                            AudioUiAction::SetDefaultSink(name) => {
                                let tx = self.tx.clone();
                                thread::spawn(move || {
                                    set_default_sink(&name);
                                    let _ = tx.send(BackendEvent::Audio(query_audio_snapshot()));
                                });
                            }
                            AudioUiAction::ToggleInputMute => {
                                let tx = self.tx.clone();
                                thread::spawn(move || {
                                    toggle_input_mute();
                                    let _ = tx.send(BackendEvent::Audio(query_audio_snapshot()));
                                });
                            }
                            AudioUiAction::SetInputVolume(v) => {
                                thread::spawn(move || set_input_volume(v));
                            }
                            AudioUiAction::SetDefaultSource(name) => {
                                let tx = self.tx.clone();
                                thread::spawn(move || {
                                    set_default_source(&name);
                                    let _ = tx.send(BackendEvent::Audio(query_audio_snapshot()));
                                });
                            }
                            AudioUiAction::ToggleStreamMute(id) => {
                                let tx = self.tx.clone();
                                thread::spawn(move || {
                                    toggle_stream_mute(id);
                                    let _ = tx.send(BackendEvent::Audio(query_audio_snapshot()));
                                });
                            }
                            AudioUiAction::SetStreamVolume(id, v) => {
                                thread::spawn(move || set_stream_volume(id, v));
                            }
                            AudioUiAction::None => {}
                        },
                        "bluetooth" => {
                            let action = render_bluetooth_panel(
                                ui,
                                &theme,
                                &self.bluetooth,
                                &mut self.bluetooth_ui,
                            );
                            match action {
                                Some(BluetoothUiAction::Run(request)) => {
                                    self.run_bluetooth_action(request);
                                    ui.request_repaint();
                                }
                                Some(BluetoothUiAction::Scan(scan)) => {
                                    self.bluetooth_monitor.set_scanning(scan);
                                }
                                Some(BluetoothUiAction::Settings) => {
                                    let _ = self.open_bluetooth_settings();
                                }
                                None => {}
                            }
                        }
                        "network" => {
                            match render_network_panel(
                                ui,
                                &theme,
                                &self.network,
                                &mut self.network_ui,
                            ) {
                                NetworkUiAction::ToggleWifi => {
                                    let enabled = self.network.wifi_enabled;
                                    let tx = self.tx.clone();
                                    thread::spawn(move || {
                                        toggle_wifi(enabled);
                                        let _ = tx.send(BackendEvent::Network(
                                            query_network_snapshot(true),
                                        ));
                                    });
                                }
                                NetworkUiAction::Rescan => {
                                    self.network.scanning = true;
                                    let tx = self.tx.clone();
                                    thread::spawn(move || {
                                        rescan_wifi();
                                        let _ = tx.send(BackendEvent::Network(
                                            query_network_snapshot(true),
                                        ));
                                    });
                                }
                                NetworkUiAction::Connect { ssid, password } => {
                                    self.network.status_message.clear();
                                    let tx = self.tx.clone();
                                    thread::spawn(move || {
                                        if let Err(e) = connect_wifi(&ssid, password.as_deref()) {
                                            let _ = tx.send(BackendEvent::NetworkError(e));
                                        }
                                        let _ = tx.send(BackendEvent::Network(
                                            query_network_snapshot(true),
                                        ));
                                    });
                                }
                                NetworkUiAction::Disconnect => {
                                    let iface = self.network.interface_name.clone();
                                    let tx = self.tx.clone();
                                    thread::spawn(move || {
                                        disconnect_wifi(&iface);
                                        let _ = tx.send(BackendEvent::Network(
                                            query_network_snapshot(true),
                                        ));
                                    });
                                }
                                NetworkUiAction::Forget(ssid) => {
                                    let tx = self.tx.clone();
                                    thread::spawn(move || {
                                        forget_network(&ssid);
                                        let _ = tx.send(BackendEvent::Network(
                                            query_network_snapshot(true),
                                        ));
                                    });
                                }
                                NetworkUiAction::CopyText(text) => {
                                    copy_to_clipboard(&text);
                                }
                                NetworkUiAction::None => {}
                            }
                        }
                        _ => {}
                    });
                    });
                card_resp.hovered()
            });

        if outer_resp.clicked() && !card_hovered {
            let _ = self.close_panel();
        }
    }
}

fn city_search_worker(tx: Sender<BackendEvent>) -> mpsc::Sender<String> {
    let (sender, receiver) = mpsc::channel::<String>();
    thread::spawn(move || {
        while let Ok(mut query) = receiver.recv() {
            while let Ok(newer) = receiver.recv_timeout(Duration::from_millis(250)) {
                query = newer;
            }
            let results = search_cities(&query);
            if tx.send(BackendEvent::WeatherSearch(query, results)).is_err() {
                break;
            }
        }
    });
    sender
}
