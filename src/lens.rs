//! Static lens for the active ring. All distances are in logical pixels.
//! The source is a neutral light field and the geometry of our own orbit.
use crate::ring;

// Two logical pixels per step during the 14 px hover expansion, with exact endpoints.
const STEPS: usize = 7;

const SCALE: f32 = 2.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub count: usize,
    pub child: bool,
}

impl Layout {
    pub fn frames(self) -> usize {
        self.count * (STEPS + 1)
    }

    pub fn frame(self, slot: usize, expansion: f32) -> usize {
        slot + self.count * (expansion.clamp(0., 1.) * STEPS as f32).round() as usize
    }

    fn orbit(self) -> ring::Orbit {
        ring::Orbit {
            count: self.count,
            child: self.child,
            radius: ring::RADIUS,
        }
    }
}

// Scale only material coverage. Glyphs and text are composed independently.
pub const fn coverage(previous: u8) -> u8 {
    ((previous as u16 * 3 + 2) / 4) as u8
}

#[derive(Clone, Copy)]
pub enum Control {
    Hub,
    Chip,
    Search,
    Empty,
    Results,
    Tool,
}
impl Control {
    pub const ALL: [Self; 6] = [
        Self::Hub,
        Self::Chip,
        Self::Search,
        Self::Empty,
        Self::Results,
        Self::Tool,
    ];
    pub fn lens(self) -> Lens {
        let (w, h) = match self {
            Self::Hub => (28., 28.),
            Self::Chip => (38., 38.),
            Self::Search => (ring::SEARCH_WIDTH, 54.),
            Self::Empty => (190., 58.),
            Self::Results => (ring::SEARCH_WIDTH, 180.),
            Self::Tool => (crate::layout::TOOL_WIDTH as f32, 42.),
        };
        Lens {
            half_width: w / 2.,
            half_height: h / 2.,
            radius: if matches!(self, Self::Results) {
                12.
            } else {
                h / 2.
            },
            center: (0., 0.),
        }
    }
}

pub struct Lens {
    half_width: f32,
    half_height: f32,
    radius: f32,
    center: (f32, f32),
}

impl Lens {
    pub fn new(layout: Layout, index: usize) -> Self {
        let slot = index % layout.count;
        let expansion = (index / layout.count) as f32 / STEPS as f32;
        let (w, h) = layout.orbit().size(slot, expansion);
        let (sin, cos) = layout.orbit().angle(slot).sin_cos();
        Self {
            half_width: w / 2.,
            half_height: h / 2.,
            radius: h / 2.,
            center: (ring::RADIUS * cos, ring::RADIUS * sin),
        }
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (
            (2. * self.half_width * SCALE) as u32,
            (2. * self.half_height * SCALE) as u32,
        )
    }

    pub fn pixel(&self, column: u32, row: u32) -> [u8; 4] {
        let x = (column as f32 + 0.5) / SCALE - self.half_width;
        let y = (row as f32 + 0.5) / SCALE - self.half_height;
        // Distance to the inner rectangle, which reduces to a line for a pill.
        let vertical = self.half_height - self.radius;
        let dy = y - y.clamp(-vertical, vertical);
        let spine = self.half_width - self.radius;
        let dx = x - x.clamp(-spine, spine);
        let length = (dx * dx + dy * dy).sqrt();
        let depth = (self.radius - length).max(0.);
        let nx = dx / length.max(0.001);
        let ny = dy / length.max(0.001);

        // Glassloom's standalone capsule model: normalize the shoulder by
        // the end-cap radius. The light field here belongs to Orbit Hub.
        let bend = inward_shift(depth, self.radius);
        let u = x - nx * bend;
        let v = y - ny * bend;
        let shoulder = (1. - depth / (self.radius * 0.52)).max(0.).powi(2);
        let sample = |x: f32, y: f32| {
            let (ox, oy) = (self.center.0 + x, self.center.1 + y);
            let d = (ox * ox + oy * oy).sqrt() - ring::RADIUS;
            // Pair the neutral orbit with its inner highlight. The local
            // gradient stays smooth across the flat reading area.
            let sky = 0.5 - 0.5 * y / self.half_height;
            let arc = if vertical > 0. {
                0.
            } else {
                band(d, 1.6) - 0.7 * band(d + ring::SWEEP_INSET, 2.2)
            };
            212. + 32. * sky + (5. + 108. * shoulder) * arc
        };
        // Narrow and diffuse reflections of the same bent ray. The short
        // tangential filter softens the orbit at grazing incidence.
        let detail = sample(u, v);
        let diffuse = 0.5 * detail + 0.25 * (sample(u + ny, v - nx) + sample(u - ny, v + nx));
        let field = diffuse + shoulder * (detail - diffuse);
        let facing = (-0.44 * nx - 0.898 * ny).abs();
        let crest = band(depth - 0.9, 0.78) * (0.22 + 0.78 * facing.powi(4));
        let halo = (-depth / 3.2).exp() * facing * facing;
        let side = (1. - ny.abs()) * band(depth, 1.2);
        let caustic = band(depth - 4.6, 2.6) * (0.5 + 0.5 * ny);
        let gray = (field - 71. * shoulder - 90. * side + 150. * crest + 45. * halo + 45. * caustic)
            .round() as u8;
        // Clamp the original lens before scaling its straight alpha.
        let alpha = (206. - 142. * shoulder + 155. * crest + 30. * caustic).round() as u8;
        [gray, gray, gray, coverage(alpha / 2)]
    }
}

fn inward_shift(depth: f32, radius: f32) -> f32 {
    let slope = (1. - depth / (radius * 0.52)).clamp(0., 1.);
    radius * (1. - (1. - slope * slope).sqrt())
}

fn band(distance: f32, width: f32) -> f32 {
    let t = distance / width;
    1. / (1. + t * t).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bevel_bends_inward_most_at_the_rim() {
        for r in [21., 28.] {
            assert_eq!(inward_shift(0., r), r);
            assert_eq!(inward_shift(r, r), 0.);
            let mut last = r;
            for step in 1..=100 {
                let shift = inward_shift(step as f32 * r / 100., r);
                assert!(shift <= last && shift >= 0.);
                last = shift;
            }
        }
    }

    #[test]
    fn cache_matches_every_pill_and_bounds_intermediate_height_error() {
        for layout in layouts() {
            let mut bytes = 0;
            for index in 0..layout.frames() {
                let (w, h) = Lens::new(layout, index).dimensions();
                bytes += w * h * 4;
            }
            assert!(bytes < 8 * 1024 * 1024);
            for slot in 0..layout.count {
                for step in 0..=140 {
                    let t = step as f32 / 140.;
                    let index = layout.frame(slot, t);
                    assert!(index < layout.frames());
                    let (w, h) = Lens::new(layout, index).dimensions();
                    let (width, height) = layout.orbit().size(slot, t);
                    assert_eq!(w as f32, width * SCALE);
                    assert!((h as f32 / SCALE - height).abs() <= 1.);
                }
            }
        }
    }

    fn layouts() -> impl Iterator<Item = Layout> {
        std::iter::once(Layout {
            count: crate::layout::CAPSULE_COUNT,
            child: false,
        })
        .chain((1..=ring::LIMIT).map(|count| Layout { count, child: true }))
    }

    #[test]
    fn controls_share_ring_coverage_and_keep_foreground_separate() {
        for alpha in 0..=127 {
            assert!((coverage(alpha) as f32 - alpha as f32 * 0.75).abs() <= 0.5);
        }
        for control in Control::ALL {
            let lens = control.lens();
            let (w, h) = lens.dimensions();
            assert!(w >= h);
            assert_eq!(lens.pixel(w / 2, h / 2)[3], 77);
            assert_ne!(lens.pixel(w / 2, 1), lens.pixel(w / 2, h / 2));
        }
    }

    #[test]
    fn neutral_lens_scales_opacity_and_refracts_the_local_track() {
        for layout in layouts() {
            for index in 0..layout.frames() {
                let lens = Lens::new(layout, index);
                let (w, h) = lens.dimensions();
                for y in 0..h {
                    let [r, g, b, a] = lens.pixel(w / 2, y);
                    assert_eq!([r, r], [g, b]);
                    assert!(a <= 95);
                    if y == 5 {
                        assert!(a < 95);
                    }
                    if y == h / 2 {
                        assert_eq!(a, 77);
                    }
                }
            }
        }
        let main = Layout {
            count: crate::layout::CAPSULE_COUNT,
            child: false,
        };
        let top = Lens::new(main, main.frame(0, 0.));
        let side = Lens::new(main, main.frame(1, 0.));
        let (width, _) = top.dimensions();
        let deltas = (0..width).map(|x| side.pixel(x, 5)[0].abs_diff(top.pixel(x, 5)[0]));
        assert!(deltas.max().unwrap() > 25);
    }
}
