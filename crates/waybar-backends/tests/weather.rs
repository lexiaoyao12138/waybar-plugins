use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use waybar_backends::weather::{
    SavedLocation, WeatherBoard, fetch_weather, search_cities, weather_bar_line,
};

struct Files {
    root: PathBuf,
    location: PathBuf,
    config: PathBuf,
}

impl Files {
    fn new() -> Self {
        static INDEX: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "weather-board-{}-{}",
            std::process::id(),
            INDEX.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self {
            location: root.join("primary.json"),
            config: root.join("weather.json"),
            root,
        }
    }

    fn open(&self) -> WeatherBoard {
        WeatherBoard::open(self.location.clone(), self.config.clone())
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

fn location(name: &str, lat: f64, lon: f64) -> SavedLocation {
    SavedLocation {
        name: name.to_owned(),
        latitude: Some(lat),
        longitude: Some(lon),
        region: String::new(),
    }
}

#[test]
fn legacy_city_remains_primary_until_explicitly_changed() {
    let files = Files::new();
    let primary = json!({"name":"北京","latitude":39.9075,"longitude":116.39723});
    fs::write(&files.location, primary.to_string()).unwrap();
    fs::write(&files.config, r#"{"unit":"imperial","refreshMinutes":33}"#).unwrap();
    let mut board = files.open();
    let mut tianshui = location("天水", 34.57952, 105.74238);
    tianshui.region = "甘肃 · 中国".into();
    assert_eq!(board.add(tianshui.clone()).unwrap(), 1);
    assert_eq!(
        board.add(location("Tianshui", 34.5795, 105.7424)).unwrap(),
        1
    );
    assert_eq!(board.add(location("天水", 31.57256, 108.58479)).unwrap(), 2);
    assert_eq!(board.primary().location.name, "北京");
    assert_eq!(
        fs::read_to_string(&files.location).unwrap(),
        primary.to_string()
    );
    assert!(board.remove(0).is_err());
    board.remove(2).unwrap();
    board.set_primary(1).unwrap();
    let mut restarted = files.open();
    assert!(restarted.imperial());
    assert_eq!(restarted.refresh_interval(), Duration::from_secs(33 * 60));
    assert_eq!(restarted.cities().len(), 2);
    assert_eq!(restarted.primary().location.region, "甘肃 · 中国");
    assert_eq!(restarted.cities()[1].location.name, "北京");
    restarted.toggle_unit().unwrap();
    restarted.remove(1).unwrap();
    let final_board = files.open();
    assert!(!final_board.imperial());
    assert_eq!(final_board.cities().len(), 1);
    assert_eq!(final_board.index_of(&tianshui), Some(0));
    let legacy: Value = serde_json::from_slice(&fs::read(&files.location).unwrap()).unwrap();
    assert_eq!(
        legacy,
        json!({"name":"天水","latitude":34.57952,"longitude":105.74238})
    );
}

#[test]
fn auto_location_can_be_restored_without_losing_saved_cities() {
    let files = Files::new();
    let mut board = files.open();
    assert!(board.primary().location.automatic());
    assert!(board.add(SavedLocation::default()).is_err());
    assert!(board.add(location("无效坐标", 91., 0.)).is_err());
    board.add(location("北京", 39.9075, 116.39723)).unwrap();
    board.add(location("天水", 34.57952, 105.74238)).unwrap();
    board.set_primary(2).unwrap();
    assert_eq!(files.open().cities().len(), 2);
    board.auto_locate().unwrap();
    assert_eq!(fs::read_to_string(&files.location).unwrap(), "{}");
    let mut restored = files.open();
    assert!(restored.primary().location.automatic());
    assert_eq!(restored.cities().len(), 3);
    let pending = restored.next_request().unwrap();
    assert!(pending.location.automatic());
    restored.auto_locate().unwrap();
    assert!(!restored.next_request().unwrap().location.automatic());
    restored.remove(1).unwrap();
    assert_eq!(files.open().cities()[1].location.name, "北京");
}

#[test]
fn failed_writes_leave_the_city_list_and_units_intact() {
    let files = Files::new();
    let mut board = files.open();
    let city = location("天水", 34.57952, 105.74238);
    board.add(city.clone()).unwrap();
    fs::create_dir(files.config.with_extension("json.tmp")).unwrap();
    assert!(board.remove(1).is_err());
    assert!(board.add(location("上海", 31.22222, 121.45806)).is_err());
    assert!(board.toggle_unit().is_err());
    assert!(board.set_primary(1).is_err());
    assert!(!board.imperial());
    assert_eq!(board.cities().len(), 2);
    assert!(board.primary().location.automatic());
    assert_eq!(files.open().index_of(&city), Some(1));
}

#[test]
fn refresh_does_not_duplicate_pending_requests() {
    let files = Files::new();
    let mut board = files.open();
    for (name, lat, lon) in [
        ("北京", 39.9075, 116.39723),
        ("天水", 34.57952, 105.74238),
        ("上海", 31.22222, 121.45806),
        ("纽约", 40.71427, -74.00597),
        ("伦敦", 51.50853, -0.12574),
    ] {
        board.add(location(name, lat, lon)).unwrap();
    }
    let requests = std::iter::from_fn(|| board.next_request()).collect::<Vec<_>>();
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[2].location.name, "天水");
    board.refresh_all();
    assert!(board.next_request().is_none());
    assert!(requests.windows(2).all(|pair| pair[0].id != pair[1].id));
    assert!(board.cities().iter().all(|c| c.refreshing()));
}

#[test]
#[ignore = "需要联网访问 Open-Meteo 地名和预报服务"]
fn real_forecasts_follow_the_right_city_after_switch_and_removal() {
    let files = Files::new();
    let primary = location("北京", 39.9075, 116.39723);
    fs::write(&files.location, serde_json::to_vec(&primary).unwrap()).unwrap();
    let mut board = files.open();
    let result = search_cities("天水市")
        .unwrap()
        .into_iter()
        .find(|city| city.name == "天水" && city.description.contains("甘肃"))
        .unwrap();
    let index = board.add(result.into()).unwrap();
    let first = board.next_request().unwrap();
    let second = board.next_request().unwrap();
    board.set_primary(index).unwrap();
    let weather = fetch_weather(&second.location).unwrap();
    assert_eq!(weather.place, "天水");
    assert!(weather.today_min_c.is_finite() && weather.today_max_c >= weather.today_min_c);
    assert_eq!(weather.days.len(), 3);
    assert!(
        weather
            .days
            .windows(2)
            .all(|days| days[0].date < days[1].date)
    );
    assert!(board.finish(second.id, Ok(weather)));
    board.remove(1).unwrap();
    board.add(primary).unwrap();
    assert!(!board.finish(first.id, fetch_weather(&first.location)));
    assert!(board.cities()[1].updated.is_none());
    let latest = board.next_request().unwrap();
    assert!(!board.finish(latest.id, fetch_weather(&latest.location)));
    assert!(board.cities()[1].updated.is_some());
    let line: Value = serde_json::from_str(&weather_bar_line(
        &board.primary().report,
        board.imperial(),
        true,
    ))
    .unwrap();
    assert!(line["tooltip"].as_str().unwrap().starts_with("天水"));
    assert!(line["alt"].as_str().unwrap().ends_with('°'));
    assert_eq!(line["class"], json!(["active"]));
}
