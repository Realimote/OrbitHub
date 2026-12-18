//! Static Phase 2 shell. Capsule actions and search input follow in Phase 3.
use crate::{
    activation::Page,
    labels,
    layout::{self, CAPSULE_DIAMETER_LOGICAL as H, RING_DIAMETER_LOGICAL as D, RING_RADIUS_RATIO},
    platform::command::Command,
    runtime,
};
use gpui::{
    div, prelude::*, px, rgb, rgba, Context, FocusHandle, KeyDownEvent, MouseButton, Window,
};

pub struct RingView {
    focus: FocusHandle,
    commands: flume::Sender<Command>,
    page: Page,
}
impl RingView {
    pub fn new(
        cx: &mut Context<Self>,
        window: &mut Window,
        commands: flume::Sender<Command>,
    ) -> Self {
        cx.observe_window_activation(window, |this, win, _| {
            if !win.is_window_active() {
                let _ = this.commands.try_send(Command::Deactivated);
            }
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
            commands,
            page: Page::Ring,
        }
    }
    pub fn set_page(&mut self, page: Page, _: &str, _: u64, _: u64) {
        self.page = page;
    }
    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }
}

impl Render for RingView {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let colors = super::colors(window);
        let close = self.commands.clone();
        let escape = self.commands.clone();
        let mut root = div()
            .relative()
            .size(px(D))
            .track_focus(&self.focus)
            .on_mouse_down(MouseButton::Left, move |_, _, _| {
                let _ = close.try_send(Command::Close {
                    restore_focus: true,
                    reason: "inside click",
                });
            })
            .on_key_down(move |event: &KeyDownEvent, _, _| {
                if event.keystroke.key == "escape" {
                    let _ = escape.try_send(Command::Escape);
                }
            });
        if self.page == Page::Search {
            return root.flex().items_center().justify_center().child(
                div()
                    .rounded_full()
                    .px_6()
                    .py_4()
                    .bg(rgb(colors.surface))
                    .text_color(rgb(colors.ink))
                    .border_1()
                    .border_color(rgb(colors.accent))
                    .child(labels::label("searchPreview")),
            );
        }
        let radius = D * RING_RADIUS_RATIO;
        root = root.child(
            div()
                .absolute()
                .left(px(D / 2. - radius))
                .top(px(D / 2. - radius))
                .size(px(2. * radius))
                .rounded_full()
                .border_1()
                .border_color(rgb(colors.accent))
                .bg(rgba((colors.background << 8) | 0xda)),
        );
        let centers = layout::capsule_centers(D, RING_RADIUS_RATIO);
        for (i, (c, (x, y))) in runtime::snapshot()
            .config
            .categories
            .iter()
            .zip(centers)
            .enumerate()
        {
            root = root.child(
                div()
                    .absolute()
                    .left(px(x - 80.))
                    .top(px(y - H / 2.))
                    .w(px(160.))
                    .h(px(H))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .rounded_full()
                    .bg(rgb(colors.surface))
                    .border_1()
                    .border_color(rgb(colors.line))
                    .hover(|style| style.border_color(rgb(colors.accent)))
                    .child(
                        div()
                            .text_color(rgb(colors.accent))
                            .text_sm()
                            .child((i + 1).to_string()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .text_color(rgb(colors.ink))
                            .child(labels::category(c).to_owned()),
                    ),
            );
        }
        root
    }
}
