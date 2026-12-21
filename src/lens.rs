//! Static lens for the six capsules. All distances are in logical pixels.
//! The source is a neutral light field and the geometry of our own orbit.
use crate::{layout::CAPSULE_COUNT, ring};

// Two logical pixels per step during the 14 px hover expansion, with exact endpoints.
const STEPS: usize = 7;
pub const FRAME_COUNT: usize = CAPSULE_COUNT * (STEPS + 1);
const SCALE: f32 = 2.;

pub fn frame(slot: usize, expansion: f32) -> usize {
    slot + CAPSULE_COUNT * (expansion.clamp(0., 1.) * STEPS as f32).round() as usize
}

pub struct Lens {
    half_width: f32,
    radius: f32,
    center: (f32, f32),
}

impl Lens {
    pub fn new(index: usize) -> Self {
        let slot = index % CAPSULE_COUNT;
        let expansion = (index / CAPSULE_COUNT) as f32 / STEPS as f32;
        let (w, h) = ring::pill_size(slot, expansion);
        let (sin, cos) = ring::angle(slot).sin_cos();
        Self {
            half_width: w / 2.,
            radius: h / 2.,
            center: (ring::RADIUS * cos, ring::RADIUS * sin),
        }
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (
            (2. * self.half_width * SCALE) as u32,
            (2. * self.radius * SCALE) as u32,
        )
    }

    pub fn pixel(&self, column: u32, row: u32) -> [u8; 4] {
        let x = (column as f32 + 0.5) / SCALE - self.half_width;
        let y = (row as f32 + 0.5) / SCALE - self.radius;
        // Distance and normal from the closest point on the capsule's spine.
        let spine = self.half_width - self.radius;
        let dx = x - x.clamp(-spine, spine);
        let length = (dx * dx + y * y).sqrt();
        let depth = (self.radius - length).max(0.);
        let nx = dx / length.max(0.001);
        let ny = y / length.max(0.001);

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
            let sky = 0.5 - 0.5 * y / self.radius;
            let arc = band(d, 1.6) - 0.7 * band(d + ring::SWEEP_INSET, 2.2);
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
        // Straight alpha for GPUI. More transmission on the shoulder, a
        // denser reading area and an almost opaque specular reflection.
        let alpha = (206. - 142. * shoulder + 155. * crest + 30. * caustic).round() as u8;
        [gray, gray, gray, alpha]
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
        let mut bytes = 0;
        for index in 0..FRAME_COUNT {
            let (w, h) = Lens::new(index).dimensions();
            bytes += w * h * 4;
        }
        assert!(bytes < 6 * 1024 * 1024);
        for slot in 0..CAPSULE_COUNT {
            for step in 0..=140 {
                let t = step as f32 / 140.;
                let index = frame(slot, t);
                assert!(index < FRAME_COUNT);
                let (w, h) = Lens::new(index).dimensions();
                let (width, height) = ring::pill_size(slot, t);
                assert_eq!(w as f32, width * SCALE);
                assert!((h as f32 / SCALE - height).abs() <= 1.);
            }
        }
    }

    #[test]
    fn neutral_lens_retains_contrast_and_refracts_the_local_track() {
        for index in 0..FRAME_COUNT {
            let lens = Lens::new(index);
            let (w, h) = lens.dimensions();
            let mut min = 255;
            let mut max = 0;
            for y in 0..h {
                let [r, g, b, a] = lens.pixel(w / 2, y);
                assert_eq!([r, r], [g, b]);
                if y == 5 {
                    assert!(a < 190);
                }
                // Evaluate the composited light level on black, where text
                // contrast is lowest, including the new variable transmission.
                let level = u32::from(r) * u32::from(a) / 255;
                max = max.max(level);
                min = min.min(level);
                if y.abs_diff(h / 2) <= 18 {
                    assert!(a < 255 && level >= 165);
                }
            }
            assert!(max - min > 50);
        }
        let top = Lens::new(frame(0, 0.));
        let side = Lens::new(frame(1, 0.));
        let (width, _) = top.dimensions();
        let deltas = (0..width).map(|x| side.pixel(x, 5)[0].abs_diff(top.pixel(x, 5)[0]));
        assert!(deltas.max().unwrap() > 25);
    }
}
