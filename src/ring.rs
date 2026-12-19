//! Geometry and navigation shared by the GPUI ring and Linux tests.
use crate::layout::{CAPSULE_COUNT, RING_DIAMETER_LOGICAL, RING_RADIUS_RATIO};
use data_logic::config::{Category, CategoryId};
use std::f32::consts::TAU;

pub const MID: f32 = RING_DIAMETER_LOGICAL / 2.;
pub const RADIUS: f32 = RING_DIAMETER_LOGICAL * RING_RADIUS_RATIO;
pub const INNER: f32 = 72.;
pub const LIMIT: usize = 8;

const HALF_LIGHT: f32 = 0.5;
const DIM_SECONDS: f32 = 0.10;
const HOLD_SECONDS: f32 = 0.08;
const FADE_SECONDS: f32 = 0.20;
pub const RELEASE_SECONDS: f32 = DIM_SECONDS + HOLD_SECONDS + FADE_SECONDS;
pub const SWEEP_INSET: f32 = 9.;
pub const CHILD_STAGGER: f32 = 0.02;
pub const SELECTED_RADIUS: f32 = 21.;

#[derive(Default)]
pub struct SettingsTransition(f32);

impl SettingsTransition {
    /// Reverse the same stagger on exit, including mid-flight changes of page.
    pub fn advance(&mut self, open: bool, dt: f32) -> [f32; 2] {
        const TRAVEL: f32 = 0.18;
        self.0 = (self.0 + if open { dt } else { -dt }).clamp(0., TRAVEL + CHILD_STAGGER);
        [0., CHILD_STAGGER].map(|delay| {
            let t = ((self.0 - delay) / TRAVEL).clamp(0., 1.);
            t * t * (3. - 2. * t)
        })
    }
}

/// Local arc anchored to the moving Settings pill, including during search.
#[derive(Clone, Copy)]
pub struct SettingsOrbit {
    pub center: (f32, f32),
    pub progress: [f32; 2],
}

impl SettingsOrbit {
    /// Sample the arc from Windows (0) to Orbit Hub (1). Interpolating the
    /// stagger along it keeps both endpoints attached to their buttons.
    pub fn point(self, fraction: f32) -> (f32, f32) {
        let (x, y) = self.center;
        let axis = (y - MID).atan2(x - MID);
        let [first, last] = self.progress;
        let t = first + (last - first) * fraction;
        let radius = 78. * t;
        let angle = axis + (1. - 2. * fraction) * (60. + 20. * t).to_radians();
        (x + radius * angle.cos(), y + radius * angle.sin())
    }
}

/// Both directions share one timeline so an interrupted switch reverses in place.
#[derive(Default)]
pub struct SearchTransition(f32);

impl SearchTransition {
    pub fn advance(&mut self, search: bool, dt: f32) -> f32 {
        let step = dt / 0.24;
        self.0 = (self.0 + if search { step } else { -step }).clamp(0., 1.);
        self.0 * self.0 * (3. - 2. * self.0)
    }
}

#[derive(Clone, Copy, Default)]
pub struct Pill {
    pub expansion: f32,
    // Independent of expansion so a fading pill can collapse immediately.
    light: f32,
    hold: f32,
}

impl Pill {
    pub fn advance(&mut self, focused: bool, dt: f32) {
        let step = dt / 0.14;
        if focused {
            self.expansion = (self.expansion + step).min(1.);
            self.light = (self.light + step).min(1.);
            self.hold = if self.light >= HALF_LIGHT {
                HOLD_SECONDS
            } else {
                0.
            };
            return;
        }
        self.expansion = (self.expansion - step).max(0.);
        // Consume elapsed time across all three stages, even on slow frames.
        let to_half = (self.light - HALF_LIGHT).max(0.) * DIM_SECONDS / (1. - HALF_LIGHT);
        if dt < to_half {
            self.light -= dt * (1. - HALF_LIGHT) / DIM_SECONDS;
            return;
        }
        let after_half = dt - to_half;
        let fade = (after_half - self.hold).max(0.);
        self.hold = (self.hold - after_half).max(0.);
        self.light = (self.light.min(HALF_LIGHT) - fade * HALF_LIGHT / FADE_SECONDS).max(0.);
    }

    pub fn brightness(self, slot: usize, sweep: Option<f32>) -> f32 {
        let Some(a) = sweep else { return self.light };
        // A cosine lobe spans the sector on either side of the moving light.
        let distance = (angle(slot) - a).cos().clamp(-1., 1.).acos();
        let phase = (distance * 3.).min(std::f32::consts::PI);
        self.light.max(HALF_LIGHT * (1. + phase.cos()) / 2.)
    }
}

pub fn pill_size(slot: usize, expansion: f32) -> (f32, f32) {
    let width = if slot == 2 { 155. } else { 142. };
    (width, 42. + 14. * expansion)
}

pub fn angle(slot: usize) -> f32 {
    TAU * (slot as f32 / CAPSULE_COUNT as f32 - 0.25)
}

/// A direction highlights a category but never acts as a click target.
pub fn direction(x: f32, y: f32) -> Option<usize> {
    let (x, y) = (x - MID, y - MID);
    if !(crate::layout::CAPSULE_DIAMETER_LOGICAL / 2.0..=MID).contains(&x.hypot(y)) {
        return None;
    }
    let turns = (y.atan2(x) / TAU + 0.25).rem_euclid(1.);
    Some((turns * CAPSULE_COUNT as f32).round() as usize % CAPSULE_COUNT)
}

pub fn step(current: Option<usize>, count: usize, forward: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match (current, forward) {
        (None, true) => 0,
        (None, false) => count - 1,
        (Some(i), true) => (i + 1) % count,
        (Some(i), false) => (i + count - 1) % count,
    })
}

/// Slots stay fixed for short lists. For long lists the item at the parent
/// angle advances with the wheel. Hovering alone must never rotate the menu.
#[derive(Default)]
pub struct Children {
    pub selected: usize,
    pub offset: usize,
}

impl Children {
    pub fn advance(&mut self, count: usize, forward: bool, wheel: bool) {
        if wheel && count <= LIMIT {
            return;
        }
        self.selected = step(Some(self.selected), count, forward).unwrap_or_default();
        if count > LIMIT {
            self.offset = self.selected;
        }
    }

    pub fn slots(
        &self,
        parent: usize,
        count: usize,
    ) -> impl Iterator<Item = (usize, f32, f32)> + '_ {
        let n = count.min(LIMIT);
        (0..n).map(move |i| {
            let a = angle(parent) + TAU * i as f32 / n as f32;
            (
                (self.offset + i) % count,
                MID + INNER * a.cos(),
                MID + INNER * a.sin(),
            )
        })
    }
}

pub fn settings_names() -> [&'static str; 2] {
    [
        crate::labels::label("windowsSettings"),
        crate::labels::label("title"),
    ]
}

pub fn entries(category: &Category) -> Vec<&str> {
    if category.id == CategoryId::Settings {
        return settings_names().to_vec();
    }
    category
        .items
        .iter()
        .filter(crate::launch::visible)
        .filter_map(|item| item.name())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::capsule_centers;

    #[test]
    fn settings_satellites_mirror_across_the_parent_axis_and_clear_the_ring() {
        let centers = capsule_centers(MID * 2., RING_RADIUS_RATIO);
        let slot = CategoryId::ALL
            .iter()
            .position(|id| *id == CategoryId::Settings)
            .unwrap();
        let (x, y) = centers[slot];
        let orbit = SettingsOrbit {
            center: (x, y),
            progress: [1.; 2],
        };
        let (wx, wy) = orbit.point(0.);
        let (hx, hy) = orbit.point(1.);
        assert!(wy < y && hy > y);
        let (ax, ay) = ((x - MID) / RADIUS, (y - MID) / RADIUS);
        // The chord is perpendicular to the axis, with its midpoint on it.
        assert!(((wx - hx) * ax + (wy - hy) * ay).abs() < 0.001);
        assert!(((wx + hx - 2. * x) * ay - (wy + hy - 2. * y) * ax).abs() < 0.001);
        for (sx, sy) in [(wx, wy), (hx, hy)] {
            assert!((sx - MID).hypot(sy - MID) > RADIUS + SELECTED_RADIUS);
            assert!(((sx - x).hypot(sy - y) - 78.).abs() < 0.001);
            for (i, (cx, cy)) in centers.into_iter().enumerate() {
                let (w, h) = pill_size(i, 1.);
                let dx = ((sx - cx).abs() - w / 2.).max(0.);
                let dy = ((sy - cy).abs() - h / 2.).max(0.);
                assert!(dx.hypot(dy) > SELECTED_RADIUS);
            }
        }
    }

    #[test]
    fn settings_motion_staggers_reverses_and_fits_the_window() {
        let mut motion = SettingsTransition::default();
        let start = motion.advance(true, CHILD_STAGGER);
        assert!(start[0] > 0. && start[1] == 0.);
        let partial = motion.advance(true, 0.08);
        assert!(partial[0] > partial[1] && partial[1] > 0.);
        motion.advance(false, 0.04);
        assert_eq!(motion.advance(true, 0.04), partial);
        assert_eq!(motion.advance(true, 1.), [1.; 2]);
        let exit = motion.advance(false, 0.01);
        assert!(exit[0] == 1. && exit[1] < 1.);
        assert_eq!(motion.advance(false, 1.), [0.; 2]);

        let center = capsule_centers(MID * 2., RING_RADIUS_RATIO)[5];
        for _ in 0..=20 {
            let orbit = SettingsOrbit {
                center,
                progress: motion.advance(true, 0.01),
            };
            for step in 0..=48 {
                let (x, y) = orbit.point(step as f32 / 48.);
                let margin = if step == 0 || step == 48 {
                    SELECTED_RADIUS
                } else {
                    1.
                };
                assert!((x - MID).abs().max((y - MID).abs()) + margin < MID);
            }
        }
    }

    #[test]
    fn search_transition_reverses_and_can_skip_motion() {
        let mut t = SearchTransition::default();
        assert_eq!(t.advance(false, 1.), 0.);
        let first = t.advance(true, 0.06);
        assert!(first > 0. && first < 0.5);
        assert_eq!(t.advance(true, 0.06), 0.5);
        assert_eq!(t.advance(false, 0.06), first);
        assert_eq!(t.advance(true, 1.), 1.);
        assert_eq!(t.advance(false, 0.12), 0.5);
        assert_eq!(t.advance(false, 1.), 0.);
    }

    #[test]
    fn release_holds_half_light_while_the_hint_collapses() {
        let mut pill = Pill::default();
        pill.advance(true, 0.14);
        assert_eq!(pill.brightness(0, Some(angle(0))), 1.);
        let mut slow = pill;
        pill.advance(false, 0.11);
        assert_eq!(pill.brightness(0, None), HALF_LIGHT);
        pill.advance(false, 0.05);
        assert_eq!(pill.expansion, 0.);
        assert_eq!(pill.brightness(0, None), HALF_LIGHT);
        pill.advance(false, 0.1);
        slow.advance(false, 0.26);
        assert!((pill.light - slow.light).abs() < 1e-5);
        assert!(pill.light > 0. && pill.light < HALF_LIGHT);
        pill.advance(true, 0.02);
        assert!(pill.light > slow.light && pill.light < 1.);
        pill.advance(false, 1.);
        assert_eq!(pill.light, 0.);
    }

    #[test]
    fn switching_targets_does_not_transfer_the_previous_hint() {
        let mut old = Pill::default();
        let mut new = Pill::default();
        old.advance(true, 1.);
        old.advance(false, 0.14);
        new.advance(true, 0.14);
        assert_eq!(old.expansion, 0.);
        assert_eq!(old.light, HALF_LIGHT);
        assert_eq!(new.expansion, 1.);
        assert_eq!(new.light, 1.);
        old.advance(false, 1.);
        assert_eq!(old.light, 0.);
        new.advance(false, RELEASE_SECONDS);
        assert!(new.light < 1e-5);
    }

    #[test]
    fn sweep_wraps_without_selecting_or_expanding() {
        let pill = Pill::default();
        for i in 0..CAPSULE_COUNT {
            let a = angle(i);
            assert!((pill.brightness(i, Some(a + TAU)) - HALF_LIGHT).abs() < 1e-5);
            assert!(pill.brightness(i, Some(angle(i + 1))) < 1e-5);
            assert!((pill.brightness(i, Some(a + TAU / 12.)) - 0.25).abs() < 1e-5);
            assert_eq!(pill.brightness(i, None), 0.);
            assert_eq!(pill.expansion, 0.);
        }
    }

    #[test]
    fn directions_and_expanded_pills_fit_window() {
        assert_eq!(direction(MID, MID), None);
        assert_eq!(direction(0., 0.), None);
        for (i, (x, y)) in capsule_centers(MID * 2., RING_RADIUS_RATIO)
            .into_iter()
            .enumerate()
        {
            assert_eq!(direction(x, y), Some(i));
            let (width, height) = pill_size(i, 1.);
            assert_eq!(width, pill_size(i, 0.).0);
            assert_eq!(height, 56.);
            assert!((x - MID).abs() + width / 2. < MID && (y - MID).abs() + height / 2. + 2. < MID);
        }
    }

    #[test]
    fn child_buttons_clear_each_other_and_dimmed_parents() {
        for parent in 0..6 {
            for count in 1..=8 {
                let buttons: Vec<_> = Children::default().slots(parent, count).collect();
                for &(i, x, y) in &buttons {
                    for &(j, a, b) in &buttons {
                        assert!(i == j || (x - a).hypot(y - b) >= 42.);
                    }
                    for (a, b) in capsule_centers(MID * 2., RING_RADIUS_RATIO) {
                        // Distance to the horizontal spine of the 168 × 56 pill.
                        let dx = ((x - a).abs() - 56.).max(0.);
                        assert!(dx.hypot((y - b).abs() - 2.) > 28. + 21.);
                    }
                }
            }
        }
    }

    #[test]
    fn wheel_only_rotates_long_lists_and_arrows_wrap() {
        let mut c = Children::default();
        assert_eq!(c.slots(1, 0).count(), 0);
        assert_eq!(step(None, 0, true), None);
        assert_eq!(step(None, 6, false), Some(5));
        c.advance(8, false, true);
        assert_eq!(c.selected, 0);
        c.advance(8, false, false);
        assert_eq!((c.selected, c.offset), (7, 0));
        c.advance(9, true, true);
        assert_eq!(
            c.slots(0, 9).map(|s| s.0).collect::<Vec<_>>(),
            [8, 0, 1, 2, 3, 4, 5, 6]
        );
        c.advance(9, true, false);
        assert_eq!((c.selected, c.offset), (0, 0));
    }

    #[test]
    fn settings_are_fixed_and_disabled_entries_are_hidden() {
        assert_eq!(
            entries(&Category::default_with(CategoryId::Settings)).len(),
            2
        );
        let mut files = Category::default_with(CategoryId::Files);
        for enabled in [true, false] {
            files.items.push(
                serde_json::from_value(serde_json::json!({
                    "type":"folder","name":"Docs","id":"test","path":"C:\\Docs","enabled":enabled
                }))
                .unwrap(),
            );
        }
        assert_eq!(entries(&files), ["Docs"]);
    }
}
