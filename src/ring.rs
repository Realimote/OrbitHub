//! Geometry and navigation shared by the GPUI ring and Linux tests.
use crate::layout::{CAPSULE_COUNT, RING_DIAMETER_LOGICAL, RING_RADIUS_RATIO};
use data_logic::config::{Category, CategoryId};
use std::{
    f32::consts::TAU,
    time::{Duration, Instant},
};

pub const MID: f32 = RING_DIAMETER_LOGICAL / 2.;
pub const RADIUS: f32 = RING_DIAMETER_LOGICAL * RING_RADIUS_RATIO;
pub const LIMIT: usize = 8;
pub const SEARCH_WIDTH: f32 = 436. * 0.92;
pub const BACK_HIT_SIZE: f32 = 48.;

const HALF_LIGHT: f32 = 0.5;
const DIM_SECONDS: f32 = 0.10;
const HOLD_SECONDS: f32 = 0.08;
const FADE_SECONDS: f32 = 0.20;
pub const SWEEP_INSET: f32 = 9.;
pub const CHILD_STAGGER: f32 = 0.02;

/// Keep the sweep on the session clock across all page transitions.
pub fn sweep(elapsed: Duration, motion: bool, search_mix: f32) -> Option<f32> {
    (motion && search_mix < 1.).then(|| {
        let turns = (elapsed.as_secs_f64() % 12.) / 12.;
        angle(0) + TAU * turns as f32
    })
}

/// Reversals start at the current point on the same scale and opacity curves.
pub struct Reveal {
    started: Instant,
    from: f32,
    pub closing: bool,
}

impl Reveal {
    const OPEN: f32 = 0.22;
    const CLOSE: f32 = 0.14;

    pub fn new(now: Instant) -> Self {
        Self {
            started: now,
            from: 0.,
            closing: false,
        }
    }

    pub fn progress(&self, now: Instant) -> f32 {
        let dt = now.duration_since(self.started).as_secs_f32();
        if self.closing {
            (self.from - dt / Self::CLOSE).max(0.)
        } else {
            (self.from + dt / Self::OPEN).min(1.)
        }
    }

    /// Inactive windows still animate during a passive exit or an edit session.
    pub fn needs_frame(
        &self,
        progress: f32,
        ring_active: bool,
        active: bool,
        editing: bool,
    ) -> bool {
        if self.closing {
            progress > 0.
        } else {
            (active || editing) && (ring_active || progress < 1.)
        }
    }

    pub fn close(&mut self, now: Instant) -> Duration {
        self.from = self.progress(now);
        self.started = now;
        self.closing = true;
        Duration::from_secs_f32(self.from * Self::CLOSE)
    }

    pub fn reopen(&mut self, now: Instant) {
        self.from = self.progress(now);
        self.started = now;
        self.closing = false;
    }

    pub fn scale(t: f32) -> f32 {
        // A small spring overshoot, with the pill widths and text kept fixed.
        1. - 0.08 * (1. - t).powi(2) * (1. - 2.4 * t)
    }
}

/// The old page is removed immediately. Only the incoming ring expands.
pub fn arrival(elapsed: f32, slot: usize) -> f32 {
    let t = ((elapsed - slot as f32 * CHILD_STAGGER) / 0.18).clamp(0., 1.);
    1. - (1. - t).powi(3)
}

/// A critically damped angular spring. Carry velocity through a change of
/// direction and integrate analytically, even if a frame was skipped.
#[derive(Clone, Copy, Debug)]
pub struct FocusArc {
    angle: f32,
    velocity: f32,
}

impl FocusArc {
    pub fn at(angle: f32) -> Self {
        Self {
            angle,
            velocity: 0.,
        }
    }

    pub fn advance(self, target: f32, dt: f32) -> Self {
        const RATE: f32 = 42.;
        let delta = self.angle - target;
        let error = delta.sin().atan2(delta.cos());
        let slope = self.velocity + RATE * error;
        let decay = (-RATE * dt).exp();
        let offset = (error + slope * dt) * decay;
        let velocity = (self.velocity - RATE * slope * dt) * decay;
        if offset.abs() < 0.0005 && velocity.abs() < 0.02 {
            return Self::at(target);
        }
        Self {
            angle: target + offset,
            velocity,
        }
    }

    /// The trailing edge lags slightly. At rest the arc is symmetric again.
    pub fn bounds(self, span: f32) -> (f32, f32) {
        let stretch = (self.velocity * 0.018).clamp(-0.45, 0.45);
        (
            self.angle - span * 0.5 - stretch.max(0.),
            span + stretch.abs(),
        )
    }
}

#[derive(Clone, Copy)]
pub struct Orbit {
    pub count: usize,
    pub radius: f32,
    pub child: bool,
}

pub const CAPTION_TOP: f32 = MID + 20.;
pub const CAPTION_HEIGHT: f32 = 84.;

impl Orbit {
    /// Leave a gap to both the hub and every expanded target, including the
    /// lower diagonals in dense rings. Only used with motion disabled.
    pub fn caption_width(self) -> f32 {
        let mut half = 102_f32;
        for (i, &(x, y)) in self.centers().iter().take(self.count).enumerate() {
            let (w, h) = self.size(i, 1.);
            if y + h / 2. >= CAPTION_TOP && y - h / 2. <= CAPTION_TOP + CAPTION_HEIGHT + 4. {
                half = half.min((x - MID).abs() - w / 2. - 4.);
            }
        }
        2. * half.max(0.).floor()
    }

    pub fn angle(self, slot: usize) -> f32 {
        if !self.child {
            return angle(slot);
        }
        // Move the four diagonals towards the equator a little so the top
        // and bottom pills have clearance even at their expanded height.
        if self.count == 8 {
            return [0_f32, 51., 90., 129., 180., 231., 270., 309.][slot].to_radians() - TAU / 4.;
        }
        TAU * (slot as f32 / self.count as f32 - 0.25)
    }

    pub fn centers(self) -> [(f32, f32); LIMIT] {
        let mut centers = [(MID, MID); LIMIT];
        if self.child {
            for (i, center) in centers.iter_mut().take(self.count).enumerate() {
                let (sin, cos) = self.angle(i).sin_cos();
                *center = (MID + self.radius * cos, MID + self.radius * sin);
            }
        } else {
            centers[..CAPSULE_COUNT].copy_from_slice(&crate::layout::capsule_centers(
                RING_DIAMETER_LOGICAL,
                self.radius / RING_DIAMETER_LOGICAL,
            ));
        }
        centers
    }

    pub fn size(self, slot: usize, expansion: f32) -> (f32, f32) {
        let (width, height) = pill_size(slot, expansion);
        if !self.child {
            return (width, height);
        }
        let width: f32 = match self.count {
            1 | 2 => 212.,
            3..=6 => 156.,
            _ => 142.,
        };
        // Use the full radius, never the animation radius, to keep text still.
        let available = MID - 6. - RADIUS * self.angle(slot).cos().abs();
        (width.min((2. * available).floor()), height)
    }

    pub fn direction(self, x: f32, y: f32) -> Option<usize> {
        let (x, y) = (x - MID, y - MID);
        if !(crate::layout::CAPSULE_DIAMETER_LOGICAL / 2.0..=MID).contains(&x.hypot(y)) {
            return None;
        }
        let a = y.atan2(x);
        (0..self.count).max_by(|&i, &j| {
            (a - self.angle(i))
                .cos()
                .total_cmp(&(a - self.angle(j)).cos())
        })
    }
}

/// Both directions share one timeline so an interrupted switch reverses in place.
#[derive(Default)]
pub struct SearchTransition(f32);

impl SearchTransition {
    /// Only a fully open search can pause the orbit clock. An immediate
    /// reversal may still have an eased opacity of 1 on the first frame.
    pub fn ring_active(&self, searching: bool) -> bool {
        !searching || self.0 < 1.
    }

    pub fn advance(&mut self, search: bool, dt: f32) -> f32 {
        let step = dt / 0.24;
        self.0 = (self.0 + if search { step } else { -step }).clamp(0., 1.);
        self.0 * self.0 * (3. - 2. * self.0)
    }
}

#[derive(Clone, Copy, Default)]
pub struct Pill {
    expansion: f32,
    // Independent of expansion so a fading pill can collapse immediately.
    light: f32,
    hold: f32,
}

impl Pill {
    /// Keep the same reversible clock for the capsule and the ink stroke.
    pub fn openness(self) -> f32 {
        self.expansion * self.expansion * (3. - 2. * self.expansion)
    }

    pub fn reach(self) -> f32 {
        1. - (1. - self.expansion).powi(3)
    }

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

    pub fn brightness(self, position: f32, sweep: Option<f32>) -> f32 {
        let Some(a) = sweep else { return self.light };
        // A cosine lobe spans the sector on either side of the moving light.
        let distance = (position - a).cos().clamp(-1., 1.).acos();
        let phase = (distance * 3.).min(std::f32::consts::PI);
        self.light.max(HALF_LIGHT * (1. + phase.cos()) / 2.)
    }
}

pub const CAPTION_DELAY: f32 = 0.55;

/// Wait through the hover expansion, pan to the end, pause, then ease back.
/// Distances are measured glyph advances in logical pixels, never byte counts.
pub fn caption_offset(overflow: f32, seconds: f32) -> f32 {
    if overflow <= 0. || seconds <= CAPTION_DELAY {
        return 0.;
    }
    let travel = (overflow / 32.).max(0.45);
    let cycle = (seconds - CAPTION_DELAY) % (2. * travel + 1.9);
    let t = (cycle.min(2. * travel + 0.95 - cycle) / travel).clamp(0., 1.);
    // A short ramp on each end keeps the middle at a steady reading speed.
    let ramp = |x: f32| if x < 0.1 { 5. * x * x } else { x - 0.05 };
    overflow
        * if t <= 0.5 {
            ramp(t) / 0.9
        } else {
            1. - ramp(1. - t) / 0.9
        }
}

pub fn pill_size(slot: usize, expansion: f32) -> (f32, f32) {
    let width = if slot == 2 { 155. } else { 142. };
    (width, 42. + 14. * expansion)
}

pub fn angle(slot: usize) -> f32 {
    TAU * (slot as f32 / CAPSULE_COUNT as f32 - 0.25)
}

/// Decorative motion only. Direction tests and capsule placement still use MID.
pub fn hub_center(pointer: Option<(f32, f32)>, motion: bool) -> (f32, f32) {
    let Some((x, y)) = pointer.filter(|_| motion) else {
        return (MID, MID);
    };
    let (dx, dy) = (x - MID, y - MID);
    let gain = 14. / RADIUS.max(dx.hypot(dy));
    (MID + dx * gain, MID + dy * gain)
}

/// Sample the line from the halo to just outside the expanding capsule.
pub fn guide(
    (x, y): (f32, f32),
    (cx, cy): (f32, f32),
    (w, h): (f32, f32),
) -> impl Fn(f32) -> (f32, f32) {
    let dx = cx - x;
    let dy = cy - y;
    let distance = dx.hypot(dy);
    let (ux, uy) = (dx / distance, dy / distance);
    // Stop at the first edge of the padded pill box when travelling out from its centre.
    let inset = ((w * 0.5 + 7.) / ux.abs()).min((h * 0.5 + 7.) / uy.abs());
    move |t| {
        let r = 16. + (distance - inset - 16.) * t;
        (x + r * ux, y + r * uy)
    }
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

/// Slots stay fixed for short lists. For long lists the item at the top
/// of the ring advances with the wheel. Hovering alone must never rotate the menu.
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

    pub fn normalize(&mut self, count: usize) {
        if self.selected >= count
            || self.offset >= count
            || (count <= LIMIT && self.offset != 0)
            || (self.selected + count - self.offset) % count >= LIMIT
        {
            *self = Self::default();
        }
    }

    pub fn index(&self, slot: usize, count: usize) -> Option<usize> {
        (slot < count.min(LIMIT)).then(|| (self.offset + slot) % count)
    }
}

/// Index 0 is the Windows action and 1 is the editor. Use this mapping
/// both for the rendered caption and for the command sent by that position.
pub fn settings_action(slot: usize, hub_first: bool) -> usize {
    slot ^ usize::from(hub_first)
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
    fn settings_slots_follow_the_same_order_as_the_actions() {
        assert_eq!([0, 1].map(|i| settings_action(i, false)), [0, 1]);
        assert_eq!([0, 1].map(|i| settings_action(i, true)), [1, 0]);
    }

    #[test]
    fn captions_only_move_for_overflow_and_pause_at_both_ends() {
        for width in [-30., 0.] {
            assert_eq!(caption_offset(width, 1.4), 0.);
        }
        assert_eq!(caption_offset(32., 0.55), 0.);
        assert!((caption_offset(32., 1.05) - 16.).abs() < 0.01);
        assert_eq!(caption_offset(32., 1.6), 32.);
        assert_eq!(caption_offset(32., 2.4), 32.);
        assert_eq!(caption_offset(32., 4.), 0.);
        for i in 0..500 {
            assert!((0.0..=2.5).contains(&caption_offset(2.5, i as f32 / 60.)));
        }
    }

    const MAIN: Orbit = Orbit {
        count: CAPSULE_COUNT,
        radius: RADIUS,
        child: false,
    };

    #[test]
    fn sweep_uses_session_time_even_while_navigating() {
        for seconds in 0..=12 {
            let elapsed = Duration::from_secs(seconds);
            let a = sweep(elapsed, true, 0.).unwrap();
            assert_eq!(sweep(elapsed, true, 0.7), Some(a));
            assert_eq!(sweep(elapsed, true, 1.), None);
            assert_eq!(sweep(elapsed, false, 0.), None);
            let expected = angle(0) + TAU * seconds as f32 / 12.;
            assert!((a - expected).cos() > 0.99999);
        }
    }

    #[test]
    fn inactive_editor_and_passive_exit_keep_frames_until_settled() {
        let now = Instant::now();
        let mut reveal = Reveal::new(now);
        assert!(reveal.needs_frame(1., true, false, true));
        assert!(!reveal.needs_frame(1., true, false, false));
        assert!(!reveal.needs_frame(1., false, true, false));
        reveal.close(now + Duration::from_secs(1));
        assert!(reveal.needs_frame(0.5, false, false, false));
        assert!(!reveal.needs_frame(0., true, false, false));
    }

    #[test]
    fn reveal_reverses_mid_flight_and_finishes_at_the_hide_deadline() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut reveal = Reveal::new(start);
        assert_eq!(Reveal::scale(reveal.progress(start)), 0.92);
        assert_eq!(reveal.progress(at(110)), 0.5);
        assert_eq!(reveal.close(at(110)).as_millis(), 70);
        assert_eq!(reveal.progress(at(110)), 0.5);
        assert_eq!(reveal.progress(at(145)), 0.25);
        reveal.reopen(at(145));
        assert_eq!(reveal.progress(at(145)), 0.25);
        assert_eq!(Reveal::scale(reveal.progress(at(320))), 1.);
        let duration = reveal.close(at(320));
        assert_eq!(duration.as_millis(), 140);
        assert_eq!(reveal.progress(at(320) + duration), 0.);
        for step in 0..=100 {
            assert!((0.92..=1.007).contains(&Reveal::scale(step as f32 / 100.)));
        }
    }

    #[test]
    fn incoming_pills_stagger_then_settle_on_the_main_track() {
        assert_eq!(arrival(0., 0), 0.);
        assert!(arrival(CHILD_STAGGER, 0) > 0.);
        assert_eq!(arrival(CHILD_STAGGER, 1), 0.);
        for slot in 0..LIMIT {
            assert_eq!(arrival(0.33, slot), 1.);
            assert_eq!(arrival(1., slot), 1.);
        }
    }

    #[test]
    fn search_and_back_geometry_fit_the_ring() {
        assert_eq!(SEARCH_WIDTH.round(), 401.);
        let (x, _) = hub_center(Some((2. * MID, MID)), true);
        assert!(x - BACK_HIT_SIZE / 2. < MID);
        assert!(x + BACK_HIT_SIZE / 2. < MID + 42.);
    }

    #[test]
    fn leaving_idle_search_keeps_drawing_even_before_time_advances() {
        let mut t = SearchTransition::default();
        t.advance(true, 1.);
        assert!(!t.ring_active(true));
        for dt in [0., 0.000001] {
            assert_eq!(t.advance(false, dt), 1.);
            assert!(t.ring_active(false));
        }
        assert!(t.advance(false, 0.016) < 1.);
        assert!(t.ring_active(true));
        t.advance(true, 1.);
        assert!(!t.ring_active(true));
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
    fn focus_arc_crosses_the_seam_by_one_slot_and_settles() {
        for (from, to, direction) in [(5, 0, 1.), (0, 5, -1.)] {
            let arc = FocusArc::at(angle(from)).advance(angle(to), 0.035);
            assert!(arc.velocity * direction > 0.);
            assert!((angle(to) - arc.angle).abs() < TAU / 6.);
            let (start, span) = arc.bounds(0.98);
            assert!(span > 0.98 && span <= 1.43);
            assert!((arc.angle - start - span / 2.) * direction > 0.);
            let settled = arc.advance(angle(to), 0.4);
            assert_eq!(settled.bounds(0.98), FocusArc::at(angle(to)).bounds(0.98));
        }
    }

    #[test]
    fn focus_retarget_preserves_velocity_and_is_frame_rate_independent() {
        let first = FocusArc::at(angle(0)).advance(angle(2), 0.03);
        let turn = first.advance(angle(5), 0.);
        assert!((first.angle - turn.angle).sin().abs() < 1e-5);
        assert_eq!(first.velocity, turn.velocity);
        let mut fine = turn;
        for _ in 0..8 {
            fine = fine.advance(angle(5), 0.01);
        }
        let coarse = first.advance(angle(5), 0.08);
        assert!((coarse.angle - fine.angle).abs() < 1e-5);
        assert!((coarse.velocity - fine.velocity).abs() < 0.001);
        assert!(fine.velocity < 0.);
    }

    #[test]
    fn guide_leads_the_caption_and_both_reverse_without_moving_the_target() {
        let mut pill = Pill::default();
        pill.advance(true, 0.07);
        let mid = (pill.openness(), pill.reach());
        assert_eq!(mid, (0.5, 0.875));
        pill.advance(true, 0.07);
        assert_eq!((pill.openness(), pill.reach()), (1., 1.));
        pill.advance(false, 0.07);
        assert_eq!((pill.openness(), pill.reach()), mid);
        pill.advance(false, 1.);
        assert_eq!((pill.openness(), pill.reach()), (0., 0.));
        pill.advance(true, 1.);
        assert_eq!((pill.openness(), pill.reach()), (1., 1.));
    }

    #[test]
    fn release_holds_half_light_while_the_hint_collapses() {
        let mut pill = Pill::default();
        pill.advance(true, 0.14);
        assert_eq!(pill.brightness(angle(0), Some(angle(0))), 1.);
        let mut slow = pill;
        pill.advance(false, 0.11);
        assert_eq!(pill.brightness(angle(0), None), HALF_LIGHT);
        pill.advance(false, 0.05);
        assert_eq!(pill.expansion, 0.);
        assert_eq!(pill.brightness(angle(0), None), HALF_LIGHT);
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
        new.advance(false, DIM_SECONDS + HOLD_SECONDS + FADE_SECONDS);
        assert!(new.light < 1e-5);
    }

    #[test]
    fn sweep_wraps_without_selecting_or_expanding() {
        let pill = Pill::default();
        for i in 0..CAPSULE_COUNT {
            let a = angle(i);
            assert!((pill.brightness(angle(i), Some(a + TAU)) - HALF_LIGHT).abs() < 1e-5);
            assert!(pill.brightness(angle(i), Some(angle(i + 1))) < 1e-5);
            assert!((pill.brightness(angle(i), Some(a + TAU / 12.)) - 0.25).abs() < 1e-5);
            assert_eq!(pill.brightness(angle(i), None), 0.);
            assert_eq!(pill.expansion, 0.);
        }
    }

    #[test]
    fn hub_motion_is_radially_bounded_and_optional() {
        let origin = (MID, MID);
        assert_eq!(hub_center(None, true), origin);
        assert_eq!(hub_center(Some(origin), true), origin);
        assert_eq!(hub_center(Some((0., MID)), false), origin);
        assert_eq!(
            hub_center(Some((MID, MID - RADIUS / 2.)), true),
            (MID, MID - 7.)
        );
        let (x, y) = hub_center(Some((0., 0.)), true);
        assert!(x < MID && x == y);
        assert!(((MID - x).hypot(MID - y) - 14.).abs() < 0.001);
        assert_eq!(MAIN.direction(x, y), None);
    }

    #[test]
    fn guides_follow_the_hub_and_clear_all_capsules() {
        for pointer in [
            None,
            Some((0., MID)),
            Some((MID, 0.)),
            Some((MID * 2., MID * 2.)),
        ] {
            let (x, y) = hub_center(pointer, true);
            for radius in [RADIUS * 0.92, RADIUS] {
                let centers = capsule_centers(MID * 2., radius / (MID * 2.));
                for (slot, (cx, cy)) in centers.into_iter().enumerate() {
                    for expansion in [0., 0.5, 1.] {
                        let line = guide((x, y), (cx, cy), pill_size(slot, expansion));
                        let (sx, sy) = line(0.);
                        let (ex, ey) = line(1.);
                        assert!(((sx - x).hypot(sy - y) - 16.).abs() < 0.001);
                        let length = (cx - x).hypot(cy - y);
                        for (a, b) in [(sx, sy), (ex, ey)] {
                            let cross = (a - x) * (cy - y) - (b - y) * (cx - x);
                            assert!(cross.abs() / length < 0.001);
                            assert!((a - cx).hypot(b - cy) < length);
                        }
                        let (w, h) = pill_size(slot, expansion);
                        assert!((ex - cx).abs() > w / 2. + 6. || (ey - cy).abs() > h / 2. + 6.);
                    }
                }
            }
        }
    }

    #[test]
    fn directions_and_expanded_pills_fit_window() {
        assert_eq!(MAIN.direction(MID, MID), None);
        assert_eq!(MAIN.direction(0., 0.), None);
        for (i, (x, y)) in capsule_centers(MID * 2., RING_RADIUS_RATIO)
            .into_iter()
            .enumerate()
        {
            assert_eq!(MAIN.direction(x, y), Some(i));
            let (width, height) = pill_size(i, 1.);
            assert_eq!(width, pill_size(i, 0.).0);
            assert_eq!(height, 56.);
            assert!((x - MID).abs() + width / 2. < MID && (y - MID).abs() + height / 2. + 2. < MID);
        }
    }

    #[test]
    fn still_captions_clear_all_targets_and_the_hub() {
        let children = (1..=LIMIT).map(|count| Orbit {
            count,
            child: true,
            ..MAIN
        });
        for orbit in std::iter::once(MAIN).chain(children) {
            let width = orbit.caption_width();
            assert!(width >= 116.);
            for (i, &(x, y)) in orbit.centers().iter().take(orbit.count).enumerate() {
                let (w, h) = orbit.size(i, 1.);
                assert!(
                    (x - MID).abs() > (w + width) / 2.
                        || y + h / 2. < CAPTION_TOP
                        || y - h / 2. > CAPTION_TOP + CAPTION_HEIGHT
                );
            }
        }
        assert!(CAPTION_TOP - hub_center(None, false).1 > 14.);
    }

    #[test]
    fn replacement_orbit_fits_all_counts_without_overlapping_targets() {
        for count in 0..=LIMIT {
            let orbit = Orbit {
                count,
                radius: RADIUS,
                child: true,
            };
            if count == 0 {
                assert_eq!(orbit.direction(MID, 50.), None);
                continue;
            }
            let centers = orbit.centers();
            assert_eq!(centers[0], MAIN.centers()[0]);
            if count == 2 {
                assert_eq!(centers[1], MAIN.centers()[3]);
            }
            for i in 0..count {
                let (x, y) = centers[i];
                let (w, h) = orbit.size(i, 1.);
                assert!(((x - MID).hypot(y - MID) - RADIUS).abs() < 0.001);
                assert_eq!(orbit.direction(x, y), Some(i));
                assert!((x - MID).abs() + w / 2. < MID && (y - MID).abs() + h / 2. < MID);
                for (j, &(a, b)) in centers.iter().take(i).enumerate() {
                    let (v, k) = orbit.size(j, 1.);
                    assert!(
                        (x - a).abs() > (v + w) / 2. || (y - b).abs() > (k + h) / 2.,
                        "{count}: {i}, {j}"
                    );
                }
            }
        }
    }

    #[test]
    fn wheel_only_rotates_long_lists_and_arrows_wrap() {
        let mut c = Children::default();
        assert_eq!(c.index(0, 0), None);
        assert_eq!(step(None, 0, true), None);
        assert_eq!(step(None, 6, false), Some(5));
        c.advance(8, false, true);
        assert_eq!(c.selected, 0);
        c.advance(8, false, false);
        assert_eq!((c.selected, c.offset), (7, 0));
        c.advance(9, true, true);
        assert_eq!(
            (0..LIMIT)
                .filter_map(|slot| c.index(slot, 9))
                .collect::<Vec<_>>(),
            [8, 0, 1, 2, 3, 4, 5, 6]
        );
        assert_eq!(c.index(8, 9), None);
        c.advance(9, true, false);
        assert_eq!((c.selected, c.offset), (0, 0));
        c.advance(9, false, true);
        c.normalize(2);
        assert_eq!((c.selected, c.offset), (0, 0));
    }

    #[test]
    fn wrapped_selection_stays_visible_after_reload() {
        let mut c = Children {
            offset: 8,
            selected: 1,
        };
        c.normalize(10);
        assert_eq!(c.index(3, 10), Some(1));
        // Appending items can push the wrapped selection past the eighth slot.
        c.normalize(16);
        assert_eq!(c.index(0, 16), Some(c.selected));
        c.normalize(0);
        assert_eq!(c.index(0, 0), None);
    }

    #[test]
    fn three_item_orbit_matches_the_reference_and_guides_follow_the_arrow() {
        let orbit = Orbit {
            count: 3,
            child: true,
            radius: RADIUS,
        };
        let centers = orbit.centers();
        assert!(centers[1].0 > MID && centers[2].0 < MID);
        assert!((centers[1].1 - centers[2].1).abs() < 0.001 && centers[1].1 > MID);
        let arrow = hub_center(Some((MID * 2., MID)), true);
        assert_eq!(orbit.direction(arrow.0, arrow.1), None);
        for (slot, &center) in centers.iter().take(3).enumerate() {
            let size = orbit.size(slot, 1.);
            let line = guide(arrow, center, size);
            let (x, y) = line(0.);
            assert!(((x - arrow.0).hypot(y - arrow.1) - 16.).abs() < 0.001);
            let (x, y) = line(1.);
            assert!((x - center.0).abs() > size.0 / 2. || (y - center.1).abs() > size.1 / 2.);
        }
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
