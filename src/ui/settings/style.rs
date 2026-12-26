//! Shared controls for the preferences, shortcut and hotkey pages.
use super::{glyph, Palette, Tool};
use crate::{editor::PanelMap, ui::input::Input};
use crate::{labels::label, theme};
use gpui::{div, prelude::*, px, rgb, App, Div, ElementId, FocusHandle, FontWeight, Stateful};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// Buttons keep the same focus handle across preference saves and re-renders.
/// The GPUI tab order is the order of the rendered controls, including inputs.
pub(super) struct Blocks {
    pub navigation: Rc<RefCell<PanelMap<FocusHandle>>>,
    handles: RefCell<HashMap<ElementId, FocusHandle>>,
    pub focused: Option<FocusHandle>,
    pub pending: bool,
}

impl Blocks {
    pub(super) fn new() -> Self {
        Self {
            navigation: Rc::new(RefCell::new(PanelMap::new(Tool::Language))),
            handles: Default::default(),
            focused: None,
            pending: false,
        }
    }

    pub(super) fn input(&self, field: &gpui::Entity<Input>, cx: &App) -> Div {
        let focus = field.read(cx).focus.clone();
        let navigation = self.navigation.clone();
        div()
            .flex_none()
            .child(field.clone())
            .on_children_prepainted(move |children, w, _| {
                if let Some(bounds) = children.first() {
                    let center = bounds.center();
                    navigation.borrow_mut().add(
                        focus.clone(),
                        center.x.into(),
                        center.y.into(),
                        focus.is_focused(w),
                    );
                }
            })
    }

    pub(super) fn active(&self, key: impl Into<ElementId>) -> bool {
        self.focused
            .as_ref()
            .is_some_and(|focus| self.handles.borrow().get(&key.into()) == Some(focus))
    }

    pub(super) fn handle(&self, key: impl Into<ElementId>, cx: &App) -> FocusHandle {
        self.handles
            .borrow_mut()
            .entry(key.into())
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    fn control(
        &self,
        key: impl Into<ElementId>,
        enabled: bool,
        c: Palette,
        cx: &App,
    ) -> Stateful<Div> {
        let key = key.into();
        // While an asynchronous save disables a row, keep its existing focus
        // attached but remove the control from keyboard traversal.
        let navigation = self.navigation.clone();
        let retain = self.pending && self.active(key.clone());
        let focus = self.handle(key.clone(), cx).tab_stop(enabled);
        div()
            .when(enabled || retain, |d| d.track_focus(&focus))
            .when(enabled, |d| d.cursor_pointer())
            .when(!enabled, |d| d.opacity(0.4))
            .on_children_prepainted(move |children, window, _| {
                if let Some(bounds) = children.into_iter().reduce(|a, b| a.union(&b)) {
                    let focused = focus.is_focused(window);
                    if enabled {
                        let center = bounds.center();
                        navigation.borrow_mut().add(
                            focus.clone(),
                            center.x.into(),
                            center.y.into(),
                            focused,
                        );
                    }
                    if focused {
                        window.request_autoscroll(bounds.dilate(px(12.)));
                    }
                }
            })
            .id(key)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap_2()
            .h(px(32.))
            .px(px(10.))
            .rounded(px(theme::CONTROL_RADIUS))
            .border_2()
            .border_color(gpui::transparent_black())
            .text_color(rgb(c.ink))
            .when(enabled, |d| d.hover(move |s| s.text_color(rgb(c.accent))))
            .focus(move |s| s.border_color(rgb(c.ink)))
    }

    pub(super) fn action(
        &self,
        key: impl Into<ElementId>,
        enabled: bool,
        c: Palette,
        cx: &App,
    ) -> Stateful<Div> {
        self.control(key, enabled, c, cx)
    }

    pub(super) fn button(
        &self,
        key: impl Into<ElementId>,
        selected: bool,
        c: Palette,
        cx: &App,
    ) -> Stateful<Div> {
        self.choice(key, selected, true, c, cx)
    }

    pub(super) fn choice(
        &self,
        key: impl Into<ElementId>,
        selected: bool,
        enabled: bool,
        c: Palette,
        cx: &App,
    ) -> Stateful<Div> {
        self.control(key, enabled, c, cx).when(selected, |d| {
            d.text_color(rgb(c.accent))
                .font_weight(FontWeight::SEMIBOLD)
                .underline()
        })
    }

    pub(super) fn primary(&self, key: &'static str, c: Palette, cx: &App) -> Stateful<Div> {
        self.control(key, true, c, cx)
            .text_color(rgb(c.accent))
            .font_weight(FontWeight::SEMIBOLD)
    }

    pub(super) fn toggle(
        &self,
        key: &'static str,
        on: bool,
        enabled: bool,
        c: Palette,
        cx: &App,
    ) -> Stateful<Div> {
        self.control(key, enabled, c, cx)
            .h(px(40.))
            .px_2()
            .justify_between()
            .child(label(key))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().text_color(rgb(c.muted)).child(label(if on {
                        "on"
                    } else {
                        "off"
                    })))
                    .child(switch(c, on)),
            )
    }
}

pub(super) fn panel_card(c: Palette) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap_2()
        .py_2()
        .border_t_1()
        .border_color(rgb(c.line))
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
