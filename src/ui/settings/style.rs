//! Shared controls for the preferences, shortcut and hotkey pages.
use super::{glyph, tint, Palette};
use crate::{labels::label, theme};
use gpui::{div, prelude::*, px, rgb, Div, FontWeight, Stateful};

fn control(key: impl Into<gpui::ElementId>, c: Palette) -> Stateful<Div> {
    div()
        .id(key)
        .tab_index(0)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(32.))
        .px(px(12.))
        .rounded(px(theme::CONTROL_RADIUS))
        .cursor_pointer()
        .border_1()
        .focus(move |s| s.border_2().border_color(rgb(c.ink)))
}

pub(super) fn button(key: impl Into<gpui::ElementId>, selected: bool, c: Palette) -> Stateful<Div> {
    control(key, c)
        .border_color(rgb(if selected { c.accent } else { c.line }))
        .bg(tint(
            c.surface,
            if selected { c.accent } else { c.ink },
            if selected {
                0.09
            } else if c.dark {
                0.05
            } else {
                0.
            },
        ))
        .text_color(rgb(c.ink))
        .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
        .hover(move |s| s.bg(tint(c.surface, c.ink, if c.dark { 0.09 } else { 0.04 })))
        .active(move |s| s.bg(tint(c.surface, c.ink, 0.12)))
}

pub(super) fn primary(key: &'static str, c: Palette) -> Stateful<Div> {
    control(key, c)
        .bg(rgb(c.accent))
        .border_color(rgb(c.accent))
        .text_color(rgb(c.surface))
        .hover(move |s| s.bg(tint(c.accent, c.surface, 0.08)))
        .active(move |s| s.bg(tint(c.accent, c.surface, 0.17)))
}

pub(super) fn toggle(key: &'static str, on: bool, c: Palette) -> Stateful<Div> {
    control(key, c)
        .h(px(40.))
        .px_2()
        .justify_between()
        .border_color(rgb(c.surface))
        .hover(move |s| s.bg(tint(c.surface, c.ink, 0.04)))
        .child(label(key))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_color(rgb(c.muted))
                        .child(label(if on { "on" } else { "off" })),
                )
                .child(switch(c, on)),
        )
}

pub(super) fn panel_card(c: Palette) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(px(theme::CARD_RADIUS))
        .bg(rgb(c.surface))
        .border_1()
        .border_color(tint(c.line, c.surface, 0.38))
}

pub(super) fn card(c: Palette, title: &'static str) -> Div {
    panel_card(c).child(div().font_weight(FontWeight::SEMIBOLD).child(label(title)))
}

pub(super) fn tile(c: Palette, icon: usize) -> Div {
    div()
        .flex_none()
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .child(glyph(icon, c.ink))
}

pub(super) fn keycap(c: Palette, key: String) -> Div {
    div()
        .flex_none()
        .px_2()
        .py_1()
        .rounded_md()
        .bg(rgb(c.background))
        .border_1()
        .border_color(rgb(c.line))
        .text_xs()
        .text_color(rgb(c.muted))
        .child(key)
}

fn switch(c: Palette, on: bool) -> Div {
    div()
        .flex_none()
        .w(px(40.))
        .h(px(20.))
        .rounded_full()
        .border_1()
        .border_color(rgb(if on { c.accent } else { c.muted }))
        .p(px(3.))
        .flex()
        .items_center()
        .when(on, |d| d.justify_end())
        .bg(rgb(if on { c.accent } else { c.surface }))
        .child(
            div()
                .size(px(12.))
                .rounded_full()
                .bg(rgb(if on { c.surface } else { c.muted })),
        )
}

pub(super) fn nav(
    key: &'static str,
    icon: usize,
    selected: bool,
    weight: f32,
    c: Palette,
) -> Stateful<Div> {
    let fill = tint(
        c.background,
        c.ink,
        if c.dark { 0.075 } else { 0.052 } * weight,
    );
    control(key, c)
        .h(px(38.))
        .px(px(1.))
        .gap(px(10.))
        .justify_start()
        .bg(fill)
        .border_color(fill)
        .hover(move |s| s.bg(tint(c.background, c.ink, if c.dark { 0.10 } else { 0.07 })))
        .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
        .child(
            div()
                .w(px(3.))
                .h(px(6. + 12. * weight))
                .rounded_full()
                .bg(rgb(c.accent))
                .opacity(weight),
        )
        .child(glyph(icon, c.ink))
        .child(label(key))
}

pub(super) fn brand(c: Palette) -> Div {
    use std::sync::{Arc, LazyLock};
    static MARKS: LazyLock<[Arc<gpui::Image>; 2]> = LazyLock::new(|| {
        [
            include_bytes!("../assets/light.png").as_slice(),
            include_bytes!("../assets/dark.png").as_slice(),
        ]
        .map(|data| {
            Arc::new(gpui::Image::from_bytes(
                gpui::ImageFormat::Png,
                data.to_vec(),
            ))
        })
    });
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .px_3()
        .py_4()
        .child(
            gpui::img(MARKS[c.dark as usize].clone())
                .size(px(34.))
                .flex_none(),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .whitespace_nowrap()
                .child(
                    div()
                        .text_size(px(15.))
                        .line_height(px(19.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label("brandName")),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(rgb(c.muted))
                        .child(label("brandSubtitle")),
                ),
        )
}
