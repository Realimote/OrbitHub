//! Edits address a fixed category and stable item IDs, never a visible row number.
use crate::config::EditError;
use data_logic::config::{AppOrigin, CategoryId, Config, Icon, Item, Shell};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Files,
    Websites,
    Applications,
    Terminal,
    Search,
    Hotkeys,
    Appearance,
    About,
}

impl Section {
    pub fn shortcut(self) -> bool {
        matches!(
            self,
            Self::Files | Self::Websites | Self::Applications | Self::Terminal
        )
    }

    pub fn can_switch(self, target: Self, editing: bool, busy: bool) -> bool {
        self != target && !busy && (!editing || self.shortcut())
    }
}

#[derive(Clone)]
pub struct Change {
    pub base: Arc<Config>,
    pub category: CategoryId,
    pub action: Action,
}

#[derive(Clone)]
pub enum Action {
    Capsule { name: Option<String>, icon: Icon },
    Put(Box<Item>),
    Delete(String),
    AddTerminals,
    Move { id: String, neighbor: String },
}

pub fn new_item(category: CategoryId) -> Option<Item> {
    let id = uuid::Uuid::new_v4().to_string();
    let name = String::new();
    let icon = Icon::auto();
    let keywords = Vec::new();
    let unknown = Default::default();
    Some(match category {
        CategoryId::Files => Item::Folder {
            id,
            name,
            icon,
            keywords,
            enabled: true,
            subtitle: None,
            unknown,
            path: String::new(),
            open_in_new_window: false,
        },
        CategoryId::Websites => Item::Url {
            id,
            name,
            icon,
            keywords,
            enabled: true,
            subtitle: None,
            unknown,
            url: String::new(),
        },
        CategoryId::Applications => Item::App {
            id,
            name,
            icon,
            keywords,
            enabled: true,
            subtitle: None,
            unknown,
            target: None,
            aumid: None,
            args: vec![],
            cwd: None,
            run_as_admin: false,
            origin: AppOrigin::Manual,
        },
        CategoryId::Terminal => Item::Command {
            id,
            name,
            icon,
            keywords,
            enabled: true,
            subtitle: None,
            unknown,
            shell: Shell::Powershell,
            args: vec![],
            cwd: None,
            run_as_admin: false,
        },
        _ => return None,
    })
}

/// Seed new profiles once. Existing profiles opt in, preserving custom and disabled items.
pub fn add_terminals(items: &mut Vec<Item>) {
    for elevated in [false, true] {
        for (kind, key) in [(Shell::Cmd, "cmd"), (Shell::Powershell, "powershell")] {
            if items.iter().any(|item| {
                matches!(item, Item::Command {
                shell, args, cwd: None, run_as_admin, ..
            } if *shell == kind && args.is_empty() && *run_as_admin == elevated)
            }) {
                continue;
            }
            if let Some(mut item) = new_item(CategoryId::Terminal) {
                if let Item::Command {
                    name,
                    shell,
                    run_as_admin,
                    ..
                } = &mut item
                {
                    *name = crate::labels::label(key).to_owned();
                    *shell = kind;
                    *run_as_admin = elevated;
                }
                items.push(item);
            }
        }
    }
}

fn locate(items: &[Item], id: &str) -> Option<usize> {
    items.iter().position(|i| i.id() == Some(id))
}

impl Change {
    pub fn conflicts(&self, config: &Config) -> bool {
        let get = |c: &Config| {
            c.categories
                .iter()
                .position(|entry| entry.id == self.category)
        };
        let (Some(a), Some(b)) = (get(&self.base), get(config)) else {
            return true;
        };
        let old = &self.base.categories[a];
        let now = &config.categories[b];
        let changed = |id: &str| {
            old.items.iter().find(|i| i.id() == Some(id))
                != now.items.iter().find(|i| i.id() == Some(id))
        };
        match &self.action {
            Action::Capsule { .. } => old.name != now.name || old.icon != now.icon,
            Action::Put(item) => item.id().is_none_or(changed),
            Action::Delete(id) => changed(id),
            Action::AddTerminals => false,
            Action::Move { .. } => !old
                .items
                .iter()
                .filter_map(Item::id)
                .eq(now.items.iter().filter_map(Item::id)),
        }
    }

    pub fn duplicate(&self, config: &Config) -> bool {
        let Action::Put(item) = &self.action else {
            return false;
        };
        let Some(key) = item.target_key() else {
            return false;
        };
        config
            .categories
            .iter()
            .flat_map(|c| &c.items)
            .any(|other| other.id() != item.id() && other.target_key().as_ref() == Some(&key))
    }

    pub fn apply(&self, config: &mut Config, overwrite: bool) -> Result<(), EditError> {
        if !overwrite && self.conflicts(config) {
            return Err(EditError::Conflict);
        }
        let cat = config
            .categories
            .iter_mut()
            .find(|c| c.id == self.category)
            .ok_or(EditError::Unavailable)?;
        if let Action::Capsule { name, icon } = &self.action {
            cat.name = name.clone();
            cat.icon = icon.clone();
            return Ok(());
        }
        if matches!(cat.id, CategoryId::Search | CategoryId::Settings) {
            return Err(EditError::Unavailable);
        }
        let items = &mut cat.items;
        match &self.action {
            Action::Put(item) => {
                if item.is_system() {
                    return Err(EditError::Unavailable);
                }
                let id = item.id().ok_or(EditError::Unavailable)?;
                if let Some(i) = locate(items, id) {
                    items[i] = *item.clone();
                } else {
                    items.push(*item.clone());
                }
            }
            Action::AddTerminals if cat.id == CategoryId::Terminal => add_terminals(items),
            Action::AddTerminals => return Err(EditError::Unavailable),
            Action::Delete(id) => {
                if let Some(i) = locate(items, id) {
                    items.remove(i);
                }
            }
            Action::Move { id, neighbor } => {
                let a = locate(items, id).ok_or(EditError::Unavailable)?;
                let b = locate(items, neighbor).ok_or(EditError::Unavailable)?;
                if a == b
                    || items[a.min(b) + 1..a.max(b)]
                        .iter()
                        .any(|item| item.id().is_some())
                {
                    return Err(EditError::Unavailable);
                }
                items.swap(a, b);
            }
            Action::Capsule { .. } => unreachable!(),
        }
        Ok(())
    }
}

/// Edit bindings and their full-screen policy as a single draft.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hotkeys {
    pub bindings: [Option<String>; 4],
    pub win: bool,
    pub search: bool,
    pub game_mode: bool,
    pub games: Vec<String>,
}

impl Hotkeys {
    pub fn read(settings: &data_logic::config::Settings) -> Self {
        Self {
            bindings: data_logic::config::hotkey::Action::ALL
                .map(|a| a.binding(&settings.hotkeys).0.map(str::to_owned)),
            win: settings.takeover.win_tap,
            search: settings.takeover.win_s,
            game_mode: settings.takeover.game_mode,
            games: settings.takeover.game_executables.clone(),
        }
    }

    pub fn apply(&self, config: &mut Config, expected: Option<&Self>) -> Result<(), EditError> {
        let current = Self::read(&config.settings);
        if expected.is_some_and(|old| old != &current && self != &current) {
            return Err(EditError::Conflict);
        }
        let keys = &mut config.settings.hotkeys;
        [
            keys.open_main_fallback,
            keys.open_search_fallback,
            keys.open_settings,
            keys.pause_takeover,
        ] = self.bindings.clone();
        config.settings.takeover.win_tap = self.win;
        config.settings.takeover.win_s = self.search;
        config.settings.takeover.game_mode = self.game_mode;
        config
            .settings
            .takeover
            .game_executables
            .clone_from(&self.games);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::{startup, Watch},
        ring,
    };
    use data_logic::config::{self, ConfigPaths, IssueCode, ValidationContext};
    use std::fs;

    #[test]
    fn only_shortcut_drafts_can_be_cancelled_by_navigation() {
        use Section::*;
        for page in [Files, Websites, Applications, Terminal] {
            assert!(page.can_switch(Appearance, true, false));
            assert!(!page.can_switch(page, true, false));
            assert!(!page.can_switch(General, true, true));
        }
        assert!(Files.can_switch(Websites, true, false));
        for page in [General, Hotkeys] {
            assert!(!page.can_switch(Files, true, false));
            assert!(page.can_switch(Files, false, false));
        }
    }

    fn folder(name: &str) -> Item {
        let mut item = new_item(CategoryId::Files).unwrap();
        if let Item::Folder {
            name: n,
            path,
            unknown,
            ..
        } = &mut item
        {
            *n = name.into();
            *path = format!("C:/Projects/{name}");
            unknown.insert("unrecognized".into(), true.into());
        }
        item
    }
    fn patch(base: &Config, action: Action) -> Change {
        Change {
            base: Arc::new(base.clone()),
            category: CategoryId::Files,
            action,
        }
    }
    #[test]
    fn four_editors_have_stable_unique_ids_and_no_injected_items() {
        let mut ids = std::collections::HashSet::new();
        for (id, kind) in CategoryId::ALL
            .into_iter()
            .zip(["folder", "url", "app", "command"])
        {
            let item = new_item(id).unwrap();
            let uuid = item.id().unwrap();
            assert!(config::is_valid_uuid(uuid));
            assert!(ids.insert(uuid.to_owned()));
            assert_eq!(item.type_name(), kind);
            assert!(item.enabled());
        }
        for id in [CategoryId::Search, CategoryId::Settings] {
            assert!(new_item(id).is_none());
            let mut cfg = Config::default();
            let mut edit = patch(&cfg, Action::Put(Box::new(folder("x"))));
            edit.category = id;
            assert!(edit.apply(&mut cfg, true).is_err());
        }
    }
    #[test]
    fn reorder_skip_groups_disable_delete_and_detect_duplicates() {
        let mut cfg = Config::default();
        let group = Item::Group {
            unknown: Default::default(),
        };
        let a = folder("A");
        let b = folder("B");
        let aid = a.id().unwrap().to_owned();
        let bid = b.id().unwrap().to_owned();
        cfg.categories[0].items = vec![a.clone(), group.clone(), b.clone()];
        let swap = patch(
            &cfg,
            Action::Move {
                id: aid.clone(),
                neighbor: bid.clone(),
            },
        );
        swap.apply(&mut cfg, false).unwrap();
        assert_eq!(cfg.categories[0].items, vec![b, group.clone(), a.clone()]);
        assert!(matches!(
            swap.apply(&mut cfg, false),
            Err(EditError::Conflict)
        ));
        assert!(patch(&cfg, Action::Put(Box::new(folder("a")))).duplicate(&cfg));
        let mut changed = a;
        if let Item::Folder { enabled, name, .. } = &mut changed {
            *enabled = false;
            *name = "New".into();
        }
        let edit = patch(&cfg, Action::Put(Box::new(changed)));
        edit.apply(&mut cfg, false).unwrap();
        assert_eq!(ring::entries(&cfg.categories[0]), vec!["B"]);
        assert_eq!(cfg.categories[0].items[2].id(), Some(aid.as_str()));
        patch(&cfg, Action::Delete(bid))
            .apply(&mut cfg, false)
            .unwrap();
        assert_eq!(cfg.categories[0].items[0], group);
        assert!(ring::entries(&cfg.categories[0]).is_empty());
    }
    #[test]
    fn stale_delete_cannot_remove_external_replacement() {
        let mut cfg = Config::default();
        let old = folder("original");
        let id = old.id().unwrap().to_owned();
        cfg.categories[0].items.push(old);
        let del = patch(&cfg, Action::Delete(id));
        cfg.categories[0].items[0] = folder("new");
        assert!(matches!(
            del.apply(&mut cfg, false),
            Err(EditError::Conflict)
        ));
        del.apply(&mut cfg, true).unwrap();
        assert_eq!(ring::entries(&cfg.categories[0]), vec!["new"]);
    }
    #[test]
    fn capsule_and_entries_survive_external_edits_restart_and_failed_saves(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir()?;
        let paths = ConfigPaths::from_config_file(tmp.path().join("config.json"));
        let (base, _) = startup(&paths)?;
        let mut worker = Watch::default();
        let add = patch(&base, Action::Put(Box::new(folder("文档"))));
        let next = worker.update(&paths, &base, false, |cfg| add.apply(cfg, false))?;
        let rename = patch(
            &base,
            Action::Capsule {
                name: Some("资料".into()),
                icon: Icon::lucide("globe"),
            },
        );
        let renamed = worker.update(&paths, &next, false, |cfg| rename.apply(cfg, false))?;
        assert_eq!(renamed.categories[0].name.as_deref(), Some("资料"));
        assert_eq!(renamed.categories[0].icon, Icon::lucide("globe"));
        assert_eq!(renamed.categories[0].items, next.categories[0].items);
        let before = fs::read(&paths.config_file)?;
        for (cat, code) in [
            (CategoryId::Websites, IssueCode::UnsupportedUrlScheme),
            (CategoryId::Files, IssueCode::RelativeFolderPath),
        ] {
            let mut item = new_item(cat).unwrap();
            match &mut item {
                Item::Url { name, url, .. } => {
                    *name = "link".into();
                    *url = "file:///C:/".into();
                }
                Item::Folder { name, path, .. } => {
                    *name = "folder".into();
                    *path = "relative".into();
                }
                _ => unreachable!(),
            }
            let change = Change {
                category: cat,
                base: renamed.clone(),
                action: Action::Put(Box::new(item)),
            };
            let Err(EditError::Save(error)) =
                worker.update(&paths, &renamed, false, |cfg| change.apply(cfg, false))
            else {
                panic!("expected validation error")
            };
            assert_eq!(error.validation_issues().unwrap()[0].code, code);
            assert_eq!(fs::read(&paths.config_file)?, before);
        }
        assert_eq!(startup(&paths)?.0, *renamed);
        Ok(())
    }
    #[test]
    fn terminal_arguments_remain_separate_and_admin_is_per_item() {
        let mut cfg = Config::default();
        let mut cmd = new_item(CategoryId::Terminal).unwrap();
        let arguments = vec![
            "-File".to_string(),
            "C:/A B/a.ps1".into(),
            "".into(),
            "a&b".into(),
        ];
        if let Item::Command {
            name,
            args,
            run_as_admin,
            ..
        } = &mut cmd
        {
            *name = "Shell".into();
            *args = arguments;
            *run_as_admin = true;
        }
        let change = Change {
            base: Arc::new(cfg.clone()),
            category: CategoryId::Terminal,
            action: Action::Put(Box::new(cmd.clone())),
        };
        change.apply(&mut cfg, false).unwrap();
        let restored: Config = serde_json::from_slice(&cfg.to_json_bytes().unwrap()).unwrap();
        assert_eq!(restored.categories[3].items.last(), Some(&cmd));
    }
    #[test]
    fn hotkey_edits_are_atomic_and_preserve_hidden_fields() {
        let mut cfg = Config::default();
        cfg.settings
            .hotkeys
            .unknown
            .insert("other".into(), 42.into());
        let old = Hotkeys::read(&cfg.settings);
        let mut updated = old.clone();
        updated.win = false;
        assert!(!old.game_mode && old.games.is_empty());
        updated.game_mode = true;
        updated.games.push(r"D:\Games\游戏.exe".into());
        updated.bindings[1] = Some("Alt+Space".into());
        updated.apply(&mut cfg, Some(&old)).unwrap();
        assert!(config::validate(&cfg, &ValidationContext::empty())
            .errors()
            .any(|e| e.code == IssueCode::InvalidHotkey));
        updated.bindings[1] = Some("Ctrl+Alt+Space".into());
        assert!(matches!(
            updated.apply(&mut cfg, Some(&old)),
            Err(EditError::Conflict)
        ));
        updated.apply(&mut cfg, None).unwrap();
        assert!(config::validate(&cfg, &ValidationContext::empty()).is_valid());
        assert_eq!(cfg.settings.hotkeys.unknown["other"], 42);
        assert!(!cfg.settings.takeover.win_tap);
        assert!(cfg.settings.takeover.win_s);
        let saved: Config = serde_json::from_value(serde_json::to_value(&cfg).unwrap()).unwrap();
        assert_eq!(Hotkeys::read(&saved.settings), updated);
        cfg.settings
            .takeover
            .game_executables
            .push("game.exe".into());
        assert!(!config::validate(&cfg, &ValidationContext::empty()).is_valid());
        assert!(matches!(
            old.apply(&mut cfg, Some(&updated)),
            Err(EditError::Conflict)
        ));
        cfg = saved;
        old.apply(&mut cfg, Some(&updated)).unwrap();
        assert_eq!(Hotkeys::read(&cfg.settings), old);
    }
}
