use std::path::PathBuf;
use std::time::Duration;

use chrono::{Datelike, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use waybar_ipc::make_bar_line;

use crate::config::{exec_detached, xdg_config_home, xdg_state_home};

mod cities;

pub use cities::{CityWeather, WeatherBoard, WeatherRequest};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SavedLocation {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub latitude: Option<f64>,
    #[serde(default)]
    pub longitude: Option<f64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub region: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherConfig {
    #[serde(default = "default_unit")]
    pub unit: String,
    #[serde(default = "default_refresh_minutes")]
    pub refresh_minutes: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cities: Vec<SavedLocation>,
}

fn default_unit() -> String {
    "metric".to_string()
}

fn default_refresh_minutes() -> u64 {
    15
}

impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            unit: default_unit(),
            refresh_minutes: default_refresh_minutes(),
            cities: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ForecastDay {
    pub date: NaiveDate,
    pub min_c: f64,
    pub max_c: f64,
    pub icon: String,
}

#[derive(Debug, Clone)]
pub struct CitySuggestion {
    pub name: String,
    pub description: String,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Debug, Clone)]
pub struct WeatherReport {
    pub temperature_c: f64,
    pub today_min_c: f64,
    pub today_max_c: f64,
    pub feels_like_c: f64,
    pub wind_kmph: f64,
    pub humidity: f64,
    pub icon: String,
    pub description: String,
    pub place: String,
    pub source: String,
    pub days: Vec<ForecastDay>,
}

impl Default for WeatherReport {
    fn default() -> Self {
        Self {
            temperature_c: f64::NAN,
            today_min_c: f64::NAN,
            today_max_c: f64::NAN,
            feels_like_c: f64::NAN,
            wind_kmph: f64::NAN,
            humidity: f64::NAN,
            icon: "".to_string(),
            description: "加载中".to_string(),
            place: "定位中…".to_string(),
            source: String::new(),
            days: Vec::new(),
        }
    }
}

pub fn location_file_path() -> PathBuf {
    xdg_state_home().join("omarchy/settings/weather.json")
}

pub fn config_file_path() -> PathBuf {
    xdg_config_home().join("omarchy-waybar/weather.json")
}

pub fn icon_for_code(code: i32, night: bool) -> &'static str {
    if code == 0 {
        return if night { "" } else { "" };
    }
    if code == 1 || code == 2 {
        return if night { "" } else { "" };
    }
    if code == 45 || code == 48 {
        return if night { "\u{e346}" } else { "\u{e313}" };
    }
    if (95..=99).contains(&code) {
        return "";
    }
    if (71..=77).contains(&code) || code == 85 || code == 86 {
        return "";
    }
    if matches!(code, 56 | 57 | 66 | 67) {
        return "";
    }
    if (51..=65).contains(&code) || (80..=82).contains(&code) {
        return "";
    }
    ""
}

pub fn description_for_code(code: i32) -> &'static str {
    if code == 0 {
        "晴"
    } else if code == 1 || code == 2 {
        "多云"
    } else if code == 45 || code == 48 {
        "雾"
    } else if (95..=99).contains(&code) {
        "雷雨"
    } else if (71..=77).contains(&code) || code == 85 || code == 86 {
        "雪"
    } else if matches!(code, 56 | 57 | 66 | 67) {
        "冻雨"
    } else if (51..=65).contains(&code) || (80..=82).contains(&code) {
        "雨"
    } else {
        "阴"
    }
}

pub fn format_temp(celsius: f64, imperial: bool, with_unit: bool) -> String {
    if !celsius.is_finite() {
        return "—".to_string();
    }
    let v = if imperial {
        celsius * 9.0 / 5.0 + 32.0
    } else {
        celsius
    };
    let suffix = if with_unit {
        if imperial { "°F" } else { "°C" }
    } else {
        "°"
    };
    format!("{}{}", v.round() as i64, suffix)
}

pub fn format_wind(kmph: f64, imperial: bool) -> String {
    if !kmph.is_finite() {
        return "—".to_string();
    }
    if imperial {
        format!("{} mph", (kmph * 0.621371).round() as i64)
    } else {
        format!("{} km/h", kmph.round() as i64)
    }
}

pub fn format_humidity(humidity: f64) -> String {
    if !humidity.is_finite() {
        return "—".to_string();
    }
    format!("{}%", humidity.round() as i64)
}

pub fn weekday_zh(date: NaiveDate) -> &'static str {
    match date.weekday() {
        chrono::Weekday::Mon => "周一",
        chrono::Weekday::Tue => "周二",
        chrono::Weekday::Wed => "周三",
        chrono::Weekday::Thu => "周四",
        chrono::Weekday::Fri => "周五",
        chrono::Weekday::Sat => "周六",
        chrono::Weekday::Sun => "周日",
    }
}

fn json_num(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().filter(|x| x.is_finite()).unwrap_or(f64::NAN),
        Some(Value::String(s)) => s
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
            .unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

pub fn parse_open_meteo(val: &Value, place: &str) -> Option<WeatherReport> {
    let cur = val.get("current")?.as_object()?;
    let temp = json_num(cur.get("temperature_2m"));
    let code = cur.get("weather_code")?.as_i64()? as i32;
    if !temp.is_finite() {
        return None;
    }
    let night = cur.get("is_day").and_then(Value::as_i64).unwrap_or(1) == 0;
    let today = cur
        .get("time")
        .and_then(Value::as_str)
        .and_then(|s| s.get(..10))
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        .unwrap_or_else(|| Local::now().date_naive());

    let mut days = Vec::new();
    let mut today_min_c = f64::NAN;
    let mut today_max_c = f64::NAN;
    if let Some(daily) = val.get("daily").and_then(Value::as_object) {
        let dates = daily.get("time").and_then(Value::as_array);
        let mins = daily.get("temperature_2m_min").and_then(Value::as_array);
        let maxs = daily.get("temperature_2m_max").and_then(Value::as_array);
        let codes = daily.get("weather_code").and_then(Value::as_array);
        if let Some(dates) = dates {
            for (i, dval) in dates.iter().enumerate() {
                if days.len() >= 3 {
                    break;
                }
                let Some(d) = dval
                    .as_str()
                    .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                else {
                    continue;
                };
                if d == today {
                    today_min_c = json_num(mins.and_then(|a| a.get(i)));
                    today_max_c = json_num(maxs.and_then(|a| a.get(i)));
                }
                if d <= today {
                    continue;
                }
                let dc = codes
                    .and_then(|a| a.get(i))
                    .and_then(Value::as_i64)
                    .unwrap_or(3) as i32;
                days.push(ForecastDay {
                    date: d,
                    min_c: json_num(mins.and_then(|a| a.get(i))),
                    max_c: json_num(maxs.and_then(|a| a.get(i))),
                    icon: icon_for_code(dc, false).to_string(),
                });
            }
        }
    }

    Some(WeatherReport {
        temperature_c: temp,
        today_min_c,
        today_max_c,
        feels_like_c: json_num(cur.get("apparent_temperature")),
        wind_kmph: json_num(cur.get("wind_speed_10m")),
        humidity: json_num(cur.get("relative_humidity_2m")),
        icon: icon_for_code(code, night).to_string(),
        description: description_for_code(code).to_string(),
        place: place.to_string(),
        source: "Open-Meteo".to_string(),
        days,
    })
}

fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into()
}

pub fn fetch_weather(loc: &SavedLocation) -> Result<WeatherReport, String> {
    let agent = http_agent();
    let (lat, lon, place) = if let (Some(la), Some(lo)) = (loc.latitude, loc.longitude) {
        (la, lo, loc.name.clone())
    } else if !loc.name.is_empty() {
        let results = search_cities(&loc.name)?;
        if let Some(first) = results.first() {
            (first.latitude, first.longitude, first.name.clone())
        } else {
            return Err(format!("未找到城市：{}", loc.name));
        }
    } else {
        let resp: Value = agent
            .get("https://geo.omarchy.org/json")
            .call()
            .map_err(|e| format!("自动定位失败: {e}"))?
            .body_mut()
            .read_json()
            .map_err(|e| format!("定位 JSON 解析失败: {e}"))?;
        let la = json_num(resp.get("latitude"));
        let lo = json_num(resp.get("longitude"));
        if !la.is_finite() || !lo.is_finite() {
            return Err("自动定位未返回有效坐标".to_string());
        }
        let city = resp
            .get("city")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("当前位置")
            .to_string();
        (la, lo, city)
    };

    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,relative_humidity_2m,apparent_temperature,is_day,weather_code,wind_speed_10m&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=4"
    );
    let body: Value = agent
        .get(&url)
        .call()
        .map_err(|e| format!("Open-Meteo 请求失败: {e}"))?
        .body_mut()
        .read_json()
        .map_err(|e| format!("Open-Meteo 解析失败: {e}"))?;

    parse_open_meteo(&body, &place).ok_or_else(|| "Open-Meteo 数据无效".to_string())
}

pub fn search_cities(query: &str) -> Result<Vec<CitySuggestion>, String> {
    let q = query.trim();
    let q = q
        .strip_suffix('市')
        .filter(|name| name.chars().count() >= 2)
        .unwrap_or(q);
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let agent = http_agent();
    let encoded: String = q
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={encoded}&count=6&language=zh&format=json"
    );
    let body: Value = agent
        .get(&url)
        .call()
        .map_err(|e| format!("搜索失败: {e}"))?
        .body_mut()
        .read_json()
        .map_err(|e| format!("搜索解析失败: {e}"))?;

    let mut list = Vec::new();
    if let Some(arr) = body.get("results").and_then(Value::as_array) {
        for item in arr {
            let Some(name) = item.get("name").and_then(Value::as_str) else {
                continue;
            };
            let lat = json_num(item.get("latitude"));
            let lon = json_num(item.get("longitude"));
            if name.trim().is_empty()
                || !(-90.0..=90.0).contains(&lat)
                || !(-180.0..=180.0).contains(&lon)
            {
                continue;
            }
            let mut desc_parts = Vec::new();
            if let Some(a1) = item
                .get("admin1")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                desc_parts.push(a1);
            }
            if let Some(c) = item
                .get("country")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                desc_parts.push(c);
            }
            list.push(CitySuggestion {
                name: name.to_string(),
                description: desc_parts.join(" · "),
                latitude: lat,
                longitude: lon,
            });
        }
    }
    Ok(list)
}

pub fn weather_bar_line(report: &WeatherReport, imperial: bool, panel_open: bool) -> String {
    let temp_short = format_temp(report.temperature_c, imperial, false);
    let tip = format!(
        "{} · {} {}",
        report.place,
        report.description,
        format_temp(report.temperature_c, imperial, true)
    );
    let mut classes = Vec::new();
    if panel_open {
        classes.push("active");
    }
    make_bar_line(&report.icon, &tip, &classes, Some(&temp_short))
}

pub fn notify_weather_status(report: &WeatherReport, imperial: bool) {
    let title = format!(
        "{} {}",
        report.place,
        format_temp(report.temperature_c, imperial, true)
    );
    let body = format!(
        "{} · 体感 {} · 风 {} · 湿度 {}",
        report.description,
        format_temp(report.feels_like_c, imperial, true),
        format_wind(report.wind_kmph, imperial),
        format_humidity(report.humidity)
    );
    exec_detached("notify-send", &[&title, &body]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_open_meteo_response() {
        let sample = json!({
            "current": {
                "time": "2026-12-16T08:00",
                "temperature_2m": 12.4,
                "apparent_temperature": 10.2,
                "relative_humidity_2m": 65,
                "wind_speed_10m": 14.3,
                "weather_code": 0,
                "is_day": 1
            },
            "daily": {
                "time": ["2026-12-16", "2026-12-17", "2026-12-18", "2026-12-19"],
                "temperature_2m_min": [5.0, 6.0, 4.0, 3.0],
                "temperature_2m_max": [14.0, 15.0, 12.0, 11.0],
                "weather_code": [0, 2, 61, 3]
            }
        });
        let report = parse_open_meteo(&sample, "Shanghai").unwrap();
        assert_eq!(report.description, "晴");
        assert_eq!(report.days.len(), 3);
        assert_eq!(format_temp(report.temperature_c, false, true), "12°C");
        assert_eq!(format_temp(report.temperature_c, true, true), "54°F");
    }
}
