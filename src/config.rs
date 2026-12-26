//! Config IO runs before GPUI starts or on the configuration worker.
use data_logic::config::{
    self, Clock, Config, ConfigPaths, FileMeta, FileSystem, Language, LoadSource, ReducedMotion,
    SearchEngine, Settings, ThemeAccent, ThemeMode, ValidationContext,
};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Paths {
    pub portable: bool,
    pub config: ConfigPaths,
    pub local: PathBuf,
    pub logs: PathBuf,
}

impl Paths {
    pub fn resolve(
        exe_dir: &Path,
        roaming: Option<PathBuf>,
        local: Option<PathBuf>,
    ) -> io::Result<Self> {
        let portable = exe_dir.join("portable.txt").try_exists()?;
        let (dir, local, logs) = if portable {
            let data = exe_dir.join("data");
            (data.join("config"), data.join("cache"), data.join("logs"))
        } else {
            let base = |p: Option<PathBuf>| {
                p.filter(|p| p.is_absolute())
                    .map(|p| p.join("OrbitHub"))
                    .ok_or_else(|| io::Error::other("missing application data directory"))
            };
            let local = base(local)?;
            (base(roaming)?, local.clone(), local.join("logs"))
        };
        Ok(Self {
            portable,
            config: ConfigPaths::from_config_file(dir.join("config.json")),
            local,
            logs,
        })
    }
}

struct Disk;
fn millis(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}
impl Clock for Disk {
    fn now_millis(&self) -> u64 {
        millis(SystemTime::now())
    }
}
fn optional<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        other => other.map(Some),
    }
}
impl FileSystem for Disk {
    fn read(&self, p: &Path) -> io::Result<Option<Vec<u8>>> {
        optional(fs::read(p))
    }
    fn write(&self, p: &Path, bytes: &[u8]) -> io::Result<()> {
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut f = fs::File::options().write(true).create_new(true).open(p)?;
        f.write_all(bytes)?;
        f.sync_all()
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }
    fn remove_file(&self, p: &Path) -> io::Result<()> {
        optional(fs::remove_file(p)).map(|_| ())
    }
    fn list_dir(&self, p: &Path) -> io::Result<Vec<PathBuf>> {
        optional(fs::read_dir(p))?
            .into_iter()
            .flatten()
            .map(|e| e.map(|entry| entry.path()))
            .collect()
    }
    fn metadata(&self, p: &Path) -> io::Result<Option<FileMeta>> {
        optional(fs::metadata(p))?
            .map(|m| {
                Ok(FileMeta {
                    size: m.len(),
                    modified_ms: millis(m.modified()?),
                })
            })
            .transpose()
    }
    fn create_dir_all(&self, p: &Path) -> io::Result<()> {
        fs::create_dir_all(p)
    }
}

pub fn startup(paths: &ConfigPaths) -> Result<(Config, bool), Box<dyn std::error::Error>> {
    let mut loaded = config::load(&Disk, &Disk, paths);
    // Never overwrite an invalid or future schema with fallback defaults.
    if loaded.source == LoadSource::Defaults
        && !paths.config_file.try_exists()?
        && !paths.last_good_file().try_exists()?
    {
        if let Some(terminal) = loaded
            .config
            .categories
            .iter_mut()
            .find(|c| c.id == config::CategoryId::Terminal)
        {
            crate::editor::add_terminals(&mut terminal.items);
        }
        config::save(
            &Disk,
            &Disk,
            paths,
            &loaded.config,
            &ValidationContext::empty(),
        )?;
        return Ok((loaded.config, false));
    }
    if loaded.source == LoadSource::File {
        remember(&loaded.config, paths);
    }
    Ok((loaded.config, loaded.source != LoadSource::File))
}

fn remember(config: &Config, paths: &ConfigPaths) {
    if config::lifecycle::remember_good(&Disk, &Disk, paths, config).is_err() {
        tracing::warn!("last-good backup unavailable");
    }
}

/// A single field edit can be applied to a newer file without replacing
/// unrelated settings, categories or forward-compatible fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preference {
    Language(Language),
    Mode(ThemeMode),
    Accent(ThemeAccent),
    LiquidGlass(bool),
    EditorAlwaysOnTop(bool),
    GameMode(bool),
    Engine(SearchEngine),
    Everything(bool),
    Listary(bool),
    Port(u16),
    Exclude(bool),
    Show(bool),
    Autostart(bool),
    Favicons(bool),
    Motion(ReducedMotion),
}

impl Preference {
    pub fn current(self, settings: &Settings) -> Self {
        match self {
            Self::Language(_) => Self::Language(settings.language),
            Self::Mode(_) => Self::Mode(settings.theme.mode),
            Self::Accent(_) => Self::Accent(settings.theme.accent),
            Self::GameMode(_) => Self::GameMode(settings.takeover.game_mode),
            Self::EditorAlwaysOnTop(_) => Self::EditorAlwaysOnTop(settings.editor_always_on_top),
            Self::LiquidGlass(_) => Self::LiquidGlass(settings.theme.liquid_glass),
            Self::Engine(_) => Self::Engine(settings.search.engine),
            Self::Everything(_) => Self::Everything(settings.search.everything.enabled),
            Self::Listary(_) => Self::Listary(settings.search.listary.enabled),
            Self::Port(_) => Self::Port(settings.search.listary.port),
            Self::Exclude(_) => Self::Exclude(settings.search.exclude_uninstall),
            Self::Show(_) => Self::Show(settings.startup.show_on_start),
            Self::Autostart(_) => Self::Autostart(settings.startup.autostart),
            Self::Favicons(_) => Self::Favicons(settings.search.favicons),
            Self::Motion(_) => Self::Motion(settings.theme.reduced_motion),
        }
    }

    fn apply(self, settings: &mut Settings) {
        match self {
            Self::Language(value) => settings.language = value,
            Self::Mode(value) => settings.theme.mode = value,
            Self::Accent(value) => settings.theme.accent = value,
            Self::GameMode(value) => settings.takeover.game_mode = value,
            Self::EditorAlwaysOnTop(value) => settings.editor_always_on_top = value,
            Self::LiquidGlass(value) => settings.theme.liquid_glass = value,
            Self::Engine(value) => settings.search.engine = value,
            Self::Everything(value) => settings.search.everything.enabled = value,
            Self::Listary(value) => settings.search.listary.enabled = value,
            Self::Port(value) => settings.search.listary.port = value,
            Self::Exclude(value) => settings.search.exclude_uninstall = value,
            Self::Show(value) => settings.startup.show_on_start = value,
            Self::Autostart(value) => settings.startup.autostart = value,
            Self::Favicons(value) => settings.search.favicons = value,
            Self::Motion(value) => settings.theme.reduced_motion = value,
        }
    }
}

#[derive(Clone)]
pub enum EditRequest {
    Set {
        expected: Option<Preference>,
        value: Preference,
    },
    Change {
        patch: Arc<crate::editor::Change>,
        overwrite: bool,
    },
    Hotkeys {
        expected: Option<Box<crate::editor::Hotkeys>>,
        value: crate::editor::Hotkeys,
    },
    Reload,
}

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error("setting changed on disk")]
    Conflict,
    #[error("shortcut reserved by local controls")]
    ReservedHotkey,
    #[error("configuration is unavailable")]
    Unavailable,
    #[error(transparent)]
    Save(#[from] config::ConfigError),
}

/// Poll only metadata in the common case. Periodically compare contents as
/// some editors preserve timestamps and length when replacing a file.
#[derive(Default)]
pub struct Watch {
    observed: Option<(Option<FileMeta>, Option<u64>)>,
    checked: u64,
    debounce: config::WatchDebouncer,
    echo: Option<config::WriteEcho>,
}
impl Watch {
    pub fn edit(
        &mut self,
        paths: &ConfigPaths,
        expected: Option<Preference>,
        value: Preference,
        current: &Config,
    ) -> Result<Arc<Config>, EditError> {
        self.update(paths, current, expected.is_none(), |next| {
            let actual = value.current(&next.settings);
            if expected.is_some_and(|base| base != actual && actual != value) {
                return Err(EditError::Conflict);
            }
            value.apply(&mut next.settings);
            Ok(())
        })
    }

    pub fn update(
        &mut self,
        paths: &ConfigPaths,
        current: &Config,
        overwrite: bool,
        apply: impl FnOnce(&mut Config) -> Result<(), EditError>,
    ) -> Result<Arc<Config>, EditError> {
        let disk = config::load(&Disk, &Disk, paths);
        let mut next = if disk.source == LoadSource::File {
            disk.config
        } else if overwrite {
            // Explicit recovery only. save() archives invalid files and
            // refuses to replace a newer schema even on explicit overwrite.
            current.clone()
        } else {
            return Err(EditError::Conflict);
        };
        apply(&mut next)?;
        let result = config::save(&Disk, &Disk, paths, &next, &ValidationContext::empty())?;
        self.echo = Some(result.echo);
        Ok(Arc::new(next))
    }

    pub fn poll(
        &mut self,
        paths: &ConfigPaths,
        now: u64,
        current: &Arc<Config>,
        recovered: bool,
    ) -> Option<(Arc<Config>, bool)> {
        let path = &paths.config_file;
        let meta = Disk.metadata(path).unwrap_or_default();
        let echo = self.echo.take();
        if echo.is_some()
            || self.observed.is_none_or(|(old, _)| old != meta)
            || now.saturating_sub(self.checked) >= 2000
        {
            let hash = fs::read(path).ok().map(|b| config::content_hash(&b));
            if let (Some(write), Some(metadata)) = (echo, meta) {
                if config::is_self_write(&write, path, metadata, Disk.now_millis())
                    && hash == Some(write.signature.hash)
                {
                    self.observed = Some((meta, hash));
                    self.checked = now;
                    self.debounce = Default::default();
                    return None;
                }
            }
            if self.observed != Some((meta, hash)) {
                self.debounce.note_event(now);
                self.observed = Some((meta, hash));
            }
            self.checked = now;
        }
        if !self.debounce.should_reload(now) {
            return None;
        }
        Self::reload(paths, current, recovered)
    }

    pub fn reload(
        paths: &ConfigPaths,
        current: &Arc<Config>,
        recovered: bool,
    ) -> Option<(Arc<Config>, bool)> {
        let loaded = config::load(&Disk, &Disk, paths);
        if loaded.source != LoadSource::File {
            return (!recovered).then(|| (current.clone(), true));
        }
        remember(&loaded.config, paths);
        (recovered || loaded.config != **current).then(|| (Arc::new(loaded.config), false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preferences_merge_external_edits_and_ignore_own_write(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let paths = ConfigPaths::from_config_file(dir.path().join("config.json"));
        let (base, _) = startup(&paths)?;
        let mut external = base.clone();
        external.categories[0].name = Some("Work".into());
        external
            .settings
            .theme
            .unknown
            .insert("extra".into(), 17.into());
        fs::write(&paths.config_file, external.to_json_bytes()?)?;
        let mut watch = Watch::default();
        let mut current = Arc::new(base);
        for value in [
            Preference::Engine(SearchEngine::Baidu),
            Preference::Exclude(false),
            Preference::Listary(false),
            Preference::Port(38383),
            Preference::Everything(false),
            Preference::Favicons(false),
            Preference::Autostart(true),
            Preference::Show(true),
            Preference::Mode(ThemeMode::Dark),
            Preference::LiquidGlass(true),
            Preference::Accent(ThemeAccent::Rose),
            Preference::Accent(ThemeAccent::Monet),
            Preference::Language(Language::EnUs),
            Preference::Motion(ReducedMotion::Reduce),
        ] {
            current = watch.edit(
                &paths,
                Some(value.current(&current.settings)),
                value,
                &current,
            )?;
            value.apply(&mut external.settings);
            assert_eq!(*current, external);
            assert!(watch.poll(&paths, 0, &current, false).is_none());
            assert!(!watch.debounce.should_reload(1000));
        }
        assert_eq!(
            serde_json::to_value(&current.settings.theme)?["accent"],
            "monet"
        );
        assert!(current.settings.theme.liquid_glass);
        assert_eq!(startup(&paths)?.0, external);
        let legacy: data_logic::config::ThemeSettings =
            serde_json::from_str(r#"{"accent":"rose"}"#)?;
        assert!(!legacy.liquid_glass);
        assert_eq!(
            serde_json::to_value(&external.settings.theme)?["liquidGlass"],
            true
        );
        Ok(())
    }

    #[test]
    fn editor_topmost_defaults_on_and_round_trips_without_migration(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let paths = ConfigPaths::from_config_file(dir.path().join("config.json"));
        let (initial, _) = startup(&paths)?;
        let mut legacy = initial.to_json_value()?;
        let settings = legacy["settings"].as_object_mut().unwrap();
        assert_eq!(settings.remove("editorAlwaysOnTop"), Some(true.into()));
        settings.insert("futureField".into(), 42.into());
        fs::write(&paths.config_file, serde_json::to_vec(&legacy)?)?;
        let (loaded, recovered) = startup(&paths)?;
        assert!(!recovered && loaded.settings.editor_always_on_top);
        let mut current = Arc::new(loaded);
        let mut watch = Watch::default();
        for enabled in [false, true] {
            let value = Preference::EditorAlwaysOnTop(enabled);
            let expected = value.current(&current.settings);
            assert_eq!(expected, Preference::EditorAlwaysOnTop(!enabled));
            current = watch.edit(&paths, Some(expected), value, &current)?;
            let (restored, recovered) = startup(&paths)?;
            assert!(!recovered);
            assert_eq!(restored.settings.editor_always_on_top, enabled);
            legacy["settings"]["editorAlwaysOnTop"] = enabled.into();
            assert_eq!(restored.to_json_value()?, legacy);
        }
        Ok(())
    }

    #[test]
    fn tray_game_toggle_merges_new_game_paths_and_survives_restart(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let paths = ConfigPaths::from_config_file(dir.path().join("config.json"));
        let (base, _) = startup(&paths)?;
        let mut external = base.clone();
        external
            .settings
            .takeover
            .game_executables
            .push(r"D:\Games\Game.exe".into());
        external.settings.takeover.win_s = false;
        fs::write(&paths.config_file, external.to_json_bytes()?)?;
        let mut current = Arc::new(base);
        let mut watch = Watch::default();
        for enabled in [true, false] {
            current = watch.edit(
                &paths,
                Some(Preference::GameMode(!enabled)),
                Preference::GameMode(enabled),
                &current,
            )?;
            external.settings.takeover.game_mode = enabled;
            assert_eq!(startup(&paths)?.0, external);
        }
        Ok(())
    }

    #[test]
    fn conflicting_preferences_need_confirmation_and_future_files_are_protected(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let paths = ConfigPaths::from_config_file(dir.path().join("config.json"));
        let (base, _) = startup(&paths)?;
        let mut watch = Watch::default();
        let target = Preference::Mode(ThemeMode::Dark);
        let old = Some(Preference::Mode(ThemeMode::Light));
        assert!(matches!(
            watch.edit(&paths, old, target, &base),
            Err(EditError::Conflict)
        ));
        assert_eq!(startup(&paths)?.0, base);
        let next = watch.edit(&paths, None, target, &base)?;
        assert_eq!(next.settings.theme.mode, ThemeMode::Dark);
        fs::write(&paths.config_file, "{")?;
        assert!(matches!(
            watch.edit(&paths, old, target, &base),
            Err(EditError::Conflict)
        ));
        watch.edit(&paths, None, target, &base)?;
        assert!(fs::read_dir(dir.path())?.flatten().any(|f| f
            .file_name()
            .to_string_lossy()
            .starts_with("config.invalid-")));
        let future = r#"{"schemaVersion":99}"#;
        fs::write(&paths.config_file, future)?;
        assert!(watch.edit(&paths, None, target, &base).is_err());
        assert_eq!(fs::read_to_string(&paths.config_file)?, future);
        Ok(())
    }

    #[test]
    fn portable_first_run_and_recovery_preserve_the_live_file(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let t = tempfile::tempdir()?;
        let dir = t.path();
        fs::write(dir.join("portable.txt"), "")?;
        let paths = Paths::resolve(dir, None, None)?;
        assert_eq!(paths.local, dir.join("data/cache"));
        assert_eq!(paths.logs, dir.join("data/logs"));
        let paths = paths.config;
        assert_eq!(paths.config_file, dir.join("data/config/config.json"));
        let (mut config, recovered) = startup(&paths)?;
        assert!(!recovered);
        assert_eq!(config.categories.len(), 6);
        config.categories[0].name = Some("Docs".into());
        config::save(&Disk, &Disk, &paths, &config, &ValidationContext::empty())?;
        assert_eq!(startup(&paths)?, (config.clone(), false));
        for bad in ["{", r#"{"schemaVersion":99}"#] {
            fs::write(&paths.config_file, bad)?;
            assert_eq!(startup(&paths)?, (config.clone(), true));
            assert_eq!(fs::read_to_string(&paths.config_file)?, bad);
        }
        Ok(())
    }
    #[test]
    fn terminal_defaults_only_seed_a_new_profile() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let paths = ConfigPaths::from_config_file(dir.path().join("config.json"));
        let (mut config, _) = startup(&paths)?;
        assert_eq!(config.categories[3].items.len(), 4);
        assert_eq!(startup(&paths)?.0, config);
        config.categories[3].items.clear();
        config::save(&Disk, &Disk, &paths, &config, &ValidationContext::empty())?;
        assert_eq!(startup(&paths)?.0, config);
        Ok(())
    }

    #[test]
    fn future_schema_without_backup_is_never_replaced() -> Result<(), Box<dyn std::error::Error>> {
        let t = tempfile::tempdir()?;
        let paths = ConfigPaths::from_config_file(t.path().join("config.json"));
        let future = r#"{"schemaVersion":99,"unknown":"preserve"}"#;
        fs::write(&paths.config_file, future)?;
        assert!(startup(&paths)?.1);
        assert_eq!(fs::read_to_string(&paths.config_file)?, future);
        assert!(!paths.last_good_file().try_exists()?);
        Ok(())
    }

    #[test]
    fn smoke_config_edits_apply_on_restart() -> Result<(), Box<dyn std::error::Error>> {
        let t = tempfile::tempdir()?;
        let paths = ConfigPaths::from_config_file(t.path().join("config.json"));
        let (mut expected, _) = startup(&paths)?;
        let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&paths.config_file)?)?;
        value["settings"]["takeover"]["winS"] = false.into();
        value["settings"]["theme"]["mode"] = "dark".into();
        value["settings"]["language"] = "zh-CN".into();
        value["categories"][0]["name"] = "资料".into();
        fs::write(&paths.config_file, serde_json::to_vec(&value)?)?;
        expected.settings.takeover.win_s = false;
        expected.settings.theme.mode = config::ThemeMode::Dark;
        expected.settings.language = config::Language::ZhCn;
        expected.categories[0].name = Some("资料".into());
        assert_eq!(startup(&paths)?, (expected, false));
        Ok(())
    }

    #[test]
    fn watch_coalesces_and_preserves_valid_edits() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let paths = ConfigPaths::from_config_file(dir.path().join("config.json"));
        let (mut settings, _) = startup(&paths)?;
        let mut watch = Watch::default();
        let initial = Arc::new(settings.clone());
        assert_eq!(watch.poll(&paths, 0, &initial, false), None);
        fs::write(&paths.config_file, "{")?;
        assert_eq!(watch.poll(&paths, 100, &initial, false), None);
        settings.settings.takeover.win_s = false;
        settings.categories[0].name = Some("资料".into());
        let bytes = serde_json::to_vec(&settings)?;
        fs::write(&paths.config_file, &bytes)?;
        assert_eq!(watch.poll(&paths, 200, &initial, false), None);
        assert_eq!(watch.poll(&paths, 499, &initial, false), None);
        assert_eq!(
            watch.poll(&paths, 500, &initial, false),
            Some((Arc::new(settings.clone()), false))
        );
        assert_eq!(fs::read(&paths.config_file)?, bytes);
        assert_eq!(watch.poll(&paths, 3000, &initial, false), None);
        let current = Arc::new(settings.clone());
        for (i, bad) in [
            "{",
            r#"{"schemaVersion":99}"#,
            r#"{"schemaVersion":1,"settings":{"hotkeys":{"openSettings":"alt+space"}}}"#,
        ]
        .iter()
        .enumerate()
        {
            let now = 6000 + i as u64 * 3000;
            fs::write(&paths.config_file, bad)?;
            assert_eq!(watch.poll(&paths, now, &current, false), None);
            assert_eq!(
                watch.poll(&paths, now + 300, &current, false),
                Some((current.clone(), true))
            );
            assert_eq!(startup(&paths)?, (settings.clone(), true));
            assert_eq!(fs::read_to_string(&paths.config_file)?, *bad);
        }
        // Repair to exactly the previous configuration clears the warning.
        fs::write(&paths.config_file, &bytes)?;
        assert_eq!(watch.poll(&paths, 16000, &current, true), None);
        assert_eq!(
            watch.poll(&paths, 16300, &current, true),
            Some((current.clone(), false))
        );
        fs::write(&paths.config_file, settings.to_json_bytes()?)?;
        assert_eq!(watch.poll(&paths, 19000, &current, false), None);
        assert_eq!(watch.poll(&paths, 19300, &current, false), None);
        Ok(())
    }

    #[test]
    fn watch_detects_same_size_edits_with_the_original_mtime(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let paths = ConfigPaths::from_config_file(dir.path().join("config.json"));
        let (mut config, _) = startup(&paths)?;
        config.categories[0].name = Some("Docs".into());
        let path = &paths.config_file;
        fs::write(path, config.to_json_bytes()?)?;
        let stamp = fs::metadata(path)?.modified()?;
        let current = Arc::new(config.clone());
        let mut watch = Watch::default();
        assert_eq!(watch.poll(&paths, 0, &current, false), None);
        assert_eq!(watch.poll(&paths, 300, &current, false), None);
        config.categories[0].name = Some("Work".into());
        fs::write(path, config.to_json_bytes()?)?;
        fs::File::options()
            .write(true)
            .open(path)?
            .set_modified(stamp)?;
        assert_eq!(watch.poll(&paths, 2000, &current, false), None);
        assert_eq!(
            watch.poll(&paths, 2300, &current, false),
            Some((Arc::new(config), false))
        );
        Ok(())
    }

    #[test]
    fn installed_data_is_split_and_missing_paths_fail_closed() -> io::Result<()> {
        let t = tempfile::tempdir()?;
        let root = t.path();
        assert!(Paths::resolve(root, None, None).is_err());
        let p = Paths::resolve(root, Some(root.join("roam")), Some(root.join("local")))?;
        assert_eq!(p.config.config_file, root.join("roam/OrbitHub/config.json"));
        assert_eq!(p.local, root.join("local/OrbitHub"));
        assert_eq!(p.logs, root.join("local/OrbitHub/logs"));
        Ok(())
    }
}
