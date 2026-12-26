use chrono::{Local, TimeZone, Utc};
use serde_json::{Value, json};
use waybar_backends::clock::{bar_formats, clock_lines, cycle_clock_format, cycle_date_format};
use waybar_backends::config::{AppConfig, ClockSettings};
use waybar_backends::world_clock::{available_zones, day_label, selected_zones};
use waybar_ipc::VALID_MODULES;

#[test]
fn waybar_exposes_separate_calendar_and_clock_targets() {
    let cfg: Value = serde_json::from_str(include_str!("../../../waybar/config.jsonc")).unwrap();
    let center = cfg["modules-center"].as_array().unwrap();
    assert_eq!(cfg["center-anchor"], "group/datetime");
    assert!(center.contains(&cfg["center-anchor"]));
    assert_eq!(cfg["group/datetime"]["orientation"], "horizontal");
    assert_eq!(
        cfg["group/datetime"]["modules"],
        json!(["custom/date", "custom/clock"])
    );
    for module in ["date", "clock"] {
        assert!(VALID_MODULES.contains(&module));
        let config = &cfg[format!("custom/{module}")];
        for (button, command) in [
            ("exec", format!("watch {module}")),
            ("on-click", format!("cmd toggle {module}")),
            ("on-click-right", format!("cmd {module}-cycle-format")),
        ] {
            assert!(config[button].as_str().unwrap().ends_with(&command));
        }
    }
}

#[test]
fn legacy_format_preserves_both_parts_and_independent_active_states() {
    let mut config: AppConfig = serde_json::from_value(json!({
        "clock": {"format": "yyyy-MM-dd ddd HH:mm", "weekStartDay": "sunday"}
    }))
    .unwrap();
    let now = Local.with_ymd_and_hms(2026, 12, 26, 15, 8, 9).unwrap();
    for active in [None, Some("date"), Some("clock")] {
        let lines = clock_lines(&config.clock, active, now);
        for (module, line, text) in [
            ("date", lines.date, "2026-12-26 周六"),
            ("clock", lines.clock, "15:08"),
        ] {
            let line: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(line["text"], text);
            assert_eq!(line["class"] == json!(["active"]), active == Some(module));
        }
    }
    cycle_clock_format(&mut config.clock);
    assert_eq!(
        bar_formats(&config.clock.format),
        ("yyyy-MM-dd ddd", "HH:mm:ss")
    );
    cycle_date_format(&mut config.clock);
    assert_eq!(
        bar_formats(&config.clock.format),
        ("M月d日 ddd", "HH:mm:ss")
    );
    assert_eq!(bar_formats("h:mm AP"), ("yyyy-MM-dd ddd", "h:mm AP"));
    assert_eq!(
        bar_formats("d MMMM 'W'ww yyyy"),
        ("d MMMM 'W'ww yyyy", "HH:mm")
    );
    assert_eq!(config.clock.week_start_day, "sunday");
    assert!(config.clock.world_time_zones.is_empty());
}

#[test]
fn pacific_clock_follows_both_dst_transitions_while_beijing_stays_at_utc_plus_eight() {
    let zones = selected_zones(&[]);
    assert_eq!(zones.len(), 2);
    assert_eq!(zones[0].id(), "America/Los_Angeles");
    assert_eq!(zones[1].id(), "Asia/Shanghai");
    for (month, day, hour, minute, expected) in [
        (3, 8, 9, 59, "01:59 -08:00"),
        (3, 8, 10, 0, "03:00 -07:00"),
        (11, 1, 8, 59, "01:59 -07:00"),
        (11, 1, 9, 0, "01:00 -08:00"),
    ] {
        let utc = Utc
            .with_ymd_and_hms(2026, month, day, hour, minute, 0)
            .unwrap();
        assert_eq!(zones[0].at(utc).format("%H:%M %:z").to_string(), expected);
        assert_eq!(zones[1].at(utc).offset().local_minus_utc(), 8 * 3600);
    }
}

#[test]
fn cities_can_be_selected_by_name_and_loaded_without_duplicates() {
    for name in ["纽约", "New York", "america/NEW_YORK"] {
        assert_eq!(available_zones(&[], name)[0].id(), "America/New_York");
    }
    assert!(available_zones(&[], "Asia/Shanghai").is_empty());
    assert!(available_zones(&[], "not_a_real_zone").is_empty());
    let settings = ClockSettings {
        world_time_zones: vec![
            "Asia/Kathmandu".into(),
            "Europe/London".into(),
            "Asia/Kathmandu".into(),
            "Asia/Shanghai".into(),
            "Unknown/Zone".into(),
        ],
        ..ClockSettings::default()
    };
    let restored: ClockSettings =
        serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
    let selected = selected_zones(&restored.world_time_zones);
    assert_eq!(selected.len(), 4);
    assert!(selected[0].pinned() && selected[1].pinned() && !selected[2].pinned());
    assert!(available_zones(&restored.world_time_zones, "加德满都").is_empty());
    let utc = Utc.with_ymd_and_hms(2026, 12, 31, 17, 0, 0).unwrap();
    let pacific = selected[0].at(utc).date_naive();
    let beijing = selected[1].at(utc).date_naive();
    assert_eq!(day_label(pacific, beijing), "昨天");
    assert_eq!(day_label(beijing, pacific), "明天");
    assert_eq!(day_label(beijing, beijing), "今天");
    assert_eq!(selected[2].at(utc).format("%H:%M").to_string(), "22:45");
    assert_eq!(selected[3].id(), "Europe/London");
}
