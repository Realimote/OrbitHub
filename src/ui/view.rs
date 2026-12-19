//! Ring and search preview. Only explicit selection dispatches a launch.
use super::orbit::{capsule, glyph, surface, tint, track};
use crate::{
    activation::Page,
    labels::{self, label},
    launch::{self, Request},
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
    liquid_glass: bool,
    pointer: Option<Point<Pixels>>,
    children: Children,
    shown: Option<std::sync::Arc<data_logic::config::Config>>,
    launching: bool,
    system_motion: bool,
    session: u64,
    opened: Instant,
    changed: Instant,
    frame: Instant,
    pills: [ring::Pill; 6],
    search_transition: ring::SearchTransition,
    settings_transition: ring::SettingsTransition,
    // Keep the outgoing satellite highlight independent of the next subring.
    settings_selection: usize,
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
            liquid_glass: std::env::args_os().nth(1).as_deref() == Some("--liquid-glass".as_ref()),
            pointer: None,
            children: Children::default(),
            shown: None,
            launching: false,
            system_motion: false,
            session: 0,
            opened: Instant::now(),
            changed: Instant::now(),
            frame: Instant::now(),
            pills: Default::default(),
            search_transition: Default::default(),
            settings_transition: Default::default(),
            settings_selection: 0,
        }
    }

    pub fn set_page(&mut self, page: Page, _: &str, session: u64, _: u64, system_motion: bool) {
        self.page = page;
        self.hot = None;
        self.pointer = None;
        self.shown = None;
        self.children = Children::default();
        self.system_motion = system_motion;
        self.changed = Instant::now();
        // Search and subrings stop requesting frames when idle.
        self.frame = self.changed;
        if self.session != session {
            self.session = session;
            self.launching = false;
            // Direct Win+S should never flash the ring.
            self.search_transition.advance(page == Page::Search, 1.);
            self.settings_transition = Default::default();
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

    fn enter(&mut self, index: usize, cx: &mut Context<Self>) {
        let request = match self.page {
            Page::Ring | Page::Search => {
                self.send(Command::Navigate(Some(CategoryId::ALL[index])));
                return;
            }
            Page::Children(CategoryId::Settings) if index == 1 => {
                self.send(Command::Settings);
                return;
            }
            Page::Children(CategoryId::Settings) => Request::WindowsSettings,
            Page::Children(category) => {
                let Some(shown) = self.shown.clone() else {
                    return;
                };
                let Some(id) = shown
                    .categories
                    .iter()
                    .find(|c| c.id == category)
                    .and_then(|c| c.items.iter().filter(launch::visible).nth(index))
                    .and_then(|item| item.id())
                    .map(str::to_owned)
                else {
                    return;
                };
                Request::Saved {
                    shown,
                    category,
                    id,
                }
            }
        };
        if self.launching {
            return;
        }
        self.launching = true;
        let session = self.session;
        let page = self.page;
        cx.spawn(async move |view, cx| {
            let result = runtime::launch(request).await;
            let _ = view.update(cx, |this, _| {
                if !matches!(
                    result,
                    Ok(launch::Opened::Normal) | Err(launch::Failure::Cancelled)
                ) {
                    this.send(Command::Notice("app", launch::feedback(&result)));
                }
                if session == this.session {
                    this.launching = false;
                    if result.is_ok() && this.page == page {
                        this.send(Command::Close {
                            restore_focus: false,
                            reason: "launched",
                        });
                    }
                }
            });
        })
        .detach();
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
                        self.enter(i, cx)
                    }
                }
                Page::Children(_) => self.enter(self.children.selected, cx),
                Page::Search => (),
            },
            "1" | "2" | "3" | "4" | "5" | "6" if self.page == Page::Ring => {
                self.enter((k.key.as_bytes()[0] - b'1') as usize, cx)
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
        let body = if self.liquid_glass {
            super::glass::capsule(c, light)
        } else {
            capsule(c, light)
        };
        body.px(px(8.))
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
        let items: Vec<_> = category.items.iter().filter(launch::visible).collect();
        if items.is_empty() {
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
        if self.children.selected >= items.len()
            || self.children.offset >= items.len()
            || (items.len() <= ring::LIMIT && self.children.offset > 0)
        {
            self.children = Children::default();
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
        for (slot, (i, x, y)) in self.children.slots(parent, items.len()).enumerate() {
            let selected = i == self.children.selected;
            let appear = ((elapsed - slot as f32 * ring::CHILD_STAGGER) / 0.14).clamp(0., 1.);
            let button = self
                .child_button(c, i, selected, (x, y), appear > 0., cx)
                .opacity(appear)
                .child((i + 1).to_string())
                .when(launch::admin(items[i]), |button| {
                    button.child(
                        surface(c, true)
                            .absolute()
                            .top(px(-6.))
                            .right(px(-6.))
                            .size(px(22.))
                            .justify_center()
                            .child(glyph(9, c.accent)),
                    )
                });
            root = root.child(button);
        }
        let elevated = launch::admin(items[self.children.selected]);
        root.child(Self::caption(
            c,
            items[self.children.selected].name().unwrap_or_default(),
            elevated,
        ))
    }

    fn satellites(
        &self,
        mut root: Div,
        c: Palette,
        orbit: ring::SettingsOrbit,
        cx: &mut Context<Self>,
    ) -> Div {
        let active = self.page == Page::Children(CategoryId::Settings);
        let selected = self.settings_selection;
        root = root.child(super::orbit::settings_arc(c, orbit));
        for (i, appear) in orbit.progress.into_iter().enumerate() {
            if appear > 0. {
                let center = orbit.point(i as f32);
                let button = self
                    .child_button(c, i, i == selected, center, active, cx)
                    .opacity(appear)
                    .child(glyph(if i == 0 { 2 } else { 5 }, c.accent));
                root = root.child(button);
            }
        }
        if active || !matches!(self.page, Page::Children(_)) {
            let name = ring::settings_names()[selected];
            root = root.child(Self::caption(c, name, false).opacity(orbit.progress[0]));
        }
        root
    }

    fn child_button(
        &self,
        c: Palette,
        i: usize,
        selected: bool,
        (x, y): (f32, f32),
        interactive: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let r = if selected { ring::SELECTED_RADIUS } else { 18. };
        let button = surface(c, selected)
            .absolute()
            .left(px(x - r))
            .top(px(y - r))
            .size(px(2. * r))
            .justify_center()
            .text_color(rgb(c.ink))
            .text_sm();
        if !interactive {
            return button;
        }
        button
            .cursor_pointer()
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                if this.pointer != Some(e.position) {
                    this.pointer = Some(e.position);
                    this.children.selected = i;

                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.enter(i, cx);
                    cx.notify();
                }),
            )
    }

    fn caption(c: Palette, name: &str, elevated: bool) -> Div {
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
            .child(div().min_w_0().truncate().child(name.to_owned()))
            .when(elevated, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_color(rgb(c.accent))
                        .child(label("adminBadge")),
                )
            })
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
                                    this.enter(i, cx);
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
        let settings = self.page == Page::Children(CategoryId::Settings);
        let satellites = self.settings_transition.advance(settings, dt);
        if settings {
            self.settings_selection = self.children.selected;
        }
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
        if let Some(i) = parent.filter(|_| !settings) {
            self.shown = Some(snapshot.config.clone());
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
            if category.id == CategoryId::Settings && satellites[0] > 0. {
                let orbit = ring::SettingsOrbit {
                    center: centers[i],
                    progress: satellites,
                };
                layer = self.satellites(layer, c, orbit, cx);
            }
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
            if settings && category.id == CategoryId::Settings {
                // Satellites start behind the pill. Hover only the exposed parts.
                pill = pill.on_mouse_move(|_, _, cx| cx.stop_propagation());
            } else if self.page == Page::Ring {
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
