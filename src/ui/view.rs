//! Ring and search. Only explicit selection dispatches a launch.
use super::orbit::{capsule, glyph, surface, tint, track, Slot};
use crate::{
    activation::Page,
    labels::{self, label},
    launch::{self, Request},
    lens::Control,
    platform::command::Command,
    ring::{self, Children, MID, RADIUS},
    runtime,
    theme::Palette,
};
use data_logic::config::{Category, CategoryId, Item, ReducedMotion};
use gpui::{
    div, prelude::*, px, rgb, Context, Div, FocusHandle, FontWeight, KeyDownEvent, MouseButton,
    MouseMoveEvent, Pixels, Point, Window,
};
use std::time::{Duration, Instant};

mod editing;
mod results;

struct Capsule<'a> {
    image: Option<gpui::AnyElement>,
    name: &'a str,
    hint: &'a str,
    icon: usize,
    index: usize,
}

impl<'a> Capsule<'a> {
    fn category(category: &'a Category, index: usize) -> Self {
        let hint = [
            "hintFiles",
            "hintWebsites",
            "hintApplications",
            "hintTerminal",
            "hintSearch",
            "hintSettings",
        ][category.id as usize];
        Self {
            image: None,
            name: labels::category(category),
            hint: label(hint),
            icon: super::orbit::category_icon(category, category.id as usize),
            index,
        }
    }

    fn item(category: &'a Category, item: &'a Item, index: usize, cx: &mut gpui::App) -> Self {
        let admin = launch::admin(item);
        let icon = item
            .icon()
            .and_then(|icon| icon.name.as_deref())
            .and_then(|name| {
                CategoryId::ALL
                    .iter()
                    .position(|id| id.default_icon() == name)
            })
            .unwrap_or_else(|| super::orbit::category_icon(category, category.id as usize));
        Self {
            image: if admin {
                None
            } else {
                super::icons::item(item, cx)
            },
            name: item.name().unwrap_or_default(),
            hint: if admin {
                label("admin")
            } else {
                item.subtitle()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| labels::category(category))
            },
            icon: if admin { 9 } else { icon },
            index,
        }
    }

    fn settings(index: usize, hub_first: bool) -> Self {
        let action = ring::settings_action(index, hub_first);
        Self {
            image: None,
            name: ring::settings_names()[action],
            hint: label(["windowsSettingsHint", "hubSettingsHint"][action]),
            icon: [7, 8][action],
            index,
        }
    }
}

const PILL_PADDING: f32 = 7.;
const PILL_GAP: f32 = 4.;
const ICON_SIZE: f32 = 28.;
const KEY_WIDTH: f32 = 19.;

fn pill_icon(
    c: Palette,
    glass: bool,
    light: f32,
    image: Option<gpui::AnyElement>,
    icon: usize,
) -> Div {
    let icon_fill = if glass {
        tint(c.surface, c.ink, 0.05 + 0.09 * light)
    } else {
        tint(c.surface, c.accent, 0.12 + 0.88 * light)
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(ICON_SIZE))
        .rounded_full()
        .bg(icon_fill)
        .child(image.unwrap_or_else(|| {
            glyph(
                icon,
                if !glass && light > 0.64 {
                    c.surface
                } else {
                    c.ink
                },
            )
            .into_any_element()
        }))
}

fn single_line(value: &str) -> String {
    value.replace(['\n', '\r', '\t', '\0'], " ")
}

impl Capsule<'_> {
    fn overflows(&self, window: &Window, width: f32) -> bool {
        let measure = |text: String, size, bold| {
            let mut style = window.text_style();
            if bold {
                style.font_weight = FontWeight::SEMIBOLD;
            }
            let run = style.to_run(text.len());
            f32::from(
                window
                    .text_system()
                    .shape_line(text.into(), px(size), &[run], None)
                    .width,
            )
        };
        let space = width - 2. * (1. + PILL_PADDING + PILL_GAP) - ICON_SIZE - KEY_WIDTH;
        measure(single_line(self.name), 13., true) > space
            || measure(single_line(self.hint), 11., false) > space
    }
}

/// Clip the shaped text to the actual flex allocation between icon and number.
/// Keep GPUI's ellipsis until the user deliberately lingers on the capsule.
fn caption(value: &str, ink: u32, title: bool, reading: Option<f32>) -> Div {
    let height = px(if title { 19. } else { 16. });
    let size = px(if title { 13. } else { 11. });
    let text = single_line(value);
    let row = div()
        .w_full()
        .h(height)
        .flex_none()
        .overflow_hidden()
        .text_size(size)
        .line_height(height)
        .text_color(rgb(ink))
        .when(title, |d| d.font_weight(FontWeight::SEMIBOLD));
    let Some(seconds) = reading.filter(|t| *t > ring::CAPTION_DELAY) else {
        return row.truncate().child(text);
    };
    row.child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let run = window.text_style().to_run(text.len());
                let line = window
                    .text_system()
                    .shape_line(text.into(), size, &[run], None);
                let dx = ring::caption_offset((line.width - bounds.size.width).into(), seconds);
                let origin = bounds.origin - gpui::point(px(dx), px(0.));
                let _ = line.paint(origin, height, window, cx);
            },
        )
        .size_full(),
    )
}

pub struct RingView {
    focus: FocusHandle,
    editor: Option<editing::Editor>,
    search: results::Search,
    commands: flume::Sender<Command>,
    page: Page,
    hot: Option<usize>,
    pointer: Option<Point<Pixels>>,
    keyboard_selection: bool,
    reading: Option<(usize, Instant)>,
    children: Children,
    shown: Option<std::sync::Arc<data_logic::config::Config>>,
    launching: bool,
    system_motion: bool,
    session: u64,
    opened: Instant,
    reveal: ring::Reveal,
    // Keep the current orbit behind the search fade, without enabling its controls.
    ring_category: Option<CategoryId>,
    swap: Option<Instant>,
    frame: Instant,
    pills: [ring::Pill; ring::LIMIT],
    focus_arc: Option<ring::FocusArc>,
    lens_layout: Option<crate::lens::Layout>,
    lenses: Option<std::sync::Arc<gpui::RenderImage>>,
    preparing: Option<gpui::Task<()>>,
    controls: Option<std::sync::Arc<gpui::RenderImage>>,
    preparing_controls: Option<gpui::Task<()>>,
    search_transition: ring::SearchTransition,
}

impl RingView {
    pub fn new(
        cx: &mut Context<Self>,
        window: &mut Window,
        commands: flume::Sender<Command>,
    ) -> Self {
        cx.observe_window_activation(window, |this, win, cx| {
            if !win.is_window_active() {
                if let Some(edit) = &mut this.editor {
                    edit.cancel_drag();
                    cx.notify();
                    edit.landing = None;
                }
                this.send(Command::Deactivated);
            }
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
            editor: None,
            search: results::Search::new(cx),
            commands,
            page: Page::Ring,
            hot: None,
            pointer: None,
            keyboard_selection: false,
            reading: None,
            children: Children::default(),
            shown: None,
            launching: false,
            system_motion: false,
            session: 0,
            opened: Instant::now(),
            reveal: ring::Reveal::new(Instant::now()),
            ring_category: None,
            swap: None,
            frame: Instant::now(),
            pills: Default::default(),
            focus_arc: None,
            lens_layout: None,
            lenses: None,
            preparing: None,
            controls: None,
            preparing_controls: None,
            search_transition: Default::default(),
        }
    }

    pub fn set_page(&mut self, page: Page, _: &str, session: u64, _: u64, system_motion: bool) {
        let now = Instant::now();
        let fresh = self.session != session;
        if fresh || page != Page::Search {
            let category = match page {
                Page::Children(id) => Some(id),
                _ => None,
            };
            self.swap = (!fresh
                && page != self.page
                && (category.is_some() || matches!(self.page, Page::Children(_))))
            .then_some(now);
            self.ring_category = category;
            self.hot = None;
            self.pointer = None;
            self.shown = None;
            self.children = Children::default();
            self.pills = Default::default();
            self.focus_arc = None;
        }
        self.reading = None;
        self.keyboard_selection = false;
        self.search.categories = Default::default();
        self.page = page;
        self.system_motion = system_motion;
        // Fully expanded search stops requesting frames when idle.
        self.frame = now;
        if fresh {
            self.session = session;
            self.launching = false;
            // Direct Win+S should never flash the ring.
            self.search_transition.advance(page == Page::Search, 1.);
            self.opened = now;
            self.reveal = ring::Reveal::new(now);
        } else if self.reveal.closing {
            self.reveal.reopen(now);
        }
    }

    fn motion(&self, preference: ReducedMotion) -> bool {
        crate::theme::motion_enabled(preference, self.system_motion)
    }

    pub fn begin_close(&mut self) -> Option<Duration> {
        self.motion(runtime::snapshot().config.settings.theme.reduced_motion)
            .then(|| self.reveal.close(Instant::now()))
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.search.focus
    }

    fn send(&self, cmd: Command) {
        let _ = self.commands.try_send(cmd);
    }

    fn enter(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.reveal.closing || self.editor.is_some() {
            return;
        }
        let request = match self.page {
            Page::Ring | Page::Search => {
                if let Some(&category) = self
                    .shown
                    .as_ref()
                    .and_then(|c| c.settings.ring_order.get(index))
                {
                    self.send(Command::Navigate(Some(category)));
                }
                return;
            }
            Page::Children(CategoryId::Settings) if index < 2 => {
                let Some(config) = &self.shown else { return };
                if ring::settings_action(index, config.settings.hub_first) == 1 {
                    self.send(Command::Settings);
                    return;
                }
                Request::WindowsSettings
            }
            Page::Children(CategoryId::Settings) => return,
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
        self.dispatch(request, cx);
    }

    fn dispatch(&mut self, request: Request, cx: &mut Context<Self>) {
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
            Page::Ring if !wheel => {
                self.hot = ring::step(self.hot, 6, forward);
                self.keyboard_selection = true;
            }
            Page::Children(id) => {
                if let Some(c) = self
                    .shown
                    .as_ref()
                    .and_then(|cfg| cfg.categories.iter().find(|c| c.id == id))
                {
                    let count = ring::entries(c).len();
                    if !wheel || count > ring::LIMIT {
                        self.children.advance(count, forward, wheel);
                        self.keyboard_selection = true;
                    }
                }
            }
            _ => (),
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.is_some() {
            self.editor_key(event, window, cx);
            return;
        }
        if self.reveal.closing {
            return;
        }
        if self.search.input.read(cx).line.mark.is_some() {
            return;
        }
        if self.page == Page::Search {
            self.search_key(event, cx);
            return;
        }
        let k = &event.keystroke;
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform || k.modifiers.shift {
            return;
        }
        match k.key.as_str() {
            "left" | "up" => self.advance(false, false),
            "right" | "down" => self.advance(true, false),
            key if event.is_held && crate::arrangement::shortcut(key).is_some() => {}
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
            key => {
                let Some(slot) = crate::arrangement::shortcut(key) else {
                    return;
                };
                if self.page == Page::Ring && slot >= 6 {
                    return;
                }
                if let Some(index) = self.index_at(slot) {
                    self.enter(index, cx)
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn sync_glass(
        &mut self,
        layout: Option<crate::lens::Layout>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.lens_layout == layout {
            return;
        }
        self.lens_layout = layout;
        self.preparing = None;
        if let Some(image) = self.lenses.take() {
            let _ = window.drop_image(image);
        }
        if let Some(layout) = layout {
            let worker = cx.background_spawn(async move { super::glass::prepare(layout) });
            self.preparing = Some(cx.spawn(async move |view, cx| {
                let image = worker.await;
                let _ = view.update(cx, |this, cx| {
                    if this.lens_layout == Some(layout) {
                        this.lenses = Some(image);
                        cx.notify();
                    }
                });
            }));
        }
    }

    fn pill(
        &self,
        c: Palette,
        content: Capsule<'_>,
        slot: usize,
        light: f32,
        local_sweep: Option<f32>,
    ) -> Div {
        let glass = self.lens_layout.is_some();
        let c = c.capsule(glass);
        let expansion = self.pills[slot].openness();
        let Capsule {
            image,
            name,
            hint,
            icon,
            index,
        } = content;
        let reading = self
            .reading
            .filter(|(i, _)| *i == index)
            .map(|(_, start)| self.frame.duration_since(start).as_secs_f32());
        let mut text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(caption(name, c.ink, true, reading));
        if expansion > 0. {
            text = text.child(
                div()
                    .h(px(16. * expansion))
                    .overflow_hidden()
                    .opacity(expansion)
                    .child(caption(hint, c.muted, false, reading)),
            );
        }
        let body = if let Some(layout) = self.lens_layout {
            super::glass::capsule(
                c,
                light,
                self.lenses.clone(),
                layout.frame(slot, expansion),
                local_sweep,
            )
        } else {
            capsule(c, light)
        };
        body.px(px(PILL_PADDING))
            .gap(px(PILL_GAP))
            .when(self.page != Page::Search, |d| d.cursor_pointer())
            .child(pill_icon(c, glass, light, image, icon))
            .child(text)
            .child(if self.repositioning() {
                // Reserve the same caption width while the key stays at the slot.
                div().flex_none().w(px(KEY_WIDTH))
            } else {
                Self::keycap(c, slot, light)
            })
    }

    fn keycap(c: Palette, slot: usize, light: f32) -> Div {
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .w(px(KEY_WIDTH))
            .h(px(20.))
            .rounded(px(crate::theme::CONTROL_RADIUS))
            .bg(tint(c.surface, c.background, 0.72))
            .border_1()
            .border_b_2()
            .border_color(tint(c.line, c.accent, 0.12 + light * 0.64))
            .text_color(tint(c.muted, c.accent, light))
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .child((slot + 1).to_string())
    }

    fn hover(&mut self, position: Point<Pixels>, index: Option<usize>, cx: &mut Context<Self>) {
        if self.pointer == Some(position) {
            return;
        }
        self.pointer = Some(position);
        self.keyboard_selection = false;
        match self.page {
            Page::Ring => self.hot = index,
            Page::Children(_) => {
                if let Some(index) = index {
                    self.children.selected = index;
                }
            }
            Page::Search => return,
        }
        cx.notify();
    }

    fn sync_controls(&mut self, enabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !enabled {
            self.preparing_controls = None;
            if let Some(image) = self.controls.take() {
                let _ = window.drop_image(image);
            }
        } else if self.controls.is_none() && self.preparing_controls.is_none() {
            let worker = cx.background_spawn(async { super::glass::controls() });
            self.preparing_controls = Some(cx.spawn(async move |view, cx| {
                let image = worker.await;
                let _ = view.update(cx, |this, cx| {
                    this.controls = Some(image);
                    this.preparing_controls = None;
                    cx.notify();
                });
            }));
        }
    }

    fn control(&self, c: Palette, active: bool, kind: Control, glass: bool) -> Div {
        if !glass {
            return surface(c, active);
        }
        super::glass::capsule(
            c,
            if active { 1. } else { 0.45 },
            self.controls.clone(),
            kind as usize,
            None,
        )
        .when(active, |d| d.border_color(rgb(c.accent)))
    }

    fn back_button(
        &self,
        c: Palette,
        glass: bool,
        (x, y): (f32, f32),
        cx: &mut Context<Self>,
    ) -> Div {
        let hit = ring::BACK_HIT_SIZE;
        div()
            .absolute()
            .group("back")
            .left(px(x - hit / 2.))
            .top(px(y - hit / 2.))
            .size(px(hit))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(
                self.control(c, false, Control::Hub, glass)
                    .size(px(28.))
                    .justify_center()
                    .group_hover("back", move |d| d.border_color(rgb(c.accent)))
                    .child(glyph(10, c.ink)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.send(Command::Navigate(None));
                }),
            )
    }

    fn empty(&self, c: Palette, glass: bool) -> Div {
        self.control(c, false, Control::Empty, glass)
            .absolute()
            .left(px(MID - 95.))
            .top(px(MID + 42.))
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
            )
    }

    fn search(
        &mut self,
        c: Palette,
        cx: &mut Context<Self>,
        progress: f32,
        config: &data_logic::config::Config,
        glass: bool,
    ) -> Div {
        let width = 248. + (ring::SEARCH_WIDTH - 248.) * progress;
        let mut chips = div().flex().gap(px(8.));
        for (i, &id) in config.settings.ring_order.iter().enumerate() {
            let category = &config.categories[id as usize];
            let selected = self.search.categories.0 == Some(i);
            let active =
                selected || (self.search.categories.0.is_none() && id == CategoryId::Search);
            chips = chips.child(
                self.control(c, active, Control::Chip, glass)
                    .when(selected, |d| d.border_2().border_color(rgb(c.accent)))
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
                        super::orbit::category_icon(category, id as usize),
                        if active { c.accent } else { c.ink },
                    )),
            );
        }
        div()
            .absolute()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(30.))
            .gap_3()
            .child(
                self.control(c, true, Control::Search, glass)
                    .w(px(width))
                    .h(px(54.))
                    .px_4()
                    .gap_3()
                    .text_color(rgb(c.ink))
                    .child(glyph(4, c.accent))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(div().flex_1().min_w_0().child(self.search.input.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(c.muted))
                            .child(label("backHint")),
                    ),
            )
            .child(if self.search.empty() {
                chips.opacity(progress)
            } else {
                self.result_panel(c, glass, cx)
            })
    }
}

impl Render for RingView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = runtime::snapshot();
        let glass = runtime::glass_enabled(&snapshot.config.settings.theme);
        let config = self
            .editor
            .as_ref()
            .and_then(|e| e.preview.clone())
            .unwrap_or_else(|| snapshot.config.clone());
        self.shown = Some(config.clone());
        let editing = self.editor.is_some();
        let origin = self.ring_origin();
        if !glass {
            self.sync_glass(None, window, cx);
        }
        if self.session == 0 {
            // The native window is created long before its first activation.
            return div().track_focus(&self.focus);
        }
        self.sync_controls(glass, window, cx);
        let c = super::colors(window, cx);
        let material = c.capsule(glass);
        let motion = self.motion(snapshot.config.settings.theme.reduced_motion);
        let now = Instant::now();
        let progress = if motion {
            self.reveal.progress(now)
        } else if self.reveal.closing {
            0.
        } else {
            1.
        };
        let elapsed = self
            .swap
            .filter(|_| motion)
            .map_or(1., |start| (now - start).as_secs_f32());
        let dt = if motion {
            (now - self.frame).as_secs_f32()
        } else {
            1.
        };
        self.frame = now;
        let searching = self.page == Page::Search;
        if searching && self.search.config_changed(&snapshot.config) {
            self.query_changed(cx);
        }
        let mix = self.search_transition.advance(searching, dt);
        let sweep = ring::sweep(now - self.opened, motion, mix);
        if motion
            && self.reveal.needs_frame(
                progress,
                self.search_transition.ring_active(searching),
                window.is_window_active(),
                editing,
            )
        {
            window.request_animation_frame();
        }
        let mut root = div()
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .opacity(progress * (2. - progress))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    if this.editor.is_some() {
                        // Blank space must not commit a child order or steal field focus.
                        w.prevent_default();
                        cx.stop_propagation();
                        return;
                    }
                    this.send(Command::Close {
                        restore_focus: true,
                        reason: "inside click",
                    })
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, w, cx| {
                    if this.editor.is_some() {
                        w.prevent_default();
                        cx.stop_propagation();
                    } else {
                        this.send(Command::Navigate(None))
                    }
                }),
            )
            .on_scroll_wheel(cx.listener(|this, e: &gpui::ScrollWheelEvent, _, cx| {
                if this.wheel_blocked() {
                    return;
                }
                let y = e.delta.pixel_delta(px(20.)).y;
                if y != px(0.) {
                    if this.page == Page::Search {
                        this.search.step(y < px(0.), false);
                    } else {
                        this.advance(y < px(0.), true);
                    }
                    cx.notify();
                }
            }));
        if editing {
            root = self.editor_events(root, cx);
        }
        if mix == 0. && !editing {
            // Keep the same native text client when typing directly from either ring.
            root = root.child(
                div()
                    .absolute()
                    .left(px(MID))
                    .top(px(MID))
                    .size(px(1.))
                    .overflow_hidden()
                    .opacity(0.)
                    .child(self.search.input.clone()),
            );
        }
        if mix > 0. {
            root = root.child(
                self.search(material, cx, mix * progress, &config, glass)
                    .opacity(mix),
            );
        }
        if mix == 1. {
            return root;
        }
        let categories = &config.categories;
        let parent = self
            .ring_category
            .and_then(|id| categories.iter().find(|cat| cat.id == id));
        let items: Vec<_> = parent
            .into_iter()
            .flat_map(|cat| &cat.items)
            .filter(launch::visible)
            .collect();
        let count = match parent {
            None => categories.len(),
            Some(cat) if cat.id == CategoryId::Settings => 2,
            Some(_) => items.len(),
        };
        if parent.is_some() {
            self.children.normalize(count);
        }
        let arrival = ring::arrival(elapsed, 0);
        let orbit = ring::Orbit {
            count: count.min(ring::LIMIT),
            radius: RADIUS
                * ring::Reveal::scale(progress)
                * (1. - 0.19 * mix)
                * (0.78 + 0.22 * arrival),
            child: parent.is_some(),
        };
        if glass {
            self.sync_glass(
                (orbit.count > 0).then_some(crate::lens::Layout {
                    count: orbit.count,
                    child: orbit.child,
                }),
                window,
                cx,
            );
        }
        let interactive = !searching && !self.reveal.closing;
        let mut layer = div()
            .absolute()
            .left(px(origin))
            .top(px(0.))
            .size(px(MID * 2.))
            .opacity((1. - mix) * arrival);
        let hub = (mix == 0. && !searching && !editing).then(|| {
            let pointer = self
                .pointer
                .filter(|_| window.is_window_hovered())
                .map(|p| (p.x.into(), p.y.into()));
            ring::hub_center(pointer, motion)
        });
        let page = self.page;
        if interactive && !editing {
            layer = layer.on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if this.page != page || this.pointer == Some(event.position) {
                    return;
                }
                let index = orbit
                    .direction(event.position.x.into(), event.position.y.into())
                    .and_then(|slot| this.children.index(slot, count));
                this.hover(event.position, index, cx);
            }));
        }
        self.update_drag(orbit, now, motion, window);
        let centers = orbit.centers();
        let mut lifted = None;
        let mut image = None;
        let mut slots = [Slot::default(); ring::LIMIT];
        let last_arc = self.focus_arc.take();
        let mut buttons = Vec::with_capacity(orbit.count);
        let previous_reading = self.reading.take();
        let mut still_caption = None;
        for slot in 0..orbit.count {
            let Some(index) = self.children.index(slot, count) else {
                continue;
            };
            let content = match parent {
                None => {
                    let id = config.settings.ring_order[index] as usize;
                    Capsule::category(&categories[id], index)
                }
                Some(cat) if cat.id == CategoryId::Settings => {
                    Capsule::settings(index, config.settings.hub_first)
                }
                Some(cat) => Capsule::item(cat, items[index], index, cx),
            };
            let active = if orbit.child {
                self.children.selected == index
            } else {
                self.hot == Some(index)
            };
            let opacity = if orbit.child {
                ring::arrival(elapsed, slot)
            } else {
                1.
            };
            let pill = &mut self.pills[slot];
            pill.advance(active, dt);
            let angle = orbit.angle(slot);
            let light = pill.brightness(angle, sweep);
            let (width, height) = orbit.size(slot, pill.openness());
            let arc = if active && motion && !editing {
                let arc = last_arc.map_or(ring::FocusArc::at(angle), |a| a.advance(angle, dt));
                self.focus_arc = Some(arc);
                Some(arc)
            } else {
                None
            };
            let drag = self.editor.as_ref().and_then(|e| e.drag.as_ref());
            let moving = drag.is_some_and(|d| d.from == slot);
            let (x, y) = if let Some(drag) = drag {
                drag.position(slot, &centers, now, motion)
            } else if let Some(landing) = self.editor.as_ref().and_then(|e| e.landing.as_ref()) {
                landing.position(slot, centers[slot], now)
            } else {
                centers[slot]
            };
            slots[slot] = Slot {
                center: (x, y),
                size: (width, height),
                light: light * opacity,
                arc,
                guide: pill.reach(),
            };
            if opacity == 0. {
                continue;
            }
            // Directional preselection and the ambient sweep never start a marquee.
            let over = window.is_window_hovered()
                && self.pointer.is_some_and(|p| {
                    (f32::from(p.x) - x).abs() <= width / 2.
                        && (f32::from(p.y) - y).abs() <= height / 2.
                });
            if interactive && active && !self.dragging() && (self.keyboard_selection || over) {
                if motion {
                    self.reading = Some(
                        previous_reading
                            .filter(|(i, _)| *i == index)
                            .unwrap_or((index, now)),
                    );
                } else if content.overflows(window, width) {
                    still_caption = Some((single_line(content.name), single_line(content.hint)));
                }
            }
            let button = self
                .pill(
                    c,
                    content,
                    slot,
                    light,
                    sweep.map(|a| a - orbit.angle(slot)),
                )
                .absolute()
                .left(px(x - width / 2.))
                .top(px(y - height / 2.))
                .w(px(width))
                .h(px(height))
                .opacity(opacity)
                .when(moving, |d| d.shadow_xl().border_color(rgb(material.accent)))
                .when(interactive && editing, |d| {
                    d.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, w, cx| {
                            cx.stop_propagation();
                            this.begin_drag(slot, centers[slot], event.position, w, cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(
                        move |this, e: &MouseMoveEvent, _, cx| {
                            this.edit_hover(index, e, cx);
                        },
                    ))
                })
                .when(interactive && !editing, |d| {
                    d.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if this.page == page {
                                this.enter(index, cx);
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(
                        move |this, event: &MouseMoveEvent, _, cx| {
                            cx.stop_propagation();
                            if this.page == page {
                                this.hover(event.position, Some(index), cx);
                            }
                        },
                    ))
                });
            let carried = moving
                || self
                    .editor
                    .as_ref()
                    .and_then(|edit| edit.landing.as_ref())
                    .is_some_and(|landing| landing.lifted == slot);
            if carried {
                if let Some(edit) = self
                    .editor
                    .as_ref()
                    .filter(|edit| edit.can_show_drag_image())
                {
                    image = edit.area.drag_image(slot, (x, y), (width, height));
                }
                if image.is_none() {
                    lifted = Some(button);
                }
            } else {
                buttons.push(button)
            }
        }
        self.sync_drag_image(image);
        layer = layer
            .child(track(
                c,
                orbit,
                slots,
                sweep,
                hub,
                glass,
                progress * arrival * (1. - mix),
            ))
            .children(buttons);
        if self.repositioning() {
            layer = self.drag_overlay(layer, orbit, material).children(lifted);
        }
        if orbit.child {
            if let Some(center) = hub.filter(|_| interactive) {
                layer = layer.child(self.back_button(material, glass, center, cx));
            }
            if count == 0 {
                layer = layer.child(self.empty(material, glass));
            }
        }
        if let Some((x, y)) = hub.filter(|_| glass && !orbit.child) {
            layer = layer.child(
                self.control(material, false, Control::Hub, true)
                    .absolute()
                    .size(px(28.))
                    .left(px(x - 14.))
                    .top(px(y - 14.))
                    .justify_center()
                    .child(div().rounded_full().size(px(5.)).bg(rgb(material.ink))),
            );
        }
        if let Some((name, hint)) = still_caption {
            let c = material;
            let width = orbit.caption_width();
            layer = layer.child(
                (if glass {
                    super::glass::panel(c, self.controls.clone())
                } else {
                    div().bg(rgb(c.surface))
                })
                .absolute()
                .left(px(MID - width / 2.))
                .top(px(ring::CAPTION_TOP))
                .w(px(width))
                .max_h(px(ring::CAPTION_HEIGHT))
                .overflow_hidden()
                .rounded(px(crate::theme::CARD_RADIUS))
                .p(px(6.))
                .text_center()
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(rgb(c.ink))
                .child(name)
                .child(div().text_xs().text_color(rgb(c.muted)).child(hint)),
            );
        }
        if editing {
            layer = self.edit_hub(layer, material, glass, cx);
            root = root.child(layer);
            self.tools(root, material, glass, motion, window, cx)
        } else {
            root.child(layer)
        }
    }
}
