//! Embedded catalogs for the new probe controls. No session files.
use std::{collections::BTreeMap, sync::LazyLock};

type Catalog = BTreeMap<String, String>;
const ZH: &str = include_str!("i18n/zh-CN.json");
const EN: &str = include_str!("i18n/en-US.json");
static LABELS: LazyLock<Catalog> = LazyLock::new(|| {
    let json = if std::env::var("ORBIT_PROBE_LANG").as_deref() == Ok("en-US") {
        EN
    } else {
        ZH
    };
    let mut labels: Catalog =
        serde_json::from_str(include_str!("../../../../src/i18n/en-US.json")).unwrap_or_default();
    labels.extend(serde_json::from_str::<Catalog>(json).unwrap_or_default());
    labels
});

pub fn label(key: &'static str) -> &'static str {
    LABELS.get(key).map_or(key, String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_catalogs_match_and_cover_controls() {
        let zh: Catalog = serde_json::from_str(ZH).unwrap();
        let en: Catalog = serde_json::from_str(EN).unwrap();
        assert!(zh.keys().eq(en.keys()));
        assert!(zh.values().chain(en.values()).all(|s| !s.is_empty()));
        for part in include_str!("ui/settings.rs").split("label(\"").skip(1) {
            let key = part.split('"').next().unwrap();
            assert!(zh.contains_key(key), "{key}");
            assert!(!label(key).is_empty());
        }
    }
}
