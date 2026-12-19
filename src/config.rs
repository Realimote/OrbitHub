//! Config IO runs before GPUI starts or on the configuration worker.
use data_logic::config::{
    self, Clock, Config, ConfigPaths, FileMeta, FileSystem, LoadSource, ValidationContext,
};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Paths {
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
        let (dir, local, logs) = if exe_dir.join("portable.txt").try_exists()? {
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
    let loaded = config::load(&Disk, &Disk, paths);
    // Never overwrite an invalid or future schema with fallback defaults.
    if loaded.source == LoadSource::Defaults
        && !paths.config_file.try_exists()?
        && !paths.last_good_file().try_exists()?
    {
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

/// Poll only metadata in the common case. Periodically compare contents as
/// some editors preserve timestamps and length when replacing a file.
#[derive(Default)]
pub struct Watch {
    observed: Option<(Option<FileMeta>, Option<u64>)>,
    checked: u64,
    debounce: config::WatchDebouncer,
}
impl Watch {
    pub fn poll(
        &mut self,
        paths: &ConfigPaths,
        now: u64,
        current: &Arc<Config>,
        recovered: bool,
    ) -> Option<(Arc<Config>, bool)> {
        let path = &paths.config_file;
        let meta = Disk.metadata(path).unwrap_or_default();
        if self.observed.is_none_or(|(old, _)| old != meta)
            || now.saturating_sub(self.checked) >= 2000
        {
            let hash = fs::read(path).ok().map(|b| config::content_hash(&b));
            if self.observed != Some((meta, hash)) {
                self.debounce.note_event(now);
                self.observed = Some((meta, hash));
            }
            self.checked = now;
        }
        if !self.debounce.should_reload(now) {
            return None;
        }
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
