mod daemon;
mod panels;

use std::env;
use std::os::unix::net::UnixStream;

use calloop::channel::channel;
use daemon::OmarchyDaemonApp;
use waybar_backends::quota::{run_gauge_watch, run_image_mode};
use waybar_ipc::socket_path;
use waybar_ui::{OmarchyTheme, run_daemon};

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() >= 2 {
        match args[1].as_str() {
            "antigravity-image" => {
                let family = args.get(2).map(String::as_str).unwrap_or("gemini");
                if family != "gemini" && family != "claude" {
                    eprintln!("Usage: omarchy-waybar antigravity-image [gemini|claude]");
                    std::process::exit(2);
                }
                let title = if family == "gemini" {
                    "Antigravity · Gemini"
                } else {
                    "Antigravity · Claude / GPT"
                };
                std::process::exit(run_image_mode(
                    &format!("antigravity-{family}"),
                    "\u{f1a0}",
                    title,
                ));
            }
            "codex-image" => {
                std::process::exit(run_image_mode("codex", "\u{ec81}", "OpenAI · Codex"));
            }
            "watch-gauge" => {
                let Some(module) = args.get(2) else {
                    std::process::exit(2);
                };
                std::process::exit(run_gauge_watch(module));
            }
            "watch" => {
                if args.len() < 3 {
                    eprintln!(
                        "Usage: omarchy-waybar watch <{}>",
                        [waybar_ipc::VALID_MODULES, waybar_ipc::BAR_BUTTONS]
                            .concat()
                            .join("|")
                    );
                    std::process::exit(2);
                }
                std::process::exit(waybar_ipc::run_watch(&args[2]));
            }
            "cmd" => {
                if args.len() < 3 {
                    eprintln!("Usage: omarchy-waybar cmd <action> [arg]");
                    std::process::exit(2);
                }
                let arg = args.get(3).map(String::as_str);
                std::process::exit(waybar_ipc::run_cmd(&args[2], arg));
            }
            "daemon" => {}
            other => {
                eprintln!("Unknown subcommand: {other}");
                std::process::exit(2);
            }
        }
    }

    // Single-instance check: if an existing daemon responds on the socket, exit cleanly.
    if UnixStream::connect(socket_path()).is_ok() {
        eprintln!("omarchy-waybar daemon is already running.");
        return;
    }

    let theme = OmarchyTheme::load_live();
    let (tx, rx) = channel();
    let app = OmarchyDaemonApp::new(theme.clone(), tx);
    if let Err(e) = run_daemon(theme, app, rx) {
        eprintln!("omarchy-waybar daemon error: {e}");
        std::process::exit(1);
    }
}
