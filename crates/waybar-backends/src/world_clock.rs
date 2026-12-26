use std::sync::LazyLock;

use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use chrono_tz::{Africa, America, Asia, Australia, Europe, Pacific, TZ_VARIANTS, Tz};

const DEFAULTS: [(Tz, &str); 2] = [
    (America::Los_Angeles, "太平洋时间"),
    (Asia::Shanghai, "北京时间"),
];

const CITIES: &[(Tz, &str)] = &[
    (Asia::Tokyo, "东京"),
    (Europe::London, "伦敦"),
    (America::New_York, "纽约"),
    (Asia::Singapore, "新加坡"),
    (Europe::Paris, "巴黎"),
    (Australia::Sydney, "悉尼"),
    (Tz::UTC, "协调世界时"),
    (Asia::Hong_Kong, "香港"),
    (Asia::Taipei, "台北"),
    (Asia::Seoul, "首尔"),
    (Asia::Dubai, "迪拜"),
    (Asia::Bangkok, "曼谷"),
    (Asia::Kolkata, "加尔各答"),
    (Asia::Kuala_Lumpur, "吉隆坡"),
    (Asia::Jakarta, "雅加达"),
    (Asia::Manila, "马尼拉"),
    (Asia::Kathmandu, "加德满都"),
    (Asia::Ho_Chi_Minh, "胡志明市"),
    (Europe::Berlin, "柏林"),
    (Europe::Amsterdam, "阿姆斯特丹"),
    (Europe::Zurich, "苏黎世"),
    (Europe::Rome, "罗马"),
    (Europe::Madrid, "马德里"),
    (Europe::Lisbon, "里斯本"),
    (Europe::Dublin, "都柏林"),
    (Europe::Moscow, "莫斯科"),
    (Europe::Stockholm, "斯德哥尔摩"),
    (Europe::Helsinki, "赫尔辛基"),
    (Europe::Istanbul, "伊斯坦布尔"),
    (America::Chicago, "芝加哥"),
    (America::Denver, "丹佛"),
    (America::Phoenix, "菲尼克斯"),
    (America::Vancouver, "温哥华"),
    (America::Toronto, "多伦多"),
    (America::Mexico_City, "墨西哥城"),
    (America::Sao_Paulo, "圣保罗"),
    (Pacific::Honolulu, "檀香山"),
    (Pacific::Auckland, "奥克兰"),
    (Australia::Melbourne, "墨尔本"),
    (Australia::Perth, "珀斯"),
    (Africa::Cairo, "开罗"),
    (Africa::Johannesburg, "约翰内斯堡"),
];

pub struct Zone {
    tz: Tz,
    pub label: String,
    search: String,
}

fn normalized(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

impl Zone {
    fn new(tz: Tz, label: String) -> Self {
        let search = normalized(&format!("{label}{}", tz.name()));
        Self { tz, label, search }
    }

    pub fn id(&self) -> &'static str {
        self.tz.name()
    }

    pub fn at(&self, utc: DateTime<Utc>) -> DateTime<FixedOffset> {
        utc.with_timezone(&self.tz).fixed_offset()
    }

    pub fn pinned(&self) -> bool {
        DEFAULTS.iter().any(|&(tz, _)| self.tz == tz)
    }
}

static ZONES: LazyLock<Vec<Zone>> = LazyLock::new(|| {
    let mut zones: Vec<_> = DEFAULTS
        .iter()
        .chain(CITIES)
        .map(|&(tz, label)| Zone::new(tz, label.to_owned()))
        .collect();
    let others = TZ_VARIANTS.iter().copied().filter(|tz| {
        matches!(
            tz.name().split('/').next(),
            Some(
                "Africa"
                    | "America"
                    | "Antarctica"
                    | "Arctic"
                    | "Asia"
                    | "Atlantic"
                    | "Australia"
                    | "Europe"
                    | "Indian"
                    | "Pacific"
            )
        ) && !DEFAULTS.iter().chain(CITIES).any(|(city, _)| city == tz)
    });
    for tz in others {
        let label = tz.name().rsplit('/').next().unwrap().replace('_', " ");
        zones.push(Zone::new(tz, label));
    }
    zones
});

pub fn selected_zones(extra: &[String]) -> Vec<&'static Zone> {
    let mut zones: Vec<_> = ZONES[..DEFAULTS.len()].iter().collect();
    for id in extra {
        if zones.iter().any(|zone| zone.id() == id) {
            continue;
        }
        if let Some(zone) = ZONES.iter().find(|zone| zone.id() == id) {
            zones.push(zone);
        }
    }
    zones
}

pub fn available_zones(extra: &[String], query: &str) -> Vec<&'static Zone> {
    let keyword = normalized(query);
    ZONES[DEFAULTS.len()..]
        .iter()
        .filter(|zone| zone.search.contains(&keyword))
        .filter(|zone| !extra.iter().any(|id| id == zone.id()))
        .collect()
}

pub fn day_label(date: NaiveDate, local: NaiveDate) -> &'static str {
    match (date - local).num_days() {
        -2 => "前天",
        -1 => "昨天",
        0 => "今天",
        1 => "明天",
        _ => "后天",
    }
}
