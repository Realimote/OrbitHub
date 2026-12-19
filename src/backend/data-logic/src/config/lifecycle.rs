//! Config lifecycle: load, migrate, validate, save, backup, last-good fallback,
//! self-write echo, watch debounce and import merge (`DATA-MODEL.md` §8,
//! `D-004`).
//!
//! All file IO and time access go through the [`FileSystem`] / [`Clock`] traits
//! so the logic is hermetic in tests. The real implementations live in
//! `src/config.rs`; they must make [`FileSystem::write`]
//! create parent directories (the memory mock does).

use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::config::error::ConfigError;
use crate::config::schema::Config;
use crate::config::schema::CURRENT_SCHEMA_VERSION;
use crate::config::validate::{normalize, validate, ValidationContext, ValidationIssue};

/// A self-write is considered ours (not an external edit) within this window.
pub const SELF_WRITE_GRACE_MS: u64 = 500;
/// File-watch events are coalesced into one reload after this quiet period.
pub const WATCH_DEBOUNCE_MS: u64 = 300;
/// Maximum number of timestamped backups of a good config.
pub const MAX_BACKUPS: usize = 10;

/// File metadata needed for change detection and the self-write echo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileMeta {
    /// File length in bytes.
    pub size: u64,
    /// Last modification time in Unix milliseconds.
    pub modified_ms: u64,
}

/// Signature of a file we just wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileSignature {
    /// Last modification time observed after the write.
    pub modified_ms: u64,
    /// File length after the write.
    pub size: u64,
    /// [`content_hash`] of the bytes we wrote.
    pub hash: u64,
}

/// Evidence that the app itself wrote the config; used to ignore the resulting
/// file-watch event (which would otherwise re-read our own write).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteEcho {
    /// The config file that was written.
    pub path: PathBuf,
    /// Size/mtime/hash observed right after the write.
    pub signature: FileSignature,
    /// Clock time of the write in Unix milliseconds.
    pub written_at_ms: u64,
}

impl WriteEcho {
    /// Whether a file-watch observation is exactly this write.
    pub fn matches(&self, path: &Path, meta: FileMeta) -> bool {
        self.path == path
            && meta.size == self.signature.size
            && meta.modified_ms == self.signature.modified_ms
    }

    /// Whether the write is still within the grace window (inclusive boundary).
    pub fn is_within_grace(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.written_at_ms) <= SELF_WRITE_GRACE_MS
    }
}

/// Whether a file-watch event is the app's own write and should be ignored.
pub fn is_self_write(echo: &WriteEcho, path: &Path, meta: FileMeta, now_ms: u64) -> bool {
    echo.matches(path, meta) && echo.is_within_grace(now_ms)
}

/// Canonical config file locations (`DATA-MODEL.md` §8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigPaths {
    /// `config.json` (the live config).
    pub config_file: PathBuf,
    /// `backups/` next to the config file.
    pub backups_dir: PathBuf,
}

impl ConfigPaths {
    /// Build paths from an explicit config file and backups directory.
    pub fn new(config_file: impl Into<PathBuf>, backups_dir: impl Into<PathBuf>) -> Self {
        Self {
            config_file: config_file.into(),
            backups_dir: backups_dir.into(),
        }
    }

    /// Place `backups/` next to the config file (the production layout).
    pub fn from_config_file(config_file: impl Into<PathBuf>) -> Self {
        let config_file = config_file.into();
        let backups_dir = config_file
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
            .join("backups");
        Self {
            config_file,
            backups_dir,
        }
    }

    /// The fixed last-good copy: `backups/last-good.json`.
    pub fn last_good_file(&self) -> PathBuf {
        self.backups_dir.join("last-good.json")
    }

    /// A timestamped backup of the current good config.
    pub fn backup_file(&self, timestamp_ms: u64) -> PathBuf {
        self.backups_dir.join(format!("config-{timestamp_ms}.json"))
    }

    /// The pre-migration backup written before rewriting an older config.
    pub fn pre_migration_file(&self, timestamp_ms: u64) -> PathBuf {
        self.backups_dir
            .join(format!("pre-migrate-{timestamp_ms}.json"))
    }

    /// The copy of an unparsable on-disk config, saved before overwriting it:
    /// `config.invalid-<ts>.json` next to the config file.
    pub fn invalid_copy_file(&self, timestamp_ms: u64) -> PathBuf {
        let stem = self
            .config_file
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("config");
        let parent = self
            .config_file
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        parent.join(format!("{stem}.invalid-{timestamp_ms}.json"))
    }
}

/// File IO abstraction. [`FileSystem::write`] must create parent directories;
/// [`FileSystem::list_dir`] returns an empty list for a missing directory.
pub trait FileSystem {
    /// Read a file; `Ok(None)` when it does not exist.
    fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>>;
    /// Write (create or truncate) a file, creating parent directories.
    fn write(&self, path: &Path, contents: &[u8]) -> io::Result<()>;
    /// Rename/replace `from` with `to` atomically on the same volume.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Remove a file; a missing file is not an error.
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    /// List a directory's entries; empty for a missing directory.
    fn list_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>>;
    /// Metadata; `Ok(None)` when the file does not exist.
    fn metadata(&self, path: &Path) -> io::Result<Option<FileMeta>>;
    /// Create a directory and its parents.
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;
}

/// Injected wall clock (Unix milliseconds).
pub trait Clock {
    /// Current Unix time in milliseconds.
    fn now_millis(&self) -> u64;
}

/// Injected UUID source for import id regeneration.
pub trait UuidGenerator {
    /// Generate a fresh UUID string.
    fn generate(&mut self) -> String;
}

/// One version-to-version migration step.
#[derive(Clone, Copy, Debug)]
pub struct MigrationStep {
    /// Version this step consumes.
    pub from: u32,
    /// Version this step produces (must be greater than `from`).
    pub to: u32,
    /// Short human-readable description for logs.
    pub description: &'static str,
    /// Applies the migration to the raw JSON document. On error, nothing is
    /// written to disk (the caller keeps the original file).
    pub apply: fn(&mut Value) -> Result<(), String>,
}

impl MigrationStep {
    /// Build a step.
    pub fn new(
        from: u32,
        to: u32,
        description: &'static str,
        apply: fn(&mut Value) -> Result<(), String>,
    ) -> Self {
        Self {
            from,
            to,
            description,
            apply,
        }
    }
}

/// What happened during one load's migration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationReport {
    /// Version found on disk.
    pub from_version: u32,
    /// Version after migration (equals [`CURRENT_SCHEMA_VERSION`] on success).
    pub to_version: u32,
    /// Number of steps applied.
    pub steps_applied: usize,
}

/// Ordered, per-version migration functions. [`Migrator::v1`] has no steps
/// because v0.1 is the first schema; Phase 1 adds a step here when the schema
/// changes.
#[derive(Debug, Clone, Default)]
pub struct Migrator {
    /// Schema version this build reads/writes.
    pub current: u32,
    /// Available steps, one per consumed version.
    pub steps: Vec<MigrationStep>,
}

impl Migrator {
    /// The v0.1 migrator: current version [`CURRENT_SCHEMA_VERSION`], no steps.
    pub fn v1() -> Self {
        Self {
            current: CURRENT_SCHEMA_VERSION,
            steps: Vec::new(),
        }
    }

    /// A migrator for an explicit current version.
    pub fn with_current(current: u32) -> Self {
        Self {
            current,
            steps: Vec::new(),
        }
    }

    /// Add one step (builder style).
    pub fn with_step(mut self, step: MigrationStep) -> Self {
        self.steps.push(step);
        self
    }

    /// Migrate a raw JSON document from its own `schemaVersion`.
    pub fn migrate(&self, value: &mut Value) -> Result<MigrationReport, ConfigError> {
        let found = peek_schema_version(value)?;
        self.migrate_from(value, found)
    }

    /// Migrate a raw JSON document from an explicit version.
    pub fn migrate_from(
        &self,
        value: &mut Value,
        from: u32,
    ) -> Result<MigrationReport, ConfigError> {
        if from > self.current {
            return Err(ConfigError::UnsupportedSchemaVersion {
                found: from,
                supported: self.current,
            });
        }
        let mut report = MigrationReport {
            from_version: from,
            to_version: from,
            steps_applied: 0,
        };
        let mut current = from;
        while current < self.current {
            let Some(step) = self.steps.iter().find(|step| step.from == current) else {
                return Err(ConfigError::MissingMigration {
                    found: current,
                    supported: self.current,
                });
            };
            if step.to <= step.from || step.to > self.current {
                return Err(ConfigError::MigrationFailed {
                    from: step.from,
                    to: step.to,
                    message: format!(
                        "migration step `{}` does not advance to a supported version",
                        step.description
                    ),
                });
            }
            (step.apply)(value).map_err(|message| ConfigError::MigrationFailed {
                from: step.from,
                to: step.to,
                message,
            })?;
            let Some(object) = value.as_object_mut() else {
                return Err(ConfigError::MigrationFailed {
                    from: step.from,
                    to: step.to,
                    message: "migrated config is no longer a JSON object".to_string(),
                });
            };
            object.insert("schemaVersion".to_string(), Value::from(step.to));
            report.steps_applied += 1;
            report.to_version = step.to;
            current = step.to;
        }
        Ok(report)
    }
}

/// Where a loaded config came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadSource {
    /// The live config file loaded cleanly.
    File,
    /// The fixed last-good copy was used because the live file was unusable.
    LastGood,
    /// Built-in defaults were used because no usable file exists.
    Defaults,
}

/// Result of [`load`] / [`load_with_migrator`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadOutcome {
    /// The normalized, structurally validated config.
    pub config: Config,
    /// Which file (if any) produced it.
    pub source: LoadSource,
    /// Non-blocking validation findings (path existence is not checked here).
    pub warnings: Vec<ValidationIssue>,
    /// Migration that ran, when the file was older.
    pub migration: Option<MigrationReport>,
    /// Human-readable recovery notes for logs/diagnostics.
    pub problems: Vec<String>,
}

/// Result of [`save`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveOutcome {
    /// Non-blocking validation findings from normalize/validate.
    pub warnings: Vec<ValidationIssue>,
    /// The self-write echo to ignore on the next watch event.
    pub echo: WriteEcho,
    /// Timestamped backup created before overwriting a different good file.
    pub backup: Option<PathBuf>,
    /// Copy of an unparsable on-disk file created before overwriting it.
    pub invalid_copy: Option<PathBuf>,
    /// The last-good copy path, refreshed on every successful save.
    pub last_good: PathBuf,
}

/// One id regenerated during import merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegeneratedId {
    /// The imported id (empty when the imported item had no id).
    pub old_id: String,
    /// The fresh id assigned to the appended item.
    pub new_id: String,
}

/// Summary of [`merge_import`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergeReport {
    /// Number of items appended (including id-regenerated ones).
    pub items_added: usize,
    /// Imported ids that collided and were regenerated.
    pub regenerated: Vec<RegeneratedId>,
}

/// Coalesces file-watch events into one reload after a quiet window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchDebouncer {
    window_ms: u64,
    last_event_ms: Option<u64>,
    pending: bool,
}

impl Default for WatchDebouncer {
    fn default() -> Self {
        Self::new(WATCH_DEBOUNCE_MS)
    }
}

impl WatchDebouncer {
    /// Build a debouncer with an explicit window.
    pub fn new(window_ms: u64) -> Self {
        Self {
            window_ms,
            last_event_ms: None,
            pending: false,
        }
    }

    /// The configured quiet window in milliseconds.
    pub fn window_ms(&self) -> u64 {
        self.window_ms
    }

    /// Record that a relevant file event arrived at `now_ms`.
    pub fn note_event(&mut self, now_ms: u64) {
        self.last_event_ms = Some(now_ms);
        self.pending = true;
    }

    /// Whether a reload should run now, and clear the pending event if so.
    pub fn should_reload(&mut self, now_ms: u64) -> bool {
        let ready = self.pending
            && self
                .last_event_ms
                .is_some_and(|last| now_ms.saturating_sub(last) >= self.window_ms);
        if ready {
            self.pending = false;
            self.last_event_ms = None;
        }
        ready
    }
}

/// FNV-1a 64-bit content hash (no dependency needed; used for self-write
/// detection and diagnostics only).
pub fn content_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Read the integer `schemaVersion` from a raw JSON document.
pub fn peek_schema_version(value: &Value) -> Result<u32, ConfigError> {
    match value.get("schemaVersion") {
        None | Some(Value::Null) => Err(ConfigError::MissingSchemaVersion),
        Some(Value::Number(number)) => number
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| ConfigError::InvalidSchemaVersion {
                found: number.to_string(),
            }),
        Some(other) => Err(ConfigError::InvalidSchemaVersion {
            found: other.to_string(),
        }),
    }
}

/// Load the config with the v0.1 migrator (no migration steps).
pub fn load(fs: &dyn FileSystem, clock: &dyn Clock, paths: &ConfigPaths) -> LoadOutcome {
    load_with_migrator(fs, clock, paths, &Migrator::v1())
}

/// Load the config, migrating older files and falling back to
/// `backups/last-good.json`, then built-in defaults.
pub fn load_with_migrator(
    fs: &dyn FileSystem,
    clock: &dyn Clock,
    paths: &ConfigPaths,
    migrator: &Migrator,
) -> LoadOutcome {
    let mut problems = Vec::new();

    match fs.read(&paths.config_file) {
        Ok(Some(bytes)) => match decode_config(fs, clock, paths, migrator, &bytes) {
            Ok((config, migration, warnings)) => {
                return LoadOutcome {
                    config,
                    source: LoadSource::File,
                    warnings,
                    migration,
                    problems,
                };
            }
            Err(error) => {
                problems.push(format!(
                    "could not load {}: {error}",
                    paths.config_file.display()
                ));
            }
        },
        Ok(None) => problems.push(format!(
            "config file {} does not exist",
            paths.config_file.display()
        )),
        Err(error) => problems.push(format!(
            "could not read {}: {error}",
            paths.config_file.display()
        )),
    }

    match read_last_good(fs, paths) {
        Ok(Some((config, warnings))) => {
            problems.push("using backups/last-good.json".to_string());
            return LoadOutcome {
                config,
                source: LoadSource::LastGood,
                warnings,
                migration: None,
                problems,
            };
        }
        Ok(None) => problems.push("no usable last-good backup".to_string()),
        Err(error) => problems.push(format!("could not read last-good backup: {error}")),
    }

    problems.push("using built-in defaults".to_string());
    let mut config = Config::default();
    let mut warnings = normalize(&mut config).issues;
    warnings.extend(validate(&config, &ValidationContext::empty()).issues);
    LoadOutcome {
        config,
        source: LoadSource::Defaults,
        warnings,
        migration: None,
        problems,
    }
}

fn decode_config(
    fs: &dyn FileSystem,
    clock: &dyn Clock,
    paths: &ConfigPaths,
    migrator: &Migrator,
    bytes: &[u8],
) -> Result<(Config, Option<MigrationReport>, Vec<ValidationIssue>), ConfigError> {
    let mut value: Value = serde_json::from_slice(bytes)?;
    let found = peek_schema_version(&value)?;
    if found > CURRENT_SCHEMA_VERSION {
        return Err(ConfigError::UnsupportedSchemaVersion {
            found,
            supported: CURRENT_SCHEMA_VERSION,
        });
    }

    let migration = if found < migrator.current {
        // Never migrate in place: write a pre-migration backup first.
        let backup = paths.pre_migration_file(clock.now_millis());
        write_atomic(fs, clock, &backup, bytes)?;
        Some(migrator.migrate_from(&mut value, found)?)
    } else {
        None
    };

    let mut config: Config = serde_json::from_value(value)?;
    let mut warnings = normalize(&mut config).issues;
    let report = validate(&config, &ValidationContext::empty());
    if report.has_errors() {
        return Err(ConfigError::Invalid {
            issues: report.errors().cloned().collect(),
        });
    }
    warnings.extend(report.issues);
    Ok((config, migration, warnings))
}

fn read_last_good(
    fs: &dyn FileSystem,
    paths: &ConfigPaths,
) -> Result<Option<(Config, Vec<ValidationIssue>)>, ConfigError> {
    let path = paths.last_good_file();
    let Some(bytes) = fs.read(&path).map_err(|source| ConfigError::Io {
        path: path.clone(),
        source,
    })?
    else {
        return Ok(None);
    };
    let value: Value = serde_json::from_slice(&bytes)?;
    let found = peek_schema_version(&value)?;
    if found > CURRENT_SCHEMA_VERSION {
        return Ok(None);
    }
    if found != CURRENT_SCHEMA_VERSION {
        // No migrator context here; a stale last-good copy is not used.
        return Ok(None);
    }
    let mut config: Config = serde_json::from_value(value)?;
    let mut warnings = normalize(&mut config).issues;
    let report = validate(&config, &ValidationContext::empty());
    if report.has_errors() {
        return Ok(None);
    }
    warnings.extend(report.issues);
    Ok(Some((config, warnings)))
}

enum ExistingFile {
    Valid,
    Invalid,
    Future(u32),
}

fn classify_existing(bytes: &[u8]) -> ExistingFile {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return ExistingFile::Invalid;
    };
    let Ok(version) = peek_schema_version(&value) else {
        return ExistingFile::Invalid;
    };
    if version > CURRENT_SCHEMA_VERSION {
        return ExistingFile::Future(version);
    }
    if version != CURRENT_SCHEMA_VERSION {
        // Older schemas are "good" for backup purposes even if this build
        // cannot deserialize them.
        return ExistingFile::Valid;
    }
    let Ok(mut config) = serde_json::from_value::<Config>(value) else {
        return ExistingFile::Invalid;
    };
    let mut report = normalize(&mut config);
    report.extend(validate(&config, &ValidationContext::empty()));
    if report.has_errors() {
        ExistingFile::Invalid
    } else {
        ExistingFile::Valid
    }
}

/// Normalize, validate and atomically save the config.
///
/// - Validation errors block the write and are returned in
///   [`ConfigError::Invalid`].
/// - A different, loadable on-disk file is backed up first (≤ [`MAX_BACKUPS`]).
/// - An unparsable on-disk file is copied to `config.invalid-<ts>.json` first.
/// - A future `schemaVersion` on disk is never overwritten.
/// - `backups/last-good.json` is refreshed on every successful save.
pub fn save(
    fs: &dyn FileSystem,
    clock: &dyn Clock,
    paths: &ConfigPaths,
    config: &Config,
    ctx: &ValidationContext<'_>,
) -> Result<SaveOutcome, ConfigError> {
    let mut normalized = config.clone();
    let mut warnings = normalize(&mut normalized).issues;
    let report = validate(&normalized, ctx);
    if report.has_errors() {
        return Err(ConfigError::Invalid {
            issues: report.errors().cloned().collect(),
        });
    }
    warnings.extend(report.issues);

    let bytes = normalized.to_json_bytes()?;
    let now = clock.now_millis();
    let mut backup = None;
    let mut invalid_copy = None;

    if let Some(existing) = fs
        .read(&paths.config_file)
        .map_err(io_error(&paths.config_file))?
    {
        match classify_existing(&existing) {
            ExistingFile::Valid => {
                if existing != bytes {
                    backup = Some(backup_current(fs, clock, paths, &existing)?);
                }
            }
            ExistingFile::Invalid => {
                let destination = paths.invalid_copy_file(now);
                write_atomic(fs, clock, &destination, &existing)?;
                invalid_copy = Some(destination);
            }
            ExistingFile::Future(version) => {
                return Err(ConfigError::UnsupportedSchemaVersion {
                    found: version,
                    supported: CURRENT_SCHEMA_VERSION,
                });
            }
        }
    }

    write_atomic(fs, clock, &paths.config_file, &bytes)?;
    let last_good = paths.last_good_file();
    write_atomic(fs, clock, &last_good, &bytes)?;

    let metadata = fs
        .metadata(&paths.config_file)
        .map_err(io_error(&paths.config_file))?
        .ok_or_else(|| ConfigError::Io {
            path: paths.config_file.clone(),
            source: io::Error::new(
                io::ErrorKind::NotFound,
                "config file metadata is missing after write",
            ),
        })?;
    let echo = WriteEcho {
        path: paths.config_file.clone(),
        signature: FileSignature {
            modified_ms: metadata.modified_ms,
            size: metadata.size,
            hash: content_hash(&bytes),
        },
        written_at_ms: now,
    };

    Ok(SaveOutcome {
        warnings,
        echo,
        backup,
        invalid_copy,
        last_good,
    })
}

fn backup_current(
    fs: &dyn FileSystem,
    clock: &dyn Clock,
    paths: &ConfigPaths,
    bytes: &[u8],
) -> Result<PathBuf, ConfigError> {
    fs.create_dir_all(&paths.backups_dir)
        .map_err(io_error(&paths.backups_dir))?;
    let entries = fs
        .list_dir(&paths.backups_dir)
        .map_err(io_error(&paths.backups_dir))?;
    let mut backups: Vec<(u64, PathBuf)> = entries
        .iter()
        .filter_map(|path| backup_timestamp(path).map(|timestamp| (timestamp, path.clone())))
        .collect();
    backups.sort_by_key(|(timestamp, _)| *timestamp);
    while backups.len() >= MAX_BACKUPS {
        let (_, oldest) = backups.remove(0);
        fs.remove_file(&oldest).map_err(io_error(&oldest))?;
    }

    let mut timestamp = clock.now_millis();
    let mut destination = paths.backup_file(timestamp);
    let mut attempts = 0u32;
    while fs
        .metadata(&destination)
        .map_err(io_error(&destination))?
        .is_some()
    {
        attempts += 1;
        if attempts > 1000 {
            return Err(ConfigError::Io {
                path: destination,
                source: io::Error::new(io::ErrorKind::AlreadyExists, "too many backups"),
            });
        }
        timestamp = clock.now_millis().saturating_add(u64::from(attempts));
        destination = paths.backup_file(timestamp);
    }
    write_atomic(fs, clock, &destination, bytes)?;
    Ok(destination)
}

fn backup_timestamp(path: &Path) -> Option<u64> {
    let name = path.file_name()?.to_str()?;
    let stamp = name.strip_prefix("config-")?.strip_suffix(".json")?;
    stamp.parse::<u64>().ok()
}

/// Persist a validated external edit without rewriting the watched file.
pub fn remember_good(
    fs: &dyn FileSystem,
    clock: &dyn Clock,
    paths: &ConfigPaths,
    config: &Config,
) -> Result<(), ConfigError> {
    let backup = paths.last_good_file();
    let bytes = config.to_json_bytes()?;
    if fs.read(&backup).map_err(io_error(&backup))?.as_deref() != Some(&bytes) {
        write_atomic(fs, clock, &backup, &bytes)?;
    }
    Ok(())
}

fn write_atomic(
    fs: &dyn FileSystem,
    clock: &dyn Clock,
    path: &Path,
    bytes: &[u8],
) -> Result<(), ConfigError> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs.create_dir_all(parent).map_err(io_error(parent))?;
    }
    let mut counter = 0u32;
    let mut temp = temp_path(path, clock.now_millis(), counter);
    while fs.metadata(&temp).map_err(io_error(&temp))?.is_some() {
        counter += 1;
        if counter > 1000 {
            return Err(ConfigError::Io {
                path: temp,
                source: io::Error::new(io::ErrorKind::AlreadyExists, "too many temp files"),
            });
        }
        temp = temp_path(path, clock.now_millis(), counter);
    }
    fs.write(&temp, bytes).map_err(io_error(&temp))?;
    if let Err(error) = fs.rename(&temp, path) {
        let _ = fs.remove_file(&temp);
        return Err(ConfigError::Io {
            path: path.to_path_buf(),
            source: error,
        });
    }
    Ok(())
}

fn temp_path(path: &Path, timestamp_ms: u64, counter: u32) -> PathBuf {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config.json");
    if counter == 0 {
        parent.join(format!(".{name}.tmp-{timestamp_ms}"))
    } else {
        parent.join(format!(".{name}.tmp-{timestamp_ms}-{counter}"))
    }
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> ConfigError + '_ {
    move |source| ConfigError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Append imported items to matching categories, regenerating colliding ids.
///
/// Imported `system` items are skipped (they are backend-injected). Items with
/// no id, or an id already used in `current`, receive a fresh id from `ids`.
pub fn merge_import(
    current: &Config,
    imported: &Config,
    ids: &mut dyn UuidGenerator,
) -> (Config, MergeReport) {
    let mut merged = current.clone();
    let mut report = MergeReport::default();
    let mut known: std::collections::HashSet<String> =
        merged.item_ids().into_iter().map(str::to_string).collect();

    for (imported_index, category) in imported.categories.iter().enumerate() {
        if merged.categories.is_empty() {
            break;
        }
        let target_index = merged
            .categories
            .iter()
            .position(|candidate| candidate.id == category.id)
            .unwrap_or_else(|| imported_index.min(merged.categories.len() - 1));

        for imported_item in &category.items {
            if imported_item.is_system() {
                continue;
            }
            let mut item = imported_item.clone();
            let old_id = item.id().unwrap_or("").to_string();
            let mut assigned = false;
            if old_id.is_empty() || known.contains(&old_id) {
                for _ in 0..16 {
                    let candidate = ids.generate();
                    if candidate.is_empty() || known.contains(&candidate) {
                        continue;
                    }
                    item.set_id(candidate.clone());
                    report.regenerated.push(RegeneratedId {
                        old_id: old_id.clone(),
                        new_id: candidate.clone(),
                    });
                    known.insert(candidate);
                    assigned = true;
                    break;
                }
                if !assigned {
                    // Defensive: a broken generator must not corrupt the merge.
                    continue;
                }
            } else {
                known.insert(old_id);
            }
            merged.categories[target_index].items.push(item);
            report.items_added += 1;
        }
    }

    (merged, report)
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;
    use crate::config::memory::{FakeClock, FakeEnv, FakeShells, MemFs, SeqUuidGen};
    use crate::config::schema::{Category, Icon, Item, LogLevel, Shell};
    use crate::config::validate::{IssueCode, Severity};

    fn paths() -> ConfigPaths {
        ConfigPaths::from_config_file("/orbit/config.json")
    }

    fn save_ok(
        fs: &MemFs,
        clock: &FakeClock,
        paths: &ConfigPaths,
        config: &Config,
        ctx: &ValidationContext<'_>,
    ) -> SaveOutcome {
        save(fs, clock, paths, config, ctx).expect("save must succeed")
    }

    fn folder_item(id: &str, name: &str, path: &str) -> Item {
        serde_json::from_value(json!({
            "type": "folder", "id": id, "name": name, "path": path
        }))
        .expect("folder item")
    }

    #[test]
    fn load_without_any_file_yields_defaults_and_diagnostics() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let outcome = load(&fs, &clock, &paths());
        assert_eq!(outcome.source, LoadSource::Defaults);
        assert_eq!(outcome.config, Config::default());
        assert!(outcome.migration.is_none());
        assert!(outcome
            .problems
            .iter()
            .any(|problem| problem.contains("does not exist")));
        assert!(outcome
            .problems
            .iter()
            .any(|problem| problem.contains("built-in defaults")));
    }

    #[test]
    fn save_then_load_round_trips_and_refreshes_last_good() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let paths = paths();
        let config = Config::default();

        let saved = save_ok(&fs, &clock, &paths, &config, &ValidationContext::empty());
        assert!(saved.warnings.is_empty(), "warnings: {:?}", saved.warnings);
        assert!(saved.backup.is_none());
        assert!(saved.invalid_copy.is_none());
        assert!(fs.get(paths.config_file.clone()).is_some());
        assert_eq!(
            fs.get(saved.last_good.clone()),
            fs.get(paths.config_file.clone())
        );

        let meta = fs
            .metadata(&paths.config_file)
            .expect("metadata call")
            .expect("config file exists");
        assert!(saved.echo.matches(&paths.config_file, meta));
        assert_eq!(
            saved.echo.signature.hash,
            content_hash(&fs.get(&paths.config_file).expect("bytes"))
        );
        assert!(saved
            .echo
            .is_within_grace(clock.now_millis() + SELF_WRITE_GRACE_MS));

        let loaded = load(&fs, &clock, &paths);
        assert_eq!(loaded.source, LoadSource::File);
        assert!(
            loaded.problems.is_empty(),
            "problems: {:?}",
            loaded.problems
        );
        assert!(
            loaded.warnings.is_empty(),
            "warnings: {:?}",
            loaded.warnings
        );
        assert_eq!(loaded.config, config);
    }

    #[test]
    fn writes_are_atomic_temp_then_rename() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let paths = paths();
        save_ok(
            &fs,
            &clock,
            &paths,
            &Config::default(),
            &ValidationContext::empty(),
        );

        let writes = fs.ops_named("write");
        assert!(
            writes
                .iter()
                .all(|op| op.ends_with(".json") || op.contains(".tmp-")),
            "writes: {writes:?}"
        );
        assert!(
            !writes.iter().any(|op| op.ends_with("/orbit/config.json")),
            "the config file itself must never be written in place: {writes:?}"
        );
        assert!(
            fs.ops_named("rename")
                .iter()
                .any(|op| op.ends_with("/orbit/config.json")),
            "expected a temp -> config.json rename"
        );
        // No temp files are left behind.
        let leftovers = fs
            .ops_named("write")
            .into_iter()
            .filter(|op| op.contains(".tmp-"))
            .filter(|op| {
                let path = op.trim_start_matches("write:");
                fs.get(path).is_some()
            })
            .count();
        assert_eq!(leftovers, 0, "temp files must be renamed away");
    }

    #[test]
    fn invalid_on_disk_json_is_copied_aside_before_overwrite() {
        let fs = MemFs::new();
        let clock = FakeClock::new(7_500);
        let paths = paths();
        fs.put(paths.config_file.clone(), b"{ not json".to_vec());

        let saved = save_ok(
            &fs,
            &clock,
            &paths,
            &Config::default(),
            &ValidationContext::empty(),
        );
        let copy = saved.invalid_copy.expect("invalid copy");
        assert_eq!(copy, PathBuf::from("/orbit/config.invalid-7500.json"));
        assert_eq!(fs.get(&copy).as_deref(), Some(&b"{ not json"[..]));
        assert!(saved.backup.is_none());
        let written = fs.get(&paths.config_file).expect("new config");
        let parsed: Config =
            serde_json::from_slice(&written).expect("written config is valid JSON");
        assert_eq!(parsed, Config::default());
    }

    #[test]
    fn a_different_good_file_is_backed_up_before_overwrite() {
        let fs = MemFs::new();
        let clock = FakeClock::new(2_000);
        let paths = paths();
        let mut first = Config::default();
        first.categories[0].name = Some("first".to_string());
        save_ok(&fs, &clock, &paths, &first, &ValidationContext::empty());
        let first_bytes = fs.get(&paths.config_file).expect("first write");

        clock.advance(10);
        let mut second = Config::default();
        second.categories[0].name = Some("second".to_string());
        let saved = save_ok(&fs, &clock, &paths, &second, &ValidationContext::empty());
        let backup = saved.backup.expect("backup");
        assert_eq!(backup, PathBuf::from("/orbit/backups/config-2010.json"));
        assert_eq!(fs.get(&backup), Some(first_bytes));
    }

    #[test]
    fn saving_identical_bytes_does_not_create_backups() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let paths = paths();
        save_ok(
            &fs,
            &clock,
            &paths,
            &Config::default(),
            &ValidationContext::empty(),
        );
        let saved = save_ok(
            &fs,
            &clock,
            &paths,
            &Config::default(),
            &ValidationContext::empty(),
        );
        assert!(saved.backup.is_none());
        assert_eq!(
            fs.ops_named("rename").len(),
            4,
            "two atomic writes per save"
        );
    }

    #[test]
    fn backups_are_rotated_to_the_limit() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let paths = paths();
        for index in 0..(MAX_BACKUPS + 2) {
            clock.advance(5);
            let mut config = Config::default();
            config.categories[0].name = Some(format!("run-{index}"));
            save_ok(&fs, &clock, &paths, &config, &ValidationContext::empty());
        }
        let backups: Vec<PathBuf> = fs
            .list_dir(&paths.backups_dir)
            .expect("list backups")
            .into_iter()
            .filter(|path| backup_timestamp(path).is_some())
            .collect();
        assert_eq!(backups.len(), MAX_BACKUPS);
        assert!(fs.get(paths.last_good_file()).is_some());
    }

    #[test]
    fn validation_errors_block_the_write() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let paths = paths();
        let mut config = Config::default();
        config.categories[1].items.push(
            serde_json::from_value(json!({"type": "url",
                "id": "22222222-2222-4222-8222-222222222222",
                "name": "bad", "url": "ftp://example.com"}))
            .expect("url item"),
        );
        let error = save(&fs, &clock, &paths, &config, &ValidationContext::empty())
            .expect_err("invalid config must not be saved");
        let issues = error.validation_issues().expect("validation issues");
        assert!(issues
            .iter()
            .any(|issue| issue.code == IssueCode::UnsupportedUrlScheme));
        assert!(fs.get(&paths.config_file).is_none());
        assert!(fs.get(paths.last_good_file()).is_none());
        assert!(
            fs.ops().is_empty(),
            "validation failures must not touch the filesystem: {:?}",
            fs.ops()
        );
    }

    #[test]
    fn a_future_schema_version_is_never_overwritten() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let paths = paths();
        let future = br#"{"schemaVersion": 2}"#.to_vec();
        fs.put(paths.config_file.clone(), future.clone());

        let error = save(
            &fs,
            &clock,
            &paths,
            &Config::default(),
            &ValidationContext::empty(),
        )
        .expect_err("future config must not be overwritten");
        assert!(matches!(
            error,
            ConfigError::UnsupportedSchemaVersion {
                found: 2,
                supported: 1
            }
        ));
        assert_eq!(fs.get(&paths.config_file), Some(future));
    }

    #[test]
    fn load_falls_back_to_last_good_when_the_live_file_is_corrupt() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let paths = paths();
        let mut good = Config::default();
        good.categories[0].name = Some("good".to_string());
        save_ok(&fs, &clock, &paths, &good, &ValidationContext::empty());

        fs.put(paths.config_file.clone(), b"garbage".to_vec());
        let loaded = load(&fs, &clock, &paths);
        assert_eq!(loaded.source, LoadSource::LastGood);
        assert_eq!(loaded.config, good);
        assert!(loaded
            .problems
            .iter()
            .any(|problem| problem.contains("last-good")));
    }

    #[test]
    fn load_falls_back_to_last_good_when_the_live_file_is_missing() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let paths = paths();
        save_ok(
            &fs,
            &clock,
            &paths,
            &Config::default(),
            &ValidationContext::empty(),
        );
        fs.remove_file(&paths.config_file)
            .expect("remove live config");

        let loaded = load(&fs, &clock, &paths);
        assert_eq!(loaded.source, LoadSource::LastGood);
        assert_eq!(loaded.config, Config::default());
    }

    #[test]
    fn load_reports_unreadable_io_and_uses_defaults() {
        let fs = MemFs::new();
        fs.fail_reads.set(true);
        let clock = FakeClock::new(1_000);
        let loaded = load(&fs, &clock, &paths());
        assert_eq!(loaded.source, LoadSource::Defaults);
        assert!(loaded
            .problems
            .iter()
            .any(|problem| problem.contains("could not read")));
    }

    #[test]
    fn load_rejects_a_future_schema_version_and_keeps_the_file() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let paths = paths();
        let future = serde_json::to_vec(&json!({"schemaVersion": 9})).expect("json");
        fs.put(paths.config_file.clone(), future.clone());
        let loaded = load(&fs, &clock, &paths);
        assert_eq!(loaded.source, LoadSource::Defaults);
        assert!(loaded
            .problems
            .iter()
            .any(|problem| problem.contains("schemaVersion 9")));
        assert_eq!(fs.get(&paths.config_file), Some(future));
    }

    #[test]
    fn load_rejects_missing_or_non_integer_schema_version() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let paths = paths();
        fs.put(paths.config_file.clone(), br#"{"categories": []}"#.to_vec());
        let loaded = load(&fs, &clock, &paths);
        assert!(loaded
            .problems
            .iter()
            .any(|problem| problem.contains("missing an integer schemaVersion")));

        fs.put(
            paths.config_file.clone(),
            br#"{"schemaVersion": "1"}"#.to_vec(),
        );
        let loaded = load(&fs, &clock, &paths);
        assert!(loaded
            .problems
            .iter()
            .any(|problem| problem.contains("not a valid integer")));
    }

    #[test]
    fn load_structurally_invalid_current_file_uses_defaults() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let paths = paths();
        fs.put(
            paths.config_file.clone(),
            br#"{"schemaVersion": 1, "settings": {}, "categories": []}"#.to_vec(),
        );
        let loaded = load(&fs, &clock, &paths);
        assert_eq!(loaded.source, LoadSource::Defaults);
        assert!(loaded
            .problems
            .iter()
            .any(|problem| problem.contains("validation error")));
    }

    fn migrate_v0_to_v1(value: &mut Value) -> Result<(), String> {
        let logging = value
            .get_mut("settings")
            .and_then(|settings| settings.get_mut("logging"))
            .and_then(Value::as_object_mut)
            .ok_or_else(|| "missing settings.logging".to_string())?;
        logging.insert("level".to_string(), Value::from("debug"));
        Ok(())
    }

    #[test]
    fn older_files_are_backed_up_and_migrated() {
        let fs = MemFs::new();
        let clock = FakeClock::new(4_000);
        let paths = paths();
        let mut value = Config::default().to_json_value().expect("json value");
        value["schemaVersion"] = json!(0);
        let original = serde_json::to_vec_pretty(&value).expect("bytes");
        fs.put(paths.config_file.clone(), original.clone());

        let migrator = Migrator::v1().with_step(MigrationStep::new(
            0,
            1,
            "v0 -> v1 (logging level)",
            migrate_v0_to_v1,
        ));
        let loaded = load_with_migrator(&fs, &clock, &paths, &migrator);
        assert_eq!(loaded.source, LoadSource::File);
        assert_eq!(loaded.config.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(loaded.config.settings.logging.level, LogLevel::Debug);
        let migration = loaded.migration.expect("migration report");
        assert_eq!(migration.from_version, 0);
        assert_eq!(migration.to_version, 1);
        assert_eq!(migration.steps_applied, 1);
        let pre = fs
            .get(PathBuf::from("/orbit/backups/pre-migrate-4000.json"))
            .expect("pre-migration backup");
        assert_eq!(pre, original);
    }

    #[test]
    fn a_missing_migration_path_falls_back_instead_of_loading() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let paths = paths();
        let mut value = Config::default().to_json_value().expect("json value");
        value["schemaVersion"] = json!(0);
        fs.put(
            paths.config_file.clone(),
            serde_json::to_vec(&value).expect("bytes"),
        );
        let loaded = load(&fs, &clock, &paths);
        assert_eq!(loaded.source, LoadSource::Defaults);
        assert!(loaded
            .problems
            .iter()
            .any(|problem| problem.contains("no migration path")));
    }

    #[test]
    fn self_write_echo_matches_and_expires() {
        let echo = WriteEcho {
            path: PathBuf::from("/orbit/config.json"),
            signature: FileSignature {
                modified_ms: 42,
                size: 10,
                hash: 7,
            },
            written_at_ms: 1_000,
        };
        let meta = FileMeta {
            size: 10,
            modified_ms: 42,
        };
        assert!(echo.matches(Path::new("/orbit/config.json"), meta));
        assert!(!echo.matches(Path::new("/orbit/other.json"), meta));
        assert!(!echo.matches(
            Path::new("/orbit/config.json"),
            FileMeta {
                size: 11,
                modified_ms: 42
            }
        ));
        assert!(echo.is_within_grace(1_000));
        assert!(echo.is_within_grace(1_000 + SELF_WRITE_GRACE_MS));
        assert!(!echo.is_within_grace(1_001 + SELF_WRITE_GRACE_MS));
        assert!(is_self_write(
            &echo,
            Path::new("/orbit/config.json"),
            meta,
            1_200
        ));
        assert!(!is_self_write(
            &echo,
            Path::new("/orbit/config.json"),
            meta,
            2_000
        ));
    }

    #[test]
    fn watch_debouncer_coalesces_events() {
        let mut debouncer = WatchDebouncer::default();
        assert_eq!(debouncer.window_ms(), WATCH_DEBOUNCE_MS);
        assert!(!debouncer.should_reload(0));
        debouncer.note_event(100);
        assert!(!debouncer.should_reload(399));
        debouncer.note_event(300);
        assert!(!debouncer.should_reload(599));
        assert!(debouncer.should_reload(600));
        assert!(!debouncer.should_reload(601));

        debouncer.note_event(10);
        assert!(debouncer.should_reload(310));
    }

    #[test]
    fn merge_import_regenerates_colliding_ids_and_skips_system_items() {
        let current_id = "11111111-1111-4111-8111-111111111111";
        let unique_id = "22222222-2222-4222-8222-222222222222";
        let mut current = Config::default();
        current.categories[0]
            .items
            .push(folder_item(current_id, "existing", "D:/existing"));

        let mut imported = Config::default();
        imported.categories[0]
            .items
            .push(folder_item(current_id, "duplicate", "D:/duplicate"));
        imported.categories[0]
            .items
            .push(folder_item(unique_id, "unique", "D:/unique"));
        imported.categories[0].items.push(
            serde_json::from_value(json!({"type": "system",
                "id": "33333333-3333-4333-8333-333333333333",
                "name": "sys", "action": "win-settings"}))
            .expect("system item"),
        );

        let mut ids = SeqUuidGen::new(500);
        let (merged, report) = merge_import(&current, &imported, &mut ids);
        assert_eq!(report.items_added, 2);
        assert_eq!(report.regenerated.len(), 1);
        assert_eq!(report.regenerated[0].old_id, current_id);
        assert_ne!(report.regenerated[0].new_id, current_id);
        assert!(crate::config::schema::is_valid_uuid(
            &report.regenerated[0].new_id
        ));
        assert_eq!(merged.categories[0].items.len(), 3);
        assert!(merged.categories[0]
            .items
            .iter()
            .all(|item| !item.is_system()));
        let ids: Vec<&str> = merged.item_ids();
        assert_eq!(ids.len(), 3);
        let unique: std::collections::HashSet<&str> = ids.iter().copied().collect();
        assert_eq!(unique.len(), 3, "ids must stay unique: {ids:?}");
    }

    #[test]
    fn merge_import_assigns_ids_to_anonymous_and_matches_categories_by_id() {
        let mut current = Config::default();
        current.categories[0].items.push(folder_item(
            "11111111-1111-4111-8111-111111111111",
            "a",
            "D:/a",
        ));

        let mut imported = Config::default();
        // Deliberately reversed category order: merge must match by id.
        imported.categories.swap(0, 1);
        imported.categories[1].items.push(
            serde_json::from_value(json!({"type": "folder", "id": "", "name": "no id",
                "path": "D:/noid"}))
            .expect("anonymous item"),
        );

        let mut ids = SeqUuidGen::new(900);
        let (merged, report) = merge_import(&current, &imported, &mut ids);
        assert_eq!(report.items_added, 1);
        assert_eq!(report.regenerated[0].old_id, "");
        assert_eq!(merged.categories[0].items.len(), 2);
        assert_eq!(merged.categories[1].items.len(), 0);
        assert!(merged.categories[0].items[1].id().is_some());
    }

    #[test]
    fn content_hash_is_fnv1a_64() {
        assert_eq!(content_hash(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(content_hash(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_ne!(content_hash(b"abc"), content_hash(b"abd"));
    }

    #[test]
    fn config_paths_follow_the_documented_layout() {
        let paths = ConfigPaths::from_config_file("C:/data/orbit/config.json");
        assert_eq!(paths.backups_dir, PathBuf::from("C:/data/orbit/backups"));
        assert_eq!(
            paths.last_good_file(),
            PathBuf::from("C:/data/orbit/backups/last-good.json")
        );
        assert_eq!(
            paths.backup_file(7),
            PathBuf::from("C:/data/orbit/backups/config-7.json")
        );
        assert_eq!(
            paths.pre_migration_file(11),
            PathBuf::from("C:/data/orbit/backups/pre-migrate-11.json")
        );
        assert_eq!(
            paths.invalid_copy_file(42),
            PathBuf::from("C:/data/orbit/config.invalid-42.json")
        );
    }

    #[test]
    fn save_surfaces_icon_warnings_without_blocking() {
        let fs = MemFs::new();
        let clock = FakeClock::new(1_000);
        let paths = paths();
        let mut config = Config::default();
        config.categories[0].icon = Icon::asset("missing");
        let env = FakeEnv::new(&[("USERPROFILE", "C:/Users/test")]);
        let shells = FakeShells::new(&[Shell::Cmd, Shell::Powershell]);
        let ctx = ValidationContext {
            env: Some(&env),
            paths: Some(&fs),
            shells: Some(&shells),
            icon_dir: Some("C:/icons"),
        };
        let saved = save_ok(&fs, &clock, &paths, &config, &ctx);
        assert!(saved
            .warnings
            .iter()
            .any(|issue| issue.code == IssueCode::IconAssetMissing));
        assert!(saved
            .warnings
            .iter()
            .all(|issue| issue.severity == Severity::Warning));
        assert!(fs.get(&paths.config_file).is_some());
    }

    #[test]
    fn category_default_is_still_serializable_for_the_api_examples() {
        // Guards the schema default used throughout these tests.
        let category = Category::default_with(crate::config::schema::CategoryId::Files);
        assert_eq!(category.id, crate::config::schema::CategoryId::Files);
        assert!(category.system);
        assert!(category.items.is_empty());
    }
}
