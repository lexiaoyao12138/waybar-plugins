use std::env;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockSettings {
    #[serde(default = "default_clock_format")]
    pub format: String,
    #[serde(default = "default_clock_format_alt")]
    pub format_alt: String,
    #[serde(default = "default_week_start")]
    pub week_start_day: String,
    #[serde(default)]
    pub birth_year: i32,
    #[serde(default = "default_life_expectancy")]
    pub life_expectancy: i32,
    #[serde(default)]
    pub world_time_zones: Vec<String>,
}

fn default_clock_format() -> String {
    "yyyy-MM-dd ddd HH:mm".to_string()
}

fn default_clock_format_alt() -> String {
    "d MMMM 'W'ww yyyy".to_string()
}

fn default_week_start() -> String {
    "monday".to_string()
}

fn default_life_expectancy() -> i32 {
    90
}

impl Default for ClockSettings {
    fn default() -> Self {
        Self {
            format: default_clock_format(),
            format_alt: default_clock_format_alt(),
            week_start_day: default_week_start(),
            birth_year: 0,
            life_expectancy: default_life_expectancy(),
            world_time_zones: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default = "default_bar_height")]
    pub bar_height: i32,
    #[serde(default)]
    pub clock: ClockSettings,
}

fn default_bar_height() -> i32 {
    36
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            bar_height: default_bar_height(),
            clock: ClockSettings::default(),
        }
    }
}

pub fn xdg_config_home() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp"))
                .join(".config")
        })
}

pub fn xdg_state_home() -> PathBuf {
    env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp"))
                .join(".local/state")
        })
}

pub fn xdg_cache_home() -> PathBuf {
    env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp"))
                .join(".cache")
        })
}

pub fn config_file_path() -> PathBuf {
    xdg_config_home().join("omarchy-waybar/config.json")
}

pub fn load_config() -> AppConfig {
    let path = config_file_path();
    let Ok(text) = fs::read_to_string(&path) else {
        return AppConfig::default();
    };
    let mut cfg: AppConfig = serde_json::from_str(&text).unwrap_or_default();
    if !(20..=120).contains(&cfg.bar_height) {
        cfg.bar_height = default_bar_height();
    }
    cfg
}

pub fn save_config(cfg: &AppConfig) -> std::io::Result<()> {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(cfg)?)?;
    fs::rename(tmp, path)
}

#[derive(Debug, Clone)]
pub struct ThemeColors {
    pub background: u32,
    pub foreground: u32,
    pub accent: u32,
    pub urgent: u32,
    pub muted: u32,
}

impl Default for ThemeColors {
    fn default() -> Self {
        Self {
            background: 0x1a1b26,
            foreground: 0xa9b1d6,
            accent: 0x7aa2f7,
            urgent: 0xf7768e,
            muted: 0x565f89,
        }
    }
}

pub fn parse_hex_rgb(hex: &str) -> Option<u32> {
    let s = hex.trim().strip_prefix('#')?;
    if s.len() >= 6 {
        u32::from_str_radix(&s[..6], 16).ok()
    } else {
        None
    }
}

pub fn load_theme_colors() -> ThemeColors {
    let mut colors = ThemeColors::default();
    let css_path = xdg_config_home().join("omarchy-niri/omarchy/current/theme/waybar.css");
    let Ok(text) = fs::read_to_string(css_path) else {
        return colors;
    };
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("@define-color") else {
            continue;
        };
        let rest = rest.trim().trim_end_matches(';').trim();
        let mut parts = rest.split_whitespace();
        let (Some(key), Some(val)) = (parts.next(), parts.next()) else {
            continue;
        };
        if let Some(rgb) = parse_hex_rgb(val) {
            match key {
                "background" => colors.background = rgb,
                "foreground" => colors.foreground = rgb,
                "accent" => colors.accent = rgb,
                "urgent" => colors.urgent = rgb,
                "muted" => colors.muted = rgb,
                _ => {}
            }
        }
    }
    colors
}

/// Copy text to Wayland clipboard via `wl-copy` (non-blocking).
pub fn copy_to_clipboard(text: &str) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    if let Ok(mut child) = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
    }
}

pub fn exec_detached(program: &str, args: &[&str]) {
    use std::process::{Command, Stdio};
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    std::thread::spawn(move || {
        if let Err(error) = command.status() {
            eprintln!("{}: {error}", command.get_program().to_string_lossy());
        }
    });
}
