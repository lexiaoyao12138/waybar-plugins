use std::process::{Command, Stdio};

use serde_json::Value;
use waybar_ipc::make_bar_line;

#[derive(Debug, Clone)]
pub struct AudioDevice {
    pub name: String,
    pub description: String,
    pub volume: f32,
    pub muted: bool,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub struct AudioStream {
    pub id: u32,
    pub name: String,
    pub media_name: String,
    pub role: String,
    pub binary: String,
    pub pid: Option<u32>,
    pub corked: bool,
    pub volume: f32,
    pub muted: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AudioSnapshot {
    pub has_output: bool,
    pub has_input: bool,
    pub output_volume: f32,
    pub output_muted: bool,
    pub input_volume: f32,
    pub input_muted: bool,
    pub sinks: Vec<AudioDevice>,
    pub sources: Vec<AudioDevice>,
    pub streams: Vec<AudioStream>,
}

impl AudioSnapshot {
    pub fn any_audible(&self) -> bool {
        (self.has_output && !self.output_muted) || (self.has_input && !self.input_muted)
    }

    pub fn output_icon(&self) -> &'static str {
        if !self.has_output || self.output_muted || self.output_volume <= 0.001 {
            ""
        } else if self.output_volume < 0.34 {
            ""
        } else if self.output_volume < 0.67 {
            ""
        } else {
            ""
        }
    }

    pub fn to_bar_line(&self, panel_open: bool) -> String {
        let pct = (self.output_volume * 100.0).round() as i32;
        let tip = if !self.has_output {
            "无音频输出设备".to_string()
        } else if self.output_muted {
            format!("已静音 ({pct}%)")
        } else {
            format!("音量 {pct}%")
        };
        let mut classes = Vec::new();
        if self.output_muted {
            classes.push("muted");
        }
        if panel_open {
            classes.push("active");
        }
        make_bar_line(self.output_icon(), &tip, &classes, None)
    }
}

fn run_pactl(args: &[&str]) -> Option<String> {
    let out = Command::new("pactl")
        .args(args)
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

fn parse_volume(val: &Value) -> f32 {
    let Some(vol_obj) = val.get("volume").and_then(Value::as_object) else {
        return 0.0;
    };
    let mut sum = 0.0_f32;
    let mut count = 0_u32;
    for ch in vol_obj.values() {
        if let Some(pct_str) = ch.get("value_percent").and_then(Value::as_str) {
            if let Ok(p) = pct_str.trim().trim_end_matches('%').parse::<f32>() {
                sum += p / 100.0;
                count += 1;
            }
        }
    }
    if count > 0 {
        (sum / count as f32).clamp(0.0, 1.5)
    } else {
        0.0
    }
}

fn audio_stream(input: &Value) -> Option<AudioStream> {
    let id = u32::try_from(input["index"].as_u64()?).ok()?;
    let props = &input["properties"];
    let property = |name: &str| props[name].as_str().unwrap_or_default();
    let name = ["application.name", "media.name"]
        .into_iter()
        .map(property)
        .find(|text| !text.is_empty())
        .unwrap_or("音频流");
    let pid = match &props["application.process.id"] {
        Value::String(value) => value.parse().ok(),
        value => value.as_u64().and_then(|v| u32::try_from(v).ok()),
    };
    Some(AudioStream {
        id,
        name: name.to_owned(),
        media_name: property("media.name").to_owned(),
        role: property("media.role").to_owned(),
        binary: property("application.process.binary").to_owned(),
        pid,
        corked: input["corked"].as_bool().unwrap_or(false),
        volume: parse_volume(input),
        muted: input["mute"].as_bool().unwrap_or(false),
    })
}

pub fn query_audio_snapshot() -> AudioSnapshot {
    let mut snap = AudioSnapshot::default();
    let default_sink = run_pactl(&["get-default-sink"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let default_source = run_pactl(&["get-default-source"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    if let Some(json_str) = run_pactl(&["-f", "json", "list", "sinks"]) {
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&json_str) {
            for item in arr {
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let desc = item
                    .get("description")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&name)
                    .to_string();
                let vol = parse_volume(&item);
                let muted = item.get("mute").and_then(Value::as_bool).unwrap_or(false);
                let is_default = !default_sink.is_empty() && name == default_sink;
                if is_default {
                    snap.has_output = true;
                    snap.output_volume = vol;
                    snap.output_muted = muted;
                }
                snap.sinks.push(AudioDevice {
                    name,
                    description: desc,
                    volume: vol,
                    muted,
                    is_default,
                });
            }
        }
    }

    if !snap.has_output {
        if let Some(first) = snap.sinks.first() {
            snap.has_output = true;
            snap.output_volume = first.volume;
            snap.output_muted = first.muted;
        }
    }

    if let Some(json_str) = run_pactl(&["-f", "json", "list", "sources"]) {
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&json_str) {
            for item in arr {
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                // Skip monitor sources
                if name.ends_with(".monitor") {
                    continue;
                }
                let desc = item
                    .get("description")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&name)
                    .to_string();
                let vol = parse_volume(&item);
                let muted = item.get("mute").and_then(Value::as_bool).unwrap_or(false);
                let is_default = !default_source.is_empty() && name == default_source;
                if is_default {
                    snap.has_input = true;
                    snap.input_volume = vol;
                    snap.input_muted = muted;
                }
                snap.sources.push(AudioDevice {
                    name,
                    description: desc,
                    volume: vol,
                    muted,
                    is_default,
                });
            }
        }
    }

    if let Some(json) = run_pactl(&["-f", "json", "list", "sink-inputs"])
        && let Ok(inputs) = serde_json::from_str::<Vec<Value>>(&json)
    {
        snap.streams = inputs.iter().filter_map(audio_stream).collect();
    }

    snap
}

pub fn set_output_volume(volume: f32) {
    let pct = (volume.clamp(0.0, 1.5) * 100.0).round() as i32;
    let _ = run_pactl(&["set-sink-volume", "@DEFAULT_SINK@", &format!("{pct}%")]);
}

pub fn step_output_volume(current: f32, delta: f32) {
    set_output_volume((current + delta).clamp(0.0, 1.5));
}

pub fn toggle_output_mute() {
    let _ = run_pactl(&["set-sink-mute", "@DEFAULT_SINK@", "toggle"]);
}

pub fn set_input_volume(volume: f32) {
    let pct = (volume.clamp(0.0, 1.5) * 100.0).round() as i32;
    let _ = run_pactl(&["set-source-volume", "@DEFAULT_SOURCE@", &format!("{pct}%")]);
}

pub fn toggle_input_mute() {
    let _ = run_pactl(&["set-source-mute", "@DEFAULT_SOURCE@", "toggle"]);
}

pub fn toggle_all_muted(any_audible: bool) {
    let target = if any_audible { "1" } else { "0" };
    let _ = run_pactl(&["set-sink-mute", "@DEFAULT_SINK@", target]);
    let _ = run_pactl(&["set-source-mute", "@DEFAULT_SOURCE@", target]);
}

pub fn set_default_sink(name: &str) {
    let _ = run_pactl(&["set-default-sink", name]);
}

pub fn set_default_source(name: &str) {
    let _ = run_pactl(&["set-default-source", name]);
}

pub fn set_stream_volume(id: u32, volume: f32) {
    let pct = (volume.clamp(0.0, 1.5) * 100.0).round() as i32;
    let _ = run_pactl(&["set-sink-input-volume", &id.to_string(), &format!("{pct}%")]);
}

pub fn toggle_stream_mute(id: u32) -> bool {
    run_pactl(&["set-sink-input-mute", &id.to_string(), "toggle"]).is_some()
}
