//! Shared controls for the preferences, shortcut and hotkey pages.
use super::{glyph, tint, Palette};
use crate::{labels::label, theme};
use gpui::{
    div, linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba, BoxShadow, Div,
    FontWeight, Stateful,
};

pub(super) fn button(key: impl Into<gpui::ElementId>, selected: bool, c: Palette) -> Stateful<Div> {
    div()
        .id(key)
        .tab_index(0)
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(34.))
        .flex_none()
        .px(px(11.))
        .rounded(px(theme::CONTROL_RADIUS))
        .cursor_pointer()
        .border_1()
        .border_color(rgb(if selected { c.accent } else { c.line }))
        .bg(tint(c.surface, c.accent, if selected { 0.12 } else { 0. }))
        .text_color(rgb(if selected { c.accent } else { c.ink }))
        .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
        .hover(move |s| {
            s.bg(tint(c.surface, c.accent, 0.17))
                .border_color(rgb(c.accent))
        })
        .focus(move |s| s.border_2().border_color(rgb(c.ink)))
}

pub(super) fn primary(key: &'static str, c: Palette) -> Stateful<Div> {
    button(key, true, c)
        .bg(rgb(c.accent))
        .text_color(rgb(c.surface))
        .hover(move |s| s.bg(tint(c.accent, c.ink, 0.14)))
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
        .shadow(vec![BoxShadow {
            color: rgba((c.shadow << 8) | if c.dark { 0x24 } else { 0x0b }).into(),
            offset: point(px(0.), px(3.)),
            blur_radius: px(9.),
            spread_radius: px(0.),
        }])
}

pub(super) fn card(c: Palette, title: &'static str) -> Div {
    panel_card(c).child(div().font_weight(FontWeight::SEMIBOLD).child(label(title)))
}

pub(super) fn tile(c: Palette, icon: usize) -> Div {
    div()
        .flex_none()
        .size(px(34.))
        .rounded(px(theme::CONTROL_RADIUS))
        .bg(tint(c.surface, c.accent, 0.10))
        .flex()
        .items_center()
        .justify_center()
        .child(glyph(icon, c.accent))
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

pub(super) fn switch(c: Palette, on: bool) -> Div {
    div()
        .w(px(34.))
        .h(px(20.))
        .rounded_full()
        .p(px(3.))
        .flex()
        .items_center()
        .when(on, |d| d.justify_end())
        .bg(rgb(if on { c.accent } else { c.muted }))
        .child(div().size(px(14.)).rounded_full().bg(rgb(c.surface)))
}

pub(super) fn nav(key: &'static str, icon: usize, selected: bool, c: Palette) -> Stateful<Div> {
    let fill = tint(c.surface, c.accent, if selected { 0.13 } else { 0. });
    let ink = if selected { c.accent } else { c.muted };
    button(key, selected, c)
        .h(px(40.))
        .px_2()
        .gap_2()
        .justify_start()
        .bg(fill)
        .border_color(fill)
        .child(
            div()
                .w(px(3.))
                .h(px(18.))
                .rounded_full()
                .bg(rgb(c.accent))
                .opacity(if selected { 1. } else { 0. }),
        )
        .child(glyph(icon, ink))
        .child(label(key))
}

pub(super) fn brand(c: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .px_1()
        .py_3()
        .child(
            div()
                .size(px(34.))
                .rounded(px(theme::CONTROL_RADIUS))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .bg(linear_gradient(
                    145.,
                    linear_color_stop(tint(c.accent, c.ink, 0.22), 0.),
                    linear_color_stop(rgb(c.accent), 1.),
                ))
                .child(glyph(8, c.surface)),
        )
        .child(
            div()
                .text_size(px(15.))
                .font_weight(FontWeight::BOLD)
                .child(label("app")),
        )
}
