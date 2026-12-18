//! Platform-independent Orbit Hub backend. Native adapters live in the application.
//!
//! Modules:
//! - [`config`]: config schema types, validation, migration, round-trip,
//!   atomic-write logic (per docs/DATA-MODEL.md).
//! - [`ranking`]: search ranking, matchTier, dedup, pinyin-initials layer
//!   (per docs/SEARCH.md).

pub mod config;
pub mod ranking;
