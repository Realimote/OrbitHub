//! Preferences save immediately. Category and item drafts require explicit save.
mod form;
mod keys;
mod style;
use super::orbit::{glyph, tint};
use crate::editor::{self, Action, Change};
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
    div, prelude::*, px, rgb, size, AsyncApp, Bounds, Div, FocusHandle, FontWeight, KeyDownEvent,
    Window, WindowBounds, WindowHandle, WindowOptions,
};
use std::sync::Arc;
use style::{button, card, primary};

#[derive(Default)]
pub struct Session(Option<WindowHandle<Settings>>);
impl Session {
    pub fn refresh(&mut self, cx: &mut AsyncApp, conflicts: u8) {
        if let Some(handle) = self.0 {
            let _ = handle.update(cx, |settings, window, cx| {
                settings.conflicts = conflicts;
                let latest = runtime::snapshot();
                let changed = settings
                    .form
                    .as_ref()
                    .is_some_and(|f| f.conflicts(&latest.config, cx))
                    || settings
                        .keys
                        .as_ref()
                        .is_some_and(|k| k.base != editor::Hotkeys::read(&latest.config.settings));
                if changed
                    && !matches!(settings.save, Save::Pending | Save::Conflict(_))
                    && !settings.dirty(cx)
                {
                    settings.form = None;
                    settings.keys = None;
                    settings.save = Save::Idle;
                    window.focus(&settings.focus);
                }
                window.set_window_title(label("title"));
                cx.notify();
            });
        }
    }
    pub fn show(&mut self, cx: &mut AsyncApp, conflicts: u8) -> Result<(), String> {
        if self.0.is_some_and(|handle| {
            handle
                .update(cx, |settings, window, cx| {
                    settings.conflicts = conflicts;
                    cx.notify();
                    window.activate_window();
                })
                .is_ok()
        }) {
            return Ok(());
        }
        let bounds = cx
            .update(|app| Bounds::centered(None, size(px(890.), px(706.)), app))
            .map_err(|e| e.to_string())?;
        let options = WindowOptions {
            window_min_size: Some(size(px(590.), px(400.))),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        self.0 = Some(
            cx.open_window(options, |window, app| {
                window.set_window_title(label("title"));
                app.new(|cx: &mut Context<Settings>| {
                    let view = cx.weak_entity();
                    window.on_window_should_close(cx, move |_, app| {
                        view.update(app, |this, cx| {
                            if matches!(this.save, Save::Pending) {
                                return false;
                            }
                            if this.dirty(cx) {
                                if !matches!(this.save, Save::Conflict(_)) {
                                    this.save = Save::Feedback("unsaved");
                                }
                                cx.notify();
                                return false;
                            }
                            true
                        })
                        .unwrap_or(true)
                    });
                    let focus = cx.focus_handle();
                    window.focus(&focus);
                    Settings {
                        conflicts,
                        focus,
                        section: Section::General,
                        save: Save::Idle,
                        form: None,
                        keys: None,
                    }
                })
            })
            .map_err(|e| e.to_string())?,
        );
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    General,
    Files,
    Websites,
    Applications,
    Terminal,
    Hotkeys,
    Appearance,
}

const SECTIONS: [(&str, Section, usize, &str); 7] = [
    ("general", Section::General, 5, "generalIntro"),
    ("filesPage", Section::Files, 0, "filesIntro"),
    ("websitesPage", Section::Websites, 1, "websitesIntro"),
    ("appsPage", Section::Applications, 2, "appsIntro"),
    ("terminalPage", Section::Terminal, 3, "terminalIntro"),
    ("hotkeys", Section::Hotkeys, 6, "keysIntro"),
    ("appearance", Section::Appearance, 7, "appearanceIntro"),
];

fn issue_label(code: IssueCode) -> &'static str {
    match code {
        IssueCode::InvalidHotkey | IssueCode::EmptyHotkey => "invalidCombo",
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

struct Settings {
    conflicts: u8,
    focus: FocusHandle,
    section: Section,
    save: Save,
    form: Option<Form>,
    keys: Option<keys::Keys>,
}

impl Settings {
    fn dirty(&self, cx: &gpui::App) -> bool {
        self.form.as_ref().is_some_and(|f| f.dirty(cx))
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
                        view.form = None;
                        view.keys = None;
                        if let EditRequest::Change { patch, .. } = req {
                            if patch.duplicate(&runtime::snapshot().config) {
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
        let mut row = div().flex().flex_wrap().gap_2();
        for &(key, value) in values {
            let current = value.current(settings);
            let mut option = button(key, current == value, c);
            if let Preference::Accent(accent) = value {
                let color = crate::theme::accent_color(accent, c.dark);
                option = option.child(div().size(px(13.)).rounded_full().bg(rgb(color)));
            }
            if matches!(self.save, Save::Pending | Save::Conflict(_)) {
                option = option.opacity(0.65);
            } else if current != value {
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
        card(c, title).child(row)
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use Preference::{Accent, Language, Mode, Motion};
        let c = super::colors(window);
        let state = runtime::snapshot();
        let settings = &state.config.settings;
        let mut sidebar = div()
            .id("sidebar")
            .overflow_y_scroll()
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .w(px(188.))
            .h_full()
            .border_r_1()
            .border_color(rgb(c.line))
            .bg(rgb(c.surface))
            .child(style::brand(c));
        let editing = self.form.is_some() || self.keys.is_some();
        let locked = editing || matches!(self.save, Save::Pending | Save::Conflict(_));
        for (key, section, icon, _) in SECTIONS {
            if matches!(section, Section::Files | Section::Hotkeys) {
                sidebar = sidebar.child(
                    div()
                        .mt_3()
                        .mb_1()
                        .px_3()
                        .text_xs()
                        .text_color(rgb(c.muted))
                        .child(label(if section == Section::Files {
                            "navShortcuts"
                        } else {
                            "navPreferences"
                        })),
                );
            }
            sidebar = sidebar.child(
                style::nav(key, icon, self.section == section, c)
                    .when(locked && self.section != section, |d| d.opacity(0.55))
                    .when(!locked, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            this.section = section;
                            this.save = Save::Idle;
                            cx.notify();
                        }))
                    }),
            );
        }
        sidebar = sidebar.child(div().flex_1()).child(
            div()
                .px_2()
                .py_3()
                .flex()
                .items_center()
                .gap_2()
                .text_xs()
                .text_color(rgb(c.muted))
                .child(div().size(px(6.)).rounded_full().bg(rgb(c.accent)))
                .child(label("preview"))
                .child(env!("CARGO_PKG_VERSION")),
        );
        let (heading, _, _, intro) = SECTIONS[self.section as usize];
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
                _ if self.section == Section::Hotkeys => "comboHelp",
                _ if self.section == Section::General || self.section == Section::Appearance => {
                    "autoSave"
                }
                _ => "listHelp",
            }
        };
        let mut footer = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .px_5()
            .py_3()
            .border_t_1()
            .border_color(rgb(c.line))
            .bg(rgb(c.surface))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(c.muted))
                    .child(label(status)),
            );
        let blocked = matches!(self.save, Save::Pending);
        if let Some(req) = conflict {
            footer =
                footer.child(
                    div()
                        .flex()
                        .gap_2()
                        .child(button("reload", false, c).child(label("reload")).on_click(
                            cx.listener(|this, _, _, cx| this.edit(EditRequest::Reload, cx)),
                        ))
                        .child(
                            button("overwrite", true, c)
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
        }
        let mut panel = div()
            .id((
                "panel",
                if editing {
                    SECTIONS.len()
                } else {
                    self.section as usize
                },
            ))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .p_5()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .mb_2()
                    .child(
                        div()
                            .text_size(px(24.))
                            .font_weight(FontWeight::BOLD)
                            .child(label(heading)),
                    )
                    .when(!editing, |d| {
                        d.child(div().text_sm().text_color(rgb(c.muted)).child(label(intro)))
                    }),
            );
        for (i, action) in data_logic::config::hotkey::Action::ALL
            .into_iter()
            .enumerate()
        {
            if self.conflicts & (1 << i) != 0 {
                let (combo, _) = action.binding(&settings.hotkeys);
                panel = panel.child(div().text_color(rgb(c.accent)).child(format!(
                    "{} · {} · {} · {}",
                    label("conflict"),
                    label(keys::NAMES[i]),
                    combo.unwrap_or_default(),
                    label("alternatives")
                )));
            }
        }
        if blocked && editing {
            panel = panel.child(label("saving"));
        } else if let Some(form) = &self.form {
            panel = panel.child(form.render(c, cx));
        } else {
            match self.section {
                Section::General => {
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
                    let mut capsules = card(c, "capsules");
                    for (i, category) in state.config.categories.iter().enumerate() {
                        capsules = capsules.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(style::tile(c, super::orbit::category_icon(category, i)))
                                .child(
                                    div()
                                        .flex_1()
                                        .truncate()
                                        .child(labels::category(category).to_owned()),
                                )
                                .child(style::keycap(c, (i + 1).to_string()))
                                .child(button(("capsule", i), false, c).child(label("edit")).when(
                                    !locked,
                                    |d| {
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
                                    },
                                )),
                        );
                    }
                    panel = panel.child(capsules);
                }
                Section::Hotkeys => {
                    panel = panel.child(self.keys_page(editor::Hotkeys::read(settings), c, cx));
                }
                Section::Appearance => {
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
                }
                Section::Files | Section::Websites | Section::Applications | Section::Terminal => {
                    let index = self.section as usize - 1;
                    panel = panel.child(self.list(state.config.clone(), index, c, locked, cx));
                }
            }
        }
        div()
            .size_full()
            .flex()
            .bg(rgb(c.background))
            .text_color(rgb(c.ink))
            .text_sm()
            .track_focus(&self.focus)
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "tab" {
                    if event.keystroke.modifiers.shift {
                        window.focus_prev()
                    } else {
                        window.focus_next()
                    }
                    cx.stop_propagation();
                }
            })
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(panel)
                    .child(footer),
            )
    }
}

impl Settings {
    fn list(
        &self,
        base: Arc<Config>,
        index: usize,
        c: Palette,
        locked: bool,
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
                .child(primary("add", c).child(label("add")).when(!locked, |d| {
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
                })),
        );
        if self.section == Section::Terminal {
            let snapshot = base.clone();
            list = list.child(
                button("addTerminals", false, c)
                    .child(label("addTerminals"))
                    .when(!locked, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            let patch = Change {
                                base: snapshot.clone(),
                                category,
                                action: Action::AddTerminals,
                            };
                            this.edit(
                                EditRequest::Change {
                                    patch: Arc::new(patch),
                                    overwrite: false,
                                },
                                cx,
                            );
                        }))
                    }),
            );
        }
        if entries.is_empty() {
            return list.child(card(c, "emptyTitle").child(label("addFirst")));
        }
        for (i, &(slot, item)) in entries.iter().enumerate() {
            let Some(id) = item.id() else { continue };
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
                let mut control = button((key, i), false, c).child(label(key));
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
                } else {
                    control = control.opacity(0.35);
                }
                actions = actions.child(control);
            }
            let snapshot = base.clone();
            actions = actions.child(button(("edit", i), false, c).child(label("edit")).when(
                !locked,
                |d| {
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
                },
            ));
            list = list.child(
                style::panel_card(c)
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(style::tile(c, index))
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
