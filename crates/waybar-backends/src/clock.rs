use std::sync::Mutex;

use chrono::{Datelike, Local, NaiveDate, Timelike, Weekday};
use waybar_ipc::make_bar_line;

use crate::config::ClockSettings;

static SXTWL_LOCK: Mutex<()> = Mutex::new(());

#[repr(C)]
struct SxtwlLunarResult {
    valid: i32,
    year: i32,
    month: i32,
    day: i32,
    leap: i32,
    has_jieqi: i32,
    jieqi: i32,
}

unsafe extern "C" {
    fn omarchy_sxtwl_from_solar(year: i32, month: i32, day: i32) -> SxtwlLunarResult;
}

#[derive(Debug, Clone, Default)]
pub struct ChineseCalendarDate {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub leap_month: bool,
    pub lunar_label: String,
    pub solar_term: String,
    pub full_label: String,
}

const LUNAR_MONTHS: [&str; 12] = [
    "正月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "冬月", "腊月",
];

const LUNAR_DAYS: [&str; 30] = [
    "初一", "初二", "初三", "初四", "初五", "初六", "初七", "初八", "初九", "初十",
    "十一", "十二", "十三", "十四", "十五", "十六", "十七", "十八", "十九", "二十",
    "廿一", "廿二", "廿三", "廿四", "廿五", "廿六", "廿七", "廿八", "廿九", "三十",
];

const SOLAR_TERMS: [&str; 24] = [
    "冬至", "小寒", "大寒", "立春", "雨水", "惊蛰", "春分", "清明", "谷雨", "立夏", "小满", "芒种",
    "夏至", "小暑", "大暑", "立秋", "处暑", "白露", "秋分", "寒露", "霜降", "立冬", "小雪", "大雪",
];

pub fn chinese_calendar_date(year: i32, month: u32, day: u32) -> ChineseCalendarDate {
    if !(1900..=2100).contains(&year) {
        return ChineseCalendarDate::default();
    }
    let _guard = SXTWL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let raw = unsafe { omarchy_sxtwl_from_solar(year, month as i32, day as i32) };
    if raw.valid == 0 || !(1..=12).contains(&raw.month) || !(1..=30).contains(&raw.day) {
        return ChineseCalendarDate::default();
    }
    let leap = raw.leap != 0;
    let m_name = if leap {
        format!("闰{}", LUNAR_MONTHS[(raw.month - 1) as usize])
    } else {
        LUNAR_MONTHS[(raw.month - 1) as usize].to_string()
    };
    let d_name = LUNAR_DAYS[(raw.day - 1) as usize];
    let lunar_label = if raw.day == 1 {
        m_name.clone()
    } else {
        d_name.to_string()
    };
    let solar_term = if raw.has_jieqi != 0 && (0..24).contains(&raw.jieqi) {
        SOLAR_TERMS[raw.jieqi as usize].to_string()
    } else {
        String::new()
    };
    let mut full_label = format!("农历{}年{}{}", raw.year, m_name, d_name);
    if !solar_term.is_empty() {
        full_label.push_str(" · ");
        full_label.push_str(&solar_term);
    }
    ChineseCalendarDate {
        year: raw.year,
        month: raw.month,
        day: raw.day,
        leap_month: leap,
        lunar_label,
        solar_term,
        full_label,
    }
}

pub fn year_progress(date: NaiveDate) -> f32 {
    let days_in_year = if date.leap_year() { 366.0 } else { 365.0 };
    (date.ordinal() as f32 / days_in_year).clamp(0.0, 1.0)
}

pub fn life_progress(birth_year: i32, life_expectancy: i32, current_year: i32) -> Option<f32> {
    if birth_year <= 0 || life_expectancy <= 0 {
        return None;
    }
    let age = (current_year - birth_year).max(0) as f32;
    Some((age / life_expectancy as f32).clamp(0.0, 1.0))
}

#[derive(Debug, Clone)]
pub struct CalendarCell {
    pub date: NaiveDate,
    pub in_month: bool,
    pub is_today: bool,
    pub lunar: String,
    pub is_solar_term: bool,
}

#[derive(Debug, Clone)]
pub struct CalendarWeek {
    pub iso_week: u32,
    pub days: [CalendarCell; 7],
}

pub fn month_grid(year: i32, month: u32, start_sunday: bool, today: NaiveDate) -> Vec<CalendarWeek> {
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(today);
    let offset = if start_sunday {
        first.weekday().num_days_from_sunday() as i64
    } else {
        first.weekday().num_days_from_monday() as i64
    };
    let start = first - chrono::Duration::days(offset);
    let mut weeks = Vec::with_capacity(6);
    for w in 0..6 {
        let week_start = start + chrono::Duration::days(w * 7);
        let iso_week = week_start.iso_week().week();
        let days = std::array::from_fn(|d| {
            let dt = week_start + chrono::Duration::days(d as i64);
            let cn = chinese_calendar_date(dt.year(), dt.month(), dt.day());
            let (lunar, is_term) = if !cn.solar_term.is_empty() {
                (cn.solar_term, true)
            } else {
                (cn.lunar_label, false)
            };
            CalendarCell {
                date: dt,
                in_month: dt.year() == year && dt.month() == month,
                is_today: dt == today,
                lunar,
                is_solar_term: is_term,
            }
        });
        weeks.push(CalendarWeek { iso_week, days });
    }
    weeks
}

pub fn weekday_headers(start_sunday: bool) -> [&'static str; 7] {
    if start_sunday {
        ["日", "一", "二", "三", "四", "五", "六"]
    } else {
        ["一", "二", "三", "四", "五", "六", "日"]
    }
}

pub fn step_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    let y = total.div_euclid(12);
    let m = (total.rem_euclid(12) + 1) as u32;
    (y, m)
}

const DATE_FORMATS: &[&str] = &["yyyy-MM-dd ddd", "M月d日 ddd", "MM-dd", "yyyy-MM-dd", "dddd"];
const TIME_FORMATS: &[&str] = &["HH:mm", "HH:mm:ss", "h:mm AP", "h:mm:ss AP"];

pub fn bar_formats(format: &str) -> (&str, &str) {
    let mut quoted = false;
    let split = format.find(|ch| {
        if ch == '\'' {
            quoted = !quoted;
        }
        !quoted && matches!(ch, 'H' | 'h')
    });
    let (date, time) = format.split_at(split.unwrap_or(format.len()));
    let date = date.trim();
    let time = time.trim();
    (
        if date.is_empty() { DATE_FORMATS[0] } else { date },
        if time.is_empty() { TIME_FORMATS[0] } else { time },
    )
}

fn next_format<'a>(formats: &[&'a str], current: &str) -> &'a str {
    let index = formats.iter().position(|item| *item == current);
    formats[index.map_or(0, |i| (i + 1) % formats.len())]
}

pub fn cycle_date_format(settings: &mut ClockSettings) {
    let (date, time) = bar_formats(&settings.format);
    let mut formats = DATE_FORMATS.to_vec();
    let alternative = bar_formats(&settings.format_alt).0;
    if !formats.contains(&alternative) {
        formats.push(alternative);
    }
    settings.format = format!("{} {time}", next_format(&formats, date));
}

pub fn cycle_clock_format(settings: &mut ClockSettings) {
    let (date, time) = bar_formats(&settings.format);
    settings.format = format!("{date} {}", next_format(TIME_FORMATS, time));
}

/// Qt-compatible Chinese locale date/time formatter matching `ShellBridge::updateClockBar`.
pub fn format_qt_datetime(now: chrono::DateTime<Local>, fmt: &str) -> String {
    let wd_long = match now.weekday() {
        Weekday::Mon => "星期一",
        Weekday::Tue => "星期二",
        Weekday::Wed => "星期三",
        Weekday::Thu => "星期四",
        Weekday::Fri => "星期五",
        Weekday::Sat => "星期六",
        Weekday::Sun => "星期日",
    };
    let wd_short = match now.weekday() {
        Weekday::Mon => "周一",
        Weekday::Tue => "周二",
        Weekday::Wed => "周三",
        Weekday::Thu => "周四",
        Weekday::Fri => "周五",
        Weekday::Sat => "周六",
        Weekday::Sun => "周日",
    };
    let months_long = [
        "一月", "二月", "三月", "四月", "五月", "六月",
        "七月", "八月", "九月", "十月", "十一月", "十二月",
    ];
    let (pm, h12) = now.hour12();
    let chars: Vec<char> = fmt.chars().collect();
    let mut out = String::with_capacity(fmt.len() + 8);
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '\'' {
            i += 1;
            while i < chars.len() && chars[i] != '\'' {
                out.push(chars[i]);
                i += 1;
            }
            if i < chars.len() && chars[i] == '\'' {
                i += 1;
            }
            continue;
        }

        let rest: String = chars[i..].iter().collect();
        if rest.starts_with("yyyy") {
            out.push_str(&format!("{:04}", now.year()));
            i += 4;
        } else if rest.starts_with("yy") {
            out.push_str(&format!("{:02}", now.year().rem_euclid(100)));
            i += 2;
        } else if rest.starts_with("MMMM") {
            out.push_str(months_long[(now.month() - 1) as usize]);
            i += 4;
        } else if rest.starts_with("MMM") {
            out.push_str(&format!("{}月", now.month()));
            i += 3;
        } else if rest.starts_with("MM") {
            out.push_str(&format!("{:02}", now.month()));
            i += 2;
        } else if rest.starts_with('M') {
            out.push_str(&format!("{}", now.month()));
            i += 1;
        } else if rest.starts_with("dddd") {
            out.push_str(wd_long);
            i += 4;
        } else if rest.starts_with("ddd") {
            out.push_str(wd_short);
            i += 3;
        } else if rest.starts_with("dd") {
            out.push_str(&format!("{:02}", now.day()));
            i += 2;
        } else if rest.starts_with('d') {
            out.push_str(&format!("{}", now.day()));
            i += 1;
        } else if rest.starts_with("HH") {
            out.push_str(&format!("{:02}", now.hour()));
            i += 2;
        } else if rest.starts_with('H') {
            out.push_str(&format!("{}", now.hour()));
            i += 1;
        } else if rest.starts_with("hh") {
            out.push_str(&format!("{:02}", h12));
            i += 2;
        } else if rest.starts_with('h') {
            out.push_str(&format!("{}", h12));
            i += 1;
        } else if rest.starts_with("mm") {
            out.push_str(&format!("{:02}", now.minute()));
            i += 2;
        } else if rest.starts_with('m') {
            out.push_str(&format!("{}", now.minute()));
            i += 1;
        } else if rest.starts_with("ss") {
            out.push_str(&format!("{:02}", now.second()));
            i += 2;
        } else if rest.starts_with('s') {
            out.push_str(&format!("{}", now.second()));
            i += 1;
        } else if rest.starts_with("ww") {
            out.push_str(&format!("{:02}", now.iso_week().week()));
            i += 2;
        } else if rest.starts_with("AP") || rest.starts_with("ap") {
            out.push_str(if pm { "下午" } else { "上午" });
            i += 2;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

pub struct ClockLines {
    pub date: String,
    pub clock: String,
}

pub fn clock_lines(
    settings: &ClockSettings,
    active: Option<&str>,
    now: chrono::DateTime<Local>,
) -> ClockLines {
    let (date, time) = bar_formats(&settings.format);
    let chinese = chinese_calendar_date(now.year(), now.month(), now.day());
    let tooltip = format!(
        "左键打开日历 · 右键切换日期格式\n{}年{}月{}日\n{}",
        now.year(), now.month(), now.day(), chinese.full_label
    );
    let line = |module, format, tooltip| {
        let classes: &[&str] = if active == Some(module) { &["active"] } else { &[] };
        make_bar_line(&format_qt_datetime(now, format), tooltip, classes, None)
    };
    ClockLines {
        date: line("date", date, &tooltip),
        clock: line("clock", time, "左键打开世界时钟 · 右键切换时间格式 · 中键设置时区"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sxtwl_computes_chinese_new_year_and_solar_term() {
        // 2026-02-17 is Lunar New Year (正月初一)
        let cny = chinese_calendar_date(2026, 2, 17);
        assert_eq!(cny.month, 1);
        assert_eq!(cny.day, 1);
        assert_eq!(cny.lunar_label, "正月");

        // 2026-04-05 is Qingming (清明)
        let qm = chinese_calendar_date(2026, 4, 5);
        assert_eq!(qm.solar_term, "清明");
    }

    #[test]
    fn month_grid_produces_six_weeks() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();
        let grid = month_grid(2026, 12, false, today);
        assert_eq!(grid.len(), 6);
        assert!(grid.iter().flat_map(|w| w.days.iter()).any(|c| c.is_today));
    }

    #[test]
    fn formats_qt_date_strings() {
        use chrono::TimeZone;
        let dt = Local.with_ymd_and_hms(2026, 12, 16, 3, 45, 9).unwrap();
        assert_eq!(format_qt_datetime(dt, "yyyy-MM-dd HH:mm"), "2026-12-16 03:45");
        assert_eq!(format_qt_datetime(dt, "d MMMM 'W'ww yyyy"), "16 十二月 W51 2026");
        assert_eq!(format_qt_datetime(dt, "ddd HH:mm:ss"), "周三 03:45:09");
    }
}
