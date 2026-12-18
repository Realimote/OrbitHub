//! Typed errors for the config module.

use std::io;
use std::path::PathBuf;

use crate::config::validate::ValidationIssue;

/// Errors raised while parsing, migrating, loading or saving the config.
///
/// Validation *warnings* are not errors; hard validation failures are reported
/// with [`ConfigError::Invalid`] and carry the located [`ValidationIssue`]s.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("config IO error for {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("config JSON is invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("config is missing an integer schemaVersion")]
    MissingSchemaVersion,
    #[error("config schemaVersion is not a valid integer: {found}")]
    InvalidSchemaVersion { found: String },
    #[error("unsupported config schemaVersion {found}; this build supports up to {supported}")]
    UnsupportedSchemaVersion { found: u32, supported: u32 },
    #[error("no migration path from config schemaVersion {found} to {supported}")]
    MissingMigration { found: u32, supported: u32 },
    #[error("config migration from schemaVersion {from} to {to} failed: {message}")]
    MigrationFailed { from: u32, to: u32, message: String },
    #[error("config has {} validation error(s)", issues.len())]
    Invalid { issues: Vec<ValidationIssue> },
}

impl ConfigError {
    /// Returns the validation issues carried by [`ConfigError::Invalid`].
    pub fn validation_issues(&self) -> Option<&[ValidationIssue]> {
        match self {
            ConfigError::Invalid { issues } => Some(issues),
            _ => None,
        }
    }
}
