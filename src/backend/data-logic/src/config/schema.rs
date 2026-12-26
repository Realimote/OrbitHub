//! Serde model for the `schemaVersion = 1` config document.
//!
//! Contract: `docs/DATA-MODEL.md` §2–§6. Unknown JSON fields are preserved in
//! `unknown` maps so that a GUI round-trip never drops data written by a newer
//! build (`D-002`/`D-003`). The `group` item type is parsed and preserved for
//! v0.2 but never rendered; `system` items are parsed so validation can drop
//! them with a warning.
//!
//! All fields are `camelCase` where the on-disk JSON is camelCase; the fixed
//! category ids and enum values keep the exact spelling from the data-model.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::config::error::ConfigError;

/// On-disk schema version understood by this build.
pub const CURRENT_SCHEMA_VERSION: u32 = 1;

const fn default_true() -> bool {
    true
}

/// The six fixed category ids, in their fixed on-disk order (`D-002`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CategoryId {
    #[serde(rename = "files")]
    Files,
    #[serde(rename = "websites")]
    Websites,
    #[serde(rename = "applications")]
    Applications,
    #[serde(rename = "terminal")]
    Terminal,
    #[serde(rename = "search")]
    Search,
    #[serde(rename = "settings")]
    Settings,
}

impl CategoryId {
    /// Fixed category order for a valid config.
    pub const ALL: [CategoryId; 6] = [
        CategoryId::Files,
        CategoryId::Websites,
        CategoryId::Applications,
        CategoryId::Terminal,
        CategoryId::Search,
        CategoryId::Settings,
    ];

    /// The stable on-disk id string.
    pub const fn as_str(self) -> &'static str {
        match self {
            CategoryId::Files => "files",
            CategoryId::Websites => "websites",
            CategoryId::Applications => "applications",
            CategoryId::Terminal => "terminal",
            CategoryId::Search => "search",
            CategoryId::Settings => "settings",
        }
    }

    /// The default icon name used by the default config.
    pub const fn default_icon(self) -> &'static str {
        match self {
            CategoryId::Files => "folder",
            CategoryId::Websites => "globe",
            CategoryId::Applications => "layout-grid",
            CategoryId::Terminal => "terminal",
            CategoryId::Search => "search",
            CategoryId::Settings => "settings",
        }
    }
}

impl fmt::Display for CategoryId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Icon reference kinds (`DATA-MODEL.md` §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconKind {
    /// Resolve from target: Shell icon / favicon / built-in.
    Auto,
    /// Named Lucide icon.
    Lucide,
    /// Custom PNG copied into the icons dir.
    Asset,
}

/// Unified icon object shared by categories and items (`D-006`).
///
/// The extra `name`/`id` fields are optional because they are only meaningful
/// for the matching kind; validation rejects a missing required one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Icon {
    /// Which icon source this reference selects.
    pub kind: IconKind,
    /// Lucide icon name (only for [`IconKind::Lucide`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Custom asset id (only for [`IconKind::Asset`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Unknown fields preserved for round-trip.
    #[serde(default, flatten)]
    pub unknown: Map<String, Value>,
}

impl Icon {
    /// `{ "kind": "auto" }`.
    pub fn auto() -> Self {
        Self {
            kind: IconKind::Auto,
            name: None,
            id: None,
            unknown: Map::new(),
        }
    }

    /// `{ "kind": "lucide", "name": ... }`.
    pub fn lucide(name: impl Into<String>) -> Self {
        Self {
            kind: IconKind::Lucide,
            name: Some(name.into()),
            id: None,
            unknown: Map::new(),
        }
    }

    /// `{ "kind": "asset", "id": ... }`.
    pub fn asset(id: impl Into<String>) -> Self {
        Self {
            kind: IconKind::Asset,
            name: None,
            id: Some(id.into()),
            unknown: Map::new(),
        }
    }
}

impl Default for Icon {
    fn default() -> Self {
        Self::auto()
    }
}

/// A top-level category (`DATA-MODEL.md` §4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    /// Fixed category id.
    pub id: CategoryId,
    /// `null` = localized default name; a string = user rename.
    #[serde(default)]
    pub name: Option<String>,
    /// Category icon object.
    pub icon: Icon,
    /// Always `true` in v1; validated.
    #[serde(default = "default_true")]
    pub system: bool,
    /// Leaf items for this category.
    #[serde(default)]
    pub items: Vec<Item>,
    /// Unknown fields preserved for round-trip.
    #[serde(default, flatten)]
    pub unknown: Map<String, Value>,
}

impl Category {
    /// Build a default category (localized name, fixed icon, empty items).
    pub fn default_with(id: CategoryId) -> Self {
        Self {
            id,
            name: None,
            icon: Icon::lucide(id.default_icon()),
            system: true,
            items: Vec::new(),
            unknown: Map::new(),
        }
    }
}

/// A single leaf item (`DATA-MODEL.md` §5).
///
/// Internally tagged on `"type"`; unknown fields are captured in the variant's
/// `unknown` map so they survive a save round-trip. `group` is a reserved v0.2
/// type whose payload is kept as-is and never rendered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Item {
    /// Explorer folder shortcut.
    Folder {
        /// Stable UUID.
        id: String,
        /// Display name (non-empty).
        name: String,
        /// Icon reference; defaults to `auto`.
        #[serde(default)]
        icon: Icon,
        /// Extra search keywords.
        #[serde(default)]
        keywords: Vec<String>,
        /// `false` hides the item from the ring and the index.
        #[serde(default = "default_true")]
        enabled: bool,
        /// Optional subtitle.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subtitle: Option<String>,
        /// Absolute folder path (env vars may be used).
        path: String,
        /// Open the folder in a new Explorer window.
        #[serde(default, rename = "openInNewWindow")]
        open_in_new_window: bool,
        /// Unknown fields preserved for round-trip.
        #[serde(default, flatten)]
        unknown: Map<String, Value>,
    },
    /// Website shortcut.
    Url {
        /// Stable UUID.
        id: String,
        /// Display name (non-empty).
        name: String,
        /// Icon reference; defaults to `auto` (favicon).
        #[serde(default)]
        icon: Icon,
        /// Extra search keywords.
        #[serde(default)]
        keywords: Vec<String>,
        /// `false` hides the item from the ring and the index.
        #[serde(default = "default_true")]
        enabled: bool,
        /// Optional subtitle.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subtitle: Option<String>,
        /// `http`/`https` URL.
        url: String,
        /// Unknown fields preserved for round-trip.
        #[serde(default, flatten)]
        unknown: Map<String, Value>,
    },
    /// Application shortcut (exe/lnk or UWP AUMID).
    App {
        /// Stable UUID.
        id: String,
        /// Display name (non-empty).
        name: String,
        /// Icon reference; defaults to `auto`.
        #[serde(default)]
        icon: Icon,
        /// Extra search keywords.
        #[serde(default)]
        keywords: Vec<String>,
        /// `false` hides the item from the ring and the index.
        #[serde(default = "default_true")]
        enabled: bool,
        /// Optional subtitle.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subtitle: Option<String>,
        /// exe/lnk path; mutually optional with `aumid`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        /// Arguments passed as an array (never interpolated into a command line).
        #[serde(default)]
        args: Vec<String>,
        /// Working directory; default `%USERPROFILE%` is applied at launch.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        /// Request UAC on every launch.
        #[serde(default, rename = "runAsAdmin")]
        run_as_admin: bool,
        /// Where the item came from; defaults to `manual`.
        #[serde(default)]
        origin: AppOrigin,
        /// UWP Application User Model Id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        aumid: Option<String>,
        /// Unknown fields preserved for round-trip.
        #[serde(default, flatten)]
        unknown: Map<String, Value>,
    },
    /// Terminal command shortcut.
    Command {
        /// Stable UUID.
        id: String,
        /// Display name (non-empty).
        name: String,
        /// Icon reference; defaults to `auto`.
        #[serde(default)]
        icon: Icon,
        /// Extra search keywords.
        #[serde(default)]
        keywords: Vec<String>,
        /// `false` hides the item from the ring and the index.
        #[serde(default = "default_true")]
        enabled: bool,
        /// Optional subtitle.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subtitle: Option<String>,
        /// Whitelisted shell.
        shell: Shell,
        /// Arguments passed as an array (never interpolated into a command line).
        #[serde(default)]
        args: Vec<String>,
        /// Working directory; empty/missing means `%USERPROFILE%`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        /// Request UAC on every launch.
        #[serde(default, rename = "runAsAdmin")]
        run_as_admin: bool,
        /// Unknown fields preserved for round-trip.
        #[serde(default, flatten)]
        unknown: Map<String, Value>,
    },
    /// Backend-injected system action; never persisted by the GUI.
    ///
    /// `system` items are dropped from a loaded config with a warning
    /// (`D-003`); keeping the variant lets validation locate and report them.
    System {
        /// Stable UUID (injected by the backend, not persisted in v1).
        id: String,
        /// Display name.
        name: String,
        /// Icon reference.
        #[serde(default)]
        icon: Icon,
        /// Extra search keywords.
        #[serde(default)]
        keywords: Vec<String>,
        /// Whether the action is enabled.
        #[serde(default = "default_true")]
        enabled: bool,
        /// Optional subtitle.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subtitle: Option<String>,
        /// `win-settings` / `orbithub-settings`; kept as a string because these
        /// items are dropped and never launched from config.
        action: String,
        /// Unknown fields preserved for round-trip.
        #[serde(default, flatten)]
        unknown: Map<String, Value>,
    },
    /// Reserved v0.2 nested group: payload preserved verbatim, never rendered.
    Group {
        /// Unknown/group payload preserved for round-trip.
        #[serde(default, flatten)]
        unknown: Map<String, Value>,
    },
}

impl Item {
    /// The item type discriminator as spelled on disk.
    pub const fn type_name(&self) -> &'static str {
        match self {
            Item::Folder { .. } => "folder",
            Item::Url { .. } => "url",
            Item::App { .. } => "app",
            Item::Command { .. } => "command",
            Item::System { .. } => "system",
            Item::Group { .. } => "group",
        }
    }

    /// The stable item id; `None` for a preserved-but-not-rendered group.
    pub fn id(&self) -> Option<&str> {
        match self {
            Item::Folder { id, .. }
            | Item::Url { id, .. }
            | Item::App { id, .. }
            | Item::Command { id, .. }
            | Item::System { id, .. } => Some(id),
            Item::Group { .. } => None,
        }
    }

    /// The display name; `None` for a preserved-but-not-rendered group.
    pub fn name(&self) -> Option<&str> {
        match self {
            Item::Folder { name, .. }
            | Item::Url { name, .. }
            | Item::App { name, .. }
            | Item::Command { name, .. }
            | Item::System { name, .. } => Some(name),
            Item::Group { .. } => None,
        }
    }

    /// The icon reference; `None` for a preserved group.
    pub fn icon(&self) -> Option<&Icon> {
        match self {
            Item::Folder { icon, .. }
            | Item::Url { icon, .. }
            | Item::App { icon, .. }
            | Item::Command { icon, .. }
            | Item::System { icon, .. } => Some(icon),
            Item::Group { .. } => None,
        }
    }

    /// Extra search keywords; empty for a preserved group.
    pub fn keywords(&self) -> &[String] {
        match self {
            Item::Folder { keywords, .. }
            | Item::Url { keywords, .. }
            | Item::App { keywords, .. }
            | Item::Command { keywords, .. }
            | Item::System { keywords, .. } => keywords,
            Item::Group { .. } => &[],
        }
    }

    /// Whether the item participates in the ring/index; groups are never rendered.
    pub const fn enabled(&self) -> bool {
        match self {
            Item::Folder { enabled, .. }
            | Item::Url { enabled, .. }
            | Item::App { enabled, .. }
            | Item::Command { enabled, .. }
            | Item::System { enabled, .. } => *enabled,
            Item::Group { .. } => false,
        }
    }

    /// Optional subtitle.
    pub fn subtitle(&self) -> Option<&str> {
        match self {
            Item::Folder { subtitle, .. }
            | Item::Url { subtitle, .. }
            | Item::App { subtitle, .. }
            | Item::Command { subtitle, .. }
            | Item::System { subtitle, .. } => subtitle.as_deref(),
            Item::Group { .. } => None,
        }
    }

    /// Whether this is a reserved `group` item.
    pub const fn is_group(&self) -> bool {
        matches!(self, Item::Group { .. })
    }

    /// Whether this is a backend-injected `system` item.
    pub const fn is_system(&self) -> bool {
        matches!(self, Item::System { .. })
    }

    /// Replace the item id (used when an import merge regenerates a UUID).
    ///
    /// Returns `false` for group items, which carry no id.
    pub fn set_id(&mut self, new_id: String) -> bool {
        let slot = match self {
            Item::Folder { id, .. }
            | Item::Url { id, .. }
            | Item::App { id, .. }
            | Item::Command { id, .. }
            | Item::System { id, .. } => id,
            Item::Group { .. } => return false,
        };
        *slot = new_id;
        true
    }

    /// A normalized identity for duplicate-target warnings and curated/indexed
    /// dedup (`folder`/`app` paths and AUMIDs are case-insensitive on Windows).
    pub fn target_key(&self) -> Option<String> {
        match self {
            Item::Folder { path, .. } => Some(normalize_path_key(path)),
            Item::Url { url, .. } => Some(url.trim().to_string()),
            Item::App { target, aumid, .. } => {
                if let Some(aumid) = aumid.as_deref().filter(|value| !value.trim().is_empty()) {
                    Some(normalize_path_key(aumid))
                } else {
                    target
                        .as_deref()
                        .filter(|value| !value.trim().is_empty())
                        .map(normalize_path_key)
                }
            }
            Item::Command {
                shell,
                args,
                cwd,
                run_as_admin,
                ..
            } => Some(format!(
                "{}\u{0}{}\u{0}{}\u{0}{}",
                shell.as_str(),
                args.join("\u{0}"),
                cwd.as_deref().unwrap_or_default(),
                run_as_admin
            )),
            Item::System { action, .. } => Some(normalize_path_key(action)),
            Item::Group { .. } => None,
        }
    }
}

/// Whether `value` is a canonical UUID string (`8-4-4-4-12` hex digits).
///
/// The data model requires stable UUID item ids; the on-disk check is
/// format-only (any UUID version is accepted for hand-written configs).
pub fn is_valid_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    bytes.iter().enumerate().all(|(index, byte)| match index {
        8 | 13 | 18 | 23 => *byte == b'-',
        _ => byte.is_ascii_hexdigit(),
    })
}

pub fn normalize_path_key(value: &str) -> String {
    let mut key = value.trim().replace('\\', "/").to_lowercase();
    // Trailing separators are cosmetic for dedup, but keep drive roots such as
    // `d:/` (and `/`) intact — they are not the same target as `d:`.
    while key.len() > 1 && key.ends_with('/') && !key.ends_with(":/") {
        key.pop();
    }
    key
}

/// `app.origin` (`DATA-MODEL.md` §5.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppOrigin {
    /// Added by hand in settings.
    #[default]
    Manual,
    /// Imported from the application index.
    Imported,
}

/// Terminal shell whitelist (`DATA-MODEL.md` §5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shell {
    /// Windows `cmd.exe`.
    Cmd,
    /// Windows PowerShell 5.1.
    Powershell,
    /// PowerShell 7 (`pwsh`), only when installed.
    Pwsh,
}

impl Shell {
    /// On-disk spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Shell::Cmd => "cmd",
            Shell::Powershell => "powershell",
            Shell::Pwsh => "pwsh",
        }
    }
}

/// UI language (`DATA-MODEL.md` §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Language {
    /// Follow the system language.
    #[default]
    #[serde(rename = "system")]
    System,
    /// Simplified Chinese.
    #[serde(rename = "zh-CN")]
    ZhCn,
    /// English (US).
    #[serde(rename = "en-US")]
    EnUs,
}

/// Ring/list layout; `list` is accepted but falls back to `ring` in v0.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeLayout {
    /// Radial ring (v0.1).
    #[default]
    Ring,
    /// KRunner-style list (v0.2; accepted + warning in v0.1).
    List,
}

/// Color-mode preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    /// Follow the OS.
    #[default]
    System,
    /// Light.
    Light,
    /// Dark.
    Dark,
}

/// Built-in accent token (`DATA-MODEL.md` §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeAccent {
    /// Default blue.
    #[default]
    Blue,
    /// Violet.
    Violet,
    /// Emerald.
    Emerald,
    /// Amber.
    Amber,
    /// Rose.
    Rose,
    /// Slate.
    Slate,
    /// Derive the accent and tonal surfaces from the local Windows wallpaper.
    Monet,
}

/// Reduced-motion preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReducedMotion {
    /// Follow the OS.
    #[default]
    System,
    /// Force reduced motion.
    Reduce,
    /// Allow motion.
    Allow,
}

/// Web search engine for the Web row (`DATA-MODEL.md` §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchEngine {
    /// Default Bing.
    #[default]
    Bing,
    /// Google.
    Google,
    /// DuckDuckGo.
    #[serde(rename = "duckduckgo")]
    DuckDuckGo,
    /// Baidu.
    Baidu,
}

/// Log level (`DATA-MODEL.md` §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// Errors only.
    Error,
    /// Warnings and errors.
    Warn,
    /// Default.
    #[default]
    Info,
    /// Verbose.
    Debug,
}

/// Theme settings group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ThemeSettings {
    /// Ring/list layout.
    pub layout: ThemeLayout,
    /// Color mode.
    pub mode: ThemeMode,
    /// Accent token.
    pub accent: ThemeAccent,
    /// Experimental neutral material on the six main capsules.
    pub liquid_glass: bool,
    /// Reduced-motion preference.
    pub reduced_motion: ReducedMotion,
    /// Unknown fields preserved for round-trip.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            layout: ThemeLayout::Ring,
            mode: ThemeMode::System,
            accent: ThemeAccent::Blue,
            liquid_glass: false,
            reduced_motion: ReducedMotion::System,
            unknown: Map::new(),
        }
    }
}

/// Win-key takeover toggles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TakeoverSettings {
    /// Take over a bare Win tap.
    pub win_tap: bool,
    /// Take over Win+S.
    pub win_s: bool,
    /// Suspend shortcuts for detected full-screen games.
    pub game_mode: bool,
    /// Additional full-screen process paths. Never used as launch targets.
    pub game_executables: Vec<String>,
    /// Unknown fields preserved for round-trip.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for TakeoverSettings {
    fn default() -> Self {
        Self {
            win_tap: true,
            win_s: true,
            game_mode: false,
            game_executables: Vec::new(),
            unknown: Map::new(),
        }
    }
}

/// Fallback hotkey combos (`DATA-MODEL.md` §3.2). `None` = unbound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HotkeySettings {
    /// Main ring fallback; default `Alt+Space`.
    pub open_main_fallback: Option<String>,
    /// Search fallback; default unbound (Win+S is a system trigger).
    pub open_search_fallback: Option<String>,
    /// Ring/list toggle; hidden/inactive before v0.2.
    pub toggle_list: Option<String>,
    /// Open settings.
    pub open_settings: Option<String>,
    /// Pause/resume Win takeover.
    pub pause_takeover: Option<String>,
    /// Unknown fields preserved for round-trip.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for HotkeySettings {
    fn default() -> Self {
        Self {
            open_main_fallback: Some("Alt+Space".to_string()),
            open_search_fallback: None,
            toggle_list: None,
            open_settings: None,
            pause_takeover: None,
            unknown: Map::new(),
        }
    }
}

/// Startup behavior.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StartupSettings {
    /// Register for autostart (HKCU Run; off by default in portable mode).
    pub autostart: bool,
    /// Show the ring on app start.
    pub show_on_start: bool,
    /// Unknown fields preserved for round-trip.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for StartupSettings {
    fn default() -> Self {
        Self {
            autostart: false,
            show_on_start: false,
            unknown: Map::new(),
        }
    }
}

/// Everything provider toggle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EverythingSettings {
    /// Whether the Everything IPC provider may be probed/used.
    pub enabled: bool,
    /// Unknown fields preserved for round-trip.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for EverythingSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            unknown: Map::new(),
        }
    }
}

/// Listary provider settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListarySettings {
    /// Whether the Listary HTTP provider may be used.
    pub enabled: bool,
    /// Local HTTP API port (1–65535); default 38431.
    pub port: u16,
    /// Unknown fields preserved for round-trip.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for ListarySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            port: 38_431,
            unknown: Map::new(),
        }
    }
}

/// Per-group result caps (`DATA-MODEL.md` §3.1: 8/8/4/1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResultLimits {
    /// Apps cap (1–12), default 8.
    pub apps: u8,
    /// Files cap (1–12), default 8.
    pub files: u8,
    /// Websites cap (1–8), default 4.
    pub websites: u8,
    /// Web row cap (always 1 in v1).
    pub web: u8,
    /// Unknown fields preserved for round-trip.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for ResultLimits {
    fn default() -> Self {
        Self {
            apps: 8,
            files: 8,
            websites: 4,
            web: 1,
            unknown: Map::new(),
        }
    }
}

/// Search settings group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SearchSettings {
    /// Everything provider settings.
    pub everything: EverythingSettings,
    /// Listary provider settings.
    pub listary: ListarySettings,
    /// Suppress uninstall shortcuts in the application index.
    pub exclude_uninstall: bool,
    /// Permit explicit site icon refreshes and retrieval on add.
    pub favicons: bool,
    /// Default engine for the Web row.
    pub engine: SearchEngine,
    /// Per-group result caps.
    pub limits: ResultLimits,
    /// Unknown fields preserved for round-trip.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            everything: EverythingSettings::default(),
            listary: ListarySettings::default(),
            exclude_uninstall: true,
            favicons: true,
            engine: SearchEngine::default(),
            limits: ResultLimits::default(),
            unknown: Map::new(),
        }
    }
}

/// Terminal settings group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TerminalSettings {
    /// Default working directory (env vars may be used).
    pub cwd: String,
    /// Prefer `wt.exe` when installed, otherwise conhost.
    pub prefer_windows_terminal: bool,
    /// Unknown fields preserved for round-trip.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            cwd: "%USERPROFILE%".to_string(),
            prefer_windows_terminal: true,
            unknown: Map::new(),
        }
    }
}

/// Logging settings group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LoggingSettings {
    /// Rolling log level.
    pub level: LogLevel,
    /// Unknown fields preserved for round-trip.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for LoggingSettings {
    fn default() -> Self {
        Self {
            level: LogLevel::Info,
            unknown: Map::new(),
        }
    }
}

/// Top-level `settings` object (`DATA-MODEL.md` §3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Clockwise display order, independent of the canonical categories array.
    #[serde(rename = "ringOrder")]
    pub ring_order: [CategoryId; 6],
    /// Display Orbit Hub before Windows in the settings subring.
    #[serde(rename = "hubFirst")]
    pub hub_first: bool,
    /// Keep the inline editor above ordinary windows. Browse mode always stays on top.
    #[serde(rename = "editorAlwaysOnTop")]
    pub editor_always_on_top: bool,
    /// UI language.
    pub language: Language,
    /// Theme settings.
    pub theme: ThemeSettings,
    /// Win-key takeover toggles.
    pub takeover: TakeoverSettings,
    /// Fallback hotkeys.
    pub hotkeys: HotkeySettings,
    /// Startup behavior.
    pub startup: StartupSettings,
    /// Search settings.
    pub search: SearchSettings,
    /// Terminal settings.
    pub terminal: TerminalSettings,
    /// Logging settings.
    pub logging: LoggingSettings,
    /// Unknown fields preserved for round-trip.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ring_order: CategoryId::ALL,
            hub_first: false,
            editor_always_on_top: true,
            language: Language::System,
            theme: ThemeSettings::default(),
            takeover: TakeoverSettings::default(),
            hotkeys: HotkeySettings::default(),
            startup: StartupSettings::default(),
            search: SearchSettings::default(),
            terminal: TerminalSettings::default(),
            logging: LoggingSettings::default(),
            unknown: Map::new(),
        }
    }
}

/// The full config document (`DATA-MODEL.md` §2, §10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    /// On-disk schema version; current build writes [`CURRENT_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// User settings.
    #[serde(default)]
    pub settings: Settings,
    /// The six fixed categories, in fixed order.
    #[serde(default)]
    pub categories: Vec<Category>,
    /// Unknown fields preserved for round-trip.
    #[serde(default, flatten)]
    pub unknown: Map<String, Value>,
}

impl Config {
    /// The first-run default config: six empty categories + default settings.
    ///
    /// Mirrors `DATA-MODEL.md` §2 (categories) and §3 (settings defaults).
    pub fn default_with_categories() -> Self {
        let categories = CategoryId::ALL
            .iter()
            .copied()
            .map(Category::default_with)
            .collect();
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            settings: Settings::default(),
            categories,
            unknown: Map::new(),
        }
    }

    /// Parse a config from a JSON string (no migration; see `lifecycle`).
    pub fn from_json_str(json: &str) -> Result<Self, ConfigError> {
        Ok(serde_json::from_str(json)?)
    }

    /// Parse a config from an already-parsed JSON value.
    pub fn from_json_value(value: Value) -> Result<Self, ConfigError> {
        Ok(serde_json::from_value(value)?)
    }

    /// Serialize to a JSON value.
    pub fn to_json_value(&self) -> Result<Value, ConfigError> {
        Ok(serde_json::to_value(self)?)
    }

    /// Serialize to a 2-space pretty JSON document with a trailing newline.
    pub fn to_json_string(&self) -> Result<String, ConfigError> {
        let mut json = serde_json::to_string_pretty(self)?;
        json.push('\n');
        Ok(json)
    }

    /// Serialize to the exact bytes that are written to disk.
    pub fn to_json_bytes(&self) -> Result<Vec<u8>, ConfigError> {
        Ok(self.to_json_string()?.into_bytes())
    }

    /// All item ids across all categories (groups have no id and are skipped).
    pub fn item_ids(&self) -> Vec<&str> {
        self.categories
            .iter()
            .flat_map(|category| category.items.iter())
            .filter_map(Item::id)
            .collect()
    }
}

impl Default for Config {
    fn default() -> Self {
        Self::default_with_categories()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn default_config() -> Config {
        Config::default()
    }

    #[test]
    fn default_config_has_six_categories_in_fixed_order() {
        let config = default_config();
        assert_eq!(config.schema_version, CURRENT_SCHEMA_VERSION);
        let ids: Vec<CategoryId> = config
            .categories
            .iter()
            .map(|category| category.id)
            .collect();
        assert_eq!(ids, CategoryId::ALL.to_vec());
        for category in &config.categories {
            assert!(category.items.is_empty());
            assert!(category.system);
            assert!(category.name.is_none());
            assert_eq!(category.icon.kind, IconKind::Lucide);
        }
    }

    #[test]
    fn default_settings_match_data_model() {
        let settings = Settings::default();
        assert_eq!(settings.language, Language::System);
        assert_eq!(settings.theme.layout, ThemeLayout::Ring);
        assert_eq!(settings.theme.mode, ThemeMode::System);
        assert_eq!(settings.theme.accent, ThemeAccent::Blue);
        assert!(!settings.theme.liquid_glass);
        assert_eq!(settings.theme.reduced_motion, ReducedMotion::System);
        assert!(settings.takeover.win_tap);
        assert!(settings.takeover.win_s);
        assert_eq!(
            settings.hotkeys.open_main_fallback.as_deref(),
            Some("Alt+Space")
        );
        assert!(settings.hotkeys.open_search_fallback.is_none());
        assert!(settings.hotkeys.toggle_list.is_none());
        assert!(settings.hotkeys.open_settings.is_none());
        assert!(settings.hotkeys.pause_takeover.is_none());
        assert!(!settings.startup.autostart);
        assert!(!settings.startup.show_on_start);
        assert!(settings.search.everything.enabled);
        assert!(settings.search.listary.enabled);
        assert_eq!(settings.search.listary.port, 38_431);
        assert_eq!(settings.search.engine, SearchEngine::Bing);
        assert_eq!(settings.search.limits.apps, 8);
        assert_eq!(settings.search.limits.files, 8);
        assert_eq!(settings.search.limits.websites, 4);
        assert_eq!(settings.search.limits.web, 1);
        assert_eq!(settings.terminal.cwd, "%USERPROFILE%");
        assert!(settings.terminal.prefer_windows_terminal);
        assert_eq!(settings.logging.level, LogLevel::Info);
    }

    #[test]
    fn default_config_round_trips_through_json() {
        let config = default_config();
        let json = config.to_json_string().expect("serialize");
        let parsed = Config::from_json_str(&json).expect("deserialize");
        assert_eq!(parsed, config);
    }

    #[test]
    fn unknown_fields_are_preserved_on_round_trip() {
        let input = json!({
            "schemaVersion": 1,
            "futureTopLevel": {"a": 1},
            "settings": {
                "futureSetting": "keep-me",
                "theme": {"layout": "ring", "mode": "dark", "accent": "blue",
                          "reducedMotion": "system", "futureTheme": [1, 2, 3]},
                "search": {"engine": "bing",
                           "limits": {"apps": 8, "files": 8, "websites": 4, "web": 1,
                                      "futureLimit": true},
                           "everything": {"enabled": true},
                           "listary": {"enabled": true, "port": 38431}}
            },
            "categories": [
                {"id": "files", "name": null, "icon": {"kind": "lucide", "name": "folder"},
                 "system": true, "futureCategory": "x",
                 "items": [{"id": "11111111-1111-4111-8111-111111111111",
                            "type": "folder", "name": "Projects", "path": "D:/Projects",
                            "futureItem": {"nested": ["v"]}}]},
                {"id": "websites", "name": null, "icon": {"kind": "lucide", "name": "globe"},
                 "system": true, "items": []},
                {"id": "applications", "name": null,
                 "icon": {"kind": "lucide", "name": "layout-grid"}, "system": true, "items": []},
                {"id": "terminal", "name": null, "icon": {"kind": "lucide", "name": "terminal"},
                 "system": true, "items": []},
                {"id": "search", "name": null, "icon": {"kind": "lucide", "name": "search"},
                 "system": true, "items": []},
                {"id": "settings", "name": null, "icon": {"kind": "lucide", "name": "settings"},
                 "system": true, "items": []}
            ]
        });
        let config = Config::from_json_value(input).expect("parse");
        let value = config.to_json_value().expect("serialize");
        assert_eq!(value["futureTopLevel"], json!({"a": 1}));
        assert_eq!(value["settings"]["futureSetting"], "keep-me");
        assert_eq!(value["settings"]["theme"]["futureTheme"], json!([1, 2, 3]));
        assert_eq!(value["settings"]["search"]["limits"]["futureLimit"], true);
        assert_eq!(value["categories"][0]["futureCategory"], "x");
        assert_eq!(
            value["categories"][0]["items"][0]["futureItem"],
            json!({"nested": ["v"]})
        );
    }

    #[test]
    fn name_null_and_user_rename_round_trip() {
        let mut config = default_config();
        config.categories[0].name = None;
        config.categories[1].name = Some("我的网站".to_string());
        let parsed = Config::from_json_str(&config.to_json_string().expect("serialize"))
            .expect("deserialize");
        assert!(parsed.categories[0].name.is_none());
        assert_eq!(parsed.categories[1].name.as_deref(), Some("我的网站"));
    }

    #[test]
    fn all_item_types_parse_and_round_trip() {
        for item in all_item_types() {
            let config = wrap_item(item.clone());
            let json = config.to_json_string().expect("serialize");
            let parsed = Config::from_json_str(&json).expect("deserialize");
            assert_eq!(
                parsed.categories[0].items.first().cloned(),
                Some(item.clone()),
                "round-trip failed for {} item: {json}",
                item.type_name()
            );
        }
    }

    #[test]
    fn group_item_payload_is_preserved_verbatim() {
        let raw = json!({
            "type": "group",
            "id": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
            "name": "Nested (v0.2)",
            "items": [{"type": "url", "url": "https://example.com"}]
        });
        let item: Item = serde_json::from_value(raw.clone()).expect("parse group");
        assert!(item.is_group());
        assert_eq!(item.id(), None);
        let serialized = serde_json::to_value(&item).expect("serialize group");
        assert_eq!(serialized["name"], "Nested (v0.2)");
        assert_eq!(serialized["items"], raw["items"]);
    }

    #[test]
    fn system_item_parses_for_validation_but_is_typed() {
        let raw = json!({
            "type": "system",
            "id": "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
            "name": "WinSys Settings",
            "action": "win-settings"
        });
        let item: Item = serde_json::from_value(raw).expect("parse system");
        assert!(item.is_system());
        assert_eq!(item.type_name(), "system");
    }

    #[test]
    fn unknown_item_type_is_a_parse_error() {
        let raw = json!({
            "schemaVersion": 1,
            "categories": [{"id": "files", "name": null,
                            "icon": {"kind": "lucide", "name": "folder"},
                            "system": true,
                            "items": [{"type": "wat", "id": "x", "name": "x"}]}]
        });
        assert!(Config::from_json_value(raw).is_err());
    }

    #[test]
    fn missing_required_item_field_is_a_parse_error() {
        let raw = json!({
            "schemaVersion": 1,
            "categories": [{"id": "files", "name": null,
                            "icon": {"kind": "lucide", "name": "folder"},
                            "system": true,
                            "items": [{"type": "folder", "id": "x", "name": "x"}]}]
        });
        assert!(Config::from_json_value(raw).is_err());
    }

    #[test]
    fn category_icon_is_required_but_item_icon_defaults_to_auto() {
        let raw = json!({
            "schemaVersion": 1,
            "categories": [{"id": "files", "name": null, "system": true,
                            "items": [{"id": "11111111-1111-4111-8111-111111111111",
                                       "type": "url", "name": "x",
                                       "url": "https://example.com"}]}]
        });
        assert!(Config::from_json_value(raw).is_err());

        let ok = json!({
            "schemaVersion": 1,
            "categories": [{"id": "files", "name": null,
                            "icon": {"kind": "lucide", "name": "folder"},
                            "system": true,
                            "items": [{"id": "11111111-1111-4111-8111-111111111111",
                                       "type": "url", "name": "x",
                                       "url": "https://example.com"}]}]
        });
        let config = Config::from_json_value(ok).expect("parse");
        assert_eq!(config.categories[0].items[0].icon(), Some(&Icon::auto()));
    }

    #[test]
    fn icon_variants_round_trip() {
        for icon in [Icon::auto(), Icon::lucide("folder"), Icon::asset("a1b2c3")] {
            let json = serde_json::to_string(&icon).expect("serialize icon");
            let parsed: Icon = serde_json::from_str(&json).expect("deserialize icon");
            assert_eq!(parsed, icon, "icon round-trip failed: {json}");
        }
        assert_eq!(
            serde_json::to_value(Icon::auto()).expect("serialize"),
            json!({"kind": "auto"})
        );
        assert_eq!(
            serde_json::to_value(Icon::lucide("folder")).expect("serialize"),
            json!({"kind": "lucide", "name": "folder"})
        );
    }

    #[test]
    fn invalid_enum_values_are_parse_errors() {
        let invalid_items = [
            json!({"type": "folder", "id": "x", "name": "x", "path": "D:/x",
                   "icon": {"kind": "emoji"}}),
            json!({"type": "app", "id": "x", "name": "x", "origin": "stolen"}),
            json!({"type": "command", "id": "x", "name": "x", "shell": "bash"}),
        ];
        for raw in invalid_items {
            assert!(serde_json::from_value::<Item>(raw).is_err());
        }
        assert!(serde_json::from_value::<Language>(json!("ja-JP")).is_err());
        assert!(serde_json::from_value::<ThemeLayout>(json!("carousel")).is_err());
    }

    fn all_item_types() -> Vec<Item> {
        vec![
            Item::Folder {
                id: "11111111-1111-4111-8111-111111111111".to_string(),
                name: "Projects".to_string(),
                icon: Icon::auto(),
                keywords: vec!["code".to_string()],
                enabled: true,
                subtitle: Some("D:/Projects".to_string()),
                path: "D:/Projects".to_string(),
                open_in_new_window: true,
                unknown: Map::new(),
            },
            Item::Url {
                id: "22222222-2222-4222-8222-222222222222".to_string(),
                name: "GitHub".to_string(),
                icon: Icon::auto(),
                keywords: Vec::new(),
                enabled: true,
                subtitle: None,
                url: "https://github.com".to_string(),
                unknown: Map::new(),
            },
            Item::App {
                id: "33333333-3333-4333-8333-333333333333".to_string(),
                name: "Example".to_string(),
                icon: Icon::lucide("app-window"),
                keywords: Vec::new(),
                enabled: false,
                subtitle: None,
                target: Some("C:/Program Files/Example/Example.exe".to_string()),
                args: vec!["--new-window".to_string()],
                cwd: Some("%USERPROFILE%".to_string()),
                run_as_admin: true,
                origin: AppOrigin::Manual,
                aumid: None,
                unknown: Map::new(),
            },
            Item::Command {
                id: "44444444-4444-4444-8444-444444444444".to_string(),
                name: "PowerShell".to_string(),
                icon: Icon::lucide("terminal"),
                keywords: Vec::new(),
                enabled: true,
                subtitle: None,
                shell: Shell::Powershell,
                args: Vec::new(),
                cwd: Some("%USERPROFILE%".to_string()),
                run_as_admin: false,
                unknown: Map::new(),
            },
        ]
    }

    fn wrap_item(item: Item) -> Config {
        let mut config = default_config();
        config.categories[0].items.push(item);
        config
    }
}
