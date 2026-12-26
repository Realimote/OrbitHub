//! Minimal GPUI view for the A-007 spike: a six-capsule ring placeholder.
//!
//! The view only proves that GPUI can render the launcher's shape in a
//! transparent, ring-sized window; it is deliberately not the app's ring
//! (no hover, no child rings, no search — those stay behind Phase 1b/2 gates).
//!
//! **Rendering is implemented, pending real-Windows verification** (A-004).

use flume::Sender;
use gpui::{
    div, prelude::*, px, rgb, rgba, Context, FocusHandle, KeyDownEvent, MouseButton, Render, Window,
};

use crate::activation::Page;
use crate::layout::{self, CAPSULE_DIAMETER_LOGICAL, RING_DIAMETER_LOGICAL, RING_RADIUS_RATIO};
use crate::platform::command::Command;

/// Fixed capsule order for the v0.1 ring (`docs/UX.md`).
pub const CAPSULE_LABELS: [&str; 6] = [
    "Files",
    "Websites",
    "Applications",
    "Terminal",
    "Search",
    "Settings",
];

/// The launcher ring placeholder.
pub struct RingView {
    focus_handle: FocusHandle,
    commands: Sender<Command>,
    status: String,
    hint: &'static str,
    streak: String,
}

impl RingView {
    pub fn drag_image(&self, _: usize, _: &Window, _: &mut Context<Self>) -> gpui::Div {
        div()
    }
    pub fn drag_failed(&mut self, _: &mut Context<Self>) {}
    pub fn clear_search(&mut self, _: &mut Context<Self>) {}
    /// Build the view; `commands` is the channel back to the launcher controller.
    pub fn new(cx: &mut Context<Self>, window: &mut Window, commands: Sender<Command>) -> Self {
        cx.observe_window_activation(window, |view, window, _| {
            if !window.is_window_active() {
                let _ = view.commands.try_send(Command::Deactivated);
            }
        })
        .detach();
        Self {
            focus_handle: cx.focus_handle(),
            commands,
            status: String::new(),
            hint: "",
            streak: String::new(),
        }
    }

    pub fn set_page(&mut self, page: Page, source: &str, id: u64, streak: u64, _: bool) {
        self.streak = if streak == 0 {
            String::new()
        } else {
            format!("Streak  {streak} / 100")
        };
        self.status = format!("{page:?}  ·  {source}  #{id}");
        self.hint = match page {
            Page::Ring => "Esc / click to close",
            Page::Search | Page::Children(_) => "Esc / Win to return to Ring",
        };
    }

    /// The diagnostic window measures immediate native hide without product animation.
    pub fn begin_close(&mut self) -> Option<std::time::Duration> {
        None
    }

    /// Focus handle the window must focus so keyboard events reach the view.
    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }
}

impl Render for RingView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let centers = layout::capsule_centers(RING_DIAMETER_LOGICAL, RING_RADIUS_RATIO);

        let close = self.commands.clone();
        let escape = self.commands.clone();
        let capsule_radius = CAPSULE_DIAMETER_LOGICAL / 2.0;

        let mut ring = div()
            .relative()
            .size(px(RING_DIAMETER_LOGICAL))
            .track_focus(&self.focus_handle)
            .on_mouse_down(MouseButton::Left, move |_event, _window, _cx| {
                // Inside the window (including the transparent gutter) swallows
                // and closes (criterion 3, T-004/U-010).
                let _ = close.send(Command::Close {
                    restore_focus: true,
                    reason: "inside click",
                });
            })
            .on_key_down(move |event: &KeyDownEvent, _window, _cx| {
                if event.keystroke.key == "escape" {
                    let _ = escape.try_send(Command::Navigate(None));
                }
            });

        // Translucent disc: shows whether the transparent window background
        // actually blends with the desktop underneath.
        ring = ring.child(
            div()
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .size(px(RING_DIAMETER_LOGICAL))
                .rounded_full()
                .bg(rgba(0x0B10_17E6))
                .border_1()
                .border_color(rgba(0x3A4B_5AFF)),
        );

        for (index, (x, y)) in centers.iter().enumerate() {
            ring = ring.child(
                div()
                    .absolute()
                    .left(px(x - capsule_radius))
                    .top(px(y - capsule_radius))
                    .size(px(CAPSULE_DIAMETER_LOGICAL))
                    .rounded_full()
                    .bg(rgb(0x0018_242E))
                    .border_1()
                    .border_color(rgb(0x0000_E5FF))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(rgb(0x00E6_EDF3))
                    .child(CAPSULE_LABELS[index]),
            );
        }

        ring.child(
            div()
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .size(px(RING_DIAMETER_LOGICAL))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(rgb(0x008B_98A6))
                .child(self.status.clone())
                .child(self.streak.clone())
                .child(self.hint),
        )
    }
}
