//! Config schema types, validation, migration, round-trip and atomic-write
//! logic (per `docs/DATA-MODEL.md`).
//!
//! The module is platform-independent on purpose: file IO is behind the
//! [`lifecycle::FileSystem`] trait and the clock behind [`lifecycle::Clock`],
//! so every test runs hermetically on Linux with an in-memory mock.
//!
//! Public surface:
//! - [`schema`]: serde model for `schemaVersion = 1`.
//! - [`validate`]: `normalize` + `validate`, typed, field-located issues.
//! - [`lifecycle`]: load/save, migration, atomic write, backups, last-good,
//!   self-write echo and watch debounce, import merge.
//! - `error`: [`ConfigError`].

pub mod error;
pub mod hotkey;
pub mod lifecycle;
pub mod schema;
pub mod validate;

#[cfg(test)]
pub(crate) mod memory;

pub use error::ConfigError;
pub use lifecycle::{
    content_hash, is_self_write, load, load_with_migrator, merge_import, peek_schema_version, save,
    Clock, ConfigPaths, FileMeta, FileSignature, FileSystem, LoadOutcome, LoadSource, MergeReport,
    MigrationReport, MigrationStep, Migrator, RegeneratedId, SaveOutcome, UuidGenerator,
    WatchDebouncer, WriteEcho, MAX_BACKUPS, SELF_WRITE_GRACE_MS, WATCH_DEBOUNCE_MS,
};
pub use schema::{
    is_valid_uuid, AppOrigin, Category, CategoryId, Config, EverythingSettings, HotkeySettings,
    Icon, IconKind, Item, Language, ListarySettings, LogLevel, LoggingSettings, ReducedMotion,
    ResultLimits, SearchEngine, SearchSettings, Settings, Shell, StartupSettings, TakeoverSettings,
    TerminalSettings, ThemeAccent, ThemeLayout, ThemeMode, ThemeSettings, CURRENT_SCHEMA_VERSION,
};
pub use validate::{
    expand_known_vars, normalize, validate, Environment, IssueCode, PathProbe, Severity,
    ShellProbe, ValidationContext, ValidationIssue, ValidationReport, KNOWN_ENV_VARS,
};
