use std::env;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::json;

pub const BAR_BUTTONS: &[&str] = &["launcher", "power"];

pub const VALID_MODULES: &[&str] = &[
    "date",
    "clock",
    "media",
    "audio",
    "bluetooth",
    "network",
    "weather",
    "codex",
    "antigravity-gemini",
    "antigravity-claude",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum IpcRequest {
    Watch {
        module: String,
    },
    Cmd {
        action: String,
        #[serde(default)]
        arg: String,
    },
}

pub fn socket_path() -> PathBuf {
    let dir = env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    dir.join("omarchy-waybar.sock")
}

pub fn make_bar_line(
    text: &str,
    tooltip: &str,
    classes: &[&str],
    alt: Option<&str>,
) -> String {
    let cls: Vec<&str> = classes.iter().copied().filter(|c| !c.is_empty()).collect();
    let mut obj = serde_json::Map::new();
    obj.insert("text".into(), json!(text));
    obj.insert("tooltip".into(), json!(tooltip));
    if let Some(a) = alt.filter(|s| !s.is_empty()) {
        obj.insert("alt".into(), json!(a));
    }
    obj.insert("class".into(), json!(cls));
    let mut line = serde_json::Value::Object(obj).to_string();
    line.push('\n');
    line
}

fn spawn_fallback_daemon() {
    if let Ok(exe) = env::current_exe() {
        let _ = Command::new(exe)
            .arg("daemon")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

pub fn run_watch(module: &str) -> i32 {
    run_watch_with(module, |line| Some(line.to_owned()))
}

pub fn run_watch_with(module: &str, mut format: impl FnMut(&str) -> Option<String>) -> i32 {
    if !VALID_MODULES.contains(&module) && !BAR_BUTTONS.contains(&module) {
        eprintln!("Unknown module: {module}");
        return 2;
    }

    let path = socket_path();
    let mut saw_error = false;
    let mut last_spawn = Instant::now();
    let stdout = std::io::stdout();

    loop {
        match UnixStream::connect(&path) {
            Ok(mut stream) => {
                saw_error = false;
                let msg = format!(
                    "{}\n",
                    json!({ "op": "watch", "module": module })
                );
                if stream.write_all(msg.as_bytes()).is_err() || stream.flush().is_err() {
                    thread::sleep(Duration::from_millis(300));
                    continue;
                }

                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let trimmed = line.trim();
                            if !trimmed.is_empty()
                                && let Some(output) = format(trimmed)
                            {
                                let mut out = stdout.lock();
                                if writeln!(out, "{output}").and_then(|_| out.flush()).is_err() {
                                    return 0;
                                }
                            }
                        }
                    }
                }
            }
            Err(_) => {
                if !saw_error {
                    saw_error = true;
                    last_spawn = Instant::now();
                } else if last_spawn.elapsed() > Duration::from_secs(3) {
                    last_spawn = Instant::now();
                    spawn_fallback_daemon();
                }
            }
        }
        thread::sleep(Duration::from_millis(300));
    }
}

pub fn run_cmd(action: &str, arg: Option<&str>) -> i32 {
    let path = socket_path();
    let mut spawned = false;
    let mut stream = None;

    for _ in 0..25 {
        if let Ok(s) = UnixStream::connect(&path) {
            stream = Some(s);
            break;
        }
        if !spawned {
            spawned = true;
            spawn_fallback_daemon();
        }
        thread::sleep(Duration::from_millis(100));
    }

    let Some(mut stream) = stream else {
        eprintln!("Failed to connect to omarchy-waybar daemon.");
        return 1;
    };

    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));

    let mut obj = serde_json::Map::new();
    obj.insert("op".into(), json!("cmd"));
    obj.insert("action".into(), json!(action));
    if let Some(a) = arg.filter(|s| !s.is_empty()) {
        obj.insert("arg".into(), json!(a));
    }
    let msg = format!("{}\n", serde_json::Value::Object(obj));
    if stream.write_all(msg.as_bytes()).is_err() || stream.flush().is_err() {
        return 1;
    }
    let mut reader = BufReader::new(stream);
    let mut resp = String::new();
    let _ = reader.read_line(&mut resp);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_line_matches_waybar_json_contract() {
        let line = make_bar_line("󰤨", "Wi-Fi", &["wifi", "signal-4", ""], Some("22°"));
        assert!(line.ends_with('\n'));
        let val: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(val["text"], "󰤨");
        assert_eq!(val["tooltip"], "Wi-Fi");
        assert_eq!(val["alt"], "22°");
        assert_eq!(val["class"], json!(["wifi", "signal-4"]));
    }
}
