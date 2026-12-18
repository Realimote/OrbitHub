//! Startup IO runs before GPUI or the hook thread starts.
use data_logic::config::{
    self, Clock, Config, ConfigPaths, FileMeta, FileSystem, LoadSource, ValidationContext,
};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Paths {
    pub config: ConfigPaths,
    pub local: PathBuf,
}

impl Paths {
    pub fn resolve(
        exe_dir: &Path,
        roaming: Option<PathBuf>,
        local: Option<PathBuf>,
    ) -> io::Result<Self> {
        let (dir, local) = if exe_dir.join("portable.txt").try_exists()? {
            let data = exe_dir.join("data");
            (data.join("config"), data.join("cache"))
        } else {
            let base = |p: Option<PathBuf>| {
                p.filter(|p| p.is_absolute())
                    .map(|p| p.join("OrbitHub"))
                    .ok_or_else(|| io::Error::other("missing application data directory"))
            };
            (base(roaming)?, base(local)?)
        };
        Ok(Self {
            config: ConfigPaths::from_config_file(dir.join("config.json")),
            local,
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
    Ok((loaded.config, loaded.source != LoadSource::File))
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
    fn installed_data_is_split_and_missing_paths_fail_closed() -> io::Result<()> {
        let t = tempfile::tempdir()?;
        let root = t.path();
        assert!(Paths::resolve(root, None, None).is_err());
        let p = Paths::resolve(root, Some(root.join("roam")), Some(root.join("local")))?;
        assert_eq!(p.config.config_file, root.join("roam/OrbitHub/config.json"));
        assert_eq!(p.local, root.join("local/OrbitHub"));
        Ok(())
    }
}
