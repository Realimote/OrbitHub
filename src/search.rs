//! Pure result construction. Rows carry typed identities, never shell command lines.
use crate::{labels::label, launch};
use data_logic::{
    config::{CategoryId, Config, Item, SearchEngine},
    ranking::{self, PinyinConverter, ResultGroup as Group},
};
use pinyin::ToPinyin;
use provider_logic::probe_cache::Provider;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub name: String,
    /// Keep the .lnk for activation even when its resolved target wins deduplication.
    pub launch: String,
    pub resolved: String,
    pub packaged: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Saved(CategoryId, String),
    Indexed { packaged: bool },
    File(Provider, bool),
    Explorer,
    Web,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub group: Group,
    pub title: String,
    pub target: Target,
    pub value: String,
    pub admin: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Open,
    Parent,
    Elevate,
    Copy,
}

impl Row {
    pub fn supports(&self, action: Action) -> bool {
        let path_app = self.group == Group::Apps
            && !matches!(self.target, Target::Indexed { packaged: true })
            && self.value.contains(['\\', '/']);
        match action {
            Action::Open => true,
            Action::Elevate => path_app,
            Action::Parent => path_app || matches!(self.target, Target::File(..)),
            Action::Copy => !matches!(self.target, Target::Explorer),
        }
    }
}

struct Initials;
impl PinyinConverter for Initials {
    fn initials(&self, value: &str) -> String {
        value
            .chars()
            .map(|c| {
                c.to_pinyin()
                    .and_then(|p| p.first_letter().chars().next())
                    .unwrap_or(c)
            })
            .collect()
    }
}

fn key(s: &str) -> String {
    s.trim().replace('/', "\\").to_lowercase()
}

pub fn include_app(name: &str, exclude_uninstall: bool) -> bool {
    let name = name.trim().to_lowercase();
    !name.is_empty()
        && !matches!(name.as_str(), "help" | "readme" | "帮助" | "自述文件")
        && !(exclude_uninstall && (name.contains("uninstall") || name.contains("卸载")))
}

/// Keep the first launch route in catalog order (user shortcut before machine
/// shortcut and App Paths). Filtering happens after deduplication.
pub fn choices(apps: &[App], exclude_uninstall: bool) -> Vec<App> {
    let mut seen = HashSet::new();
    let mut options: Vec<_> = apps
        .iter()
        .filter(|app| include_app(&app.name, exclude_uninstall) && seen.insert(key(&app.resolved)))
        .cloned()
        .collect();
    options.sort_by_cached_key(|app| app.name.to_lowercase());
    options
}

impl App {
    pub fn draft(&self) -> Item {
        let mut item =
            crate::editor::new_item(CategoryId::Applications).expect("fixed application category");
        if let Item::App {
            name,
            target,
            aumid,
            origin,
            ..
        } = &mut item
        {
            name.clone_from(&self.name);
            *origin = data_logic::config::AppOrigin::Imported;
            if self.packaged {
                *aumid = Some(self.launch.clone());
            } else {
                *target = Some(self.launch.clone());
            }
        }
        item
    }
}

pub fn engine_key(engine: SearchEngine) -> &'static str {
    match engine {
        SearchEngine::Bing => "bing",
        SearchEngine::Google => "google",
        SearchEngine::DuckDuckGo => "duckduckgo",
        SearchEngine::Baidu => "baidu",
    }
}

fn web(query: &str, engine: SearchEngine) -> Row {
    let direct = launch::web_url(query).ok();
    let title = if direct.is_some() {
        label("openUrl").to_owned()
    } else {
        format!("{} · {}", label("webSearch"), label(engine_key(engine)))
    };
    let value = direct.unwrap_or_else(|| {
        let base = match engine {
            SearchEngine::Bing => "https://www.bing.com/search?q=",
            SearchEngine::Google => "https://www.google.com/search?q=",
            SearchEngine::DuckDuckGo => "https://duckduckgo.com/?q=",
            SearchEngine::Baidu => "https://www.baidu.com/s?wd=",
        };
        format!(
            "{base}{}",
            url::form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>()
        )
    });
    Row {
        group: Group::Web,
        title,
        target: Target::Web,
        value,
        admin: false,
    }
}

pub fn local(query: &str, config: &Config, apps: &[App]) -> Vec<Row> {
    let query = query.trim();
    if query.is_empty() {
        return vec![];
    }
    let search = &config.settings.search;
    let aliases: HashMap<_, _> = apps
        .iter()
        .map(|a| (key(&a.launch), key(&a.resolved)))
        .collect();
    let mut seen = HashSet::new();
    let mut matches = vec![];
    let mut add = |row: Row, identity: String, keywords: &[String], indexed: bool| {
        if let Some(tier) = ranking::classify(&row.title, keywords, query, &Initials) {
            if !seen.insert((row.group, identity)) {
                return;
            }
            matches.push(((row.group, tier, indexed, row.title.chars().count()), row));
        }
    };
    for category in &config.categories {
        for item in category.items.iter().filter(launch::visible) {
            let (group, value) = match (category.id, item) {
                (CategoryId::Applications, Item::App { target, aumid, .. }) => (
                    Group::Apps,
                    target
                        .as_deref()
                        .filter(|t| !t.is_empty())
                        .or(aumid.as_deref())
                        .unwrap_or_default(),
                ),
                (CategoryId::Websites, Item::Url { url, .. }) => (Group::Websites, url.as_str()),
                _ => continue,
            };
            let identity = if group == Group::Websites {
                value.to_owned()
            } else {
                let normalized = key(value);
                aliases.get(&normalized).cloned().unwrap_or(normalized)
            };
            add(
                Row {
                    group,
                    title: item.name().unwrap_or_default().into(),
                    value: value.into(),
                    target: Target::Saved(category.id, item.id().unwrap_or_default().into()),
                    admin: launch::admin(item),
                },
                identity,
                item.keywords(),
                false,
            );
        }
    }
    for app in apps {
        if include_app(&app.name, search.exclude_uninstall) {
            add(
                Row {
                    group: Group::Apps,
                    title: app.name.clone(),
                    value: app.launch.clone(),
                    target: Target::Indexed {
                        packaged: app.packaged,
                    },
                    admin: false,
                },
                key(&app.resolved),
                &[],
                true,
            );
        }
    }
    matches.sort_by(|(a, l), (b, r)| a.cmp(b).then_with(|| l.title.cmp(&r.title)));
    let mut rows = Vec::new();
    for (group, limit) in [
        (Group::Apps, search.limits.apps.min(8)),
        (Group::Websites, search.limits.websites.min(4)),
    ] {
        rows.extend(
            matches
                .iter()
                .filter(|(_, r)| r.group == group)
                .take(limit as usize)
                .map(|(_, r)| r.clone()),
        );
    }
    rows.push(web(query, search.engine));
    rows
}

pub fn files(
    query: &str,
    provider: Option<(Provider, Vec<(String, bool)>)>,
    limit: u8,
) -> Vec<Row> {
    if query.trim().is_empty() {
        return vec![];
    }
    let Some((source, paths)) = provider else {
        return vec![Row {
            group: Group::Files,
            title: label("explorerSearch").into(),
            value: query.into(),
            target: Target::Explorer,
            admin: false,
        }];
    };
    let mut seen = HashSet::new();
    paths
        .into_iter()
        .filter_map(|(path, folder)| {
            let value = launch::literal_path(&path).ok()?;
            if !seen.insert(key(&value)) {
                return None;
            }
            let title = value
                .rsplit('\\')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(&value)
                .to_owned();
            Some(Row {
                group: Group::Files,
                title,
                value,
                target: Target::File(source, folder),
                admin: false,
            })
        })
        .take(limit.min(8) as usize)
        .collect()
}

/// An empty search keeps text focus while navigating the six category chips.
#[derive(Default)]
pub struct Categories(pub Option<usize>);

impl Categories {
    pub fn navigate(&mut self, key: &str, control: bool, shift: bool) -> bool {
        let forward = match (control, shift, key) {
            (false, false, "right" | "down" | "tab") => true,
            (false, false, "left" | "up") | (false, true, "tab") => false,
            _ => return false,
        };
        self.0 = crate::ring::step(self.0, 6, forward);
        true
    }
}

#[derive(Default)]
pub struct Results {
    pub generation: u64,
    pub rows: Vec<Row>,
    pub selected: usize,
    chosen: bool,
}
impl Results {
    pub fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.rows.clear();
        self.selected = 0;
        self.chosen = false;
    }
    pub fn merge(&mut self, generation: u64, rows: Vec<Row>) {
        if generation != self.generation {
            return;
        }
        let previous = self
            .chosen
            .then(|| self.rows.get(self.selected).cloned())
            .flatten();
        self.rows.extend(rows);
        self.rows.sort_by_key(|r| r.group);
        self.selected = previous
            .and_then(|old| self.rows.iter().position(|r| r == &old))
            .unwrap_or_default();
    }
    /// Never default to sending a local query to the browser, even while files are pending.
    pub fn active(&self) -> Option<&Row> {
        self.rows
            .get(self.selected)
            .filter(|row| self.chosen || row.target != Target::Web)
    }
    pub fn matches_action(&self, generation: u64, row: &Row) -> bool {
        self.generation == generation && self.active() == Some(row)
    }
    pub fn select(&mut self, index: usize) {
        if index < self.rows.len() {
            self.selected = index;
            self.chosen = true;
        }
    }
    pub fn step(&mut self, forward: bool, group: bool) {
        let n = self.rows.len();
        if n == 0 {
            return;
        }
        let from = self.selected;
        let mut i = from;
        loop {
            i = if forward {
                (i + 1) % n
            } else {
                (i + n - 1) % n
            };
            if !group || i == from || self.rows[i].group != self.rows[from].group {
                break;
            }
        }
        if group {
            while i > 0 && self.rows[i - 1].group == self.rows[i].group {
                i -= 1;
            }
        }
        self.select(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(name: &str, n: usize) -> App {
        App {
            name: name.into(),
            launch: format!(r"C:\menu\{n}.lnk"),
            resolved: format!(r"C:\Apps\{n}.exe"),
            packaged: false,
        }
    }
    #[test]
    fn import_preserves_shortcuts_and_packaged_ids_and_never_runs_as_admin() {
        let link = app("Paint", 1);
        let mut exe = link.clone();
        exe.launch = exe.resolved.to_lowercase();
        exe.resolved = exe.launch.clone();
        let store = App {
            name: "Calc".into(),
            launch: "Family!Calc".into(),
            resolved: "Family!Calc".into(),
            packaged: true,
        };
        let apps = [link.clone(), exe, store.clone(), app("卸载", 2)];
        assert_eq!(choices(&apps, true), [store.clone(), link.clone()]);
        assert_eq!(choices(&apps, false).len(), 3);
        for app in [link, store] {
            let draft = app.draft();
            assert_ne!(draft.id(), app.draft().id());
            let Item::App {
                target,
                aumid,
                origin,
                run_as_admin,
                ..
            } = draft
            else {
                panic!()
            };
            assert_eq!(origin, data_logic::config::AppOrigin::Imported);
            assert!(!run_as_admin);
            assert_eq!(target.as_ref(), (!app.packaged).then_some(&app.launch));
            assert_eq!(aumid.as_ref(), app.packaged.then_some(&app.launch));
        }
    }
    #[test]
    fn local_priority_caps_initials_and_privacy() {
        let mut c = Config::default_with_categories();
        let mut entry = crate::editor::new_item(CategoryId::Applications).unwrap();
        if let Item::App {
            name,
            target,
            keywords,
            ..
        } = &mut entry
        {
            *name = "雷神模拟器".into();
            *target = Some(r"c:\apps\0.EXE".into());
            keywords.push("emu".into());
        }
        c.categories[2].items.push(entry);
        let mut apps = vec![app("Emulator", 0), app("Uninstall emu", 1)];
        assert_eq!(local("lsmnq", &c, &apps)[0].title, "雷神模拟器");
        let rows = local("emu", &c, &apps);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].target, Target::Web);
        assert!(local(" ", &c, &apps).is_empty());
        apps.extend((2..18).map(|i| app("emu", i)));
        assert_eq!(local("emu", &c, &apps).len(), 9);
        assert!(!include_app("软件卸载", true));
        assert!(include_app("软件卸载", false));
    }
    #[test]
    fn web_is_an_encoded_action_and_never_a_custom_scheme() {
        for engine in [
            SearchEngine::Bing,
            SearchEngine::Baidu,
            SearchEngine::Google,
            SearchEngine::DuckDuckGo,
        ] {
            let q = "file:///C:/x & 中文#";
            let url = url::Url::parse(&web(q, engine).value).unwrap();
            assert_eq!(url.scheme(), "https");
            assert_eq!(url.query_pairs().collect::<Vec<_>>().len(), 1);
            assert_eq!(url.query_pairs().next().unwrap().1, q);
            assert_eq!(
                web("https://example.org/x", engine).value,
                "https://example.org/x"
            );
        }
    }
    #[test]
    fn late_batches_keep_explicit_selection_and_stale_queries_are_discarded() {
        let mut r = Results::default();
        r.merge(0, local("emu", &Config::default(), &[app("emu", 1)]));
        r.step(true, true);
        r.merge(0, files("emu", None, 8));
        assert_eq!(r.selected, 2);
        assert_eq!(r.rows[1].target, Target::Explorer);
        r.step(false, false);
        assert_eq!(r.selected, 1);
        r.clear();
        r.merge(0, files("stale", None, 8));
        assert!(r.rows.is_empty());
    }
    #[test]
    fn menu_action_requires_the_same_selection_and_query() {
        let mut results = Results::default();
        results.merge(0, local("emu", &Config::default(), &[app("emu", 1)]));
        results.select(1);
        let row = results.active().unwrap().clone();
        results.merge(0, files("emu", None, 8));
        assert!(results.matches_action(0, &row));
        results.select(0);
        assert!(!results.matches_action(0, &row));
        results.clear();
        results.merge(1, vec![row.clone()]);
        results.select(0);
        assert!(!results.matches_action(0, &row));
    }

    #[test]
    fn empty_query_navigation_wraps_without_consuming_text_or_chords() {
        let mut categories = Categories::default();
        for key in ["1", "a", "space", "enter"] {
            assert!(!categories.navigate(key, false, false));
        }
        assert!(!categories.navigate("left", false, true));
        assert!(!categories.navigate("down", true, false));
        assert_eq!(categories.0, None);
        for (key, shift, expected) in [
            ("tab", true, 5),
            ("right", false, 0),
            ("down", false, 1),
            ("up", false, 0),
            ("left", false, 5),
            ("tab", false, 0),
        ] {
            assert!(categories.navigate(key, false, shift));
            assert_eq!(categories.0, Some(expected));
        }
    }

    #[test]
    fn web_requires_deliberate_selection_even_if_it_is_the_only_match() {
        let mut r = Results::default();
        r.merge(0, local("private", &Config::default(), &[]));
        assert!(r.active().is_none());
        r.step(true, false);
        assert_eq!(r.active().unwrap().target, Target::Web);
        r.clear();
        r.merge(1, local("private", &Config::default(), &[]));
        r.merge(1, files("private", None, 8));
        assert_eq!(r.active().unwrap().target, Target::Explorer);
    }
    #[test]
    fn file_rows_are_bounded_validated_and_deduplicated() {
        let input = vec![
            (r"C:\A b".into(), true),
            (r"c:\a B".into(), false),
            ("https://example.com".into(), false),
            (r"C:\..\a".into(), false),
        ];
        let rows = files("a", Some((Provider::Everything, input)), 8);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "A b");
        assert!(!rows[0].supports(Action::Elevate));
        assert!(files("a", Some((Provider::Listary, vec![])), 8).is_empty());
    }
}
