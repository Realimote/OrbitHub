//! A picker owns one immutable source snapshot. Filtering and paging only
//! change the visible indices, never the identity of a checked row.
use crate::{bookmarks::Bookmark, config::EditError, editor, launch, search};
use data_logic::config::{schema::normalize_path_key, CategoryId, Item};
use std::collections::{BTreeSet, HashSet};

pub enum Choice {
    App(search::App),
    Site(Bookmark),
    Folder { name: String, path: String },
}

impl Choice {
    pub fn folder(path: String) -> Self {
        let name = path
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .filter(|s| !s.is_empty() && !s.ends_with(':'))
            .unwrap_or(&path)
            .to_owned();
        Self::Folder { name, path }
    }

    pub fn fields(&self) -> (&str, &str) {
        match self {
            Self::App(app) => (&app.name, &app.launch),
            Self::Site(site) => (&site.name, &site.url),
            Self::Folder { name, path } => (name, path),
        }
    }

    fn draft(&self) -> Option<Item> {
        match self {
            Self::App(app) => Some(app.draft()),
            Self::Site(site) => site.draft(),
            Self::Folder { name, path } => {
                let mut item = editor::new_item(CategoryId::Files)?;
                if let Item::Folder {
                    name: n, path: p, ..
                } = &mut item
                {
                    n.clone_from(name);
                    p.clone_from(path);
                }
                Some(item)
            }
        }
    }
}

fn key(item: &Item) -> Option<String> {
    match item {
        Item::Url { url, .. } => launch::web_url(url.trim())
            .ok()
            .or_else(|| item.target_key()),
        _ => item.target_key(),
    }
}

#[derive(Default)]
pub struct Candidates {
    rows: Vec<Choice>,
    pub matches: Vec<usize>,
    selected: BTreeSet<usize>,
    pub skipped: usize,
}

impl Candidates {
    pub fn new(mut rows: Vec<Choice>, existing: &[Item]) -> Self {
        let mut seen: HashSet<_> = existing.iter().filter_map(key).collect();
        let count = rows.len();
        rows.retain(|row| match row {
            Choice::Site(site) => seen.insert(site.url.clone()),
            Choice::Folder { path, .. } => seen.insert(normalize_path_key(path)),
            Choice::App(app) => {
                let launch = normalize_path_key(&app.launch);
                let resolved = normalize_path_key(&app.resolved);
                if seen.contains(&launch) || seen.contains(&resolved) {
                    return false;
                }
                seen.insert(launch);
                seen.insert(resolved);
                true
            }
        });
        Self {
            matches: (0..rows.len()).collect(),
            skipped: count - rows.len(),
            rows,
            ..Self::default()
        }
    }

    pub fn filter(&mut self, query: &str) {
        let query = query.trim().to_lowercase();
        self.matches.clear();
        self.matches
            .extend(self.rows.iter().enumerate().filter_map(|(i, choice)| {
                let (name, target) = choice.fields();
                (query.is_empty()
                    || name.to_lowercase().contains(&query)
                    || target.to_lowercase().contains(&query))
                .then_some(i)
            }));
    }

    pub fn row(&self, i: usize) -> &Choice {
        &self.rows[i]
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    pub fn count(&self) -> usize {
        self.selected.len()
    }
    pub fn checked(&self, i: usize) -> bool {
        self.selected.contains(&i)
    }
    pub fn toggle(&mut self, i: usize) {
        if i < self.rows.len() && !self.selected.insert(i) {
            self.selected.remove(&i);
        }
    }

    pub fn drafts(&self) -> Vec<Item> {
        self.selected
            .iter()
            .filter_map(|&i| self.rows[i].draft())
            .collect()
    }
}

/// Recheck the latest on-disk category, including disabled items. Never
/// replace an existing shortcut if another edit landed while picking.
pub fn append(
    category: CategoryId,
    items: &mut Vec<Item>,
    drafts: &[Item],
) -> Result<(), EditError> {
    let mut seen: HashSet<_> = items.iter().filter_map(key).collect();
    let mut additions = Vec::new();
    for draft in drafts {
        if !matches!(
            (category, draft),
            (CategoryId::Files, Item::Folder { .. })
                | (CategoryId::Websites, Item::Url { .. })
                | (CategoryId::Applications, Item::App { .. })
        ) {
            return Err(EditError::Unavailable);
        }
        if seen.insert(key(draft).ok_or(EditError::Unavailable)?) {
            additions.push(draft.clone());
        }
    }
    items.extend(additions);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{Action, Change};
    use data_logic::config::Config;
    use std::sync::Arc;

    fn site(url: &str) -> Choice {
        Choice::Site(Bookmark {
            name: "Same title".into(),
            url: url.into(),
        })
    }

    #[test]
    fn firefox_selection_survives_filtering_paging_and_repeated_toggles() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bookmarks.html");
        let mut html = String::from("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n");
        for i in 0..11 {
            html.push_str(&format!(
                "<DT><A HREF=\"https://example.org/{i}\">页面{i}</A>\n"
            ));
        }
        html.push_str("<DT><A HREF=\"https://EXAMPLE.org/9\">重复</A>");
        std::fs::write(&path, html).unwrap();
        let rows = crate::bookmarks::read_html(&path)
            .unwrap()
            .into_iter()
            .map(Choice::Site)
            .collect();
        let mut list = Candidates::new(rows, &[]);
        assert_eq!(list.matches.len(), 11);
        assert_eq!(list.count(), 0);
        // The parser sorts by title, so 页面10 precedes 页面2.
        let ninth = list
            .matches
            .iter()
            .position(|&i| list.row(i).fields().0 == "页面9")
            .unwrap();
        assert!(ninth >= 8);
        list.toggle(list.matches[ninth]);
        list.filter("页面0");
        assert_eq!(list.matches.len(), 1);
        list.toggle(list.matches[0]);
        list.filter("org/9");
        let other = list.matches[0];
        assert!(list.checked(other));
        list.toggle(other);
        assert_eq!(list.count(), 1);
        list.toggle(other);
        list.filter("nothing");
        assert!(list.matches.is_empty());
        let items = list.drafts();
        assert_eq!(items.len(), 2);
        assert_ne!(items[0].id(), items[1].id());
        assert_eq!(items[0].name(), Some("页面0"));
        assert_eq!(items[1].name(), Some("页面9"));
    }

    #[test]
    fn import_rechecks_current_targets_and_is_idempotent() {
        let mut cfg = Config::default_with_categories();
        let cat = CategoryId::Websites;
        let change = Change {
            base: Arc::new(cfg.clone()),
            category: cat,
            action: Action::Import(
                [
                    "https://example.org/",
                    "https://example.org/A",
                    "https://example.org/A",
                    "https://example.org/a",
                ]
                .map(|url| site(url).draft().unwrap())
                .into(),
            ),
        };
        let mut old = site("https://EXAMPLE.org:443").draft().unwrap();
        if let Item::Url { enabled, .. } = &mut old {
            *enabled = false;
        }
        cfg.categories[cat as usize].items.push(old.clone());
        change.apply(&mut cfg, false).unwrap();
        let saved = cfg.clone();
        change.apply(&mut cfg, true).unwrap();
        assert_eq!(saved, cfg);
        let items = &cfg.categories[cat as usize].items;
        assert_eq!(items.len(), 3);
        assert_eq!(items[0], old);
        assert!(Candidates::new(vec![site("https://example.org/")], items).is_empty());
    }

    #[test]
    fn folder_selection_normalizes_windows_paths_and_rejects_mixed_batches() {
        let mut list = Candidates::new(
            [r"C:\Docs", "c:/DOCS/", r"D:\Docs", r"E:\"]
                .map(|path| Choice::folder(path.into()))
                .into(),
            &[],
        );
        assert_eq!(list.skipped, 1);
        assert_eq!(list.row(2).fields().0, r"E:\");
        list.toggle(0);
        list.toggle(1);
        let mut items = Vec::new();
        let mut drafts = list.drafts();
        append(CategoryId::Files, &mut items, &drafts).unwrap();
        assert_eq!(items.len(), 2);
        assert!(Candidates::new(vec![Choice::folder("c:/docs".into())], &items).is_empty());
        drafts.push(site("https://example.org/").draft().unwrap());
        let mut empty = Vec::new();
        assert!(append(CategoryId::Files, &mut empty, &drafts).is_err());
        assert!(empty.is_empty());
    }

    #[test]
    fn validation_failure_keeps_the_whole_batch_off_disk_until_retry(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use crate::config::{startup, Watch};
        use data_logic::config::ConfigPaths;
        let dir = tempfile::tempdir()?;
        let paths = ConfigPaths::from_config_file(dir.path().join("config.json"));
        let (initial, _) = startup(&paths)?;
        let before = std::fs::read(&paths.config_file)?;
        let mut watch = Watch::default();
        let mut drafts =
            [r"C:\Users", "relative"].map(|path| Choice::folder(path.to_owned()).draft().unwrap());
        let mut save = |drafts: &[Item]| {
            let patch = Change {
                base: Arc::new(initial.clone()),
                category: CategoryId::Files,
                action: Action::Import(drafts.to_vec()),
            };
            watch.update(&paths, &initial, false, |cfg| patch.apply(cfg, false))
        };
        assert!(matches!(save(&drafts), Err(EditError::Save(_))));
        assert_eq!(std::fs::read(&paths.config_file)?, before);
        drafts[1] = Choice::folder("D:/Projects".into()).draft().unwrap();
        save(&drafts)?;
        save(&drafts)?;
        let (loaded, _) = startup(&paths)?;
        assert!(loaded.categories[CategoryId::Files as usize]
            .items
            .ends_with(&drafts));
        assert_eq!(
            loaded.categories[CategoryId::Files as usize].items.len(),
            initial.categories[CategoryId::Files as usize].items.len() + 2
        );
        Ok(())
    }

    #[test]
    fn app_picker_skips_saved_executables_shortcuts_and_aumids() {
        let app = |launch: &str, resolved: &str| {
            Choice::App(search::App {
                name: "Editor".into(),
                launch: launch.into(),
                resolved: resolved.into(),
                packaged: launch.contains('!'),
            })
        };
        let saved = [
            app("c:/a.exe", "c:/a.exe"),
            app("c:/b.lnk", "c:/b.exe"),
            app("Package!App", "Package!App"),
        ]
        .map(|row| row.draft().unwrap());
        let rows = vec![
            app("c:/shortcut.lnk", r"C:\A.EXE"),
            app("C:/B.lnk", "c:/b.exe"),
            app("package!app", "package!app"),
            app("c:/c.lnk", "c:/c.exe"),
        ];
        let list = Candidates::new(rows, &saved);
        assert_eq!(list.skipped, 3);
        assert_eq!(list.row(0).fields().1, "c:/c.lnk");
    }
}
