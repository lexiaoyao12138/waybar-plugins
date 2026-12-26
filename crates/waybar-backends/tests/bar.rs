use serde_json::Value;
use waybar_backends::quota::{QuotaSnapshot, gauge_svg};
use waybar_ipc::BAR_BUTTONS;

const STYLE: &str = include_str!("../../../waybar/style.css");

fn active_color() -> &'static str {
    STYLE
        .split_once("@define-color panel_active ")
        .unwrap()
        .1
        .split(';')
        .next()
        .unwrap()
}

#[test]
fn clickable_entries_share_the_clock_accent_without_hover_effects() {
    let config: Value = serde_json::from_str(include_str!("../../../waybar/config.jsonc")).unwrap();
    let rule = STYLE
        .split('}')
        .find(|s| s.contains("#custom-clock.active"))
        .unwrap();
    assert!(rule.contains("color: @panel_active"));
    for (key, entry) in config.as_object().unwrap() {
        let Some(command) = entry["on-click"].as_str() else {
            continue;
        };
        assert_eq!(entry["tooltip"], false, "{key}");
        assert_eq!(entry["cursor"], false, "{key}");
        if let Some(id) = key.strip_prefix("custom/") {
            assert!(rule.contains(&format!("#custom-{id}.active")), "{key}");
        }
        for button in BAR_BUTTONS {
            if command.contains(&format!("cmd press {button}")) {
                assert!(
                    entry["on-click-release"]
                        .as_str()
                        .unwrap()
                        .ends_with(&format!("cmd release {button}"))
                );
            }
        }
    }
    for css in [STYLE, include_str!("../../../waybar/style-large.css")] {
        assert!(
            !css.lines()
                .any(|line| line.contains('#') && line.contains(":hover"))
        );
    }
}

#[test]
fn quota_gauges_keep_the_clock_accent_even_without_fresh_data() {
    let quota = QuotaSnapshot::waiting("额度", "--");
    let active: Value = serde_json::from_str(&quota.to_bar_line(true)).unwrap();
    assert!(
        active["class"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "active")
    );
    let color = active_color();
    for remaining in [-1.0, 60.0] {
        let svg = gauge_svg(remaining, true, "G", true);
        assert!(svg.contains(&format!("fill='{color}'")));
        assert!(!svg.contains("opacity="));
        assert!(!gauge_svg(remaining, true, "G", false).contains(color));
    }
}

#[test]
fn cachy_update_tray_changes_color_without_changing_the_glyph() {
    let config: Value = serde_json::from_str(include_str!("../../../waybar/config.jsonc")).unwrap();
    assert!(config["tray"]["icons"].get("Cachy-Update").is_none());
    assert_eq!(config["tray"]["optical-align"], true);
    let root = std::env::temp_dir().join(format!("waybar-tray-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../waybar/install-tray-icons.sh"
    );
    assert!(
        std::process::Command::new(script)
            .arg(&root)
            .status()
            .unwrap()
            .success()
    );
    let icons = root.join("icons/hicolor/scalable/apps");
    for variant in ["blue", "light", "dark"] {
        let normal =
            std::fs::read_to_string(icons.join(format!("cachy-update-{variant}.svg"))).unwrap();
        assert!(normal.contains("&#xf0bd;"));
        assert!(normal.contains("Nerd Font"));
        assert!(normal.contains("#f1f2f6"));
        for suffix in ["", "-cb"] {
            let name = format!("cachy-update_updates-available-{variant}{suffix}.svg");
            let available = std::fs::read_to_string(icons.join(name)).unwrap();
            assert_eq!(available, normal.replace("#f1f2f6", active_color()));
        }
    }
    std::fs::remove_dir_all(root).unwrap();
}
