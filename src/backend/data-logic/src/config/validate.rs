//! Config normalization and validation (`DATA-MODEL.md` §7, `D-005`).
//!
//! [`normalize`] applies the non-destructive v1 downgrades that the data model
//! requires (drop `system` items, drop items from the backend-injected
//! `search`/`settings` categories, force `system: true`, fall back `list` →
//! `ring`) and reports each downgrade as a warning.
//!
//! [`validate`] then checks structure and reports *field-located* issues
//! (`categories[0].items[2].url`). It never panics and never performs IO: path
//! existence is checked through [`PathProbe`] and environment variables through
//! [`Environment`], both injected. Path existence is a **warning**, never an
//! error, so offline/removable drives and unmounted VHDs still load.

use std::collections::HashMap;

use crate::config::schema::{
    Category, CategoryId, Config, Icon, IconKind, Item, Shell, ThemeLayout, CURRENT_SCHEMA_VERSION,
};

/// Environment variables that the data model allows expanding (`DATA-MODEL.md`
/// §9). Other `%VAR%` spellings are preserved verbatim and reported when a path
/// cannot be verified.
pub const KNOWN_ENV_VARS: [&str; 7] = [
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "WINDIR",
    "TEMP",
];

/// Issue severity. Only [`Severity::Error`] blocks a load/save.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// The config is usable but something was downgraded or cannot be verified.
    Warning,
    /// The config violates a locked rule and must not be written.
    Error,
}

/// Machine-readable issue classes. UI can localize from these instead of
/// parsing messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IssueCode {
    /// `schemaVersion` is not the version this build supports.
    UnsupportedSchemaVersion,
    /// `categories` does not contain exactly six entries.
    CategoriesCount,
    /// A fixed category id is missing.
    CategoriesMissing,
    /// A fixed category id appears in the wrong position.
    CategoryOrder,
    /// A fixed category id appears more than once.
    CategoryIdDuplicate,
    /// A category `name` is an empty string.
    EmptyCategoryName,
    /// `category.system` is not `true`.
    CategorySystemFalse,
    /// `category.system` was forced back to `true` during normalization.
    CategorySystemForced,
    /// An item was dropped because `search`/`settings` items are injected.
    SystemCategoryItemsDropped,
    /// An item `name` is empty.
    EmptyItemName,
    /// An item `id` is not a UUID.
    InvalidItemId,
    /// An item `id` duplicates an earlier item.
    DuplicateItemId,
    /// A folder `path` is empty.
    EmptyFolderPath,
    /// A folder `path` is relative.
    RelativeFolderPath,
    /// A referenced file/folder does not exist (warning only).
    MissingPath,
    /// Two items resolve to the same target (warning only).
    DuplicateTarget,
    /// A URL is malformed.
    InvalidUrl,
    /// A URL scheme is not `http`/`https`.
    UnsupportedUrlScheme,
    /// An app item has neither `target` nor `aumid`.
    AppTargetMissing,
    /// A command `cwd` is an empty string.
    EmptyCommandCwd,
    /// A `pwsh` command item is used but PowerShell 7 is not installed.
    PwshUnavailable,
    /// A reserved v0.2 `group` item is present (never rendered in v1).
    GroupItemNotRendered,
    /// A `system` item is persisted in the config (backend-injected only).
    SystemItemPresent,
    /// A `system` item was dropped during normalization.
    SystemItemDropped,
    /// `theme.layout = list` fell back to `ring` in v0.1.
    ThemeLayoutFallback,
    /// A Lucide icon reference is empty/invalid.
    InvalidLucideIcon,
    /// An asset icon reference is empty/path-traversing/invalid.
    InvalidIconAsset,
    /// An asset icon file is missing from the icons directory.
    IconAssetMissing,
    /// A path could not be checked because an environment variable is unresolved.
    UnexpandedVariable,
    /// `search.listary.port` is outside 1–65535.
    ListaryPortOutOfRange,
    /// A search limit is outside its v1 range.
    LimitsOutOfRange,
    /// A hotkey combo string is empty.
    EmptyHotkey,
    /// Invalid combination or duplicate action binding.
    InvalidHotkey,
    /// A custom game requires a full executable path.
    InvalidGamePath,
    /// `terminal.cwd` is empty.
    EmptyTerminalCwd,
    /// The last-good config was used after the primary file failed.
    LastGoodFallback,
    /// Built-in defaults were used because no usable config was found.
    DefaultsFallback,
}

/// One located validation finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    /// Warning or error.
    pub severity: Severity,
    /// JSON-ish field path, e.g. `categories[0].items[2].url`.
    pub path: String,
    /// Machine-readable class.
    pub code: IssueCode,
    /// Human-readable explanation (English in the spike; UI localizes by code).
    pub message: String,
}

impl ValidationIssue {
    /// Whether this finding blocks a save/load.
    pub const fn is_error(&self) -> bool {
        matches!(self.severity, Severity::Error)
    }
}

/// Collection of findings, retained in discovery order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidationReport {
    /// All findings, warnings and errors together.
    pub issues: Vec<ValidationIssue>,
}

impl ValidationReport {
    /// Whether any finding is an error.
    pub fn has_errors(&self) -> bool {
        self.issues.iter().any(ValidationIssue::is_error)
    }

    /// Whether the config is acceptable (no errors).
    pub fn is_valid(&self) -> bool {
        !self.has_errors()
    }

    /// Iterate errors only.
    pub fn errors(&self) -> impl Iterator<Item = &ValidationIssue> {
        self.issues.iter().filter(|issue| issue.is_error())
    }

    /// Iterate warnings only.
    pub fn warnings(&self) -> impl Iterator<Item = &ValidationIssue> {
        self.issues.iter().filter(|issue| !issue.is_error())
    }

    /// Append every finding of another report.
    pub fn extend(&mut self, other: ValidationReport) {
        self.issues.extend(other.issues);
    }

    fn issue(
        &mut self,
        severity: Severity,
        code: IssueCode,
        path: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.issues.push(ValidationIssue {
            severity,
            path: path.into(),
            code,
            message: message.into(),
        });
    }

    /// Record an error.
    pub fn error(&mut self, code: IssueCode, path: impl Into<String>, message: impl Into<String>) {
        self.issue(Severity::Error, code, path, message);
    }

    /// Record a warning.
    pub fn warning(
        &mut self,
        code: IssueCode,
        path: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.issue(Severity::Warning, code, path, message);
    }
}

/// Injected path-existence probe (`Path::exists` in production, memory map in
/// tests). Receives the env-expanded path string as written in the config.
pub trait PathProbe {
    /// Whether the path exists. Must never panic.
    fn exists(&self, path: &str) -> bool;
}

/// Injected environment access for `%VAR%` expansion.
pub trait Environment {
    /// Value of an environment variable, if set.
    fn var(&self, name: &str) -> Option<String>;
}

/// Injected shell availability probe (`where pwsh`, etc. in production).
pub trait ShellProbe {
    /// Whether the shell executable is installed.
    fn is_available(&self, shell: Shell) -> bool;
}

/// Everything validation may need from the platform, all optional so the pure
/// logic can validate structurally without touching the OS.
#[derive(Clone, Copy, Default)]
pub struct ValidationContext<'a> {
    /// Environment for `%VAR%` expansion; `None` = cannot expand.
    pub env: Option<&'a dyn Environment>,
    /// Path-existence probe; `None` = skip existence warnings.
    pub paths: Option<&'a dyn PathProbe>,
    /// Shell-availability probe; `None` = skip `pwsh` warning.
    pub shells: Option<&'a dyn ShellProbe>,
    /// Icons directory used to warn about missing asset PNGs.
    pub icon_dir: Option<&'a str>,
}

impl<'a> ValidationContext<'a> {
    /// A context with no platform probes: structural validation only.
    pub const fn empty() -> Self {
        Self {
            env: None,
            paths: None,
            shells: None,
            icon_dir: None,
        }
    }
}

/// Apply the v1 downgrades required by the data model and report them.
///
/// Must run before [`validate`] on configs read from disk or incoming from the
/// frontend; saving always normalizes first so the file on disk is canonical.
pub fn normalize(config: &mut Config) -> ValidationReport {
    let mut report = ValidationReport::default();

    if config.settings.theme.layout == ThemeLayout::List {
        config.settings.theme.layout = ThemeLayout::Ring;
        report.warning(
            IssueCode::ThemeLayoutFallback,
            "settings.theme.layout",
            "theme.layout = \"list\" is not implemented in v0.1; falling back to \"ring\"",
        );
    }

    for (category_index, category) in config.categories.iter_mut().enumerate() {
        if !category.system {
            category.system = true;
            report.warning(
                IssueCode::CategorySystemForced,
                format!("categories[{category_index}].system"),
                "category.system must be true in v1; value forced back to true",
            );
        }

        let injected = matches!(category.id, CategoryId::Search | CategoryId::Settings);
        let mut kept = Vec::with_capacity(category.items.len());
        for (item_index, item) in category.items.drain(..).enumerate() {
            let item_path = format!("categories[{category_index}].items[{item_index}]");
            if injected {
                report.warning(
                    IssueCode::SystemCategoryItemsDropped,
                    item_path,
                    format!(
                        "category `{}` items are injected by the backend and cannot be persisted; item dropped",
                        category.id
                    ),
                );
                continue;
            }
            if item.is_system() {
                report.warning(
                    IssueCode::SystemItemDropped,
                    item_path,
                    "system items are injected by the backend; item dropped",
                );
                continue;
            }
            kept.push(item);
        }
        category.items = kept;
    }

    report
}

/// Validate a normalized config. Warnings are non-blocking; errors are located
/// by field path and block the load/save.
pub fn validate(config: &Config, ctx: &ValidationContext<'_>) -> ValidationReport {
    let mut report = ValidationReport::default();

    if config.schema_version != CURRENT_SCHEMA_VERSION {
        report.error(
            IssueCode::UnsupportedSchemaVersion,
            "schemaVersion",
            format!(
                "schemaVersion {} is not supported; this build supports {}",
                config.schema_version, CURRENT_SCHEMA_VERSION
            ),
        );
    }

    let mut state = ValidationState::default();
    validate_categories(config, ctx, &mut state, &mut report);
    validate_settings(&config.settings, ctx, &mut report);

    report
}

#[derive(Default)]
struct ValidationState {
    ids: HashMap<String, String>,
    targets: HashMap<String, String>,
}

fn validate_categories(
    config: &Config,
    ctx: &ValidationContext<'_>,
    state: &mut ValidationState,
    report: &mut ValidationReport,
) {
    if !CategoryId::ALL
        .iter()
        .all(|id| config.settings.ring_order.contains(id))
    {
        report.error(
            IssueCode::CategoryOrder,
            "settings.ringOrder",
            "ringOrder must contain each category once".to_owned(),
        );
    }
    if config.categories.len() != CategoryId::ALL.len() {
        report.error(
            IssueCode::CategoriesCount,
            "categories",
            format!(
                "categories must contain exactly {} entries, found {}",
                CategoryId::ALL.len(),
                config.categories.len()
            ),
        );
    }

    let mut first_seen: HashMap<CategoryId, usize> = HashMap::new();
    for (index, category) in config.categories.iter().enumerate() {
        if let Some(previous) = first_seen.insert(category.id, index) {
            report.error(
                IssueCode::CategoryIdDuplicate,
                format!("categories[{index}].id"),
                format!(
                    "category id `{}` already appeared at categories[{previous}]",
                    category.id
                ),
            );
        }
    }

    for (expected_index, expected_id) in CategoryId::ALL.iter().copied().enumerate() {
        match config.categories.get(expected_index) {
            Some(category) if category.id == expected_id => {}
            Some(category) => report.error(
                IssueCode::CategoryOrder,
                format!("categories[{expected_index}].id"),
                format!(
                    "expected category `{expected_id}` at position {expected_index}, found `{}`",
                    category.id
                ),
            ),
            None => report.error(
                IssueCode::CategoriesMissing,
                format!("categories[{expected_index}]"),
                format!("missing fixed category `{expected_id}`"),
            ),
        }
    }

    for (category_index, category) in config.categories.iter().enumerate() {
        let category_path = format!("categories[{category_index}]");
        validate_category(category, &category_path, ctx, state, report);
    }
}

fn validate_category(
    category: &Category,
    category_path: &str,
    ctx: &ValidationContext<'_>,
    state: &mut ValidationState,
    report: &mut ValidationReport,
) {
    if let Some(name) = category.name.as_deref() {
        if name.trim().is_empty() {
            report.error(
                IssueCode::EmptyCategoryName,
                format!("{category_path}.name"),
                "category name must be null or a non-empty string",
            );
        }
    }
    if !category.system {
        report.error(
            IssueCode::CategorySystemFalse,
            format!("{category_path}.system"),
            "category.system must be true in v1",
        );
    }
    if category.id == CategoryId::Search && !category.items.is_empty() {
        report.warning(
            IssueCode::SystemCategoryItemsDropped,
            format!("{category_path}.items"),
            "search items are injected by the backend and are dropped",
        );
    }
    validate_icon(
        &category.icon,
        &format!("{category_path}.icon"),
        ctx,
        report,
    );

    for (item_index, item) in category.items.iter().enumerate() {
        let item_path = format!("{category_path}.items[{item_index}]");
        validate_item(item, &item_path, ctx, state, report);
    }
}

fn validate_item(
    item: &Item,
    item_path: &str,
    ctx: &ValidationContext<'_>,
    state: &mut ValidationState,
    report: &mut ValidationReport,
) {
    match item {
        Item::Group { .. } => {
            report.warning(
                IssueCode::GroupItemNotRendered,
                item_path,
                "group items are reserved for v0.2; preserved verbatim but not rendered",
            );
            return;
        }
        Item::System { .. } => {
            report.warning(
                IssueCode::SystemItemPresent,
                item_path,
                "system items are injected by the backend and must not be persisted; they are dropped on load",
            );
            return;
        }
        _ => {}
    }

    if let Some(id) = item.id() {
        if !crate::config::schema::is_valid_uuid(id) {
            report.error(
                IssueCode::InvalidItemId,
                format!("{item_path}.id"),
                format!("item id `{id}` is not a UUID"),
            );
        }
        if let Some(first_seen) = state.ids.get(id).cloned() {
            report.error(
                IssueCode::DuplicateItemId,
                format!("{item_path}.id"),
                format!("item id `{id}` already used at {first_seen}"),
            );
        } else {
            state.ids.insert(id.to_string(), format!("{item_path}.id"));
        }
    }

    if let Some(name) = item.name() {
        if name.trim().is_empty() {
            report.error(
                IssueCode::EmptyItemName,
                format!("{item_path}.name"),
                "item name must be a non-empty string",
            );
        }
    }

    if let Some(icon) = item.icon() {
        validate_icon(icon, &format!("{item_path}.icon"), ctx, report);
    }

    if let Some(key) = item.target_key() {
        if let Some(first_seen) = state.targets.get(&key).cloned() {
            report.warning(
                IssueCode::DuplicateTarget,
                item_path,
                format!("duplicate target already used at {first_seen}: {key}"),
            );
        } else {
            state.targets.insert(key, item_path.to_string());
        }
    }

    match item {
        Item::Folder { path, .. } => {
            validate_folder_path(path, &format!("{item_path}.path"), ctx, report)
        }
        Item::Url { url, .. } => validate_url(url, &format!("{item_path}.url"), report),
        Item::App { target, aumid, .. } => {
            validate_app(target.as_deref(), aumid.as_deref(), item_path, ctx, report)
        }
        Item::Command { shell, cwd, .. } => {
            validate_command(*shell, cwd.as_deref(), item_path, ctx, report)
        }
        Item::System { .. } | Item::Group { .. } => {}
    }
}

fn validate_folder_path(
    raw: &str,
    field_path: &str,
    ctx: &ValidationContext<'_>,
    report: &mut ValidationReport,
) {
    if raw.trim().is_empty() {
        report.error(
            IssueCode::EmptyFolderPath,
            field_path,
            "folder path must be an absolute path",
        );
        return;
    }
    match classify_path(raw) {
        PathAbsoluteness::Absolute => {}
        PathAbsoluteness::Relative => {
            report.error(
                IssueCode::RelativeFolderPath,
                field_path,
                format!("folder path must be absolute: {raw}"),
            );
            return;
        }
        PathAbsoluteness::Unverifiable(reason) => {
            report.warning(IssueCode::UnexpandedVariable, field_path, reason);
            return;
        }
    }
    probe_path(raw, field_path, ctx, report, "folder path");
}

fn validate_url(raw: &str, field_path: &str, report: &mut ValidationReport) {
    match http_url_problem(raw) {
        None => {}
        Some(UrlProblem::UnsupportedScheme(scheme)) => report.error(
            IssueCode::UnsupportedUrlScheme,
            field_path,
            format!("only http/https URLs are allowed, found scheme `{scheme}`"),
        ),
        Some(UrlProblem::Malformed) => report.error(
            IssueCode::InvalidUrl,
            field_path,
            format!("URL could not be parsed: {raw}"),
        ),
    }
}

fn validate_app(
    target: Option<&str>,
    aumid: Option<&str>,
    item_path: &str,
    ctx: &ValidationContext<'_>,
    report: &mut ValidationReport,
) {
    let target = target.filter(|value| !value.trim().is_empty());
    let aumid = aumid.filter(|value| !value.trim().is_empty());
    if target.is_none() && aumid.is_none() {
        report.error(
            IssueCode::AppTargetMissing,
            item_path,
            "app items need at least one of `target` or `aumid`",
        );
        return;
    }
    if let Some(target) = target {
        if looks_like_file_path(target) {
            probe_path(
                target,
                &format!("{item_path}.target"),
                ctx,
                report,
                "app target",
            );
        }
    }
}

fn validate_command(
    shell: Shell,
    cwd: Option<&str>,
    item_path: &str,
    ctx: &ValidationContext<'_>,
    report: &mut ValidationReport,
) {
    if let Some(cwd) = cwd {
        if cwd.trim().is_empty() {
            report.warning(
                IssueCode::EmptyCommandCwd,
                format!("{item_path}.cwd"),
                "empty command cwd; %USERPROFILE% is used at launch",
            );
        } else {
            report.extend(check_expansion(cwd, &format!("{item_path}.cwd"), ctx));
        }
    }
    if shell == Shell::Pwsh {
        if let Some(shells) = ctx.shells {
            if !shells.is_available(Shell::Pwsh) {
                report.warning(
                    IssueCode::PwshUnavailable,
                    format!("{item_path}.shell"),
                    "pwsh item is used but PowerShell 7 is not installed",
                );
            }
        }
    }
}

fn validate_settings(
    settings: &crate::config::schema::Settings,
    ctx: &ValidationContext<'_>,
    report: &mut ValidationReport,
) {
    if settings.theme.layout == ThemeLayout::List {
        report.warning(
            IssueCode::ThemeLayoutFallback,
            "settings.theme.layout",
            "theme.layout = \"list\" is not implemented in v0.1; it falls back to \"ring\"",
        );
    }

    for (i, path) in settings.takeover.game_executables.iter().enumerate() {
        let bytes = path.as_bytes();
        if bytes.len() < 8
            || !bytes[0].is_ascii_alphabetic()
            || bytes[1] != b':'
            || !matches!(bytes[2], b'/' | b'\\')
            || !path.to_ascii_lowercase().ends_with(".exe")
            || path[3..].contains([':', '"', '*', '?', '<', '>', '|'])
            || path.chars().any(char::is_control)
            || path[3..]
                .split(['/', '\\'])
                .any(|part| matches!(part, "" | "." | ".."))
        {
            report.error(
                IssueCode::InvalidGamePath,
                format!("settings.takeover.gameExecutables[{i}]"),
                "expected a full game EXE path",
            );
        }
    }
    use super::hotkey::{Action, Combo};
    let mut seen = Vec::new();
    for action in Action::ALL {
        let (text, path) = action.binding(&settings.hotkeys);
        let Some(text) = text else { continue };
        match Combo::parse(text) {
            Some(combo) if !seen.contains(&combo) => {
                if combo.reserved() {
                    report.warning(IssueCode::InvalidHotkey, path, "reserved by local controls");
                }
                seen.push(combo);
            }
            _ if text.trim().is_empty() => {
                report.error(IssueCode::EmptyHotkey, path, "empty combination")
            }
            _ => report.error(
                IssueCode::InvalidHotkey,
                path,
                "invalid or duplicate combination",
            ),
        }
    }

    if settings.search.listary.port == 0 {
        report.error(
            IssueCode::ListaryPortOutOfRange,
            "settings.search.listary.port",
            "Listary port must be within 1–65535",
        );
    }

    let limits = &settings.search.limits;
    let limit_rules: [(&str, u8, u8, u8); 4] = [
        ("apps", limits.apps, 1, 12),
        ("files", limits.files, 1, 12),
        ("websites", limits.websites, 1, 8),
        ("web", limits.web, 1, 1),
    ];
    for (name, value, min, max) in limit_rules {
        if value < min || value > max {
            report.error(
                IssueCode::LimitsOutOfRange,
                format!("settings.search.limits.{name}"),
                format!("search limit `{name}` must be within {min}–{max}, found {value}"),
            );
        }
    }

    if settings.terminal.cwd.trim().is_empty() {
        report.error(
            IssueCode::EmptyTerminalCwd,
            "settings.terminal.cwd",
            "terminal cwd must be a path or environment variable",
        );
    } else {
        report.extend(check_expansion(
            &settings.terminal.cwd,
            "settings.terminal.cwd",
            ctx,
        ));
    }
}

fn validate_icon(
    icon: &Icon,
    field_path: &str,
    ctx: &ValidationContext<'_>,
    report: &mut ValidationReport,
) {
    match icon.kind {
        IconKind::Auto => {}
        IconKind::Lucide => {
            let valid = icon.name.as_deref().is_some_and(valid_lucide_name);
            if !valid {
                report.error(
                    IssueCode::InvalidLucideIcon,
                    field_path,
                    "lucide icons need a non-empty Lucide icon name",
                );
            }
        }
        IconKind::Asset => {
            let valid = icon.id.as_deref().is_some_and(valid_asset_id);
            if !valid {
                report.error(
                    IssueCode::InvalidIconAsset,
                    field_path,
                    "asset icons need a non-empty asset id without path separators or `..`",
                );
            } else if let (Some(id), Some(dir), Some(probe)) =
                (icon.id.as_deref(), ctx.icon_dir, ctx.paths)
            {
                let dir = dir.trim().trim_end_matches(['/', '\\']);
                if !dir.is_empty() {
                    let file = format!("{dir}/{id}.png");
                    if !probe.exists(&file) {
                        report.warning(
                            IssueCode::IconAssetMissing,
                            field_path,
                            format!("asset icon file does not exist: {file}"),
                        );
                    }
                }
            }
        }
    }
}

fn valid_lucide_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn valid_asset_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PathAbsoluteness {
    Absolute,
    Relative,
    Unverifiable(&'static str),
}

fn classify_path(raw: &str) -> PathAbsoluteness {
    let value = raw.trim();
    if value.is_empty() {
        return PathAbsoluteness::Relative;
    }

    if let Some(rest) = known_var_prefix(value) {
        if rest.is_empty() || starts_with_separator(rest) {
            return PathAbsoluteness::Absolute;
        }
        return PathAbsoluteness::Relative;
    }
    if let Some(stripped) = value.strip_prefix('%') {
        if let Some(end) = stripped.find('%') {
            if end > 0 {
                return PathAbsoluteness::Unverifiable(
                    "path starts with an environment variable outside the v1 allow-list; \
                     it is preserved but cannot be verified",
                );
            }
        }
        return PathAbsoluteness::Relative;
    }

    let bytes = value.as_bytes();
    if starts_with_separator(value) {
        return PathAbsoluteness::Absolute;
    }
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'/' || bytes[2] == b'\\')
    {
        return PathAbsoluteness::Absolute;
    }
    PathAbsoluteness::Relative
}

fn starts_with_separator(value: &str) -> bool {
    value.starts_with('/') || value.starts_with('\\')
}

/// If `value` starts with a `%VAR%` from [`KNOWN_ENV_VARS`], return the rest.
fn known_var_prefix(value: &str) -> Option<&str> {
    let after = value.strip_prefix('%')?;
    let end = after.find('%')?;
    let name = &after[..end];
    if KNOWN_ENV_VARS
        .iter()
        .any(|known| known.eq_ignore_ascii_case(name))
    {
        Some(&after[end + 1..])
    } else {
        None
    }
}

/// Expand `%VAR%` occurrences that are in the allow-list; return the expanded
/// string plus the names that could not be resolved (unknown variable or no
/// injected environment).
pub fn expand_known_vars(raw: &str, env: Option<&dyn Environment>) -> (String, Vec<String>) {
    let mut output = String::with_capacity(raw.len());
    let mut unresolved = Vec::new();
    let mut rest = raw;

    while let Some(start) = rest.find('%') {
        output.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            output.push_str(&rest[start..]);
            rest = "";
            break;
        };
        if end == 0 {
            output.push_str("%%");
            rest = &after[1..];
            continue;
        }
        let name = &after[..end];
        let known = KNOWN_ENV_VARS
            .iter()
            .any(|known| known.eq_ignore_ascii_case(name));
        match env.and_then(|env| env.var(name)).filter(|_| known) {
            Some(value) => output.push_str(&value),
            None => {
                unresolved.push(name.to_string());
                output.push_str(&rest[start..start + end + 2]);
            }
        }
        rest = &after[end + 1..];
    }
    output.push_str(rest);
    (output, unresolved)
}

fn check_expansion(raw: &str, field_path: &str, ctx: &ValidationContext<'_>) -> ValidationReport {
    let mut report = ValidationReport::default();
    if ctx.env.is_none() {
        // No platform environment injected: structural validation only.
        return report;
    }
    let (_, unresolved) = expand_known_vars(raw, ctx.env);
    if !unresolved.is_empty() {
        report.warning(
            IssueCode::UnexpandedVariable,
            field_path,
            format!(
                "environment variable(s) could not be expanded: {}",
                unresolved.join(", ")
            ),
        );
    }
    report
}

fn probe_path(
    raw: &str,
    field_path: &str,
    ctx: &ValidationContext<'_>,
    report: &mut ValidationReport,
    what: &str,
) {
    let Some(probe) = ctx.paths else {
        return;
    };
    let (expanded, unresolved) = expand_known_vars(raw, ctx.env);
    if !unresolved.is_empty() {
        report.warning(
            IssueCode::UnexpandedVariable,
            field_path,
            format!(
                "cannot verify {what}: environment variable(s) not expanded: {}",
                unresolved.join(", ")
            ),
        );
        return;
    }
    if !probe.exists(&expanded) {
        report.warning(
            IssueCode::MissingPath,
            field_path,
            format!(
                "{what} does not exist (warning only; offline/removable drives are not errors): {expanded}"
            ),
        );
    }
}

fn looks_like_file_path(target: &str) -> bool {
    let lower = target.to_ascii_lowercase();
    lower.ends_with(".exe")
        || lower.ends_with(".lnk")
        || target.contains('/')
        || target.contains('\\')
        || target.contains(':')
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum UrlProblem {
    UnsupportedScheme(String),
    Malformed,
}

fn http_url_problem(raw: &str) -> Option<UrlProblem> {
    let value = raw.trim();
    if value.is_empty()
        || value
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Some(UrlProblem::Malformed);
    }
    let Some((scheme, rest)) = value.split_once("://") else {
        return Some(UrlProblem::Malformed);
    };
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
    {
        return Some(UrlProblem::Malformed);
    }
    let lower = scheme.to_ascii_lowercase();
    if lower != "http" && lower != "https" {
        return Some(UrlProblem::UnsupportedScheme(scheme.to_string()));
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    if host.is_empty() || host.starts_with(':') {
        return Some(UrlProblem::Malformed);
    }
    None
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::config::schema::{Config, HotkeySettings, Icon, ListarySettings, SearchSettings};

    struct TestEnv(Vec<(&'static str, &'static str)>);

    impl Environment for TestEnv {
        fn var(&self, name: &str) -> Option<String> {
            self.0
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| (*value).to_string())
        }
    }

    struct TestPaths(Vec<&'static str>);

    impl PathProbe for TestPaths {
        fn exists(&self, path: &str) -> bool {
            self.0.contains(&path)
        }
    }

    struct TestShells(Vec<Shell>);

    impl ShellProbe for TestShells {
        fn is_available(&self, shell: Shell) -> bool {
            self.0.contains(&shell)
        }
    }

    fn valid_config() -> Config {
        Config::default()
    }

    fn validate_struct(config: &Config, ctx: &ValidationContext<'_>) -> ValidationReport {
        validate(config, ctx)
    }

    fn has_code(report: &ValidationReport, code: IssueCode) -> bool {
        report.issues.iter().any(|issue| issue.code == code)
    }

    fn item(mut config: Config, raw: serde_json::Value) -> Config {
        let parsed: Item = serde_json::from_value(raw).expect("item parses");
        config.categories[0].items.push(parsed);
        config
    }

    fn folder_item(path: &str) -> serde_json::Value {
        json!({"type": "folder", "id": "11111111-1111-4111-8111-111111111111",
               "name": "Projects", "path": path})
    }

    #[test]
    fn default_config_is_valid_without_probes() {
        let report = validate_struct(&valid_config(), &ValidationContext::empty());
        assert!(report.is_valid(), "issues: {:?}", report.issues);
        assert!(
            report.issues.is_empty(),
            "unexpected warnings: {:?}",
            report.issues
        );
    }

    #[test]
    fn default_config_is_valid_with_probes() {
        let env = TestEnv(vec![("USERPROFILE", "C:/Users/test")]);
        let paths = TestPaths(vec!["C:/Users/test"]);
        let shells = TestShells(vec![Shell::Cmd, Shell::Powershell]);
        let ctx = ValidationContext {
            env: Some(&env),
            paths: Some(&paths),
            shells: Some(&shells),
            icon_dir: Some("C:/icons"),
        };
        let report = validate_struct(&valid_config(), &ctx);
        assert!(report.is_valid(), "issues: {:?}", report.issues);
    }

    #[test]
    fn wrong_category_count_and_order_are_errors() {
        let mut config = valid_config();
        config.categories.pop();
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(has_code(&report, IssueCode::CategoriesCount));
        assert!(has_code(&report, IssueCode::CategoriesMissing));
        assert!(report.has_errors());

        let mut reordered = valid_config();
        reordered.categories.swap(0, 1);
        let report = validate_struct(&reordered, &ValidationContext::empty());
        assert!(has_code(&report, IssueCode::CategoryOrder));
        assert!(report.has_errors());
    }

    #[test]
    fn ring_order_must_be_a_permutation() {
        let mut config = valid_config();
        config.settings.ring_order.reverse();
        assert!(!validate_struct(&config, &ValidationContext::empty()).has_errors());
        config.settings.ring_order[0] = config.settings.ring_order[1];
        assert!(has_code(
            &validate_struct(&config, &ValidationContext::empty()),
            IssueCode::CategoryOrder
        ));
    }

    #[test]
    fn duplicate_category_id_is_an_error() {
        let mut config = valid_config();
        config.categories[1].id = CategoryId::Files;
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(has_code(&report, IssueCode::CategoryIdDuplicate));
    }

    #[test]
    fn names_must_be_null_or_non_empty() {
        let mut config = valid_config();
        config.categories[0].name = Some("  ".to_string());
        config.categories[0].items.push(
            serde_json::from_value(json!({"type": "url",
                "id": "22222222-2222-4222-8222-222222222222",
                "name": " ", "url": "https://example.com"}))
            .expect("item"),
        );
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(has_code(&report, IssueCode::EmptyCategoryName));
        assert!(has_code(&report, IssueCode::EmptyItemName));
        assert_eq!(
            report
                .issues
                .iter()
                .find(|issue| issue.code == IssueCode::EmptyItemName)
                .map(|issue| issue.path.as_str()),
            Some("categories[0].items[0].name")
        );
    }

    #[test]
    fn category_icon_must_be_valid() {
        let mut config = valid_config();
        config.categories[0].icon = Icon::lucide("");
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(has_code(&report, IssueCode::InvalidLucideIcon));
        assert_eq!(
            report.issues[0].path, "categories[0].icon",
            "issue must be located to the field path"
        );
    }

    #[test]
    fn item_id_must_be_uuid_and_unique() {
        let mut config = valid_config();
        let bad = json!({"type": "url", "id": "not-a-uuid", "name": "x",
                         "url": "https://example.com"});
        config = item(config, bad);
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(has_code(&report, IssueCode::InvalidItemId));

        let mut config = valid_config();
        let target = json!({"type": "url",
            "id": "22222222-2222-4222-8222-222222222222",
            "name": "one", "url": "https://example.com"});
        config = item(config, target);
        let mut second = config.clone();
        second.categories[0].items[0].set_id("22222222-2222-4222-8222-222222222222".to_string());
        second.categories[0].items.push(
            serde_json::from_value(json!({"type": "url",
                "id": "22222222-2222-4222-8222-222222222222",
                "name": "two", "url": "https://example.org"}))
            .expect("item"),
        );
        let report = validate_struct(&second, &ValidationContext::empty());
        assert!(has_code(&report, IssueCode::DuplicateItemId));
        assert!(report
            .issues
            .iter()
            .any(|issue| issue.code == IssueCode::DuplicateItemId
                && issue.path == "categories[0].items[1].id"));
    }

    #[test]
    fn folder_path_must_be_absolute_and_accepts_env_vars() {
        let relative = item(valid_config(), folder_item("Projects"));
        let report = validate_struct(&relative, &ValidationContext::empty());
        assert!(has_code(&report, IssueCode::RelativeFolderPath));

        let empty = item(valid_config(), folder_item(""));
        let report = validate_struct(&empty, &ValidationContext::empty());
        assert!(has_code(&report, IssueCode::EmptyFolderPath));

        for absolute in [
            "D:/Projects",
            "C:\\Projects",
            "\\\\server\\share\\Projects",
            "%USERPROFILE%\\Projects",
            "%USERPROFILE%/Projects",
            "/home/test/projects",
        ] {
            let config = item(valid_config(), folder_item(absolute));
            let report = validate_struct(&config, &ValidationContext::empty());
            assert!(
                report.is_valid(),
                "expected `{absolute}` to be absolute: {:?}",
                report.issues
            );
        }
    }

    #[test]
    fn unknown_env_var_prefix_is_a_warning_not_an_error() {
        let config = item(valid_config(), folder_item("%ONEDRIVE%\\Projects"));
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(report.is_valid(), "issues: {:?}", report.issues);
        assert!(has_code(&report, IssueCode::UnexpandedVariable));
    }

    #[test]
    fn missing_folder_path_is_a_warning_never_an_error() {
        let config = item(valid_config(), folder_item("Z:/OfflineDrive/Projects"));
        let paths = TestPaths(vec![]);
        let ctx = ValidationContext {
            paths: Some(&paths),
            ..ValidationContext::empty()
        };
        let report = validate_struct(&config, &ctx);
        assert!(report.is_valid());
        assert!(has_code(&report, IssueCode::MissingPath));
        assert_eq!(
            report
                .issues
                .iter()
                .find(|issue| issue.code == IssueCode::MissingPath)
                .map(|issue| issue.path.as_str()),
            Some("categories[0].items[0].path")
        );
    }

    #[test]
    fn env_vars_are_expanded_before_existence_check() {
        let config = item(valid_config(), folder_item("%USERPROFILE%/Projects"));
        let env = TestEnv(vec![("USERPROFILE", "C:/Users/test")]);
        let paths = TestPaths(vec!["C:/Users/test/Projects"]);
        let ctx = ValidationContext {
            env: Some(&env),
            paths: Some(&paths),
            ..ValidationContext::empty()
        };
        let report = validate_struct(&config, &ctx);
        assert!(report.is_valid(), "issues: {:?}", report.issues);
        assert!(!has_code(&report, IssueCode::MissingPath));

        let paths = TestPaths(vec![]);
        let ctx = ValidationContext {
            env: Some(&env),
            paths: Some(&paths),
            ..ValidationContext::empty()
        };
        let report = validate_struct(&config, &ctx);
        assert!(has_code(&report, IssueCode::MissingPath));
    }

    #[test]
    fn urls_are_restricted_to_http_and_https() {
        for (url, expected) in [
            ("https://example.com", None),
            ("http://example.com/path?q=1", None),
            ("HTTPS://Example.COM", None),
            ("ftp://example.com", Some(IssueCode::UnsupportedUrlScheme)),
            ("file:///C:/x", Some(IssueCode::UnsupportedUrlScheme)),
            ("example.com", Some(IssueCode::InvalidUrl)),
            ("https://", Some(IssueCode::InvalidUrl)),
            ("https://exa mple.com", Some(IssueCode::InvalidUrl)),
        ] {
            let mut config = valid_config();
            config.categories[1].items.push(
                serde_json::from_value(json!({"type": "url",
                    "id": "22222222-2222-4222-8222-222222222222",
                    "name": "site", "url": url}))
                .expect("item"),
            );
            let report = validate_struct(&config, &ValidationContext::empty());
            match expected {
                None => assert!(report.is_valid(), "url {url}: {:?}", report.issues),
                Some(code) => assert!(has_code(&report, code), "url {url}: {:?}", report.issues),
            }
        }
    }

    #[test]
    fn app_needs_target_or_aumid() {
        let mut config = valid_config();
        config.categories[2].items.push(
            serde_json::from_value(json!({"type": "app",
                "id": "33333333-3333-4333-8333-333333333333", "name": "Empty app"}))
            .expect("item"),
        );
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(has_code(&report, IssueCode::AppTargetMissing));

        let mut config = valid_config();
        config.categories[2].items.push(
            serde_json::from_value(json!({"type": "app",
                "id": "33333333-3333-4333-8333-333333333333", "name": "UWP",
                "aumid": "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"}))
            .expect("item"),
        );
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(report.is_valid(), "issues: {:?}", report.issues);
    }

    #[test]
    fn missing_app_target_is_a_warning_only() {
        let mut config = valid_config();
        config.categories[2].items.push(
            serde_json::from_value(json!({"type": "app",
                "id": "33333333-3333-4333-8333-333333333333", "name": "App",
                "target": "C:/Missing/App.exe"}))
            .expect("item"),
        );
        let paths = TestPaths(vec![]);
        let ctx = ValidationContext {
            paths: Some(&paths),
            ..ValidationContext::empty()
        };
        let report = validate_struct(&config, &ctx);
        assert!(report.is_valid());
        assert!(has_code(&report, IssueCode::MissingPath));
    }

    #[test]
    fn command_shell_whitelist_and_pwsh_warning() {
        let mut config = valid_config();
        config.categories[3].items.push(
            serde_json::from_value(json!({"type": "command",
                "id": "44444444-4444-4444-8444-444444444444", "name": "pwsh",
                "shell": "pwsh"}))
            .expect("item"),
        );
        let shells = TestShells(vec![Shell::Cmd]);
        let ctx = ValidationContext {
            shells: Some(&shells),
            ..ValidationContext::empty()
        };
        let report = validate_struct(&config, &ctx);
        assert!(report.is_valid());
        assert!(has_code(&report, IssueCode::PwshUnavailable));

        let shells = TestShells(vec![Shell::Cmd, Shell::Pwsh]);
        let ctx = ValidationContext {
            shells: Some(&shells),
            ..ValidationContext::empty()
        };
        let report = validate_struct(&config, &ctx);
        assert!(!has_code(&report, IssueCode::PwshUnavailable));
    }

    #[test]
    fn empty_cwd_is_a_warning() {
        let mut config = valid_config();
        config.categories[3].items.push(
            serde_json::from_value(json!({"type": "command",
                "id": "44444444-4444-4444-8444-444444444444", "name": "cmd",
                "shell": "cmd", "cwd": ""}))
            .expect("item"),
        );
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(report.is_valid());
        assert!(has_code(&report, IssueCode::EmptyCommandCwd));
    }

    #[test]
    fn duplicate_targets_warn_but_do_not_block() {
        let mut config = valid_config();
        config.categories[0].items.push(
            serde_json::from_value(json!({"type": "folder",
                "id": "11111111-1111-4111-8111-111111111111", "name": "A",
                "path": "D:/Projects"}))
            .expect("item"),
        );
        config.categories[0].items.push(
            serde_json::from_value(json!({"type": "folder",
                "id": "22222222-2222-4222-8222-222222222222", "name": "A2",
                "path": "d:\\projects\\"}))
            .expect("item"),
        );
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(report.is_valid());
        assert!(has_code(&report, IssueCode::DuplicateTarget));
        assert!(report
            .issues
            .iter()
            .any(|issue| issue.code == IssueCode::DuplicateTarget
                && issue.path == "categories[0].items[1]"));
    }

    #[test]
    fn asset_icons_reject_traversal_and_warn_when_missing() {
        let mut config = valid_config();
        config.categories[0].icon = Icon::asset("../evil");
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(has_code(&report, IssueCode::InvalidIconAsset));

        let mut config = valid_config();
        config.categories[0].icon = Icon::asset("abc123");
        let paths = TestPaths(vec![]);
        let ctx = ValidationContext {
            paths: Some(&paths),
            icon_dir: Some("C:/data/icons"),
            ..ValidationContext::empty()
        };
        let report = validate_struct(&config, &ctx);
        assert!(report.is_valid());
        assert!(has_code(&report, IssueCode::IconAssetMissing));

        let paths = TestPaths(vec!["C:/data/icons/abc123.png"]);
        let ctx = ValidationContext {
            paths: Some(&paths),
            icon_dir: Some("C:/data/icons/"),
            ..ValidationContext::empty()
        };
        let report = validate_struct(&config, &ctx);
        assert!(!has_code(&report, IssueCode::IconAssetMissing));
    }

    #[test]
    fn legacy_local_shortcuts_warn_without_invalidating_the_entire_file() {
        let mut cfg = valid_config();
        for key in [
            "Ctrl+Enter",
            "Ctrl+Up",
            "Control + Down",
            "ctrl+v",
            "Shift+Ctrl+C",
            "Shift+Tab",
            "Shift+Enter",
            "Shift+A",
            "Shift+Left",
        ] {
            cfg.settings.hotkeys.open_search_fallback = Some(key.into());
            let report = validate_struct(&cfg, &ValidationContext::empty());
            assert!(report.is_valid());
            assert!(
                report
                    .issues
                    .iter()
                    .any(|i| i.code == IssueCode::InvalidHotkey),
                "{key}"
            );
        }
        for key in ["Ctrl+Alt+Space", "Ctrl+Shift+F", "Alt+Down"] {
            cfg.settings.hotkeys.open_search_fallback = Some(key.into());
            assert!(validate_struct(&cfg, &ValidationContext::empty())
                .issues
                .is_empty());
        }
    }

    #[test]
    fn settings_ranges_and_hotkeys_are_validated() {
        let mut config = valid_config();
        config.settings.search.listary = ListarySettings {
            port: 0,
            ..ListarySettings::default()
        };
        config.settings.search = SearchSettings {
            limits: crate::config::schema::ResultLimits {
                apps: 0,
                files: 13,
                websites: 9,
                web: 2,
                ..crate::config::schema::ResultLimits::default()
            },
            ..config.settings.search
        };
        config.settings.hotkeys = HotkeySettings {
            open_settings: Some("  ".to_string()),
            ..HotkeySettings::default()
        };
        config.settings.terminal.cwd = " ".to_string();
        let report = validate_struct(&config, &ValidationContext::empty());
        for code in [
            IssueCode::ListaryPortOutOfRange,
            IssueCode::LimitsOutOfRange,
            IssueCode::EmptyHotkey,
            IssueCode::EmptyTerminalCwd,
        ] {
            assert!(has_code(&report, code), "missing {code:?}");
        }
        assert!(report.has_errors());
    }

    #[test]
    fn unsupported_schema_version_is_an_error() {
        let mut config = valid_config();
        config.schema_version = 99;
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(has_code(&report, IssueCode::UnsupportedSchemaVersion));
    }

    #[test]
    fn normalize_drops_system_and_injected_items_with_warnings() {
        let mut config = valid_config();
        config.categories[0].items.push(
            serde_json::from_value(json!({"type": "system",
                "id": "55555555-5555-4555-8555-555555555555", "name": "sys",
                "action": "win-settings"}))
            .expect("item"),
        );
        config.categories[4].items.push(
            serde_json::from_value(json!({"type": "url",
                "id": "66666666-6666-4666-8666-666666666666", "name": "injected",
                "url": "https://example.com"}))
            .expect("item"),
        );
        let normalized = normalize(&mut config);
        assert!(config.categories[0].items.is_empty());
        assert!(config.categories[4].items.is_empty());
        assert!(has_code(&normalized, IssueCode::SystemItemDropped));
        assert!(has_code(&normalized, IssueCode::SystemCategoryItemsDropped));
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(report.is_valid());
    }

    #[test]
    fn normalize_falls_back_list_layout_and_forces_system_true() {
        let mut config = valid_config();
        config.settings.theme.layout = ThemeLayout::List;
        config.categories[0].system = false;
        let normalized = normalize(&mut config);
        assert_eq!(config.settings.theme.layout, ThemeLayout::Ring);
        assert!(config.categories[0].system);
        assert!(has_code(&normalized, IssueCode::ThemeLayoutFallback));
        assert!(has_code(&normalized, IssueCode::CategorySystemForced));
    }

    #[test]
    fn group_is_preserved_but_warned() {
        let mut config = valid_config();
        config.categories[0].items.push(
            serde_json::from_value(json!({"type": "group", "id": "x", "items": []}))
                .expect("group"),
        );
        let mut config_clone = config.clone();
        let normalized = normalize(&mut config_clone);
        assert_eq!(config_clone.categories[0].items.len(), 1);
        assert!(!has_code(&normalized, IssueCode::GroupItemNotRendered));
        let report = validate_struct(&config, &ValidationContext::empty());
        assert!(report.is_valid());
        assert!(has_code(&report, IssueCode::GroupItemNotRendered));
    }

    #[test]
    fn known_vars_expand_and_unknown_vars_stay() {
        let env = TestEnv(vec![("USERPROFILE", "C:/Users/test")]);
        let (expanded, unresolved) =
            expand_known_vars("%USERPROFILE%/Projects/%TEMP%/%OTHER%", Some(&env));
        assert_eq!(expanded, "C:/Users/test/Projects/%TEMP%/%OTHER%");
        assert_eq!(unresolved, vec!["TEMP".to_string(), "OTHER".to_string()]);

        let (expanded, unresolved) = expand_known_vars("%USERPROFILE%", None);
        assert_eq!(expanded, "%USERPROFILE%");
        assert_eq!(unresolved, vec!["USERPROFILE".to_string()]);
    }

    #[test]
    fn uuid_format_check() {
        assert!(crate::config::schema::is_valid_uuid(
            "6f1c2a6e-7a3b-4c5d-9e10-2b3c4d5e6f70"
        ));
        for invalid in [
            "",
            "6f1c2a6e7a3b4c5d9e102b3c4d5e6f70",
            "6f1c2a6e-7a3b-4c5d-9e10-2b3c4d5e6f7z",
            "6f1c2a6e-7a3b-4c5d-9e10-2b3c4d5e6f700",
        ] {
            assert!(!crate::config::schema::is_valid_uuid(invalid), "{invalid}");
        }
    }

    #[test]
    fn error_paths_are_precise() {
        let mut config = valid_config();
        config.categories[0].items.push(
            serde_json::from_value(json!({"type": "url",
                "id": "22222222-2222-4222-8222-222222222222",
                "name": "bad", "url": "ftp://example.com"}))
            .expect("item"),
        );
        let report = validate_struct(&config, &ValidationContext::empty());
        let issue = report
            .issues
            .iter()
            .find(|issue| issue.code == IssueCode::UnsupportedUrlScheme)
            .expect("url error");
        assert_eq!(issue.path, "categories[0].items[0].url");
    }
}
