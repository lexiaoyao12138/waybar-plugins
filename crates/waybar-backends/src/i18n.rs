use std::collections::HashMap;
use std::env;
use std::sync::OnceLock;

const EN_JSON: &str = include_str!("../../../omarchy-source/default/i18n/en/shell.json");
const ZH_CN_JSON: &str = include_str!("../../../omarchy-source/default/i18n/zh-CN/shell.json");

struct I18nStore {
    is_zh: bool,
    en: HashMap<String, String>,
    zh: HashMap<String, String>,
}

static STORE: OnceLock<I18nStore> = OnceLock::new();

fn flatten_json(prefix: &str, val: &serde_json::Value, out: &mut HashMap<String, String>) {
    match val {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                let key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten_json(&key, v, out);
            }
        }
        serde_json::Value::String(s) => {
            out.insert(prefix.to_string(), s.clone());
        }
        _ => {}
    }
}

fn store() -> &'static I18nStore {
    STORE.get_or_init(|| {
        let lang = env::var("LC_ALL")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| env::var("LC_MESSAGES").ok().filter(|s| !s.is_empty()))
            .or_else(|| env::var("LANG").ok())
            .unwrap_or_default()
            .to_lowercase();
        let is_zh = lang.starts_with("zh");

        let mut en = HashMap::new();
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(EN_JSON) {
            flatten_json("", &v, &mut en);
        }
        let mut zh = HashMap::new();
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(ZH_CN_JSON) {
            flatten_json("", &v, &mut zh);
        }
        I18nStore { is_zh, en, zh }
    })
}

pub fn is_zh() -> bool {
    store().is_zh
}

pub fn t(key: &str) -> &str {
    let s = store();
    if s.is_zh {
        if let Some(v) = s.zh.get(key) {
            return v.as_str();
        }
    }
    if let Some(v) = s.en.get(key) {
        return v.as_str();
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_embedded_translations() {
        let s = store();
        assert!(!s.en.is_empty());
        assert!(!s.zh.is_empty());
        assert_ne!(t("audio.mute"), "audio.mute");
    }
}
