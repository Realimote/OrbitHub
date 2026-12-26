//! Preferences save immediately. Category and item drafts require explicit save.
mod apps;
mod form;
mod keys;
mod search;
mod style;
use super::orbit::{glyph, tint};
use crate::editor::{self, Action, Change, Tool};
use crate::{
    config::{EditError, EditRequest, Preference},
    labels::{self, label},
    runtime,
    theme::Palette,
};
use data_logic::config::{Config, IssueCode, Item};
use data_logic::config::{ReducedMotion, ThemeAccent, ThemeMode};
use form::Form;
use gpui::{
    div, prelude::*, px, rgb, AsyncApp, Div, FocusHandle, FontWeight, Window, WindowHandle,
};
use std::{sync::Arc, time::Instant};
use style::{card, Blocks};

#[derive(Default)]
pub struct Session(Option<WindowHandle<super::view::RingView>>);
impl Session {
    pub fn refresh(&mut self, cx: &mut AsyncApp, conflicts: u8) {
        if let Some(handle) = self.0 {
            let _ = handle.update(cx, |view, _, cx| view.refresh_editor(conflicts, cx));
        }
    }
    pub fn show(
        &mut self,
        cx: &mut AsyncApp,
        conflicts: u8,
        _motion: bool,
        handle: WindowHandle<super::view::RingView>,
        area: Option<crate::layout::EditArea>,
    ) -> Result<(), String> {
        let area = area.ok_or("missing editor geometry")?;
        handle
            .update(cx, |view, window, cx| {
                view.start_editor(area, conflicts, window, cx)
            })
            .map_err(|e| e.to_string())?;
        self.0 = Some(handle);
        Ok(())
    }
}

fn issue_label(code: IssueCode) -> &'static str {
    match code {
        IssueCode::InvalidHotkey | IssueCode::EmptyHotkey => "invalidCombo",
        IssueCode::InvalidGamePath => "invalidGame",
        IssueCode::EmptyItemName => "needName",
        IssueCode::EmptyFolderPath | IssueCode::RelativeFolderPath => "needPath",
        IssueCode::InvalidUrl | IssueCode::UnsupportedUrlScheme => "needUrl",
        IssueCode::AppTargetMissing => "needApp",
        _ => "saveFailed",
    }
}

enum Save {
    Idle,
    Pending,
    Testing,
    Failed,
    Conflict(EditRequest),
    Feedback(&'static str),
}

pub(super) struct Settings {
    conflicts: u8,
    pub(super) focus: FocusHandle,
    blocks: Blocks,
    scroll: gpui::ScrollHandle,
    tool: Tool,
    transition: Instant,
    system_motion: bool,
    save: Save,
    picker: Option<apps::Picker>,
    form: Option<Form>,
    keys: Option<keys::Keys>,
    search: search::Controls,
}

impl Settings {
    pub(super) fn new(conflicts: u8, system_motion: bool, cx: &mut Context<Self>) -> Self {
        Self {
            conflicts,
            system_motion,
            focus: cx.focus_handle(),
            blocks: Blocks::new(),
            scroll: gpui::ScrollHandle::new(),
            tool: Tool::Language,
            transition: Instant::now(),
            save: Save::Idle,
            picker: None,
            form: None,
            keys: None,
            search: Default::default(),
        }
    }

    pub(super) fn refresh(&mut self, conflicts: u8, cx: &mut Context<Self>) {
        self.conflicts = conflicts;
        let snapshot = runtime::snapshot();
        if !self.locked(cx)
            && (self
                .form
                .as_ref()
                .is_some_and(|f| f.conflicts(&snapshot.config, cx))
                || self
                    .keys
                    .as_ref()
                    .is_some_and(|k| k.base != editor::Hotkeys::read(&snapshot.config.settings)))
        {
            self.form = None;
            self.keys = None;
            self.save = Save::Idle;
        }
        cx.notify();
    }

    pub(super) fn locked(&self, cx: &gpui::App) -> bool {
        matches!(self.save, Save::Pending | Save::Testing | Save::Conflict(_)) || self.dirty(cx)
    }

    pub(super) fn select(&mut self, tool: Tool, cx: &mut Context<Self>) {
        if tool != self.tool && !self.locked(cx) {
            self.form = None;
            self.keys = None;
            self.picker = None;
            self.search.port = None;
            self.scroll = gpui::ScrollHandle::new();
            self.tool = tool;
            self.transition = Instant::now();
            self.save = Save::Idle;
            cx.notify();
        }
    }

    pub(super) fn back_button(&self, c: Palette, cx: &gpui::App) -> gpui::Stateful<Div> {
        self.blocks.action("return-ring", !self.locked(cx), c, cx)
    }

    pub(super) fn restore_focus(&self, w: &mut Window) {
        if let Some(last) = self.blocks.navigation.borrow().restore() {
            w.focus(last);
        } else if !self.blocks.pending {
            w.focus(&self.focus);
            w.focus_next();
        }
    }

    pub(super) fn navigate(&self, key: &str, w: &mut Window, cx: &gpui::App) -> bool {
        let map = self.blocks.navigation.borrow();
        if let Some(next) = w.focused(cx).and_then(|f| map.navigate(&f, key)) {
            w.focus(next);
            return true;
        }
        false
    }

    fn source(&self) -> Option<(apps::Source, &'static str, &'static str)> {
        match self.tool {
            Tool::Folders => Some((apps::Source::Folders, "pickFolders", "foldersHelp")),
            Tool::Detected => Some((apps::Source::Apps, "pickApp", "pickerHelp")),
            Tool::Browsers => Some((apps::Source::Profiles, "pickBookmark", "bookmarkHelp")),
            Tool::Firefox => Some((apps::Source::Html, "pickHtml", "htmlHelp")),
            _ => None,
        }
    }

    pub(super) fn activate(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus);
        if self.locked(cx) || self.form.is_some() || self.keys.is_some() || self.picker.is_some() {
            return;
        }
        if let Some(id) = self.tool.add_category() {
            let base = runtime::snapshot().config.clone();
            self.form = Some(Form::open(
                base.clone(),
                &base.categories[id as usize],
                editor::new_item(id),
                w,
                cx,
            ));
            self.save = Save::Idle;
        } else if let Some((source, _, _)) = self.source() {
            self.open_picker(source, w, cx);
        }
        cx.notify();
    }

    fn dirty(&self, cx: &gpui::App) -> bool {
        self.search
            .port
            .as_ref()
            .is_some_and(|(port, input)| input.read(cx).line.text != port.to_string())
            || self.picker.as_ref().is_some_and(apps::Picker::dirty)
            || self.form.as_ref().is_some_and(|f| f.dirty(cx))
            || self.keys.as_ref().is_some_and(|k| k.base != k.value(cx))
    }

    fn edit(&mut self, request: EditRequest, cx: &mut Context<Self>) {
        if matches!(self.save, Save::Pending) {
            return;
        }
        self.save = Save::Pending;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = runtime::edit(request.clone()).await;
            let _ = view.update(cx, |view, cx| {
                view.save = match (request, result) {
                    (req, Ok(())) => {
                        if matches!(
                            req,
                            EditRequest::Set {
                                value: Preference::Port(_),
                                ..
                            } | EditRequest::Reload
                        ) {
                            view.search.port = None;
                        }
                        view.form = None;
                        view.keys = None;
                        view.picker = None;
                        if let EditRequest::Change { patch, .. } = req {
                            if let Action::Put(item) = &patch.action {
                                if let Item::Url { id, .. } = item.as_ref() {
                                    if !patch
                                        .base
                                        .categories
                                        .iter()
                                        .flat_map(|cat| &cat.items)
                                        .any(|i| i.id() == Some(id.as_str()))
                                    {
                                        if let Some(key) = crate::icons::Key::item(item) {
                                            super::icons::refresh(key, cx);
                                        }
                                    }
                                }
                            }
                            if let Action::Import(drafts) = &patch.action {
                                apps::import_feedback(patch.category, drafts, cx)
                            } else if patch.duplicate(&runtime::snapshot().config) {
                                Save::Feedback("duplicateTarget")
                            } else {
                                Save::Feedback("saved")
                            }
                        } else {
                            Save::Idle
                        }
                    }
                    (EditRequest::Hotkeys { value, .. }, Err(EditError::Conflict)) => {
                        Save::Conflict(EditRequest::Hotkeys {
                            expected: None,
                            value,
                        })
                    }
                    (EditRequest::Set { value, .. }, Err(EditError::Conflict)) => {
                        Save::Conflict(EditRequest::Set {
                            expected: None,
                            value,
                        })
                    }
                    (EditRequest::Change { patch, .. }, Err(EditError::Conflict)) => {
                        Save::Conflict(EditRequest::Change {
                            patch,
                            overwrite: true,
                        })
                    }
                    (_, Err(EditError::ReservedHotkey)) => Save::Feedback("reservedCombo"),
                    (_, Err(EditError::Save(error))) => Save::Feedback(
                        error
                            .validation_issues()
                            .and_then(|issues| issues.first())
                            .map_or("saveFailed", |e| issue_label(e.code)),
                    ),
                    _ => Save::Failed,
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn choices(
        &self,
        c: Palette,
        settings: &data_logic::config::Settings,
        title: &'static str,
        values: &[(&'static str, Preference)],
        cx: &mut Context<Self>,
    ) -> Div {
        let mut row = div().flex().max_w_full().flex_wrap().gap(px(6.));
        let locked = matches!(self.save, Save::Pending | Save::Conflict(_));
        for &(key, value) in values {
            let current = value.current(settings);
            let mut option = self.blocks.choice(key, current == value, !locked, c, cx);
            if let Preference::Accent(accent) = value {
                let sample = crate::theme::preset(accent, c.dark);
                let chosen = current == value;
                option = option
                    .flex_col()
                    .gap_1()
                    .w(gpui::relative(0.31))
                    .h(px(66.))
                    .px_1()
                    .text_xs()
                    .child(
                        div()
                            .w(px(46.))
                            .h(px(28.))
                            .rounded(px(crate::theme::CONTROL_RADIUS))
                            .bg(rgb(sample.accent))
                            .border_2()
                            .border_color(rgb(sample.surface))
                            .flex()
                            .justify_center()
                            .items_center()
                            .when(chosen, |d| d.child(glyph(11, sample.surface))),
                    );
            }
            if !locked && current != value {
                option = option.on_click(cx.listener(move |this, _, _, cx| {
                    this.edit(
                        EditRequest::Set {
                            expected: Some(current),
                            value,
                        },
                        cx,
                    )
                }));
            }
            row = row.child(option.child(label(key)));
        }
        if matches!(values.first(), Some((_, Preference::Accent(_)))) {
            let active = settings.theme.accent == ThemeAccent::Monet;
            let hint = match cx.try_global::<super::Monet>() {
                _ if !active => "monetOff",
                Some(state) if !state.loaded => "monetLoading",
                Some(state) if state.colors.is_none() => "monetFallback",
                Some(state) if state.from_engine => "monetEngine",
                _ => "monetHint",
            };
            let mut follow = self.blocks.toggle("monet", active, !locked, c, cx);
            if !locked {
                let expected = Preference::Accent(settings.theme.accent);
                follow = follow.on_click(cx.listener(move |this, _, _, cx| {
                    let value = Preference::Accent(if active {
                        ThemeAccent::Blue
                    } else {
                        ThemeAccent::Monet
                    });
                    this.edit(
                        EditRequest::Set {
                            expected: Some(expected),
                            value,
                        },
                        cx,
                    );
                }));
            }
            return card(c, title).child(row.w_full().justify_between()).child(
                div()
                    .border_t_1()
                    .border_color(rgb(c.line))
                    .pt_1()
                    .child(follow)
                    .child(
                        div()
                            .px_2()
                            .text_xs()
                            .text_color(rgb(c.muted))
                            .child(label(hint)),
                    ),
            );
        }
        style::panel_card(c)
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(
                        values.iter().any(|(key, _)| self.blocks.active(*key)),
                        |d| d.text_color(rgb(c.accent)),
                    )
                    .child(label(title)),
            )
            .child(row)
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use Preference::{Accent, Language, Mode, Motion};
        let c = super::colors(window, cx);
        let state = runtime::snapshot();
        let settings = &state.config.settings;
        let c = c.capsule(runtime::glass_enabled(&settings.theme));
        self.blocks.navigation.borrow_mut().begin(self.tool);
        let focused = window.focused(cx);
        // A move changes the row position without changing its UUID or focus.
        let reveal = focused != self.blocks.focused
            || (self.blocks.pending && !matches!(self.save, Save::Pending));
        self.blocks.focused = focused;
        let blocked = matches!(self.save, Save::Pending);
        self.blocks.pending = blocked;
        let editing = self.form.is_some() || self.keys.is_some();
        let locked = editing || matches!(self.save, Save::Pending | Save::Conflict(_));
        let motion =
            crate::theme::motion_enabled(settings.theme.reduced_motion, self.system_motion);
        let progress = crate::theme::section_progress(self.transition.elapsed(), motion);
        if progress < 1. {
            window.request_animation_frame();
        }
        let heading = self.tool.label();
        let conflict = match &self.save {
            Save::Conflict(req) => Some(req.clone()),
            Save::Pending => None,
            _ if self.keys.is_some() => self
                .keys
                .as_ref()
                .filter(|k| k.base != editor::Hotkeys::read(settings))
                .map(|k| k.request(true, cx)),
            _ => self
                .form
                .as_ref()
                .filter(|f| f.conflicts(&state.config, cx))
                .map(|f| EditRequest::Change {
                    patch: Arc::new(f.change(cx)),
                    overwrite: true,
                }),
        };
        let status = if conflict.is_some() {
            "editConflict"
        } else {
            match self.save {
                Save::Pending => "saving",
                Save::Testing => "testing",
                Save::Failed => "saveFailed",
                Save::Feedback(key) => key,
                _ if state.recovered => "recovered",
                _ if editing => "draftHelp",
                _ if self.picker.is_some() => self.source().map_or("listHelp", |(_, _, help)| help),
                _ if self.tool == Tool::Hotkeys => "comboHelp",
                _ if matches!(
                    self.tool,
                    Tool::Language | Tool::Startup | Tool::Appearance | Tool::Engine | Tool::Index
                ) =>
                {
                    "autoSave"
                }
                _ if self.tool == Tool::Providers => "searchSave",
                _ if self.tool == Tool::About => "aboutIntro",
                _ => "listHelp",
            }
        };
        let mut footer = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .px_3()
            .py_3()
            .border_t_1()
            .border_color(rgb(c.line))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(c.muted))
                    .child(label(status)),
            );
        if let Some(req) = conflict {
            footer = footer.child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        self.blocks
                            .button("reload", false, c, cx)
                            .child(label("reload"))
                            .on_click(
                                cx.listener(|this, _, _, cx| this.edit(EditRequest::Reload, cx)),
                            ),
                    )
                    .child(
                        self.blocks
                            .button("overwrite", true, c, cx)
                            .child(label("overwrite"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let latest = match &req {
                                    EditRequest::Change { patch, .. }
                                        if matches!(
                                            patch.action,
                                            Action::Put(_) | Action::Capsule { .. }
                                        ) =>
                                    {
                                        this.form.as_ref().map(|f| EditRequest::Change {
                                            patch: Arc::new(f.change(cx)),
                                            overwrite: true,
                                        })
                                    }
                                    EditRequest::Hotkeys { .. } => {
                                        this.keys.as_ref().map(|k| k.request(true, cx))
                                    }
                                    _ => None,
                                };
                                this.edit(latest.unwrap_or_else(|| req.clone()), cx);
                            })),
                    ),
            );
        } else if self.keys.is_some() && !matches!(self.save, Save::Pending) {
            footer = footer.child(self.key_actions(c, cx));
        } else if let Some(f) = &self.form {
            footer = footer.child(self.form_actions(f, c, cx));
        } else if let Some(picker) = self.picker.as_ref().filter(|_| !blocked) {
            footer = footer.child(picker.actions(&self.blocks, c, cx));
        }
        let content = if self.picker.is_some() && self.form.is_none() {
            "picker"
        } else if editing {
            "draft"
        } else {
            "panel"
        };
        let mut panel = div()
            .id((content, self.tool as usize))
            .flex_1()
            .min_h_0()
            .opacity(0.55 + 0.45 * progress)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap_2()
            .px_3()
            .py_3()
            .child(
                div()
                    .flex_none()
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label(heading)),
            );
        for (i, action) in data_logic::config::hotkey::Action::ALL
            .into_iter()
            .enumerate()
        {
            if self.conflicts & (1 << i) != 0 {
                let (combo, _) = action.binding(&settings.hotkeys);
                let advice = if combo
                    .and_then(data_logic::config::hotkey::Combo::parse)
                    .is_some_and(|c| c.reserved())
                {
                    "reservedCombo"
                } else {
                    "alternatives"
                };
                panel = panel.child(div().text_color(rgb(c.accent)).child(format!(
                    "{} · {} · {} · {}",
                    label("conflict"),
                    label(keys::NAMES[i]),
                    combo.unwrap_or_default(),
                    label(advice)
                )));
            }
        }
        if (blocked && editing)
            || (self.picker.is_some() && matches!(self.save, Save::Pending | Save::Conflict(_)))
        {
            panel = panel.child(label(status));
        } else if let Some(form) = &self.form {
            panel = panel.child(form.render(&self.blocks, c, cx));
        } else if let Some(picker) = &mut self.picker {
            panel = panel.child(picker.render(&self.blocks, c, motion, window, cx));
        } else {
            match self.tool {
                Tool::Language => {
                    panel = panel.child(self.choices(
                        c,
                        settings,
                        "language",
                        &[
                            ("system", Language(data_logic::config::Language::System)),
                            ("zh", Language(data_logic::config::Language::ZhCn)),
                            ("en", Language(data_logic::config::Language::EnUs)),
                        ],
                        cx,
                    ));
                }
                Tool::Startup => {
                    panel = panel.child(self.startup(settings, c, locked, cx));
                }
                Tool::Appearance => {
                    let enabled = runtime::glass_enabled(&settings.theme);
                    let expected = Preference::LiquidGlass(settings.theme.liquid_glass);
                    let toggle = self
                        .blocks
                        .toggle("liquidGlass", enabled, !locked, c, cx)
                        .when(!locked, |d| {
                            d.on_click(cx.listener(move |this, _, _, cx| {
                                this.edit(
                                    EditRequest::Set {
                                        expected: Some(expected),
                                        value: Preference::LiquidGlass(!enabled),
                                    },
                                    cx,
                                )
                            }))
                        });
                    panel = panel
                        .child(self.choices(
                            c,
                            settings,
                            "colorMode",
                            &[
                                ("system", Mode(ThemeMode::System)),
                                ("light", Mode(ThemeMode::Light)),
                                ("dark", Mode(ThemeMode::Dark)),
                            ],
                            cx,
                        ))
                        .child(
                            style::panel_card(c)
                                .child(self.switch(
                                    "editorAlwaysOnTop",
                                    settings.editor_always_on_top,
                                    Preference::EditorAlwaysOnTop(!settings.editor_always_on_top),
                                    c,
                                    locked,
                                    cx,
                                ))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(c.muted))
                                        .child(label("editorTopmostHint")),
                                ),
                        )
                        .child(self.choices(
                            c,
                            settings,
                            "accent",
                            &[
                                ("blue", Accent(ThemeAccent::Blue)),
                                ("violet", Accent(ThemeAccent::Violet)),
                                ("emerald", Accent(ThemeAccent::Emerald)),
                                ("amber", Accent(ThemeAccent::Amber)),
                                ("rose", Accent(ThemeAccent::Rose)),
                                ("slate", Accent(ThemeAccent::Slate)),
                            ],
                            cx,
                        ))
                        .child(
                            card(c, "experimental").child(toggle).child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(c.muted))
                                    .child(label("liquidGlassHint")),
                            ),
                        )
                        .child(self.choices(
                            c,
                            settings,
                            "motion",
                            &[
                                ("systemMotion", Motion(ReducedMotion::System)),
                                ("allow", Motion(ReducedMotion::Allow)),
                                ("reduce", Motion(ReducedMotion::Reduce)),
                            ],
                            cx,
                        ));
                    let mut capsules = card(c, "capsules").gap_1();
                    for (slot, id) in settings.ring_order.iter().enumerate() {
                        let i = *id as usize;
                        let category = &state.config.categories[i];
                        capsules = capsules.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .border_t_1()
                                .border_color(tint(c.line, c.surface, 0.45))
                                .pt_2()
                                .child(style::tile(c, super::orbit::category_icon(category, i)))
                                .child(
                                    div()
                                        .flex_1()
                                        .truncate()
                                        .when(self.blocks.active(("capsule", i)), |d| {
                                            d.text_color(rgb(c.accent))
                                        })
                                        .child(labels::category(category).to_owned()),
                                )
                                .child(style::keycap(c, (slot + 1).to_string()))
                                .child(
                                    self.blocks
                                        .action(("capsule", i), !locked, c, cx)
                                        .child(label("edit"))
                                        .when(!locked, |d| {
                                            let base = state.config.clone();
                                            d.on_click(cx.listener(move |this, _, w, cx| {
                                                this.form = Some(Form::open(
                                                    base.clone(),
                                                    &base.categories[i],
                                                    None,
                                                    w,
                                                    cx,
                                                ));
                                                this.save = Save::Idle;
                                                cx.notify();
                                            }))
                                        }),
                                ),
                        );
                    }
                    panel = panel.child(capsules);
                }
                Tool::Engine | Tool::Providers | Tool::Index => {
                    panel = panel.child(self.search_page(settings, c, locked, cx))
                }
                Tool::About => panel = panel.child(self.about(c, cx)),
                Tool::Hotkeys => {
                    panel = panel.child(self.keys_page(editor::Hotkeys::read(settings), c, cx))
                }
                Tool::Folders | Tool::Browsers | Tool::Firefox | Tool::Detected => {
                    if let Some((_, key, help)) = self.source() {
                        panel = panel.child(
                            card(c, key).child(label(help)).child(
                                self.blocks
                                    .primary("import", c, cx)
                                    .child(label("chooseSource"))
                                    .on_click(cx.listener(|this, _, w, cx| this.activate(w, cx))),
                            ),
                        );
                    }
                }
                Tool::Defaults => (),
                tool => {
                    if let Some(id) = tool.add_category() {
                        panel = panel.child(self.list(
                            state.config.clone(),
                            id as usize,
                            c,
                            locked,
                            window,
                            cx,
                        ));
                    }
                }
            }
        }
        let scroll = self.scroll.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(rgb(c.ink))
            .text_size(px(14.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .on_children_prepainted(move |_, w, _| {
                        // Only follow newly focused controls. Manual wheel scrolling
                        // must remain possible while the same button is focused.
                        let Some(bounds) = w.take_autoscroll().filter(|_| reveal) else {
                            return;
                        };
                        let viewport = scroll.bounds();
                        let dy = editor::reveal_offset(
                            viewport.top().into(),
                            viewport.bottom().into(),
                            bounds.top().into(),
                            bounds.bottom().into(),
                        );
                        if dy != 0. {
                            let mut offset = scroll.offset();
                            offset.y += px(dy);
                            scroll.set_offset(offset);
                            w.request_animation_frame();
                        }
                    })
                    .child(panel),
            )
            .child(footer)
    }
}

impl Settings {
    fn list(
        &self,
        base: Arc<Config>,
        index: usize,
        c: Palette,
        locked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let cat = &base.categories[index];
        let category = cat.id;
        let entries: Vec<_> = cat
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.id().is_some() && !item.is_system())
            .collect();
        let mut list = div().flex().flex_col().gap_3().flex_none().child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(glyph(super::orbit::category_icon(cat, index), c.accent))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .child(labels::category(cat).to_owned()),
                )
                .child(
                    self.blocks
                        .action("add", !locked, c, cx)
                        .text_color(rgb(c.accent))
                        .child(label("add"))
                        .when(!locked, |d| {
                            let base = base.clone();
                            d.on_click(cx.listener(move |this, _, w, cx| {
                                this.form = Some(Form::open(
                                    base.clone(),
                                    &base.categories[index],
                                    editor::new_item(category),
                                    w,
                                    cx,
                                ));
                                this.save = Save::Idle;
                                cx.notify();
                            }))
                        }),
                ),
        );
        if entries.is_empty() {
            return list.child(card(c, "emptyTitle").child(label("addFirst")));
        }
        for (i, &(slot, item)) in entries.iter().enumerate() {
            let Some(id) = item.id() else { continue };
            let row_key = |key: &str| gpui::SharedString::from(format!("{key}-{id}"));
            let (target, admin) = match item {
                Item::Folder { path, .. } => (path.as_str(), false),
                Item::Url { url, .. } => (url.as_str(), false),
                Item::App {
                    target,
                    aumid,
                    run_as_admin,
                    ..
                } => (
                    target.as_deref().or(aumid.as_deref()).unwrap_or_default(),
                    *run_as_admin,
                ),
                Item::Command {
                    shell,
                    run_as_admin,
                    ..
                } => (shell.as_str(), *run_as_admin),
                _ => continue,
            };
            let mut actions = div().flex().flex_wrap().items_center().gap_2().child(
                div()
                    .flex_1()
                    .text_xs()
                    .text_color(rgb(c.muted))
                    .child(label(if item.enabled() {
                        "enabled"
                    } else {
                        "disabledItem"
                    }))
                    .when(admin, |d| d.child(label("adminBadge"))),
            );
            for (key, j) in [("moveUp", i.checked_sub(1)), ("moveDown", Some(i + 1))] {
                let neighbor = j.and_then(|j| entries.get(j)).and_then(|(_, it)| it.id());
                if !locked && neighbor.is_none() && self.blocks.active(row_key(key)) {
                    // At the end of the list the move button ceases to be usable.
                    // Keep the same item in view and avoid reversing the last move.
                    let target = self.blocks.handle(row_key("edit"), cx);
                    window.focus(&target);
                }
                let mut control = self
                    .blocks
                    .action(row_key(key), neighbor.is_some() && !locked, c, cx)
                    .child(label(key));
                if let Some(other) = neighbor.filter(|_| !locked) {
                    let patch = Arc::new(Change {
                        base: base.clone(),
                        category,
                        action: Action::Move {
                            id: id.to_owned(),
                            neighbor: other.to_owned(),
                        },
                    });
                    control = control.on_click(cx.listener(move |this, _, _, cx| {
                        this.edit(
                            EditRequest::Change {
                                patch: patch.clone(),
                                overwrite: false,
                            },
                            cx,
                        );
                    }));
                }
                actions = actions.child(control);
            }
            if let Some(key @ crate::icons::Key::Site(_)) =
                crate::icons::Key::item(item).filter(|_| base.settings.search.favicons)
            {
                actions = actions.child(
                    self.blocks
                        .action(row_key("refreshIcon"), !locked, c, cx)
                        .child(label("refreshIcon"))
                        .when(!locked, |d| {
                            d.on_click(cx.listener(move |_, _, _, cx| {
                                super::icons::refresh(key.clone(), cx)
                            }))
                        }),
                );
            }
            let snapshot = base.clone();
            actions = actions.child(
                self.blocks
                    .action(row_key("edit"), !locked, c, cx)
                    .child(label("edit"))
                    .when(!locked, |d| {
                        d.on_click(cx.listener(move |this, _, w, cx| {
                            let cat = &snapshot.categories[index];
                            this.form = Some(Form::open(
                                snapshot.clone(),
                                cat,
                                Some(cat.items[slot].clone()),
                                w,
                                cx,
                            ));
                            this.save = Save::Idle;
                            cx.notify();
                        }))
                    }),
            );
            let active = ["moveUp", "moveDown", "refreshIcon", "edit"]
                .into_iter()
                .any(|key| self.blocks.active(row_key(key)));
            list = list.child(
                style::panel_card(c)
                    .when(active, |d| d.text_color(rgb(c.accent)))
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(super::icons::tile(item, style::tile(c, index), cx))
                            .when(admin, |d| d.child(glyph(9, c.accent)))
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(item.name().unwrap_or_default().to_owned()),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .text_color(rgb(c.muted))
                            .child(target.to_owned()),
                    )
                    .child(actions),
            );
        }
        list
    }
}
