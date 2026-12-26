//! Pure geometry for the launcher window.
//!
//! These functions are platform independent (plain integers and floats), so the
//! ring placement, work-area clamp, per-monitor DPI conversion and the
//! six-capsule ring layout are covered by hermetic Linux unit tests. The Windows
//! implementation feeds them real values from `MonitorFromPoint`,
//! `GetMonitorInfoW` and `GetDpiForMonitor`; the GPUI render path feeds them
//! logical pixels.
//!
//! Ring geometry uses fixed slots. Display order is a separate user preference.

/// Number of main capsules (fixed by `docs/UX.md`, v0.1 ring only).
pub const CAPSULE_COUNT: usize = 6;

/// Ring diameter in logical (96 DPI) pixels. Placeholder size for the spike.
pub const RING_DIAMETER_LOGICAL: f32 = 480.0;

/// Capsule diameter in logical pixels. Placeholder size for the spike.
pub const CAPSULE_DIAMETER_LOGICAL: f32 = 64.0;

/// Capsule centre distance from the ring centre, as a fraction of the diameter.
pub const RING_RADIUS_RATIO: f32 = 0.36;

/// Windows' reference DPI. Per-monitor effective DPI is divided by this.
pub const USER_DEFAULT_SCREEN_DPI: u32 = 96;

/// Owner-drawn tray items use the pointer monitor's scale. Reserve a check
/// gutter and trailing padding without clipping larger system fonts.
pub fn tray_item_size(scale: f32, text_width: u32, text_height: u32) -> (u32, u32) {
    let px = |n: f32| (n * scale).round() as u32;
    (
        px(172. * 0.85).max(text_width + px(34.)),
        px(26.).max(text_height + px(6.)),
    )
}

/// Physical (device) pixel rectangle, as reported by Win32.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl PhysicalRect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Compare against monitor bounds (including the taskbar), not work area.
    pub fn covers(&self, monitor: &PhysicalRect) -> bool {
        monitor.width > 0
            && monitor.height > 0
            && self.x <= monitor.x
            && self.y <= monitor.y
            && self.right() >= monitor.right()
            && self.bottom() >= monitor.bottom()
    }

    /// Exclusive right edge, saturating instead of overflowing.
    pub fn right(&self) -> i32 {
        self.x.saturating_add(self.width)
    }

    /// Exclusive bottom edge, saturating instead of overflowing.
    pub fn bottom(&self) -> i32 {
        self.y.saturating_add(self.height)
    }
}

/// Logical pixel rectangle handed to GPUI (`Bounds<Pixels>`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogicalRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Convert a monitor's effective DPI into a scale factor (`1.0` at 96 DPI).
///
/// A zero DPI (query failed) collapses to `1.0` rather than producing `inf`.
pub fn scale_factor_from_dpi(dpi: u32) -> f32 {
    if dpi == 0 {
        return 1.0;
    }
    dpi as f32 / USER_DEFAULT_SCREEN_DPI as f32
}

/// Physical diameter for a logical ring diameter at the given scale factor.
pub fn physical_ring_size(logical_diameter: f32, scale: f32) -> i32 {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    (logical_diameter * scale).round().max(1.0) as i32
}

/// Centre a `size` x `size` square on the cursor, then clamp it into the work area.
///
/// `work` is the monitor *work* area in physical pixels (`rcWork`), so the clamp
/// keeps the ring clear of the taskbar and off-screen edges (A-003/U-004).
pub fn place_at_cursor(
    cursor_x: i32,
    cursor_y: i32,
    size: i32,
    work: &PhysicalRect,
) -> PhysicalRect {
    let size = size.max(1);
    let centred = PhysicalRect::new(
        cursor_x.saturating_sub(size / 2),
        cursor_y.saturating_sub(size / 2),
        size,
        size,
    );
    clamp_to(centred, work)
}

/// Clamp a rectangle into the work area, shrinking it only if it is larger.
pub fn clamp_to(rect: PhysicalRect, work: &PhysicalRect) -> PhysicalRect {
    let work_width = work.width.max(1);
    let work_height = work.height.max(1);
    let width = rect.width.max(1).min(work_width);
    let height = rect.height.max(1).min(work_height);
    let max_x = work.right().saturating_sub(width);
    let max_y = work.bottom().saturating_sub(height);
    let x = rect.x.clamp(work.x, max_x.max(work.x));
    let y = rect.y.clamp(work.y, max_y.max(work.y));
    PhysicalRect::new(x, y, width, height)
}

/// GPUI logical bounds for a physical rectangle on a monitor with `scale`.
pub fn to_logical(rect: &PhysicalRect, scale: f32) -> LogicalRect {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    LogicalRect {
        x: rect.x as f32 / scale,
        y: rect.y as f32 / scale,
        width: rect.width as f32 / scale,
        height: rect.height as f32 / scale,
    }
}

/// Capsule centres, clockwise from 12 o'clock, in window-local logical pixels.
///
/// The top slot is 0. The category shown there follows the saved ring order.
pub fn capsule_centers(diameter: f32, radius_ratio: f32) -> [(f32, f32); CAPSULE_COUNT] {
    let centre = diameter / 2.0;
    let radius = diameter * radius_ratio;
    let step = std::f32::consts::TAU / CAPSULE_COUNT as f32;
    let mut centers = [(0.0_f32, 0.0_f32); CAPSULE_COUNT];
    let mut index = 0;
    while index < CAPSULE_COUNT {
        // -90 degrees is 12 o'clock; each subsequent capsule is one step clockwise.
        let angle = -std::f32::consts::FRAC_PI_2 + index as f32 * step;
        centers[index] = (centre + radius * angle.cos(), centre + radius * angle.sin());
        index += 1;
    }
    centers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_is_compact_at_each_scale_and_expands_for_large_text() {
        assert_eq!(tray_item_size(1., 110, 16), (146, 26));
        assert_eq!(tray_item_size(1.5, 165, 24), (219, 39));
        assert_eq!(tray_item_size(2., 220, 32), (292, 52));
        assert_eq!(tray_item_size(1., 190, 25), (224, 31));
    }

    fn work_area() -> PhysicalRect {
        // 1920x1080 primary monitor at 100% scale, 40 px taskbar at the bottom.
        PhysicalRect::new(0, 0, 1920, 1040)
    }

    #[test]
    fn game_client_must_cover_the_entire_monitor_even_at_negative_origins() {
        let primary = PhysicalRect::new(0, 0, 1920, 1080);
        assert!(!work_area().covers(&primary));
        let left = PhysicalRect::new(-2560, -320, 2560, 1440);
        assert!(left.covers(&left));
        assert!(!primary.covers(&left));
        assert!(PhysicalRect::new(-2561, -321, 2562, 1442).covers(&left));
        assert!(!PhysicalRect::new(-2560, -320, 2560, 1439).covers(&left));
        assert!(!left.covers(&PhysicalRect::new(0, 0, 0, 0)));
    }

    #[test]
    fn scale_factor_matches_windows_percentage() {
        assert!((scale_factor_from_dpi(96) - 1.0).abs() < f32::EPSILON);
        assert!((scale_factor_from_dpi(120) - 1.25).abs() < 1e-6);
        assert!((scale_factor_from_dpi(144) - 1.5).abs() < 1e-6);
        assert!((scale_factor_from_dpi(192) - 2.0).abs() < 1e-6);
        // A failed DPI query must not poison geometry with inf/NaN.
        assert!((scale_factor_from_dpi(0) - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn ring_size_scales_with_dpi() {
        assert_eq!(physical_ring_size(480.0, 1.0), 480);
        assert_eq!(physical_ring_size(480.0, 1.25), 600);
        assert_eq!(physical_ring_size(480.0, 1.5), 720);
        assert_eq!(physical_ring_size(480.0, 2.0), 960);
        // Degenerate scales fall back to 1.0 instead of panicking/overflowing.
        assert_eq!(physical_ring_size(480.0, 0.0), 480);
        assert_eq!(physical_ring_size(480.0, f32::NAN), 480);
    }

    #[test]
    fn places_centred_on_cursor_when_room_exists() {
        let placed = place_at_cursor(960, 520, 480, &work_area());
        assert_eq!(placed, PhysicalRect::new(720, 280, 480, 480));
    }

    #[test]
    fn clamps_at_every_work_area_edge() {
        let work = work_area();
        // Cursor in the four corners: the ring must stay inside the work area.
        for (x, y) in [(0, 0), (1919, 0), (0, 1039), (1919, 1039)] {
            let placed = place_at_cursor(x, y, 480, &work);
            assert!(placed.x >= work.x, "left edge escaped for {x},{y}");
            assert!(placed.y >= work.y, "top edge escaped for {x},{y}");
            assert!(
                placed.right() <= work.right(),
                "right edge escaped for {x},{y}"
            );
            assert!(
                placed.bottom() <= work.bottom(),
                "bottom edge escaped for {x},{y}"
            );
            assert_eq!(placed.width, 480);
            assert_eq!(placed.height, 480);
        }
    }

    #[test]
    fn clamps_near_taskbar_on_the_bottom_edge() {
        let work = work_area();
        let placed = place_at_cursor(960, 1030, 480, &work);
        assert_eq!(placed.bottom(), work.bottom());
        assert_eq!(placed.y, work.bottom() - 480);
    }

    #[test]
    fn handles_secondary_monitor_with_negative_origin() {
        // Monitor to the left of the primary one: negative physical coordinates.
        let left_monitor = PhysicalRect::new(-1920, 0, 1920, 1040);
        let placed = place_at_cursor(-1500, 520, 480, &left_monitor);
        assert_eq!(placed, PhysicalRect::new(-1740, 280, 480, 480));
        assert!(placed.x >= left_monitor.x);
        assert!(placed.right() <= left_monitor.right());

        // A cursor close to the shared edge must be clamped to the monitor's left
        // edge, not centred (which would straddle onto the primary monitor).
        let clamped = place_at_cursor(-1900, 520, 480, &left_monitor);
        assert_eq!(clamped.x, left_monitor.x);
    }

    #[test]
    fn shrinks_ring_that_is_larger_than_the_work_area() {
        let tiny = PhysicalRect::new(0, 0, 320, 240);
        let placed = place_at_cursor(160, 120, 480, &tiny);
        assert_eq!(placed, PhysicalRect::new(0, 0, 320, 240));
    }

    #[test]
    fn physical_to_logical_round_trips_multiplication() {
        let physical = PhysicalRect::new(1200, 600, 720, 960);
        let logical = to_logical(&physical, 1.5);
        assert_eq!(logical.x, 800.0);
        assert_eq!(logical.y, 400.0);
        assert_eq!(logical.width, 480.0);
        assert_eq!(logical.height, 640.0);
        // 125% scale on a secondary monitor with negative origin.
        let scaled = to_logical(&PhysicalRect::new(-2400, 120, 1200, 1000), 1.25);
        assert_eq!(scaled.x, -1920.0);
        assert_eq!(scaled.y, 96.0);
        assert_eq!(scaled.width, 960.0);
    }

    #[test]
    fn ring_has_six_capsules_on_the_circle() {
        let centers = capsule_centers(480.0, RING_RADIUS_RATIO);
        assert_eq!(centers.len(), CAPSULE_COUNT);
        let centre = 240.0;
        let radius = 480.0 * RING_RADIUS_RATIO;
        for (index, (x, y)) in centers.iter().enumerate() {
            let distance = ((x - centre).powi(2) + (y - centre).powi(2)).sqrt();
            assert!(
                (distance - radius).abs() < 0.01,
                "capsule {index} is not on the ring: {distance} vs {radius}"
            );
            // Capsule centres must leave room for a capsule-sized disc.
            assert!(*x >= 0.0 && *x <= 480.0, "capsule {index} x={x}");
            assert!(*y >= 0.0 && *y <= 480.0, "capsule {index} y={y}");
        }
        // Index 0 is 12 o'clock (Files), symmetric about the vertical axis.
        assert!((centers[0].0 - centre).abs() < 0.01);
        assert!(centers[0].1 < centre);
        // Opposite capsules are symmetric through the centre.
        for index in 1..CAPSULE_COUNT / 2 {
            let (x, y) = centers[index];
            let (ox, oy) = centers[index + CAPSULE_COUNT / 2];
            assert!(((x - centre) + (ox - centre)).abs() < 0.01);
            assert!(((y - centre) + (oy - centre)).abs() < 0.01);
        }
    }

    #[test]
    fn capsule_centres_are_distinct() {
        let centers = capsule_centers(480.0, RING_RADIUS_RATIO);
        for i in 0..CAPSULE_COUNT {
            for j in (i + 1)..CAPSULE_COUNT {
                let (x1, y1) = centers[i];
                let (x2, y2) = centers[j];
                let distance = ((x1 - x2).powi(2) + (y1 - y2).powi(2)).sqrt();
                assert!(
                    distance > CAPSULE_DIAMETER_LOGICAL,
                    "capsules {i} and {j} overlap: {distance}"
                );
            }
        }
    }
}

pub const TOOL_WIDTH: u16 = 168;
pub const TOOL_RAIL: u16 = TOOL_WIDTH + 32;
pub const MAX_PANEL: u16 = 432;
pub const MIN_PANEL: u16 = 312;

/// The original ring is an immutable anchor. Only the editor-facing edge moves.
#[derive(Clone, Copy)]
pub struct EditArea {
    ring: PhysicalRect,
    pub scale: f32,
    pub available: i32,
    pub left: bool,
}
impl EditArea {
    pub fn new(ring: PhysicalRect, work: PhysicalRect, scale: f32) -> Self {
        let before = ring.x - work.x;
        let after = work.right() - ring.right();
        let available = before.max(after).max(0);
        let compact = available < ((TOOL_RAIL + MIN_PANEL) as f32 * scale).round() as i32;
        let limit = if compact {
            TOOL_RAIL
        } else {
            TOOL_RAIL + MAX_PANEL
        };
        let available = available.min((limit as f32 * scale).round() as i32);
        Self {
            ring,
            scale,
            available,
            left: before >= after,
        }
    }

    /// Reserve the largest panel once. Only the visible region changes afterwards.
    pub fn window(self) -> PhysicalRect {
        self.bounds(TOOL_RAIL + MAX_PANEL)
    }

    pub fn bounds(self, extra: u16) -> PhysicalRect {
        let width = ((extra as f32 * self.scale).round() as i32).min(self.available);
        PhysicalRect {
            x: self.ring.x - if self.left { width } else { 0 },
            width: self.ring.width + width,
            ..self.ring
        }
    }
}

#[cfg(test)]
#[test]
fn editing_keeps_ring_anchored_on_both_sides_at_fractional_dpi() {
    let work = PhysicalRect::new(-1920, 0, 1920, 1080);
    for (x, left) in [(-1920, false), (-1300, true), (-720, true)] {
        let ring = PhysicalRect::new(x, 0, 720, 720);
        let area = EditArea::new(ring, work, 1.5);
        assert_eq!(area.bounds(0), ring);
        assert_eq!(area.left, left);
        let expanded = area.bounds(720);
        assert!(expanded.x >= work.x && expanded.right() <= work.right());
        if left {
            assert_eq!(expanded.right(), ring.right())
        } else {
            assert_eq!(expanded.x, ring.x)
        }
        assert_eq!(area.bounds(200).width, 1020);
        if x == -1300 {
            assert_eq!(area.bounds(TOOL_RAIL), expanded);
        }
    }
}
/// Screen coordinates of the carried pill. Only the image crosses monitors.
/// The original ring and drop targets keep their own scale and origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragImage {
    pub x: i32,
    pub y: i32,
    pub slot: usize,
    pub width: f32,
    pub height: f32,
}

impl DragImage {
    pub fn logical_size(self) -> (f32, f32) {
        (self.width + 32., self.height + 32.)
    }

    pub fn bounds(self, scale: f32) -> PhysicalRect {
        let (width, height) = self.logical_size();
        let width = physical_ring_size(width, scale);
        let height = physical_ring_size(height, scale);
        PhysicalRect::new(self.x - width / 2, self.y - height / 2, width, height)
    }
}
