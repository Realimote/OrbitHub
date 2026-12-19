//! Each selection sends one typed edit to the configuration worker.
use super::orbit::{glyph, tint};
use crate::{
    config::{EditError, EditRequest, Preference},
    labels::{self, label},
    runtime,
    theme::Palette,
};
use data_logic::config::{ReducedMotion, ThemeAccent, ThemeMode};
use gpui::{
    div, prelude::*, px, rgb, size, AsyncApp, Bounds, Div, FocusHandle, FontWeight, KeyDownEvent,
    Stateful, Window, WindowBounds, WindowHandle, WindowOptions,
};

#[derive(Default)]
pub struct Session(Option<WindowHandle<Settings>>);
impl Session {
    pub fn refresh(&mut self, cx: &mut AsyncApp, conflicts: u8) {
        if let Some(handle) = self.0 {
            let _ = handle.update(cx, |settings, window, cx| {
                settings.conflicts = conflicts;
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
            .update(|app| Bounds::centered(None, size(px(740.), px(570.)), app))
            .map_err(|e| e.to_string())?;
        let options = WindowOptions {
            window_min_size: Some(size(px(590.), px(400.))),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        self.0 = Some(
            cx.open_window(options, |window, app| {
                window.set_window_title(label("title"));
                app.new(|cx| {
                    let focus = cx.focus_handle();
                    window.focus(&focus);
                    Settings {
                        conflicts,
                        focus,
                        section: Section::General,
                        save: Save::Idle,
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
    Appearance,
}

#[derive(Clone, Copy)]
enum Save {
    Idle,
    Pending,
    Failed,
    Conflict(Preference),
}

struct Settings {
    conflicts: u8,
    focus: FocusHandle,
    section: Section,
    save: Save,
}

fn button(key: &'static str, selected: bool, c: Palette) -> Stateful<Div> {
    div()
        .id(key)
        .tab_index(0)
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(36.))
        .flex_none()
        .px_3()
        .rounded_md()
        .cursor_pointer()
        .border_1()
        .border_color(rgb(if selected { c.accent } else { c.line }))
        .bg(tint(c.surface, c.accent, if selected { 0.14 } else { 0. }))
        .hover(move |s| s.bg(tint(c.surface, c.accent, 0.19)))
        .focus(move |s| s.border_2().border_color(rgb(c.ink)))
}

fn card(c: Palette, title: &'static str) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded_lg()
        .bg(rgb(c.surface))
        .border_1()
        .border_color(rgb(c.line))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(label(title)))
}

impl Settings {
    fn edit(&mut self, request: EditRequest, cx: &mut Context<Self>) {
        if matches!(self.save, Save::Pending) {
            return;
        }
        self.save = Save::Pending;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = runtime::edit(request).await;
            let _ = view.update(cx, |view, cx| {
                view.save = match (request, result) {
                    (_, Ok(())) => Save::Idle,
                    (EditRequest::Set { value, .. }, Err(EditError::Conflict)) => {
                        Save::Conflict(value)
                    }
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
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .w(px(178.))
            .h_full()
            .bg(rgb(c.surface))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .py_3()
                    .child(glyph(5, c.accent))
                    .child(div().font_weight(FontWeight::BOLD).child(label("app"))),
            );
        for (key, section) in [
            ("general", Section::General),
            ("appearance", Section::Appearance),
        ] {
            sidebar = sidebar.child(
                button(key, self.section == section, c)
                    .justify_start()
                    .child(label(key))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.section = section;
                        cx.notify();
                    })),
            );
        }
        sidebar = sidebar
            .child(div().flex_1())
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(c.muted))
                    .child(label("preview")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(c.muted))
                    .child(env!("CARGO_PKG_VERSION")),
            );
        let heading = match self.section {
            Section::General => "general",
            Section::Appearance => "appearance",
        };
        let mut panel = div()
            .id(("panel", self.section as usize))
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .p_6()
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label(heading)),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(c.muted))
                    .child(label(match self.save {
                        Save::Pending => "saving",
                        Save::Failed => "saveFailed",
                        Save::Conflict(_) => "editConflict",
                        Save::Idle if state.recovered => "recovered",
                        Save::Idle => "autoSave",
                    })),
            );
        if let Save::Conflict(value) = self.save {
            panel =
                panel.child(
                    div()
                        .flex()
                        .gap_2()
                        .child(button("reload", false, c).child(label("reload")).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.edit(EditRequest::Reload, cx);
                            }),
                        ))
                        .child(
                            button("overwrite", true, c)
                                .child(label("overwrite"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.edit(
                                        EditRequest::Set {
                                            expected: None,
                                            value,
                                        },
                                        cx,
                                    );
                                })),
                        ),
                );
        }
        for (i, action) in data_logic::config::hotkey::Action::ALL
            .into_iter()
            .enumerate()
        {
            if self.conflicts & (1 << i) != 0 {
                let (combo, field) = action.binding(&settings.hotkeys);
                panel = panel.child(div().text_color(rgb(c.accent)).child(format!(
                    "{} · {} · {} · {}",
                    label("conflict"),
                    field,
                    combo.unwrap_or_default(),
                    label("alternatives")
                )));
            }
        }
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
                            .child(glyph(super::orbit::category_icon(category, i), c.accent))
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .child(labels::category(category).to_owned()),
                            )
                            .child(div().text_color(rgb(c.muted)).child((i + 1).to_string())),
                    );
                }
                panel = panel.child(capsules);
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
            .child(panel)
    }
}
