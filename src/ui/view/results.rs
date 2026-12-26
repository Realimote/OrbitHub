//! GPUI owns the input and cancellation handles. Workers only receive snapshots.
use super::*;
use crate::{
    search::{self, Action, Results, Target},
    ui::input::Input,
};
use data_logic::{config::Config, ranking::ResultGroup};
use gpui::{ClipboardItem, Entity, Task};
use provider_logic::probe_cache::Provider;
use std::sync::Arc;

pub(super) struct Search {
    pub(super) input: Entity<Input>,
    pub(super) focus: FocusHandle,
    shown: Option<Arc<Config>>,
    query: String,
    composing: bool,
    pub(super) categories: search::Categories,
    results: Results,
    jobs: [Option<Task<()>>; 2],
    menu: bool,
    first_file: Option<Instant>,
}
impl Search {
    pub(super) fn new(cx: &mut Context<RingView>) -> Self {
        let input = Input::new("", cx);
        let focus = input.update(cx, |input, _| {
            input.launcher = true;
            input.focus.clone()
        });
        cx.observe(&input, |view, _, cx| view.query_changed(cx))
            .detach();
        Self {
            input,
            focus,
            shown: None,
            query: String::new(),
            composing: false,
            categories: Default::default(),
            results: Results::default(),
            jobs: [None, None],
            menu: false,
            first_file: None,
        }
    }
    pub(super) fn config_changed(&self, config: &Arc<Config>) -> bool {
        self.shown
            .as_ref()
            .is_some_and(|old| !Arc::ptr_eq(old, config))
    }
    pub(super) fn empty(&self) -> bool {
        self.query.trim().is_empty() || self.composing
    }
    pub(super) fn step(&mut self, forward: bool, group: bool) {
        self.menu = false;
        self.results.step(forward, group);
    }
    fn cancel(&mut self) {
        self.categories = Default::default();
        self.results.clear();
        self.first_file = None;
        self.jobs = [None, None];
        self.menu = false;
    }
}
impl RingView {
    pub fn clear_search(&mut self, cx: &mut Context<Self>) {
        self.search.cancel();
        self.search.query.clear();
        self.search.composing = false;
        self.search.shown = None;
        self.search.input.update(cx, |input, cx| {
            input.line = Default::default();
            cx.notify();
        });
    }

    pub(super) fn query_changed(&mut self, cx: &mut Context<Self>) {
        let line = &self.search.input.read(cx).line;
        let composing = line.mark.is_some();
        let config = runtime::snapshot().config.clone();
        if self.search.query == line.text
            && self.search.composing == composing
            && !self.search.config_changed(&config)
        {
            return;
        }
        let first = self.search.query.is_empty() && !line.text.is_empty();
        self.search.query = line.text.clone();
        self.search.composing = composing;
        self.search.shown = Some(config.clone());
        self.search.cancel();
        cx.notify();
        if first && self.page != Page::Search {
            self.send(Command::Navigate(Some(CategoryId::Search)));
        }
        if self.search.empty() {
            return;
        }
        let generation = self.search.results.generation;
        let committed = Instant::now();
        for (i, delay) in [120, 250].into_iter().enumerate() {
            let query = self.search.query.trim().to_owned();
            let config = config.clone();
            self.search.jobs[i] = Some(cx.spawn(async move |view, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                let dispatched = Instant::now();
                let rows = if i == 0 {
                    cx.background_spawn(async move {
                        search::local(&query, &config, &runtime::catalog())
                    })
                    .await
                } else {
                    runtime::file_search(config.settings.search.clone(), Some(query)).await
                };
                let _ = view.update(cx, |view, cx| {
                    if generation == view.search.results.generation {
                        tracing::info!(
                            batch = if i == 0 { "local" } else { "files" },
                            search_us = dispatched.elapsed().as_micros() as u64,
                            from_commit_us = committed.elapsed().as_micros() as u64,
                            "search batch"
                        );
                        if i == 1 {
                            view.search.first_file = Some(committed);
                        }
                        view.search.results.merge(generation, rows);
                        view.search.jobs[i] = None;
                        cx.notify();
                    }
                });
            }));
        }
    }
    fn act(&mut self, action: Action, cx: &mut Context<Self>) {
        let s = &mut self.search;
        if s.composing || self.reveal.closing || self.page != Page::Search {
            return;
        }
        let Some(row) = s.results.active().cloned().filter(|r| r.supports(action)) else {
            return;
        };
        let Some(shown) = s.shown.clone() else { return };
        s.menu = false;
        if action == Action::Copy {
            cx.write_to_clipboard(ClipboardItem::new_string(row.value));
        } else {
            self.dispatch(Request::Search { shown, row, action }, cx);
        }
        cx.notify();
    }
    pub(super) fn search_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let m = k.modifiers;
        if m.alt || m.platform || self.search.composing {
            return;
        }
        if self.search.empty() {
            if self.search.categories.navigate(&k.key, m.control, m.shift) {
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if !m.modified() && k.key == "enter" && !e.is_held {
                if let Some(i) = self.search.categories.0.take() {
                    self.enter(i, cx);
                }
                cx.stop_propagation();
                cx.notify();
                return;
            }
        }
        match (k.key.as_str(), m.control, m.shift) {
            ("up" | "down", false, false) => self.search.step(k.key == "down", false),
            ("tab", false, shift) => self.search.step(!shift, true),
            _ if e.is_held => return,
            ("escape", false, false) if self.search.menu => self.search.menu = false,
            ("escape", false, false) if !self.search.query.is_empty() => self.clear_search(cx),
            ("escape" | "backspace", false, false) => self.send(Command::Navigate(None)),
            ("enter", false, false) => self.act(Action::Open, cx),
            ("enter", false, true) => self.act(Action::Parent, cx),
            ("enter", true, false) => self.act(Action::Elevate, cx),
            ("c", true, true) => self.act(Action::Copy, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn result_panel(&mut self, c: Palette, glass: bool, cx: &mut Context<Self>) -> Div {
        // Only the first layout after the live file batch is eligible.
        // Never count a later scroll to files initially below the fold.
        let mut first_file = self.search.first_file.take();
        let s = &self.search;
        let selected = s.results.selected;
        let rows = &s.results.rows;
        let start = selected.saturating_sub(4).min(rows.len().saturating_sub(6));
        let mut panel = (if glass {
            crate::ui::glass::panel(c, self.controls.clone())
        } else {
            div()
                .bg(rgb(c.surface))
                .border_1()
                .border_color(rgb(c.line))
                .shadow_lg()
        })
        .flex()
        .flex_col()
        .w(px(ring::SEARCH_WIDTH))
        .p_2()
        .gap_1()
        .rounded_xl()
        .text_color(rgb(c.ink))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());
        for (i, row) in rows.iter().enumerate().skip(start).take(6) {
            let key = match row.target {
                Target::File(Provider::Everything, _) => "everything",
                Target::File(Provider::Listary, _) => "listary",
                _ => match row.group {
                    ResultGroup::Apps => "applications",
                    ResultGroup::Files => "files",
                    ResultGroup::Websites => "websites",
                    ResultGroup::Web => "webSearch",
                },
            };
            let icon = match &row.target {
                Target::Indexed { packaged: false } | Target::File(..) => {
                    crate::ui::icons::lookup(crate::icons::Key::Shell(row.value.clone()), cx)
                        .map(crate::ui::icons::element)
                }
                Target::Saved(_, id) => s
                    .shown
                    .iter()
                    .flat_map(|config| &config.categories)
                    .flat_map(|cat| &cat.items)
                    .find(|item| item.id() == Some(id))
                    .and_then(|item| crate::ui::icons::item(item, cx)),
                _ => None,
            };
            let active = i == selected && s.results.active().is_some();
            let generation = s.results.generation;
            let menu_open = active && s.menu;
            let original = row.clone();
            let other = row.clone();
            let highlight = move |amount| gpui::Rgba {
                a: if glass { 0.62 } else { 1. },
                ..tint(c.surface, c.accent, amount)
            };
            let mut entry = div()
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .h(px(46.))
                .rounded_md()
                .when(active, |d| d.bg(highlight(0.13)))
                .when(active && glass, |d| {
                    d.border_1().border_color(rgb(c.accent))
                })
                .hover(move |d| d.bg(highlight(0.09)))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if menu_open {
                            if this.search.results.matches_action(generation, &original) {
                                this.search.menu = false;
                                cx.notify();
                            }
                        } else if generation == this.search.results.generation
                            && this.search.results.rows.get(i) == Some(&original)
                        {
                            this.search.results.select(i);
                            this.act(Action::Open, cx);
                        }
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if generation != this.search.results.generation
                            || this.search.results.rows.get(i) != Some(&other)
                        {
                            return;
                        }
                        this.search.results.select(i);
                        this.search.menu = true;
                        cx.notify();
                    }),
                );
            if let Target::File(provider, _) = row.target {
                if let Some(started) = first_file.take() {
                    entry = entry.child(
                        gpui::canvas(
                            |_, _, _| (),
                            move |_, _, _, _| {
                                tracing::info!(
                                    ?provider,
                                    glass,
                                    file_paint_us = started.elapsed().as_micros() as u64,
                                    "first visible file"
                                );
                            },
                        )
                        .absolute()
                        .size_full(),
                    );
                }
            }
            if menu_open {
                for (action, key) in [
                    (Action::Open, "openResult"),
                    (Action::Parent, "openParent"),
                    (Action::Elevate, "elevate"),
                    (Action::Copy, "copyResult"),
                ] {
                    if row.supports(action) {
                        let target = row.clone();
                        entry = entry.child(
                            div()
                                .text_xs()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(highlight(0.))
                                .hover(move |d| d.text_color(rgb(c.accent)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if this.search.menu
                                            && this
                                                .search
                                                .results
                                                .matches_action(generation, &target)
                                        {
                                            this.act(action, cx);
                                        }
                                    }),
                                )
                                .child(label(key)),
                        );
                    }
                }
            } else {
                entry = entry
                    .child(
                        div()
                            .w(px(3.))
                            .h(px(22.))
                            .rounded_full()
                            .when(active, |d| d.bg(rgb(c.mark))),
                    )
                    .child(
                        div()
                            .size(px(22.))
                            .flex_none()
                            .child(icon.unwrap_or_else(|| {
                                glyph(
                                    match row.group {
                                        ResultGroup::Apps => 2,
                                        ResultGroup::Files => 0,
                                        _ => 1,
                                    },
                                    c.accent,
                                )
                                .into_any_element()
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_sm()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(single_line(&row.title)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .truncate()
                                    .text_color(rgb(c.muted))
                                    .child(single_line(&row.value)),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(c.muted))
                            .child(label(key))
                            .when(row.admin, |d| d.child(label("adminBadge"))),
                    );
            }
            panel = panel.child(entry);
        }
        panel.child(
            div()
                .flex()
                .items_center()
                .px_2()
                .text_xs()
                .text_color(rgb(c.muted))
                .child(label(if s.jobs.iter().any(Option::is_some) {
                    "searching"
                } else if s.results.active().is_none() {
                    "webHint"
                } else {
                    "resultHint"
                }))
                .child(div().flex_1())
                .when(s.results.active().is_some(), |d| {
                    d.child(format!("{} / {}", selected + 1, rows.len()))
                }),
        )
    }
}
