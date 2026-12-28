use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Local, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use waybar_ipc::socket_path;

use crate::config::xdg_cache_home;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuotaWindow {
    pub group: String,
    pub label: String,
    pub minutes: i32,
    pub remaining: f64,
    pub resets_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaSnapshot {
    pub title: String,
    pub text: String,
    pub tooltip: String,
    pub panel_details: String,
    pub classes: Vec<String>,
    pub five_hour_remaining: f64,
    pub weekly_remaining: f64,
    pub windows: Vec<QuotaWindow>,
    pub stale: bool,
    pub available: bool,
}

impl QuotaSnapshot {
    pub fn waiting(title: &str, text: &str) -> Self {
        Self {
            title: title.to_string(),
            text: text.to_string(),
            tooltip: "正在等待额度数据".to_string(),
            panel_details: "正在等待额度数据".to_string(),
            classes: vec!["unavailable".to_string()],
            five_hour_remaining: -1.0,
            weekly_remaining: -1.0,
            windows: Vec::new(),
            stale: false,
            available: false,
        }
    }

    pub fn to_bar_line(&self, active: bool) -> String {
        let mut classes = self.classes.clone();
        if active {
            classes.push("active".to_owned());
        }
        if self.stale && !classes.iter().any(|c| c == "stale") {
            classes.push("stale".to_string());
        }
        let obj = json!({
            "text": self.text,
            "tooltip": self.tooltip,
            "panelDetails": self.panel_details,
            "class": classes,
            "fiveHourRemaining": self.five_hour_remaining,
            "weeklyRemaining": self.weekly_remaining,
            "windows": self.windows,
        });
        format!("{obj}\n")
    }
}

pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn countdown_ticks(resets_at: i64, minutes: i32, now: i64) -> i64 {
    let unit = if minutes == 10080 { 3600 } else { 60 };
    let remaining = resets_at.saturating_sub(now).max(0);
    remaining / unit + i64::from(remaining % unit != 0)
}

impl QuotaWindow {
    pub fn countdown_changed(&self, previous: i64, now: i64) -> bool {
        countdown_ticks(self.resets_at, self.minutes, previous)
            != countdown_ticks(self.resets_at, self.minutes, now)
    }
}

pub fn countdown_text(resets_at: i64, minutes: i32, now: i64) -> String {
    if resets_at <= 0 {
        return if minutes == 10080 {
            "--d --h".to_string()
        } else {
            "--h --m".to_string()
        };
    }
    let ticks = countdown_ticks(resets_at, minutes, now);
    let base = if minutes == 10080 { 24 } else { 60 };
    if minutes == 10080 {
        format!("{:02}d {:02}h", ticks / base, ticks % base)
    } else {
        format!("{:02}h {:02}m", ticks / base, ticks % base)
    }
}

fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Generates the 24x24 Waybar ring gauge SVG matching `src/quota_gauge.cpp`.
pub fn gauge_svg(remaining: f64, stale: bool, glyph: &str, active: bool) -> String {
    let ink = if active { "#a6c8ff" } else { "#d8dce5" };
    let arc = if active { ink } else { "#a5b4df" };
    let opacity = if stale && !active {
        " opacity='0.45'"
    } else {
        ""
    };
    let available = remaining.is_finite() && remaining >= 0.0;
    let track_dash = if available {
        ""
    } else {
        " stroke-dasharray='0.5 3'"
    };
    let mut svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'><g fill='none' stroke-width='1.9' stroke-linecap='round'{opacity}><circle cx='12' cy='12' r='10.1' stroke='#414651'{track_dash}/>"
    );
    if available && remaining > 0.0 {
        let circumference = 2.0 * std::f64::consts::PI * 10.1;
        let fraction = remaining.clamp(0.0, 100.0) / 100.0;
        let dash = if fraction < 1.0 {
            format!(
                " stroke-dasharray='{:.4} {:.4}'",
                circumference * fraction,
                circumference
            )
        } else {
            String::new()
        };
        svg.push_str(&format!(
            "<circle cx='12' cy='12' r='10.1' stroke='{arc}' transform='rotate(-90 12 12)'{dash}/>"
        ));
    }
    svg.push_str(&format!(
        "<text x='12' y='12' text-anchor='middle' dominant-baseline='central' font-family='JetBrainsMono Nerd Font Propo' font-size='10.5' font-weight='normal' fill='{ink}' stroke='none'>{}</text></g></svg>",
        html_escape(glyph)
    ));
    svg
}

fn gauge_remaining(module: &str, quota: &Value) -> f64 {
    let five_hour = quota["fiveHourRemaining"].as_f64().unwrap_or(-1.0);
    if module == "codex" && five_hour < 0.0 {
        return quota["weeklyRemaining"].as_f64().unwrap_or(-1.0);
    }
    five_hour
}

fn has_class(quota: &Value, name: &str) -> bool {
    quota["class"]
        .as_array()
        .is_some_and(|classes| classes.iter().any(|class| class == name))
}

fn gauge_percent(remaining: f64) -> String {
    if !remaining.is_finite() || remaining < 0.0 {
        return "--%".to_owned();
    }
    let percent = (remaining.min(100.0) * 10.0).round() / 10.0;
    format!("{percent}%")
}

fn render_gauge(remaining: f64, glyph: &str, quota: &Value) -> String {
    gauge_svg(
        remaining,
        has_class(quota, "stale"),
        glyph,
        has_class(quota, "active"),
    )
}

fn write_gauge(name: &str, svg: &str) -> std::io::Result<PathBuf> {
    let cache_dir = xdg_cache_home().join("omarchy-waybar");
    let path = cache_dir.join(format!("{name}.svg"));
    if fs::read_to_string(&path).is_ok_and(|existing| existing == svg) {
        return Ok(path);
    }
    fs::create_dir_all(&cache_dir)?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, svg)?;
    fs::rename(tmp, &path)?;
    Ok(path)
}

pub fn run_gauge_watch(module: &str) -> i32 {
    let glyph = match module {
        "codex" => "\u{ec81}",
        "antigravity-gemini" | "antigravity-claude" => "\u{f1a0}",
        _ => return 2,
    };
    let mut previous = (String::new(), String::new());
    let mut slot = 0;
    waybar_ipc::run_watch_with(module, |line| {
        let quota = serde_json::from_str(line).ok()?;
        let remaining = gauge_remaining(module, &quota);
        let svg = render_gauge(remaining, glyph, &quota);
        let percent = gauge_percent(remaining);
        if svg == previous.0 && percent == previous.1 {
            return None;
        }
        // Waybar skips embedded images when the label, including its path, is unchanged.
        let name = format!("{module}-gauge-{slot}");
        let text = match write_gauge(&name, &svg) {
            Ok(path) => {
                let text = format!("\\0icon\\1f{}\\n\u{2009}{percent}", path.display());
                previous = (svg, percent);
                slot ^= 1;
                text
            }
            Err(_) => {
                previous = Default::default();
                format!("{glyph}\u{2009}{percent}")
            }
        };
        Some(json!({"text": text, "class": quota["class"]}).to_string())
    })
}

/// CLI `codex-image` / `antigravity-image` fast path (no GUI, pure Rust).
pub fn run_image_mode(module: &str, glyph: &str, title: &str) -> i32 {
    let mut quota = Value::Object(serde_json::Map::new());
    if let Ok(mut stream) = UnixStream::connect(socket_path()) {
        let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));
        let req = format!("{}\n", json!({ "op": "watch", "module": module }));
        if stream.write_all(req.as_bytes()).is_ok() && stream.flush().is_ok() {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() {
                if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                    quota = v;
                }
            }
        }
    }

    let svg = render_gauge(gauge_remaining(module, &quota), glyph, &quota);
    let Ok(path) = write_gauge(&format!("{module}-gauge"), &svg) else {
        return 1;
    };

    let tip_body = quota
        .get("tooltip")
        .and_then(Value::as_str)
        .unwrap_or("正在等待额度数据");
    let tooltip = format!("{}\n{}", html_escape(title), tip_body).replace('\n', "&#10;");
    println!("{}\n{}", path.display(), tooltip);
    0
}

fn window_name(minutes: i32) -> String {
    if minutes <= 0 {
        "额度窗口".to_string()
    } else if minutes % 1440 == 0 {
        format!("{} 天", minutes / 1440)
    } else if minutes % 60 == 0 {
        format!("{} 小时", minutes / 60)
    } else {
        format!("{minutes} 分钟")
    }
}

fn format_local_mmdd_hhmm(epoch_secs: i64) -> String {
    Local
        .timestamp_opt(epoch_secs, 0)
        .single()
        .map(|dt| dt.format("%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

pub fn parse_codex_quota(result: &Value) -> QuotaSnapshot {
    let mut buckets = result
        .get("rateLimitsByLimitId")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let legacy = result.get("rateLimits").and_then(Value::as_object);
    if buckets.is_empty() {
        if let Some(leg) = legacy {
            let id = leg
                .get("limitId")
                .and_then(Value::as_str)
                .unwrap_or("codex")
                .to_string();
            buckets.insert(id, Value::Object(leg.clone()));
        }
    }
    let mut selected = if buckets.contains_key("codex") {
        "codex".to_string()
    } else {
        buckets.keys().next().cloned().unwrap_or_default()
    };
    if !buckets.contains_key("codex") {
        if let Some(leg) = legacy {
            selected = leg
                .get("limitId")
                .and_then(Value::as_str)
                .unwrap_or("codex")
                .to_string();
            buckets.insert(selected.clone(), Value::Object(leg.clone()));
        }
    }

    let mut details = Vec::new();
    let mut notes = Vec::new();
    let mut percentages = Vec::new();
    let mut windows = Vec::new();
    let mut selected_credits = false;
    let mut minimum = 100.0_f64;
    let mut five_hour_remaining = -1.0_f64;
    let mut weekly_remaining = -1.0_f64;
    let mut available = false;

    for (key, bucket_val) in &buckets {
        let Some(bucket) = bucket_val.as_object() else {
            continue;
        };
        let mut heading = bucket
            .get("limitName")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(key.as_str())
            .to_string();
        if let Some(plan) = bucket
            .get("planType")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            heading.push_str(&format!(" · {plan}"));
        }
        details.push(heading.clone());

        for wkey in ["primary", "secondary"] {
            let Some(window) = bucket.get(wkey).and_then(Value::as_object) else {
                continue;
            };
            let Some(used) = window
                .get("usedPercent")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite())
            else {
                continue;
            };
            let remaining = (100.0 - used).clamp(0.0, 100.0);
            let percent = if remaining == remaining.floor() {
                format!("{:.0}%", remaining)
            } else {
                format!("{:.1}%", remaining)
            };
            let minutes = window
                .get("windowDurationMins")
                .and_then(Value::as_i64)
                .unwrap_or(0) as i32;
            let resets_at = window
                .get("resetsAt")
                .and_then(Value::as_i64)
                .filter(|&v| v > 0)
                .unwrap_or(0);
            let label = window_name(minutes);
            let mut line = format!("{label}：剩余 {percent}");
            if resets_at > 0 {
                line.push_str(&format!("，重置 {}", format_local_mmdd_hhmm(resets_at)));
            }
            details.push(line);
            windows.push(QuotaWindow {
                group: heading.clone(),
                label,
                minutes,
                remaining,
                resets_at,
            });
            available = true;
            if key == &selected {
                if minutes == 300 {
                    five_hour_remaining = remaining;
                }
                if minutes == 10080 {
                    weekly_remaining = remaining;
                }
                percentages.push(percent);
                minimum = minimum.min(remaining);
            }
        }

        if let Some(credits) = bucket.get("credits").and_then(Value::as_object) {
            let has = credits.get("hasCredits").and_then(Value::as_bool).unwrap_or(false);
            let unlimited = credits.get("unlimited").and_then(Value::as_bool).unwrap_or(false);
            if has || unlimited {
                available = true;
                if key == &selected {
                    selected_credits = true;
                }
                if unlimited {
                    details.push("积分：不限量".to_string());
                    notes.push(format!("{heading} · 积分：不限量"));
                } else {
                    let bal = credits.get("balance").map(|v| {
                        if let Some(s) = v.as_str() {
                            s.to_string()
                        } else if let Some(n) = v.as_f64() {
                            format!("{n}")
                        } else {
                            "未知".to_string()
                        }
                    }).unwrap_or_else(|| "未知".to_string());
                    details.push(format!("积分余额：{bal}"));
                    notes.push(format!("{heading} · 积分余额：{bal}"));
                }
            }
        }
        if bucket
            .get("rateLimitReachedType")
            .is_some_and(|v| !v.is_null())
        {
            details.push("已达到服务端用量限制".to_string());
            notes.push(format!("{heading} · 已达到服务端用量限制"));
        }
        details.push(String::new());
    }

    let mut text = if percentages.is_empty() {
        "Codex --".to_string()
    } else {
        format!("Codex {}", percentages.join(" · "))
    };
    if selected_credits && percentages.is_empty() {
        text = "Codex 积分".to_string();
    }
    let mut classes = Vec::new();
    if !percentages.is_empty() {
        if minimum <= 10.0 {
            classes.push("critical".to_string());
        } else if minimum <= 25.0 {
            classes.push("warning".to_string());
        }
    }
    let tooltip = if available {
        details.join("\n").trim().to_string()
    } else {
        "账户未返回可用的套餐额度窗口。请确认 Codex 已使用 ChatGPT 账户登录。\nAPI Key 用量不能作为套餐剩余额度。".to_string()
    };
    let panel_details = if available {
        let now_str = Local::now().format("%H:%M:%S").to_string();
        if notes.is_empty() {
            format!("更新时间：{now_str}")
        } else {
            format!("{}\n更新时间：{now_str}", notes.join("\n"))
        }
    } else {
        tooltip.clone()
    };

    QuotaSnapshot {
        title: "OpenAI · Codex".to_string(),
        text,
        tooltip,
        panel_details,
        classes,
        five_hour_remaining,
        weekly_remaining,
        windows,
        stale: false,
        available,
    }
}

pub fn parse_antigravity_report(report: &Value) -> Option<HashMap<String, QuotaSnapshot>> {
    if report.get("status").and_then(Value::as_str) != Some("SUCCESS") {
        return None;
    }
    let command = report.get("command")?.as_object()?;
    if command.get("name").and_then(Value::as_str) != Some("usage") {
        return None;
    }
    let groups = command.get("data")?.get("groups")?.as_array()?;

    let mut out = HashMap::new();
    out.insert(
        "gemini".to_string(),
        QuotaSnapshot::waiting("Antigravity · Gemini", "Gemini --"),
    );
    out.insert(
        "claude".to_string(),
        QuotaSnapshot::waiting("Antigravity · Claude / GPT", "Claude --"),
    );

    let mut details: HashMap<&str, (Option<String>, Option<String>)> = HashMap::new();
    let mut win_map: HashMap<&str, (Option<QuotaWindow>, Option<QuotaWindow>)> = HashMap::new();

    for group in groups {
        let Some(buckets) = group.get("buckets").and_then(Value::as_array) else {
            continue;
        };
        for bucket in buckets {
            let Some(id) = bucket.get("id").and_then(Value::as_str) else {
                continue;
            };
            let (family, weekly) = match id {
                "gemini-5h" => ("gemini", false),
                "gemini-weekly" => ("gemini", true),
                "3p-5h" => ("claude", false),
                "3p-weekly" => ("claude", true),
                _ => continue,
            };
            let disabled = bucket.get("disabled").and_then(Value::as_bool).unwrap_or(false)
                || bucket.get("isDisabled").and_then(Value::as_bool).unwrap_or(false)
                || bucket.get("enabled").and_then(Value::as_bool) == Some(false);
            if disabled {
                continue;
            }
            let Some(frac) = bucket
                .get("remaining_fraction")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0)
            else {
                continue;
            };
            let percent = frac * 100.0;
            let snap = out.get_mut(family).unwrap();
            let target = if weekly {
                &mut snap.weekly_remaining
            } else {
                &mut snap.five_hour_remaining
            };
            if *target >= 0.0 && percent >= *target {
                continue;
            }
            *target = percent;
            snap.available = true;

            let resets_at = bucket
                .get("reset_time")
                .and_then(Value::as_str)
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| dt.timestamp())
                .filter(|&ts| ts > 0)
                .unwrap_or(0);

            let mut line = format!(
                "{}：剩余 {:.2}%",
                if weekly { "7 天" } else { "5 小时" },
                percent
            );
            if resets_at > 0 {
                line.push_str(&format!("，重置 {}", format_local_mmdd_hhmm(resets_at)));
            }
            let w = QuotaWindow {
                group: String::new(),
                label: if weekly { "周额度" } else { "5 小时" }.to_string(),
                minutes: if weekly { 10080 } else { 300 },
                remaining: percent,
                resets_at,
            };
            let d_entry = details.entry(family).or_default();
            let w_entry = win_map.entry(family).or_default();
            if weekly {
                d_entry.1 = Some(line);
                w_entry.1 = Some(w);
            } else {
                d_entry.0 = Some(line);
                w_entry.0 = Some(w);
            }
        }
    }

    let now_str = Local::now().format("%H:%M:%S").to_string();
    for (family, snap) in out.iter_mut() {
        let mut lines = Vec::new();
        let mut wins = Vec::new();
        if let Some((d5, dw)) = details.get(family.as_str()) {
            if let Some(s) = d5 {
                lines.push(s.clone());
            }
            if let Some(s) = dw {
                lines.push(s.clone());
            }
        }
        if let Some((w5, ww)) = win_map.get(family.as_str()) {
            if let Some(w) = w5 {
                wins.push(w.clone());
            }
            if let Some(w) = ww {
                wins.push(w.clone());
            }
        }
        snap.windows = wins;
        snap.tooltip = if lines.is_empty() {
            "暂无可用额度数据".to_string()
        } else {
            lines.join("\n")
        };
        snap.panel_details = format!("更新时间：{now_str}");
        snap.classes.clear();
        let min_rem = [snap.five_hour_remaining, snap.weekly_remaining]
            .into_iter()
            .filter(|v| *v >= 0.0)
            .fold(100.0_f64, f64::min);
        if snap.available {
            if min_rem <= 10.0 {
                snap.classes.push("critical".to_string());
            } else if min_rem <= 25.0 {
                snap.classes.push("warning".to_string());
            }
        } else {
            snap.classes.push("unavailable".to_string());
        }
    }

    Some(out)
}

fn find_bin(env_key: &str, name: &str) -> PathBuf {
    if let Some(val) = env::var_os(env_key).filter(|s| !s.is_empty()) {
        return PathBuf::from(val);
    }
    if let Some(home) = env::var_os("HOME") {
        let local = PathBuf::from(home).join(".local/bin").join(name);
        if local.exists() {
            return local;
        }
    }
    PathBuf::from(name)
}

pub fn fetch_codex_quota() -> Result<QuotaSnapshot, String> {
    let bin = find_bin("OMARCHY_CODEX_BIN", "codex");
    let mut child = Command::new(&bin)
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("无法启动 {}: {e}", bin.display()))?;

    let mut stdin = child.stdin.take().ok_or("stdin unavailable")?;
    let stdout = child.stdout.take().ok_or("stdout unavailable")?;
    let mut reader = BufReader::new(stdout);

    let init = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "clientInfo": { "name": "omarchy-waybar", "version": "0.1.0" },
            "capabilities": {}
        }
    });
    writeln!(stdin, "{init}").map_err(|e| e.to_string())?;
    let _ = stdin.flush();

    let mut line = String::new();
    let mut initialized = false;
    for _ in 0..32 {
        line.clear();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
            if v.get("id").and_then(Value::as_i64) == Some(1) {
                initialized = true;
                break;
            }
        }
    }
    if !initialized {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Codex app-server 初始化失败".to_string());
    }

    let notif = json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} });
    let read_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "account/rateLimits/read",
        "params": {}
    });
    writeln!(stdin, "{notif}").map_err(|e| e.to_string())?;
    writeln!(stdin, "{read_req}").map_err(|e| e.to_string())?;
    let _ = stdin.flush();

    let mut result = Err("未收到 Codex 额度响应".to_string());
    for _ in 0..32 {
        line.clear();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
            if v.get("id").and_then(Value::as_i64) == Some(2) {
                if let Some(res) = v.get("result") {
                    result = Ok(parse_codex_quota(res));
                } else if let Some(err) = v.get("error") {
                    result = Err(err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("Codex RPC 错误")
                        .to_string());
                }
                break;
            }
        }
    }

    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
    result
}

pub fn fetch_antigravity_quotas() -> Result<HashMap<String, QuotaSnapshot>, String> {
    let bin = find_bin("OMARCHY_AGY_BIN", "agy");
    let tmp_dir = env::temp_dir().join(format!("omarchy-agy-{}", std::process::id()));
    let _ = fs::create_dir_all(&tmp_dir);
    let output = Command::new(&bin)
        .args(["usage", "--json"])
        .current_dir(&tmp_dir)
        .env("NO_UPDATE_NOTIFIER", "1")
        .env("BROWSER", "false")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("无法启动 {}: {e}", bin.display()))?;
    let _ = fs::remove_dir_all(&tmp_dir);

    if !output.status.success() {
        return Err(format!("agy 退出码 {:?}", output.status.code()));
    }
    let val: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("agy JSON 解析失败: {e}"))?;
    parse_antigravity_report(&val).ok_or_else(|| "agy 未返回有效 usage 数据".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdown_formats_five_hour_and_weekly() {
        assert_eq!(countdown_text(0, 300, 1000), "--h --m");
        assert_eq!(countdown_text(0, 10080, 1000), "--d --h");
        assert_eq!(countdown_text(1000 + 3661, 300, 1000), "01h 02m");
        assert_eq!(countdown_text(1000 + 86400 + 3601, 10080, 1000), "01d 02h");
        assert_eq!(countdown_text(900, 300, 1000), "00h 00m");
    }

    #[test]
    fn gauge_svg_handles_available_and_missing() {
        let ok = gauge_svg(50.0, false, "\u{ec81}", false);
        assert!(ok.contains("stroke='#a5b4df'"));
        assert!(!ok.contains("opacity='0.45'"));

        let missing = gauge_svg(-1.0, true, "\u{f1a0}", false);
        assert!(missing.contains("opacity='0.45'"));
        assert!(missing.contains("stroke-dasharray='0.5 3'"));
        assert!(!missing.contains("stroke='#a5b4df'"));
    }

    #[test]
    fn codex_gauge_uses_weekly_only_when_five_hour_is_missing() {
        for (five_hour, weekly, expected, label) in [
            (-1.0, 65.0, 65.0, "65%"),
            (0.0, 65.0, 0.0, "0%"),
            (25.0, 65.0, 25.0, "25%"),
            (100.0, 65.0, 100.0, "100%"),
            (-1.0, -1.0, -1.0, "--%"),
        ] {
            let quota = json!({"fiveHourRemaining": five_hour, "weeklyRemaining": weekly});
            assert_eq!(gauge_remaining("codex", &quota), expected);
            assert_eq!(gauge_percent(gauge_remaining("codex", &quota)), label);
            assert_eq!(gauge_remaining("antigravity-gemini", &quota), five_hour);
        }
    }

    #[test]
    fn parses_codex_rate_limits() {
        let sample = json!({
            "rateLimitsByLimitId": {
                "codex": {
                    "limitName": "Codex",
                    "planType": "plus",
                    "primary": { "usedPercent": 22.5, "windowDurationMins": 300, "resetsAt": 1700000000 },
                    "secondary": { "usedPercent": 40.0, "windowDurationMins": 10080, "resetsAt": 1700500000 }
                }
            }
        });
        let q = parse_codex_quota(&sample);
        assert!(q.available);
        let line = serde_json::from_str(&q.to_bar_line(false)).unwrap();
        assert_eq!(gauge_percent(gauge_remaining("codex", &line)), "77.5%");
        assert!((q.five_hour_remaining - 77.5).abs() < 1e-6);
        assert!((q.weekly_remaining - 60.0).abs() < 1e-6);
        assert_eq!(q.windows.len(), 2);
        for win in &q.windows {
            let unit = if win.minutes == 10080 { 3600 } else { 60 };
            let reset = win.resets_at;
            assert!(!win.countdown_changed(reset - unit, reset - 1));
            assert!(win.countdown_changed(reset - unit - 1, reset - unit));
            assert!(win.countdown_changed(reset - 1, reset));
            assert!(!win.countdown_changed(reset, reset + 1));
        }
    }

    #[test]
    fn parses_antigravity_usage_json() {
        let sample = json!({
            "status": "SUCCESS",
            "command": {
                "name": "usage",
                "data": {
                    "groups": [{
                        "buckets": [
                            { "id": "gemini-5h", "remaining_fraction": 0.85, "reset_time": "2026-12-16T10:00:00Z" },
                            { "id": "gemini-weekly", "remaining_fraction": 0.60, "reset_time": "1970-01-01T00:00:00Z" }
                        ]
                    }]
                }
            }
        });
        let map = parse_antigravity_report(&sample).unwrap();
        let g = &map["gemini"];
        assert!(g.available);
        let line = serde_json::from_str(&g.to_bar_line(true)).unwrap();
        assert_eq!(gauge_percent(gauge_remaining("antigravity-gemini", &line)), "85%");
        assert!((g.five_hour_remaining - 85.0).abs() < 1e-6);
        assert!((g.weekly_remaining - 60.0).abs() < 1e-6);
        assert_eq!(g.windows.len(), 2);
        assert_eq!(g.windows[1].resets_at, 0);
    }
}
