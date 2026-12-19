use data_logic::config::{Category, Language};
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        LazyLock,
    },
};

type Catalog = BTreeMap<String, String>;
static EN: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("i18n/en-US.json")).expect("embedded English catalog")
});
static ZH: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("i18n/zh-CN.json")).expect("embedded Chinese catalog")
});
static CHINESE: AtomicBool = AtomicBool::new(false);

fn chinese(language: Language, system: bool) -> bool {
    match language {
        Language::ZhCn => true,
        Language::EnUs => false,
        Language::System => system,
    }
}
pub fn select(language: Language, system: bool) {
    CHINESE.store(chinese(language, system), Ordering::Relaxed);
}

pub fn label(key: &'static str) -> &'static str {
    let catalog = if CHINESE.load(Ordering::Relaxed) {
        &ZH
    } else {
        &EN
    };
    catalog
        .get(key)
        .or_else(|| EN.get(key))
        .map_or(key, String::as_str)
}

pub fn category(c: &Category) -> &str {
    c.name.as_deref().unwrap_or_else(|| label(c.id.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use data_logic::config::CategoryId;
    #[test]
    fn catalogs_cover_fixed_categories_and_preserve_renames() {
        assert!(EN.keys().eq(ZH.keys()));
        assert!(EN.values().chain(ZH.values()).all(|v| !v.is_empty()));
        for id in CategoryId::ALL {
            let mut c = Category::default_with(id);
            assert_eq!(category(&c), EN[id.as_str()]);
            assert_eq!(category(&c), ZH[id.as_str()]);
            c.name = Some("资料".into());
            assert_eq!(category(&c), "资料");
        }
        assert!(chinese(Language::System, true));
        assert!(!chinese(Language::EnUs, true));
        assert!(chinese(Language::ZhCn, false));
    }
}
