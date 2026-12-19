//! Phase 3A ring. Only the Orbit Hub settings leaf launches in this preview.
use super::orbit::{capsule, glyph, surface, tint, track};
use crate::{
    activation::Page,
    labels::{self, label},
    platform::command::Command,
    ring::{self, Children, MID, RADIUS},
    runtime,
    theme::Palette,
};
use data_logic::config::{Category, CategoryId, ReducedMotion};
use gpui::{
    div, prelude::*, px, rgb, Context, Div, FocusHandle, FontWeight, KeyDownEvent, MouseButton,
    MouseMoveEvent, Pixels, Point, Window,
};
use std::{f32::consts::TAU, time::Instant};

pub struct RingView {
    focus: FocusHandle,
    commands: flume::Sender<Command>,
    page: Page,
    hot: Option<usize>,
    pointer: Option<Point<Pixels>>,
    children: Children,
    preview: bool,
    system_motion: bool,
    session: u64,
    opened: Instant,
    changed: Instant,
    frame: Instant,
    pills: [ring::Pill; 6],
    search_transition: ring::SearchTransition,
}

impl RingView {
    pub fn new(
        cx: &mut Context<Self>,
        window: &mut Window,
        commands: flume::Sender<Command>,
    ) -> Self {
        cx.observe_window_activation(window, |this, win, _| {
            if !win.is_window_active() {
                this.send(Command::Deactivated);
            }
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
            commands,
            page: Page::Ring,
            hot: None,
            pointer: None,
            children: Children::default(),
            preview: false,
            system_motion: false,
            session: 0,
            opened: Instant::now(),
            changed: Instant::now(),
            frame: Instant::now(),
            pills: Default::default(),
            search_transition: Default::default(),
        }
    }

    pub fn set_page(&mut self, page: Page, _: &str, session: u64, _: u64, system_motion: bool) {
        self.page = page;
        self.hot = None;
        self.pointer = None;
        self.preview = false;
        self.children = Children::default();
        self.system_motion = system_motion;
        self.changed = Instant::now();
        // Search and subrings stop requesting frames when idle.
        self.frame = self.changed;
        if self.session != session {
            self.session = session;
            // Direct Win+S should never flash the ring.
            self.search_transition.advance(page == Page::Search, 1.);
            self.opened = self.changed;
            self.pills = Default::default();
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    fn send(&self, cmd: Command) {
        let _ = self.commands.try_send(cmd);
    }

    fn enter(&mut self, index: usize) {
        match self.page {
            Page::Ring | Page::Search => self.send(Command::Navigate(Some(CategoryId::ALL[index]))),
            Page::Children(CategoryId::Settings) if index == 1 => self.send(Command::Settings),
            Page::Children(_) => {
                self.children.selected = index;
                self.preview = true;
            }
        }
    }

    fn advance(&mut self, forward: bool, wheel: bool) {
        match self.page {
            Page::Ring if !wheel => self.hot = ring::step(self.hot, 6, forward),
            Page::Children(id) => {
                let snapshot = runtime::snapshot();
                if let Some(c) = snapshot.config.categories.iter().find(|c| c.id == id) {
                    let count = ring::entries(c).len();
                    if !wheel || count > ring::LIMIT {
                        self.children.advance(count, forward, wheel);
                        self.preview = false;
                    }
                }
            }
            _ => (),
        }
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform || k.modifiers.shift {
            return;
        }
        match k.key.as_str() {
            "left" | "up" => self.advance(false, false),
            "right" | "down" => self.advance(true, false),
            _ if event.is_held => return,
            "escape" | "backspace" => self.send(Command::Navigate(None)),
            "enter" => match self.page {
                Page::Ring => {
                    if let Some(i) = self.hot {
                        self.enter(i)
                    }
                }
                Page::Children(_) => self.enter(self.children.selected),
                Page::Search => (),
            },
            "1" | "2" | "3" | "4" | "5" | "6" if self.page == Page::Ring => {
                self.enter((k.key.as_bytes()[0] - b'1') as usize)
            }
            _ => return,
        }
        cx.notify();
    }

    fn pill(&self, c: Palette, category: &Category, i: usize, light: f32) -> Div {
        let expansion = self.pills[i].expansion;
        let hint = [
            "hintFiles",
            "hintWebsites",
            "hintApplications",
            "hintTerminal",
            "hintSearch",
            "hintSettings",
        ][i];
        let icon = super::orbit::category_icon(category, i);
        let mut text = div().flex_1().min_w_0().flex().flex_col().child(
            div()
                .truncate()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(c.ink))
                .child(labels::category(category).to_owned()),
        );
        if expansion > 0. {
            text = text.child(
                div()
                    .truncate()
                    .text_size(px(11.))
                    .line_height(px(16.))
                    .h(px(16. * expansion))
                    .overflow_hidden()
                    .opacity(expansion)
                    .text_color(rgb(c.muted))
                    .child(label(hint)),
            );
        }
        capsule(c, light)
            .px(px(8.))
            .gap(px(6.))
            .when(self.page != Page::Search, |d| d.cursor_pointer())
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.))
                    .rounded_full()
                    .bg(tint(c.surface, c.accent, 0.12 + 0.88 * light))
                    .child(glyph(icon, if light > 0.64 { c.surface } else { c.ink })),
            )
            .child(text)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(17.))
                    .rounded_full()
                    .bg(rgb(c.background))
                    .border_1()
                    .border_color(tint(c.line, c.accent, light))
                    .text_color(tint(c.muted, c.accent, light))
                    .text_size(px(11.))
                    .child((i + 1).to_string()),
            )
    }

    fn subring(
        &mut self,
        mut root: Div,
        c: Palette,
        parent: usize,
        category: &Category,
        elapsed: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let names = ring::entries(category);
        if names.is_empty() {
            return root.child(
                surface(c, false)
                    .absolute()
                    .left(px(MID - 95.))
                    .top(px(MID - 29.))
                    .w(px(190.))
                    .h(px(58.))
                    .flex_col()
                    .justify_center()
                    .text_color(rgb(c.ink))
                    .text_sm()
                    .child(label("emptyTitle"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(c.muted))
                            .child(label("emptyDetails")),
                    ),
            );
        }
        if self.children.selected >= names.len()
            || self.children.offset >= names.len()
            || (names.len() <= ring::LIMIT && self.children.offset > 0)
        {
            self.children = Children::default();
            self.preview = false;
        }
        root = root.child(
            div()
                .absolute()
                .left(px(MID - ring::INNER))
                .top(px(MID - ring::INNER))
                .size(px(2. * ring::INNER))
                .rounded_full()
                .border_1()
                .border_color(rgb(c.line)),
        );
        for (slot, (i, x, y)) in self.children.slots(parent, names.len()).enumerate() {
            let selected = i == self.children.selected;
            let r = if selected { 21. } else { 18. };
            let appear = ((elapsed - slot as f32 * 0.02) / 0.14).clamp(0., 1.);
            let mut button = surface(c, selected)
                .absolute()
                .left(px(x - r))
                .top(px(y - r))
                .size(px(2. * r))
                .opacity(appear)
                .cursor_pointer()
                .justify_center()
                .text_color(rgb(c.ink))
                .text_sm()
                .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                    if this.pointer != Some(e.position) {
                        this.pointer = Some(e.position);
                        this.children.selected = i;
                        this.preview = false;
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.enter(i);
                        cx.notify();
                    }),
                );
            if category.id == CategoryId::Settings {
                button = button.child(glyph(if i == 0 { 2 } else { 5 }, c.accent));
            } else {
                button = button.child((i + 1).to_string());
            }
            root = root.child(button);
        }
        let name = names[self.children.selected];
        let caption = if self.preview {
            label("leafPreview")
        } else {
            name
        };
        root.child(
            surface(c, false)
                .absolute()
                .left(px(MID - 147.))
                .top(px(445.))
                .w(px(294.))
                .h(px(30.))
                .justify_center()
                .px_3()
                .text_color(rgb(c.ink))
                .text_sm()
                .child(div().truncate().child(caption.to_owned())),
        )
    }

    fn search(
        &self,
        c: Palette,
        cx: &mut Context<Self>,
        progress: f32,
        categories: &[Category],
    ) -> Div {
        let width = 248. + 116. * progress;
        let mut chips = div().flex().gap(px(8.));
        for (i, category) in categories.iter().enumerate() {
            chips = chips.child(
                surface(c, i == 4)
                    .size(px(38.))
                    .justify_center()
                    .when(self.page == Page::Search, |d| {
                        d.cursor_pointer()
                            .hover(|d| d.border_color(rgb(c.accent)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.enter(i);
                                }),
                            )
                    })
                    .child(glyph(
                        super::orbit::category_icon(category, i),
                        if i == 4 { c.accent } else { c.ink },
                    )),
            );
        }
        div()
            .absolute()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                surface(c, true)
                    .w(px(width))
                    .h(px(54.))
                    .px_4()
                    .gap_3()
                    .text_color(rgb(c.ink))
                    .child(glyph(4, c.accent))
                    .child(label("searchTitle"))
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(c.muted))
                            .child(label("backHint")),
                    ),
            )
            .child(chips.opacity(progress))
    }
}

impl Render for RingView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = super::colors(window);
        let snapshot = runtime::snapshot();
        let motion = match snapshot.config.settings.theme.reduced_motion {
            ReducedMotion::Reduce => false,
            ReducedMotion::Allow => true,
            ReducedMotion::System => self.system_motion,
        };
        let now = Instant::now();
        let elapsed = if motion {
            (now - self.opened).as_secs_f32()
        } else {
            1.
        };
        let page_elapsed = if motion {
            (now - self.changed).as_secs_f32()
        } else {
            1.
        };
        let dt = if motion {
            (now - self.frame).as_secs_f32()
        } else {
            1.
        };
        self.frame = now;
        let progress = 1. - (1. - elapsed / 0.18).max(0.).powi(3);
        let searching = self.page == Page::Search;
        let mix = self.search_transition.advance(searching, dt);
        let animating = match self.page {
            Page::Ring => true,
            Page::Children(_) => page_elapsed < ring::RELEASE_SECONDS,
            Page::Search => mix < 1. || progress < 1.,
        };
        if motion && window.is_window_active() && animating {
            window.request_animation_frame();
        }
        let mut root = div()
            .relative()
            .size(px(MID * 2.))
            .track_focus(&self.focus)
            .opacity(0.55 + 0.45 * progress)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.send(Command::Close {
                        restore_focus: true,
                        reason: "inside click",
                    })
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, _| this.send(Command::Navigate(None))),
            )
            .on_scroll_wheel(cx.listener(|this, e: &gpui::ScrollWheelEvent, _, cx| {
                let y = e.delta.pixel_delta(px(20.)).y;
                if y != px(0.) {
                    this.advance(y < px(0.), true);
                    cx.notify();
                }
            }));
        if mix > 0. {
            root = root.child(
                self.search(c, cx, mix * progress, &snapshot.config.categories)
                    .opacity(mix),
            );
        }
        if mix == 1. {
            return root;
        }
        let mut layer = div().absolute().size_full().opacity(1. - mix);
        let radius = RADIUS * (0.92 + 0.08 * progress) * (1. - 0.19 * mix);
        let categories = &snapshot.config.categories;
        let parent = match self.page {
            Page::Children(id) => categories.iter().position(|c| c.id == id),
            _ => None,
        };
        let active = parent.or(self.hot);
        for (i, pill) in self.pills.iter_mut().enumerate() {
            pill.advance(active == Some(i), dt);
        }
        let sweep = (motion && parent.is_none()).then_some(ring::angle(0) + elapsed * TAU / 12.);
        let lights = std::array::from_fn(|i| self.pills[i].brightness(i, sweep));
        layer = layer.child(track(
            c,
            radius,
            lights,
            self.pills.map(|p| p.expansion),
            sweep,
            parent.is_some(),
        ));
        if let Some(i) = parent {
            layer = self.subring(layer, c, i, &categories[i], page_elapsed, cx);
        } else if self.page == Page::Ring {
            layer = layer.on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.pointer != Some(event.position) {
                    this.pointer = Some(event.position);
                    this.hot = ring::direction(event.position.x.into(), event.position.y.into());
                    cx.notify();
                }
            }));
        }
        let centers = crate::layout::capsule_centers(MID * 2., radius / (MID * 2.));
        for (i, category) in categories.iter().enumerate() {
            let (width, height) = ring::pill_size(i, self.pills[i].expansion);
            let (x, y) = centers[i];
            let mut pill = self
                .pill(c, category, i, lights[i])
                .absolute()
                .left(px(x - width / 2.))
                .top(px(y - height / 2.))
                .w(px(width))
                .h(px(height))
                .opacity(if parent.is_some() && parent != Some(i) {
                    0.46
                } else {
                    1.
                })
                .when(self.page != Page::Search, |d| {
                    d.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.send(Command::Navigate(Some(CategoryId::ALL[i])));
                        }),
                    )
                });
            if self.page == Page::Ring {
                pill =
                    pill.on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        cx.stop_propagation();
                        if this.pointer != Some(event.position) {
                            this.pointer = Some(event.position);
                            this.hot = Some(i);
                            cx.notify();
                        }
                    }));
            }
            layer = layer.child(pill);
        }
        root.child(layer)
    }
}
