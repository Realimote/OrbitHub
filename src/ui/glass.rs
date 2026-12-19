//! Local highlights follow the capsule contour. No desktop sampling or extra timer.
use super::orbit::{surface, tint};
use crate::theme::{Palette, GLINT};
use gpui::{
    canvas, linear_color_stop, linear_gradient, point, prelude::*, px, rgba, BoxShadow, Div,
    PathBuilder, Rgba,
};

pub fn capsule(c: Palette, light: f32) -> Div {
    let ice = tint(c.surface, c.accent, 0.09 + 0.11 * light);
    let base = tint(c.background, c.surface, 0.3);
    let edge = tint(c.line, c.accent, 0.42 + 0.58 * light);
    let underside = Rgba {
        a: if c.dark { 0.88 } else { 0.82 },
        ..base
    };
    let top = Rgba {
        a: 0.84 + 0.08 * light,
        ..ice
    };
    let shadow = |color, y, blur| BoxShadow {
        color,
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
    };
    let sheen = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let r = h * 0.5;
            if r < 5. || w < h {
                return;
            }
            let at = |x, y| bounds.origin + point(px(x), px(y));
            // A shallow curved reflection tapers across the upper half, under the label.
            let mut reflection = PathBuilder::fill();
            reflection.move_to(at(2., r));
            reflection.cubic_bezier_to(at(r, 2.), at(2., r * 0.45), at(r * 0.45, 2.));
            reflection.line_to(at(w - r, 2.));
            reflection.cubic_bezier_to(at(w - 2., r), at(w - r * 0.45, 2.), at(w - 2., r * 0.45));
            reflection.cubic_bezier_to(at(2., r), at(w * 0.68, 0.), at(w * 0.32, h * 0.68));
            reflection.close();
            if let Ok(p) = reflection.build() {
                window.paint_path(
                    p,
                    linear_gradient(
                        172.,
                        linear_color_stop(
                            rgba((GLINT << 8) | if c.dark { 0x29 } else { 0x86 }),
                            0.,
                        ),
                        linear_color_stop(rgba(GLINT << 8), 1.),
                    ),
                );
            }
            // Two asymmetric rim reflections. The moving main-track light
            // lengthens the glint without moving the capsule or its content.
            for upper in [true, false] {
                let edge_point = |x, y| if upper { at(x, y) } else { at(w - x, h - y) };
                let mut rim = PathBuilder::stroke(px(if upper { 1.5 } else { 1.1 }));
                rim.move_to(edge_point(1.4, r));
                rim.cubic_bezier_to(
                    edge_point(r, 1.4),
                    edge_point(1.4, 0.46 * r),
                    edge_point(0.46 * r, 1.4),
                );
                rim.line_to(edge_point(w * (0.49 + 0.2 * light), 1.4));
                if let Ok(p) = rim.build() {
                    let color = if upper { GLINT } else { c.accent };
                    window.paint_path(
                        p,
                        linear_gradient(
                            if upper { 105. } else { 285. },
                            linear_color_stop(
                                rgba((color << 8) | if upper { 0xe8 } else { 0xb0 }),
                                0.,
                            ),
                            linear_color_stop(rgba(color << 8), 1.),
                        ),
                    );
                }
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full();

    surface(c, false)
        .bg(linear_gradient(
            158.,
            linear_color_stop(top, 0.),
            linear_color_stop(underside, 1.),
        ))
        .border_color(edge)
        .shadow(vec![
            shadow(rgba((c.shadow << 8) | 0x32).into(), 5., 12.),
            shadow(
                rgba((c.accent << 8) | (28. + 42. * light) as u32).into(),
                1.,
                6. + 4. * light,
            ),
        ])
        .child(sheen)
}
