//! Ring order is a permutation of identities, independent of key labels and scroll.
use crate::{
    config::EditError,
    launch,
    ring::{Orbit, LIMIT},
};
use data_logic::config::{CategoryId, Config, Item};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Order {
    Main([CategoryId; 6]),
    System(bool),
    Items(CategoryId, Vec<String>),
}

impl Order {
    pub fn read(config: &Config, parent: Option<CategoryId>) -> Self {
        match parent {
            None => Self::Main(config.settings.ring_order),
            Some(CategoryId::Settings) => Self::System(config.settings.hub_first),
            Some(id) => Self::Items(
                id,
                config.categories[id as usize]
                    .items
                    .iter()
                    .filter(launch::visible)
                    .filter_map(Item::id)
                    .map(str::to_owned)
                    .collect(),
            ),
        }
    }

    pub fn parent(&self) -> Option<CategoryId> {
        match self {
            Self::Main(_) => None,
            Self::System(_) => Some(CategoryId::Settings),
            Self::Items(id, _) => Some(*id),
        }
    }

    pub fn original(&self, config: &Config) -> Self {
        Self::read(config, self.parent())
    }

    /// Follow the visible arc even when the eight slots straddle the list boundary.
    pub fn insert(&mut self, offset: usize, from: usize, to: usize) {
        fn shift<T>(items: &mut [T], offset: usize, from: usize, to: usize) {
            let len = items.len();
            if from >= len.min(LIMIT) || to >= len.min(LIMIT) || offset >= len {
                return;
            }
            let mut i = from;
            while i != to {
                let next = if i < to { i + 1 } else { i - 1 };
                items.swap((offset + i) % len, (offset + next) % len);
                i = next;
            }
        }
        match self {
            Self::Main(ids) => shift(ids, 0, from, to),
            Self::System(first) if matches!((from, to), (0, 1) | (1, 0)) => *first = !*first,
            Self::System(_) => (),
            Self::Items(_, ids) => shift(ids, offset, from, to),
        }
    }

    pub fn apply(&self, config: &mut Config) -> Result<(), EditError> {
        match self {
            Self::Main(ids) => config.settings.ring_order = *ids,
            Self::System(first) => config.settings.hub_first = *first,
            Self::Items(id, ids) => {
                let items = &mut config.categories[*id as usize].items;
                // Take the latest item data. Disabled and opaque group slots stay intact.
                let mut visible: HashMap<_, _> = items
                    .iter()
                    .filter(launch::visible)
                    .filter_map(|item| Some((item.id()?.to_owned(), item.clone())))
                    .collect();
                let ordered = ids
                    .iter()
                    .map(|id| visible.remove(id).ok_or(EditError::Conflict))
                    .collect::<Result<Vec<_>, _>>()?;
                if !visible.is_empty() {
                    return Err(EditError::Conflict);
                }
                for (slot, item) in items
                    .iter_mut()
                    .filter(|i| launch::visible(&&**i))
                    .zip(ordered)
                {
                    *slot = item;
                }
            }
        }
        Ok(())
    }
}

pub fn shortcut(key: &str) -> Option<usize> {
    match key.as_bytes() {
        [b @ b'1'..=b'8'] => Some((b - b'1') as usize),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    Reload,
    Retry,
    Overwrite,
}

/// Never preselect an action that can discard either version of an order.
#[derive(Clone, Copy)]
pub struct Recovery {
    pub actions: [Resolution; 2],
    pub selected: Option<usize>,
}

impl Recovery {
    pub fn new(error: &EditError) -> Self {
        let save = if matches!(error, EditError::Conflict) {
            Resolution::Overwrite
        } else {
            Resolution::Retry
        };
        Self {
            actions: [Resolution::Reload, save],
            selected: None,
        }
    }

    pub fn key(&mut self, key: &str, control: bool, shift: bool, held: bool) -> Option<Resolution> {
        if held {
            return None;
        }
        if let Some(forward) = crate::editor::block_step(key, shift, control) {
            self.selected = crate::ring::step(self.selected, self.actions.len(), forward);
        } else if !control && !shift {
            match key {
                "enter" | "space" => return self.selected.map(|i| self.actions[i]),
                "escape" => self.selected = None,
                _ => (),
            }
        }
        None
    }
}

pub struct Drag {
    pub from: usize,
    pub gap: usize,
    point: (f32, f32),
    click_origin: Option<(f32, f32)>,
    grab: (f32, f32),
    pending: Option<(usize, Instant)>,
    previous: usize,
    changed: Instant,
    started: Instant,
}

impl Drag {
    pub fn new(from: usize, point: (f32, f32), center: (f32, f32), now: Instant) -> Self {
        Self {
            from,
            gap: from,
            point,
            click_origin: Some(point),
            grab: (point.0 - center.0, point.1 - center.1),
            pending: None,
            previous: from,
            changed: now,
            started: now,
        }
    }
    pub fn move_to(&mut self, point: (f32, f32)) {
        self.point = point;
        // Once a real drag starts, returning to the source is still a drag.
        if let Some((x, y)) = self.click_origin {
            if (point.0 - x).hypot(point.1 - y) >= 5. {
                self.click_origin = None;
            }
        }
    }

    pub fn is_click(&self) -> bool {
        self.click_origin.is_some() && self.from == self.gap
    }

    pub fn opens_children(&self, clicks: usize, category: CategoryId) -> bool {
        self.is_click() && clicks == 2 && category != CategoryId::Search
    }

    pub fn update(&mut self, orbit: Orbit, now: Instant) {
        if self.click_origin.is_some() {
            return;
        }
        let hovered = orbit
            .centers()
            .into_iter()
            .take(orbit.count)
            .enumerate()
            .filter_map(|(i, (x, y))| {
                let (width, height) = orbit.size(i, 0.);
                let dx = (self.point.0 - x).abs();
                let dy = (self.point.1 - y).abs();
                (dx <= width / 2. + 24. && dy <= height / 2. + 24.)
                    .then_some((i, dx * dx + dy * dy))
            })
            // In overlapping margins the nearest slot wins, including the gap.
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
            .filter(|i| *i != self.gap);
        match (hovered, self.pending) {
            (Some(i), Some((j, start))) if i == j => {
                if now.duration_since(start) >= Duration::from_millis(180) {
                    self.previous = self.gap;
                    self.gap = i;
                    self.changed = now;
                    self.pending = None;
                }
            }
            _ => self.pending = hovered.map(|i| (i, now)),
        }
    }

    pub fn landing_slot(&self, slot: usize) -> usize {
        if slot == self.from {
            self.gap
        } else {
            self.destination(slot, self.gap)
        }
    }

    fn destination(&self, slot: usize, gap: usize) -> usize {
        if slot > self.from && slot <= gap {
            slot - 1
        } else if slot < self.from && slot >= gap {
            slot + 1
        } else {
            slot
        }
    }

    pub fn position(
        &self,
        slot: usize,
        centers: &[(f32, f32); LIMIT],
        now: Instant,
        motion: bool,
    ) -> (f32, f32) {
        let t = crate::theme::section_progress(now.duration_since(self.changed), motion);
        if slot == self.from {
            return (
                self.point.0 - self.grab.0,
                self.point.1
                    - self.grab.1
                    - if motion {
                        6. * spring(now.duration_since(self.started).as_secs_f32() / 0.14)
                    } else {
                        0.
                    },
            );
        }
        let a = centers[self.destination(slot, self.previous)];
        let b = centers[self.destination(slot, self.gap)];
        (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
    }
}

/// Fast lift with a soft overshoot and a finite endpoint.
pub fn spring(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    1. - (1. - t).powi(3) * (1. - 2.6 * t)
}

pub struct Landing {
    pub lifted: usize,
    start: Instant,
    points: [(f32, f32); LIMIT],
}

impl Landing {
    pub fn new(drag: &Drag, orbit: Orbit, now: Instant) -> Self {
        Self::build(drag, orbit, now, |slot| drag.landing_slot(slot))
    }

    pub fn cancelled(drag: &Drag, orbit: Orbit, now: Instant) -> Self {
        Self::build(drag, orbit, now, |slot| slot)
    }

    fn build(drag: &Drag, orbit: Orbit, now: Instant, target: impl Fn(usize) -> usize) -> Self {
        let centers = orbit.centers();
        let mut points = centers;
        for slot in 0..orbit.count {
            points[target(slot)] = drag.position(slot, &centers, now, true);
        }
        Self {
            start: now,
            points,
            lifted: target(drag.from),
        }
    }
    pub fn finished(&self, now: Instant) -> bool {
        now.duration_since(self.start) >= Duration::from_millis(180)
    }
    pub fn position(&self, slot: usize, end: (f32, f32), now: Instant) -> (f32, f32) {
        let t = spring(now.duration_since(self.start).as_secs_f32() / 0.18);
        let (x, y) = self.points[slot];
        (x + (end.0 - x) * t, y + (end.1 - y) * t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        editor::{new_item, Action, Change},
        ring::{Children, RADIUS},
    };
    #[test]
    fn recovery_never_implicitly_discards_either_order() {
        let mut r = Recovery::new(&EditError::Conflict);
        assert_eq!(r.key("enter", false, false, false), None);
        r.key("up", false, false, false);
        for (ctrl, shift, held) in [
            (true, false, false),
            (false, true, false),
            (false, false, true),
        ] {
            for key in ["enter", "r", "space"] {
                assert_eq!(r.key(key, ctrl, shift, held), None);
            }
        }
        assert_eq!(
            r.key("enter", false, false, false),
            Some(Resolution::Overwrite)
        );
        r.key("escape", false, false, false);
        assert_eq!(r.key("space", false, false, false), None);
        r.key("tab", false, false, false);
        assert_eq!(
            r.key("space", false, false, false),
            Some(Resolution::Reload)
        );
        let mut failed = Recovery::new(&EditError::Unavailable);
        failed.key("tab", false, true, false);
        assert_eq!(
            failed.key("enter", false, false, false),
            Some(Resolution::Retry)
        );
    }

    #[test]
    fn shortcuts_follow_visible_slots_and_wrap() {
        let child = Children {
            offset: 8,
            selected: 8,
        };
        assert_eq!(child.index(shortcut("1").unwrap(), 10), Some(8));
        assert_eq!(child.index(shortcut("8").unwrap(), 10), Some(5));
        assert_eq!(child.index(shortcut("8").unwrap(), 2), None);
        for key in ["0", "9", "01", ""] {
            assert_eq!(shortcut(key), None)
        }
        let mut o = Order::Items(CategoryId::Files, (0..10).map(|i| i.to_string()).collect());
        o.insert(8, 0, 3);
        let Order::Items(_, ids) = o else { panic!() };
        assert_eq!(ids, ["1", "8", "2", "3", "4", "5", "6", "7", "9", "0"]);
    }
    #[test]
    fn returning_to_source_after_dragging_does_not_pin_the_group() {
        let mut d = Drag::new(0, (10., 20.), (15., 15.), Instant::now());
        d.move_to((12., 22.));
        assert!(d.is_click());
        assert!(!d.opens_children(1, CategoryId::Files));
        assert!(!d.opens_children(2, CategoryId::Search));
        assert!(d.opens_children(2, CategoryId::Settings));
        d.move_to((13., 24.));
        d.move_to((10., 20.));
        assert!(!d.is_click());
        assert!(!d.opens_children(2, CategoryId::Files));
    }

    #[test]
    fn leaving_the_window_resets_dwell_but_allows_dragging_back_in() {
        let orbit = Orbit {
            count: 6,
            child: false,
            radius: RADIUS,
        };
        let centers = orbit.centers();
        let start = Instant::now();
        let mut drag = Drag::new(0, centers[0], centers[0], start);
        drag.move_to(centers[2]);
        drag.update(orbit, start);
        drag.move_to((-950., 1024.));
        drag.update(orbit, start + Duration::from_millis(100));
        assert_eq!(drag.position(0, &centers, start, false), (-950., 1024.));
        drag.move_to(centers[2]);
        drag.update(orbit, start + Duration::from_millis(500));
        assert_eq!(drag.gap, 0);
        drag.update(orbit, start + Duration::from_millis(680));
        assert_eq!(drag.gap, 2);
    }

    #[test]
    fn cancelling_during_a_shift_returns_every_item_to_its_original_slot() {
        let orbit = Orbit {
            count: 8,
            child: true,
            radius: RADIUS,
        };
        let centers = orbit.centers();
        let start = Instant::now();
        let mut d = Drag::new(6, centers[6], centers[6], start);
        d.move_to(centers[2]);
        d.update(orbit, start);
        d.update(orbit, start + Duration::from_millis(180));
        assert_eq!(d.gap, 2);
        let cancel = start + Duration::from_millis(245);
        let landing = Landing::cancelled(&d, orbit, cancel);
        for (slot, &center) in centers.iter().enumerate() {
            assert_eq!(
                landing.position(slot, center, cancel),
                d.position(slot, &centers, cancel, true)
            );
            let end = landing.position(slot, center, cancel + Duration::from_millis(180));
            assert!((end.0 - center.0).abs() < 0.001 && (end.1 - center.1).abs() < 0.001);
        }
    }

    #[test]
    fn drag_accepts_the_outer_margin_and_prefers_the_nearest_dense_slot() {
        let now = Instant::now();
        for count in [6, 8] {
            let orbit = Orbit {
                count,
                child: count == 8,
                radius: RADIUS,
            };
            let centers = orbit.centers();
            let mut drag = Drag::new(3, centers[3], centers[3], now);
            let (x, y) = centers[0];
            drag.move_to((x - orbit.size(0, 0.).0 / 2. - 20., y - 40.));
            drag.update(orbit, now);
            drag.update(orbit, now + Duration::from_millis(180));
            assert_eq!(drag.gap, 0);
            if count == 8 {
                // Slot 1 and 0 overlap at reduced radius during arrival.
                let orbit = Orbit {
                    radius: RADIUS * 0.78,
                    ..orbit
                };
                let c = orbit.centers();
                drag.move_to(((c[0].0 + c[1].0) * 0.5 + 8., (c[0].1 + c[1].1) * 0.5));
                for ms in [200, 380, 400, 580] {
                    drag.update(orbit, now + Duration::from_millis(ms));
                }
                assert_eq!(drag.gap, 1);
            }
        }
    }

    #[test]
    fn held_target_moves_intervening_pills_and_resets_on_leave() {
        let orbit = Orbit {
            count: 6,
            child: false,
            radius: RADIUS,
        };
        let centers = orbit.centers();
        let now = Instant::now();
        let mut d = Drag::new(0, centers[0], centers[0], now);
        let mut at = |pos, ms| {
            d.move_to(pos);
            d.update(orbit, now + Duration::from_millis(ms));
            d.gap
        };
        assert_eq!(at(centers[3], 0), 0);
        assert_eq!(at((240., 240.), 150), 0);
        assert_eq!(at(centers[3], 200), 0);
        assert_eq!(at(centers[3], 379), 0);
        assert_eq!(at(centers[3], 380), 3);
        let released = now + Duration::from_millis(380);
        let landing = Landing::new(&d, orbit, released);
        for (slot, &center) in centers.iter().enumerate().take(orbit.count) {
            let dest = d.landing_slot(slot);
            assert_eq!(
                landing.position(dest, centers[dest], released),
                d.position(slot, &centers, released, true)
            );
            let settled = landing.position(slot, center, released + Duration::from_millis(180));
            assert!((settled.0 - center.0).abs() < 0.001 && (settled.1 - center.1).abs() < 0.001);
        }
        for i in 1..=3 {
            assert_eq!(d.position(i, &centers, now, false), centers[i - 1]);
        }
    }
    #[test]
    fn display_order_roundtrips_and_merges_by_id() {
        let mut cfg = Config::default_with_categories();
        for parent in [None, Some(CategoryId::Settings)] {
            let mut o = Order::read(&cfg, parent);
            o.insert(0, 1, 0);
            o.apply(&mut cfg).unwrap();
        }
        assert_eq!(cfg.settings.ring_order[0], CategoryId::Websites);
        assert!(cfg.settings.hub_first);
        let json = serde_json::to_string(&cfg).unwrap();
        assert_eq!(serde_json::from_str::<Config>(&json).unwrap(), cfg);
        let id = CategoryId::Files;
        let mut items: Vec<_> = (0..4).map(|_| new_item(id).unwrap()).collect();
        if let Item::Folder { enabled, .. } = &mut items[1] {
            *enabled = false;
        }
        cfg.categories[0].items = items.clone();
        let mut order = Order::read(&cfg, Some(id));
        order.insert(0, 2, 0);
        let patch = Change {
            base: cfg.clone().into(),
            category: id,
            action: Action::Arrange(order),
        };
        if let Item::Folder { name, .. } = &mut cfg.categories[0].items[3] {
            *name = "changed".into();
        }
        patch.apply(&mut cfg, false).unwrap();
        assert_eq!(cfg.categories[0].items[0].name(), Some("changed"));
        assert_eq!(cfg.categories[0].items[1], items[1]);
        assert_eq!(cfg.categories[0].items[2], items[0]);
        assert!(matches!(
            patch.apply(&mut cfg, false),
            Err(EditError::Conflict)
        ));
        cfg.categories[0].items.pop();
        assert!(patch.apply(&mut cfg, true).is_err());
    }
}
