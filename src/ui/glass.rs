//! The lens is a retained GPUI image. Text, icons and the moving reflection are
//! separate layers, so only the material needs to be prepared on the worker.
use super::orbit::tint;
use crate::{
    lens::{self, Lens},
    theme::{Palette, GLINT},
};
use gpui::{
    canvas, div, fill, linear_color_stop, linear_gradient, point, prelude::*, px, rgba, BoxShadow,
    Div, PathBuilder, RenderImage,
};
use image::{Frame, Rgba, RgbaImage};
use std::sync::Arc;

pub fn prepare(layout: lens::Layout) -> Arc<RenderImage> {
    render_lenses((0..layout.frames()).map(|index| Lens::new(layout, index)))
}

pub fn controls() -> Arc<RenderImage> {
    render_lenses(lens::Control::ALL.into_iter().map(lens::Control::lens))
}

fn render_lenses(lenses: impl Iterator<Item = Lens>) -> Arc<RenderImage> {
    let frames = lenses
        .map(|lens| {
            let (w, h) = lens.dimensions();
            let pixels = RgbaImage::from_fn(w, h, |x, y| Rgba(lens.pixel(x, y)));
            Frame::new(pixels)
        })
        .collect::<Vec<_>>();
    Arc::new(RenderImage::new(frames))
}

pub fn capsule(
    c: Palette,
    light: f32,
    image: Option<Arc<RenderImage>>,
    frame: usize,
    local_angle: Option<f32>,
) -> Div {
    let shadow = |alpha, y, blur, spread| BoxShadow {
        color: rgba((c.shadow << 8) | alpha).into(),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(spread),
    };
    let lens = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let r = h * 0.5;
            if r < 5. || w < h {
                return;
            }
            let painted = image.is_some_and(|texture| {
                window
                    .paint_image(bounds, px(r).into(), texture, frame, false)
                    .is_ok()
            });
            if !painted {
                // Also covers the first frames while the texture is being prepared.
                let translucent = |color| gpui::Rgba {
                    a: lens::coverage(103) as f32 / 255.,
                    ..color
                };
                let fallback = linear_gradient(
                    158.,
                    linear_color_stop(translucent(tint(c.surface, GLINT, light)), 0.),
                    linear_color_stop(
                        translucent(tint(c.background, c.surface, 0.12 + 0.35 * light)),
                        1.,
                    ),
                );
                window.paint_quad(fill(bounds, fallback).corner_radii(px(r)));
            }
            // Keep coverage independent of the sweep. Two soft, moving
            // glints follow the real outline, including between cached heights.
            let phase = local_angle.map_or(-0.55, f32::sin);
            let shine =
                |amount: f32| rgba((GLINT << 8) | (amount * lens::coverage(127) as f32) as u32);
            for upper in [true, false] {
                let at = |x: f32, y: f32| {
                    let (x, y) = if upper { (x, y) } else { (w - x, h - y) };
                    bounds.origin + point(px(x), px(y))
                };
                let peak = (0.38 + 0.27 * phase) * w;
                for (width, intensity) in [(3.0, 0.22), (1.0, 0.82)] {
                    let inset = width / 2. + 0.25;
                    let ctrl = inset + 0.448 * (r - inset);
                    let mut rim = PathBuilder::stroke(px(width));
                    rim.move_to(at(inset, r));
                    rim.cubic_bezier_to(at(r, inset), at(inset, ctrl), at(ctrl, inset));
                    rim.line_to(at(w - r, inset));
                    rim.cubic_bezier_to(at(w - inset, r), at(w - ctrl, inset), at(w - inset, ctrl));
                    if let Ok(path) = rim.build() {
                        let strength = intensity * (0.52 + 0.48 * light);
                        // GPUI's gradients have two stops. Split at the peak via
                        // a bounded content mask to fade out in both directions.
                        let center = at(peak, 0.).x;
                        let reach = px(w * 0.32);
                        for left in [true, false] {
                            let (from, to) = if left {
                                (center - reach, center)
                            } else {
                                (center, center + reach)
                            };
                            let mask = gpui::ContentMask {
                                bounds: gpui::Bounds::from_corners(
                                    point(from, bounds.top()),
                                    point(to, bounds.bottom()),
                                ),
                            };
                            let (a, b) = if left { (0., strength) } else { (strength, 0.) };
                            let start = f32::from(from - bounds.left()) / w;
                            window.with_content_mask(Some(mask), |window| {
                                window.paint_path(
                                    path.clone(),
                                    linear_gradient(
                                        90.,
                                        linear_color_stop(shine(a), start),
                                        linear_color_stop(shine(b), start + 0.32),
                                    ),
                                );
                            });
                        }
                    }
                }
            }
        },
    )
    .absolute()
    .inset_0();

    div()
        .flex()
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(rgba(
            (GLINT << 8) | lens::coverage((29. + 41. * light) as u8) as u32,
        ))
        .shadow(vec![
            shadow(0x27, 6., 13., -3.),
            shadow(0x16, 1., 3., 0.),
            shadow(0x1a, 0., 0.5, 0.5),
        ])
        .child(lens)
}

// Back the variable-height reading area with a stronger neutral layer so
// small text stays legible on dark desktops. Never fade the foreground.
pub fn panel(c: Palette, image: Option<Arc<RenderImage>>) -> Div {
    let stop = |color, alpha| rgba((color << 8) | lens::coverage(alpha) as u32);
    div()
        .bg(linear_gradient(
            160.,
            linear_color_stop(stop(c.surface, 210), 0.),
            linear_color_stop(stop(c.background, 186), 1.),
        ))
        .border_1()
        .border_color(stop(GLINT, 210))
        .shadow_lg()
        .when_some(image, |d, image| {
            d.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let _ = window.paint_image(
                            bounds,
                            px(12.).into(),
                            image,
                            lens::Control::Results as usize,
                            false,
                        );
                    },
                )
                .absolute()
                .inset_0(),
            )
        })
}
