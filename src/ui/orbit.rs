//! Vector details are drawn directly into the transparent launcher window.
use crate::{
    ring::{self, MID},
    theme::Palette,
};
use gpui::{
    canvas, fill, linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba, size,
    Bounds, BoxShadow, Div, PathBuilder, Rgba, Window,
};
use std::f32::consts::TAU;

pub fn surface(c: Palette, active: bool) -> Div {
    let shadow = |y, blur, alpha| BoxShadow {
        color: rgba((c.shadow << 8) | alpha).into(),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
    };
    gpui::div()
        .flex()
        .items_center()
        .rounded_full()
        .bg(rgba((c.surface << 8) | 0xf5))
        .border_1()
        .border_color(rgb(if active { c.accent } else { c.line }))
        .shadow(vec![
            shadow(2., 2., 0x24),
            shadow(5., if active { 14. } else { 9. }, 0x26),
        ])
}

pub fn tint(base: u32, accent: u32, amount: f32) -> Rgba {
    rgb(base).blend(Rgba {
        a: amount,
        ..rgb(accent)
    })
}

pub fn capsule(c: Palette, light: f32) -> Div {
    let top = Rgba {
        a: 0.98,
        ..tint(c.surface, c.accent, 0.015 + 0.11 * light)
    };
    let bottom = Rgba {
        a: 0.96,
        ..tint(c.surface, c.background, 0.52)
    };
    surface(c, false)
        .bg(linear_gradient(
            180.,
            linear_color_stop(top, 0.),
            linear_color_stop(bottom, 1.),
        ))
        .border_color(tint(c.line, c.accent, light))
}

#[derive(Clone, Copy, Default)]
pub struct Slot {
    pub center: (f32, f32),
    pub size: (f32, f32),
    pub light: f32,
    pub arc: Option<ring::FocusArc>,
    pub guide: f32,
}

pub fn track(
    c: Palette,
    orbit: ring::Orbit,
    slots: [Slot; ring::LIMIT],
    sweep: Option<f32>,
    hub: Option<(f32, f32)>,
    glass: bool,
    reveal: f32,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let radius = orbit.radius;
            let pos = |a: f32, r: f32| {
                bounds.origin + point(px(MID + r * a.cos()), px(MID + r * a.sin()))
            };
            let arc =
                |window: &mut Window, r, start: f32, len: f32, width: f32, color, alpha: u32| {
                    if len <= 0. {
                        return;
                    }
                    let mut path = PathBuilder::stroke(px(width));
                    path.move_to(pos(start, r));
                    let n = (len * 30.).ceil() as usize;
                    for i in 1..=n {
                        path.line_to(pos(start + len * i as f32 / n as f32, r));
                    }
                    if let Ok(p) = path.build() {
                        window.paint_path(p, rgba((color << 8) | alpha));
                    }
                };
            // Two strokes meet at six o'clock. Use the reveal clock in both
            // directions so reopening mid-close retraces the same contour.
            let length = TAU * reveal * (2. - reveal);
            let start = ring::angle(0) - length * 0.5;
            arc(window, radius, start, length, 9., c.shadow, 14);
            arc(window, radius, start, length, 1.5, c.muted, 72);
            if reveal > 0. && reveal < 1. {
                let tip = (length * 0.5).min(0.25 * (1. - reveal));
                for a in [start, start + length - tip] {
                    arc(window, radius, a, tip, 2.5, c.accent, 188);
                }
            }
            if let Some(a) = sweep {
                let inner = radius - ring::SWEEP_INSET;
                // One uniformly lit segment; its centre also drives the pill lights.
                let length = 0.42;
                arc(window, inner, a - length / 2., length, 3., c.accent, 230);
            }
            if let Some((x, y)) = hub.filter(|_| !orbit.child && !glass) {
                let disc = |r: f32, color| {
                    let origin = bounds.origin + point(px(x - r), px(y - r));
                    fill(Bounds::new(origin, size(px(2. * r), px(2. * r))), color)
                        .corner_radii(px(r))
                };
                window.paint_quad(disc(14., rgba((c.muted << 8) | 0x26)));
                window.paint_quad(
                    disc(8.5, rgba((c.surface << 8) | 0xb8))
                        .border_widths(px(2.))
                        .border_color(rgba((c.muted << 8) | 0x99)),
                );
                window.paint_quad(disc(2.5, rgb(c.mark)));
            }
            let span = if orbit.child {
                (TAU / orbit.count.max(1) as f32 * 0.90).min(1.74)
            } else {
                0.98
            };
            for (i, slot) in slots.into_iter().take(orbit.count).enumerate() {
                let light = slot.light;
                if light <= 0. {
                    continue;
                }
                let (start, len) = slot
                    .arc
                    .unwrap_or_else(|| ring::FocusArc::at(orbit.angle(i)))
                    .bounds(span);
                arc(
                    window,
                    radius,
                    start,
                    len,
                    7.,
                    c.accent,
                    (38. * light) as u32,
                );
                arc(
                    window,
                    radius,
                    start,
                    len,
                    2.5,
                    c.accent,
                    (230. * light) as u32,
                );
                // The ambient sweep lights the track without drawing a guide.
                if let Some(center) = hub.filter(|_| slot.guide > 0.) {
                    let line = ring::guide(center, slot.center, slot.size);
                    let at = |t| {
                        let (x, y) = line(t);
                        bounds.origin + point(px(x), px(y))
                    };
                    for band in 0..3 {
                        let t = band as f32;
                        if slot.guide <= t / 3. {
                            break;
                        }
                        let mut dashes = PathBuilder::stroke(px(1. + t * 0.35));
                        for j in 0..4 {
                            let step = t * 4. + j as f32;
                            if step / 12. >= slot.guide {
                                break;
                            }
                            dashes.move_to(at(step / 12.));
                            dashes.line_to(at(((step + 0.22 + 0.1 * t) / 12.).min(slot.guide)));
                        }
                        if let Ok(p) = dashes.build() {
                            window.paint_path(
                                p,
                                rgba((c.accent << 8) | ((80. + 54. * t) * light) as u32),
                            );
                        }
                    }
                    let dot =
                        Bounds::new(at(slot.guide) - point(px(2.), px(2.)), size(px(4.), px(4.)));
                    window.paint_quad(
                        fill(dot, rgba((c.mark << 8) | (255. * light) as u32)).corner_radii(px(2.)),
                    );
                }
            }
        },
    )
    .absolute()
    .size(px(MID * 2.))
}

pub fn category_icon(category: &data_logic::config::Category, fallback: usize) -> usize {
    data_logic::config::CategoryId::ALL
        .iter()
        .position(|id| Some(id.default_icon()) == category.icon.name.as_deref())
        .unwrap_or(fallback)
}

/// Category, navigation and status glyphs with a shared 20-unit grid.
pub fn glyph(index: usize, color: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let mut p = PathBuilder::stroke(px(1.75));
            let at = |x, y| bounds.origin + point(px(x), px(y));
            let mut line = |points: &[(f32, f32)]| {
                p.move_to(at(points[0].0, points[0].1));
                for &(x, y) in &points[1..] {
                    p.line_to(at(x, y));
                }
            };
            let oval = |rx: f32, ry: f32| {
                (0..=36)
                    .map(|i| {
                        let a = TAU * i as f32 / 36.;
                        (10. + rx * a.cos(), 10. + ry * a.sin())
                    })
                    .collect::<Vec<_>>()
            };
            match index {
                0 => {
                    line(&[
                        (2., 16.),
                        (2., 4.),
                        (8., 4.),
                        (10., 6.),
                        (18., 6.),
                        (18., 16.),
                        (2., 16.),
                    ]);
                    line(&[(2., 8.5), (18., 8.5)]);
                }
                1 => {
                    line(&oval(8., 8.));
                    line(&oval(3.5, 8.));
                    line(&[(2., 10.), (18., 10.)]);
                }
                2 => {
                    for (x, y) in [(3., 3.), (11.5, 3.), (3., 11.5), (11.5, 11.5)] {
                        line(&[
                            (x, y),
                            (x + 5.5, y),
                            (x + 5.5, y + 5.5),
                            (x, y + 5.5),
                            (x, y),
                        ]);
                    }
                }
                3 => {
                    line(&[(3., 5.), (8., 10.), (3., 15.)]);
                    line(&[(10., 15.), (17., 15.)]);
                }
                4 => {
                    line(
                        &oval(6., 6.)
                            .into_iter()
                            .map(|(x, y)| (x - 1.5, y - 1.5))
                            .collect::<Vec<_>>(),
                    );
                    line(&[(13., 13.), (18., 18.)]);
                }
                6 => {
                    line(&[(1.5, 4.), (18.5, 4.), (18.5, 16.), (1.5, 16.), (1.5, 4.)]);
                    for y in [7.5, 10.] {
                        for x in [4.5, 8., 11.5, 15.] {
                            line(&[(x, y), (x + 0.9, y)]);
                        }
                    }
                    line(&[(6., 13.), (14., 13.)]);
                }
                7 => {
                    line(&oval(4., 4.));
                    for i in 0..8 {
                        let a = i as f32 * TAU / 8.;
                        line(&[
                            (10. + 6.5 * a.cos(), 10. + 6.5 * a.sin()),
                            (10. + 9. * a.cos(), 10. + 9. * a.sin()),
                        ]);
                    }
                }
                8 => {
                    line(
                        &(0..=32)
                            .map(|i| {
                                let a = (i as f32 / 32. * 0.86 - 0.04) * TAU;
                                (10. + 8. * a.cos(), 10. + 8. * a.sin())
                            })
                            .collect::<Vec<_>>(),
                    );
                    line(&[
                        (10., 5.),
                        (11.5, 8.5),
                        (15., 10.),
                        (11.5, 11.5),
                        (10., 15.),
                        (8.5, 11.5),
                        (5., 10.),
                        (8.5, 8.5),
                        (10., 5.),
                    ]);
                    line(&[(15., 4.), (16.5, 4.)]);
                }
                12 => line(&[
                    (4., 18.),
                    (4., 2.),
                    (16., 2.),
                    (16., 18.),
                    (10., 14.),
                    (4., 18.),
                ]),
                13 => {
                    line(&oval(8., 8.));
                    line(&[(8., 6.), (13., 10.), (8., 14.), (8., 6.)]);
                }
                14 => {
                    line(&[(3., 10.), (17., 10.)]);
                    line(&[(10., 3.), (10., 17.)]);
                }
                11 => line(&[(3.5, 10.), (8., 14.5), (16.5, 5.5)]),
                10 => {
                    line(&[(16., 10.), (4., 10.)]);
                    line(&[(10., 4.), (4., 10.), (10., 16.)]);
                }
                9 => {
                    line(&[
                        (10., 1.5),
                        (17., 4.5),
                        (16., 12.),
                        (14., 15.),
                        (10., 18.5),
                        (6., 15.),
                        (4., 12.),
                        (3., 4.5),
                        (10., 1.5),
                    ]);
                    line(&[(10., 2.), (10., 18.)]);
                    line(&[(4., 10.), (16., 10.)]);
                }
                _ => {
                    line(&oval(3., 3.));
                    line(
                        &(0..=32)
                            .map(|i| {
                                let a = TAU * (i as f32 - 0.5) / 32.;
                                let r = if i % 4 < 2 { 8.5 } else { 6.8 };
                                (10. + r * a.cos(), 10. + r * a.sin())
                            })
                            .collect::<Vec<_>>(),
                    );
                }
            }
            if let Ok(path) = p.build() {
                window.paint_path(path, rgb(color));
            }
        },
    )
    .size(px(20.))
    .flex_none()
}

/// Short strokes spaced uniformly along the two straights and semicircular caps.
pub fn vacancy(c: Palette, width: f32, height: f32) -> impl IntoElement + gpui::Styled {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let radius = height / 2. - 1.;
            let straight = width - height;
            let arc = TAU * radius / 2.;
            let perimeter = 2. * (straight + arc);
            let position = |distance: f32| {
                let second = distance >= straight + arc;
                let s = distance % (straight + arc);
                let (x, y) = if s < straight {
                    (height / 2. + s, 1.)
                } else {
                    let a = (s - straight) / radius;
                    (
                        width - height / 2. + radius * a.sin(),
                        height / 2. - radius * a.cos(),
                    )
                };
                let (x, y) = if second {
                    (width - x, height - y)
                } else {
                    (x, y)
                };
                bounds.origin + point(px(x), px(y))
            };
            let count = (perimeter / 9.).round() as usize;
            let step = perimeter / count as f32;
            let mut path = PathBuilder::stroke(px(1.7));
            for i in 0..count {
                path.move_to(position(step * i as f32));
                for j in 1..=3 {
                    path.line_to(position(step * (i as f32 + j as f32 * 0.2)));
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(c.accent));
            }
        },
    )
}
