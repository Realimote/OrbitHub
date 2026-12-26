//! Edits address a fixed category and stable item IDs, never a visible row number.
use crate::config::EditError;
use crate::layout::{DragImage, EditArea, RING_DIAMETER_LOGICAL, TOOL_RAIL};
use data_logic::config::{AppOrigin, CategoryId, Config, Icon, Item, Shell};
use std::sync::Arc;

impl EditArea {
    pub fn drag_image(
        self,
        slot: usize,
        (x, y): (f32, f32),
        (width, height): (f32, f32),
    ) -> Option<DragImage> {
        let ring = self.bounds(0);
        let image = DragImage {
            slot,
            x: ring.x + (x * self.scale).round() as i32,
            y: ring.y + (y * self.scale).round() as i32,
            width,
            height,
        };
        (!ring.covers(&image.bounds(self.scale))).then_some(image)
    }

    fn side_width(self) -> f32 {
        self.available as f32 / self.scale
    }
    /// GPUI's root spans the reserve even where the native region is clipped.
    pub fn contains_drop(self, extra: u16, x: f32, y: f32) -> bool {
        let visible = self.bounds(extra);
        let x = (x * self.scale).round() as i32 + self.window().x;
        let y = (y * self.scale).round() as i32;
        (visible.x..visible.right()).contains(&x) && (0..visible.height).contains(&y)
    }

    pub fn origin(self) -> f32 {
        if self.left {
            self.side_width()
        } else {
            0.
        }
    }

    /// Rail and panel positions share one coordinate system, independent of
    /// the timing of WM_SIZE and the current GPUI viewport.
    pub fn rail(self) -> f32 {
        if self.left {
            (self.origin() - TOOL_RAIL as f32).max(0.)
        } else {
            RING_DIAMETER_LOGICAL - (TOOL_RAIL as f32 - self.side_width()).max(0.)
        }
    }

    pub fn panel(self, preferred: u16) -> (f32, f32, bool) {
        let side = self.side_width();
        let compact = side <= TOOL_RAIL as f32 + 0.5;
        let available = if compact {
            RING_DIAMETER_LOGICAL + side
        } else {
            side
        };
        let width = (available - TOOL_RAIL as f32).min(preferred as f32) - 12.;
        let x = if self.left != compact {
            self.rail() - width - 4.
        } else {
            self.rail() + TOOL_RAIL as f32 + 4.
        };
        (x, width, compact)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingKey<'a> {
    Plain(&'a str),
    Finish,
    Move(bool),
}

/// Process only exact chords. Modified Esc must never finish a draft.
pub fn ring_key(key: &str, control: bool, shift: bool, held: bool) -> Option<RingKey<'_>> {
    if shift || (held && !matches!(key, "up" | "down")) {
        return None;
    }
    match (control, key) {
        (true, "enter") => Some(RingKey::Finish),
        (true, "up" | "down") => Some(RingKey::Move(key == "down")),
        (false, _) => Some(RingKey::Plain(key)),
        _ => None,
    }
}

/// Walk all controls in reading order, including siblings on the same row.
pub fn block_step(key: &str, shift: bool, control: bool) -> Option<bool> {
    match (control, shift, key) {
        (false, _, "tab") => Some(!shift),
        (false, false, "up") => Some(false),
        (false, false, "down") => Some(true),
        _ => None,
    }
}

/// Controls arrive in prepaint order, after flex wrapping and DPI rounding.
/// Group by row here so a scrolled body still precedes the fixed footer.
pub struct PanelMap<T> {
    controls: Vec<(T, f32, f32)>,
    remembered: std::collections::HashMap<Tool, T>,
    tool: Tool,
}

impl<T: Clone + PartialEq> PanelMap<T> {
    pub fn new(tool: Tool) -> Self {
        Self {
            controls: Vec::new(),
            remembered: Default::default(),
            tool,
        }
    }

    pub fn begin(&mut self, tool: Tool) {
        self.controls.clear();
        self.tool = tool;
    }

    pub fn add(&mut self, id: T, x: f32, y: f32, focused: bool) {
        if focused {
            self.remembered.insert(self.tool, id.clone());
        }
        self.controls.push((id, x, y));
    }

    pub fn restore(&self) -> Option<&T> {
        let last = self.remembered.get(&self.tool);
        self.controls
            .iter()
            .find(|(id, ..)| Some(id) == last)
            .or_else(|| self.controls.first())
            .map(|(id, ..)| id)
    }

    fn row(&self, i: usize) -> std::ops::Range<usize> {
        let same = |j: usize| {
            let (_, x, y) = self.controls[j];
            let (_, next_x, next_y) = self.controls[j + 1];
            x < next_x && (y - next_y).abs() <= 10.
        };
        let mut start = i;
        let mut end = i + 1;
        while start > 0 && same(start - 1) {
            start -= 1;
        }
        while end < self.controls.len() && same(end - 1) {
            end += 1;
        }
        start..end
    }

    pub fn navigate(&self, current: &T, key: &str) -> Option<&T> {
        let i = self.controls.iter().position(|(id, ..)| id == current)?;
        let row = self.row(i);
        let index = match key {
            "left" if i > row.start => i - 1,
            "right" if i + 1 < row.end => i + 1,
            "home" => row.start,
            "end" => row.end - 1,
            "up" | "down" => {
                let adjacent = if key == "up" {
                    row.start.checked_sub(1).unwrap_or(self.controls.len() - 1)
                } else {
                    row.end % self.controls.len()
                };
                let distance = |j: usize| (self.controls[j].1 - self.controls[i].1).abs();
                self.row(adjacent)
                    .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))?
            }
            _ => return None,
        };
        Some(&self.controls[index].0)
    }
}

/// Minimal scroll delta for the newly focused control in viewport coordinates.
pub fn reveal_offset(top: f32, bottom: f32, start: f32, end: f32) -> f32 {
    if start < top {
        top - start
    } else if end > bottom {
        bottom - end
    } else {
        0.
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Ring,
    Tools,
    Panel,
}

impl Focus {
    /// Horizontal arrows never rotate either ring. A held key must not
    /// jump across two boundaries or activate a tool with side effects.
    pub fn horizontal(self, left: bool, key: &str, child: bool, held: bool) -> Self {
        if child || held || !matches!(key, "left" | "right") {
            return self;
        }
        match (self, (key == "left") == left) {
            (Self::Ring, true) | (Self::Panel, false) => Self::Tools,
            (Self::Tools, true) => Self::Panel,
            (Self::Tools, false) => Self::Ring,
            _ => self,
        }
    }

    pub fn finish_on_escape(self, child: bool, dragging: bool) -> bool {
        self == Self::Ring && !child && !dragging
    }
}

/// Only the main ring exposes these controls. Their identities do not move
/// when a user rearranges the parent category.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Tool {
    Folder,
    Folders,
    Website,
    Browsers,
    Firefox,
    App,
    Detected,
    Terminal,
    Defaults,
    Engine,
    Providers,
    Index,
    Language,
    Startup,
    Hotkeys,
    Appearance,
    About,
}

impl Tool {
    pub fn for_category(category: CategoryId) -> &'static [Self] {
        use Tool::*;
        match category {
            CategoryId::Files => &[Folder, Folders],
            CategoryId::Websites => &[Website, Browsers, Firefox],
            CategoryId::Applications => &[App, Detected],
            CategoryId::Terminal => &[Terminal, Defaults],
            CategoryId::Search => &[Engine, Providers, Index],
            CategoryId::Settings => &[Language, Startup, Hotkeys, Appearance, About],
        }
    }

    pub fn glyph(self) -> usize {
        use Tool::*;
        match self {
            Folder | Folders => 0,
            Website | Language => 1,
            App | Index => 2,
            Terminal => 3,
            Engine | Detected => 4,
            Providers => 5,
            Hotkeys => 6,
            Appearance => 7,
            About => 8,
            Browsers | Firefox => 12,
            Startup => 13,
            Defaults => 14,
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Browsers => "browserTool",
            Self::Firefox => "firefoxTool",
            Self::Detected => "detectedTool",
            Self::Defaults => "defaultsTool",
            Self::Engine => "engineTool",
            Self::Providers => "providersTool",
            _ => self.label(),
        }
    }

    pub fn label(self) -> &'static str {
        use Tool::*;
        match self {
            Folder => "addFolder",
            Folders => "pickFolders",
            Website => "addWebsite",
            Browsers => "importBrowser",
            Firefox => "importFirefox",
            App => "addApp",
            Detected => "detectedApps",
            Terminal => "addTerminal",
            Defaults => "addTerminals",
            Engine => "engine",
            Providers => "providers",
            Index => "catalog",
            Language => "language",
            Startup => "startup",
            Hotkeys => "hotkeys",
            Appearance => "appearance",
            About => "about",
        }
    }
    pub fn add_category(self) -> Option<CategoryId> {
        match self {
            Self::Folder => Some(CategoryId::Files),
            Self::Website => Some(CategoryId::Websites),
            Self::App => Some(CategoryId::Applications),
            Self::Terminal => Some(CategoryId::Terminal),
            _ => None,
        }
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
    Import(Vec<Item>),
    Delete(String),
    AddTerminals,
    Arrange(crate::arrangement::Order),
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
            Action::AddTerminals | Action::Import(_) => false,
            Action::Arrange(order) => order.original(&self.base) != order.original(config),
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
        if let Action::Arrange(order) = &self.action {
            return order.apply(config);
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
            Action::Import(drafts) => crate::import::append(cat.id, items, drafts)?,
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
            Action::Capsule { .. } | Action::Arrange(_) => unreachable!(),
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
        use data_logic::config::hotkey::Combo;
        if self
            .bindings
            .iter()
            .flatten()
            .filter_map(|s| Combo::parse(s))
            .any(Combo::reserved)
        {
            return Err(EditError::ReservedHotkey);
        }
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
    use crate::layout::{physical_ring_size, PhysicalRect, MAX_PANEL, MIN_PANEL};
    use crate::{
        config::{startup, Watch},
        ring,
    };
    use data_logic::config::{self, ConfigPaths, IssueCode, ValidationContext};
    use std::fs;

    #[test]
    fn panel_changes_only_clip_the_editor_and_never_reverse_the_first_preview() {
        let work = PhysicalRect::new(-2560, 0, 2560, 1440);
        for scale in [1., 1.25, 1.5, 2.] {
            let size = physical_ring_size(RING_DIAMETER_LOGICAL, scale);
            for x in [work.x, work.right() - size] {
                let area = EditArea::new(PhysicalRect::new(x, 75, size, size), work, scale);
                let window = area.window();
                assert_eq!(window.x + (area.origin() * scale).round() as i32, x);
                for preferred in [350, MAX_PANEL, 368, 350] {
                    let clip = area.bounds(TOOL_RAIL + preferred);
                    let (panel, width, compact) = area.panel(preferred);
                    assert!(!compact);
                    assert_eq!(area.left, panel + width < area.rail());
                    assert!(area.left || panel > area.rail() + TOOL_RAIL as f32);
                    assert!(window.x + (panel * scale).round() as i32 >= clip.x);
                    assert!(window.x + ((panel + width) * scale).round() as i32 <= clip.right());
                }
            }
        }
    }

    #[test]
    fn only_genuinely_narrow_work_areas_overlay_the_ring() {
        let ring = PhysicalRect::new(0, 0, 480, 480);
        for space in [0, 110, 511, 512, 580] {
            let area = EditArea::new(ring, PhysicalRect::new(0, 0, 480 + space, 720), 1.);
            let (x, width, compact) = area.panel(MAX_PANEL);
            assert_eq!(compact, space < i32::from(TOOL_RAIL + MIN_PANEL));
            assert!(x >= 0. && width > 0. && x + width <= area.window().width as f32);
        }
    }

    #[test]
    fn clipped_editor_space_is_outside_the_drop_target() {
        let work = PhysicalRect::new(-2560, 0, 2560, 1440);
        for x in [-2560, -720] {
            let area = EditArea::new(PhysicalRect::new(x, 100, 720, 720), work, 1.5);
            let strip = if area.left { 10. } else { 1000. };
            assert!(!area.contains_drop(TOOL_RAIL, strip, 120.));
            assert!(area.contains_drop(TOOL_RAIL + MAX_PANEL, strip, 120.));
            assert!(area.contains_drop(0, area.origin() + 10., 120.));
            assert!(!area.contains_drop(0, area.origin() + 10., 480.));
        }
    }

    #[test]
    fn edit_shortcuts_require_exact_modifiers() {
        assert_eq!(
            ring_key("down", true, false, true),
            Some(RingKey::Move(true))
        );
        assert_eq!(ring_key("enter", true, false, false), Some(RingKey::Finish));
        for key in ["enter", "up", "down", "escape", "1"] {
            assert_eq!(ring_key(key, true, true, false), None);
            assert_eq!(ring_key(key, false, true, false), None);
        }
        assert_eq!(ring_key("escape", true, false, false), None);
        assert_eq!(ring_key("escape", false, false, true), None);
        assert_eq!(ring_key("enter", true, false, true), None);
    }

    #[test]
    fn block_keys_leave_horizontal_navigation_and_text_shortcuts_alone() {
        assert_eq!(block_step("down", false, false), Some(true));
        assert_eq!(block_step("up", false, false), Some(false));
        assert_eq!(block_step("tab", true, false), Some(false));
        assert_eq!(block_step("tab", false, false), Some(true));
        for key in ["left", "right", "enter", "escape", "1", "space"] {
            assert_eq!(block_step(key, false, false), None);
        }
        assert_eq!(block_step("up", false, true), None);
    }

    #[test]
    fn drag_image_crosses_all_edges_without_moving_the_ring() {
        use crate::layout::PhysicalRect;
        let ring = PhysicalRect::new(-1200, 120, 720, 720);
        let area = EditArea::new(ring, PhysicalRect::new(-1920, 0, 1920, 1080), 1.5);
        let image = |x, y| area.drag_image(2, (x, y), (156., 56.));
        assert_eq!(image(240., 240.), None);
        for (x, y) in [
            (60., 240.),
            (460., 240.),
            (200., 0.),
            (150., 510.),
            (900., -300.),
        ] {
            let bounds = image(x, y).unwrap().bounds(2.);
            assert_eq!(
                bounds.x + bounds.width / 2,
                ring.x + (x * 1.5).round() as i32
            );
            assert_eq!(
                bounds.y + bounds.height / 2,
                ring.y + (y * 1.5).round() as i32
            );
            assert_eq!((bounds.width, bounds.height), (376, 176));
            assert_eq!(area.bounds(0), ring);
        }
    }

    #[test]
    fn panel_arrows_follow_wrapping_and_nearest_column() {
        let mut map = PanelMap::new(Tool::Appearance);
        for (id, x, y) in [
            (1, 32., 40.),
            (2, 90., 42.),
            (3, 180., 41.),
            (4, 43., 80.),
            (5, 116., 80.),
            (6, 150., 130.),
        ] {
            map.add(id, x, y, false);
        }
        assert_eq!(map.navigate(&2, "left"), Some(&1));
        assert_eq!(map.navigate(&2, "right"), Some(&3));
        assert_eq!(map.navigate(&3, "right"), None);
        assert_eq!(map.navigate(&4, "left"), None);
        assert_eq!(map.navigate(&3, "down"), Some(&5));
        assert_eq!(map.navigate(&5, "up"), Some(&2));
        assert_eq!(map.navigate(&6, "down"), Some(&3));
        assert_eq!(map.navigate(&2, "home"), Some(&1));
        assert_eq!(map.navigate(&2, "end"), Some(&3));
    }

    #[test]
    fn panel_memory_is_per_tool_and_only_restores_enabled_controls() {
        let mut map = PanelMap::new(Tool::Language);
        map.add(7, 10., 20., true);
        map.begin(Tool::Engine);
        map.add(1, 20., 20., false);
        map.add(7, 40., 20., false);
        assert_eq!(map.restore(), Some(&1));
        map.begin(Tool::Language);
        map.add(1, 10., 20., false);
        map.add(7, 20., 20., false);
        assert_eq!(map.restore(), Some(&7));
        map.begin(Tool::Language);
        assert_eq!(map.restore(), None);
        map.add(5, 10., 20., false);
        assert_eq!(map.restore(), Some(&5));
    }

    #[test]
    fn keyboard_scroll_reveals_only_the_clipped_edge() {
        assert_eq!(reveal_offset(30., 350., 50., 110.), 0.);
        assert_eq!(reveal_offset(30., 350., 8., 68.), 22.);
        assert_eq!(reveal_offset(30., 350., 500., 560.), -210.);
    }

    #[test]
    fn editor_navigation_is_mirrored_and_escape_only_finishes_the_main_ring() {
        use Focus::*;
        for (left, out, back) in [(true, "left", "right"), (false, "right", "left")] {
            let step = |f: Focus, key| f.horizontal(left, key, false, false);
            assert_eq!(step(Ring, out), Tools);
            assert_eq!(step(Tools, out), Panel);
            assert_eq!(step(Panel, back), Tools);
            assert_eq!(step(Tools, back), Ring);
            assert_eq!(step(Ring, back), Ring);
            assert_eq!(Ring.horizontal(left, out, true, false), Ring);
            assert_eq!(Tools.horizontal(left, out, false, true), Tools);
            for f in [Ring, Tools, Panel] {
                assert_eq!(step(f, "up"), f);
                assert_eq!(f.finish_on_escape(false, false), f == Ring);
                assert!(!f.finish_on_escape(true, false));
                assert!(!f.finish_on_escape(false, true));
            }
        }
    }

    #[test]
    fn tools_belong_to_stable_categories() {
        assert_eq!(
            CategoryId::ALL.map(|c| Tool::for_category(c).len()),
            [2, 3, 2, 2, 3, 5]
        );
        for id in CategoryId::ALL {
            let tools = Tool::for_category(id);
            if !matches!(id, CategoryId::Search | CategoryId::Settings) {
                assert_eq!(tools[0].add_category(), Some(id));
            }
            for tool in tools {
                assert_ne!(crate::labels::label(tool.label()), tool.label());
                assert_ne!(crate::labels::label(tool.short_label()), tool.short_label());
            }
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
    fn reordered_rings_survive_restart_without_moving_category_records(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use crate::arrangement::Order;
        let tmp = tempfile::tempdir()?;
        let paths = ConfigPaths::from_config_file(tmp.path().join("config.json"));
        let (initial, _) = startup(&paths)?;
        let mut worker = Watch::default();
        let mut current = Arc::new(initial);
        for parent in [None, Some(CategoryId::Settings), Some(CategoryId::Terminal)] {
            let mut order = Order::read(&current, parent);
            order.insert(0, 0, 1);
            let change = Change {
                base: current.clone(),
                category: parent.unwrap_or(CategoryId::Settings),
                action: Action::Arrange(order.clone()),
            };
            current = worker.update(&paths, &current, false, |cfg| change.apply(cfg, false))?;
            assert_eq!(Order::read(&startup(&paths)?.0, parent), order);
        }
        let (restored, recovered) = startup(&paths)?;
        assert!(!recovered);
        assert_eq!(restored.settings.ring_order[0], CategoryId::Websites);
        assert!(restored.settings.hub_first);
        assert!(restored.categories.iter().map(|c| c.id).eq(CategoryId::ALL));
        Ok(())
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
        updated.bindings[1] = Some("Ctrl+Enter".into());
        for expected in [Some(&old), None] {
            assert!(matches!(
                updated.apply(&mut cfg, expected),
                Err(EditError::ReservedHotkey)
            ));
            assert_eq!(Hotkeys::read(&cfg.settings), old);
        }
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
