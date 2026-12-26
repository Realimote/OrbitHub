//! Source snapshots are read only on explicit activation.
use super::{
    card, label, runtime, Action, Blocks, Change, EditRequest, Form, Palette, Save, Settings,
};
use crate::{
    bookmarks,
    import::{Candidates, Choice},
    search,
    ui::input::Input,
};
use data_logic::config::{CategoryId, Item};
use gpui::{canvas, div, point, prelude::*, px, rgb, Div, Entity, PathBuilder, Task, Window};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};

const PAGE: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    Apps,
    Profiles,
    Html,
    Folders,
}

impl Source {
    fn category(self) -> CategoryId {
        match self {
            Self::Apps => CategoryId::Applications,
            Self::Folders => CategoryId::Files,
            Self::Profiles | Self::Html => CategoryId::Websites,
        }
    }
}

pub(super) struct Picker {
    source: Source,
    query: Entity<Input>,
    choices: Candidates,
    transitions: HashMap<usize, (Instant, f32)>,
    page: usize,
    scanning: Option<Task<()>>,
}

/// The worker may have skipped duplicates added since the picker opened.
/// Only refresh icons for new UUIDs, once per website origin.
pub(super) fn import_feedback(
    category: CategoryId,
    drafts: &[Item],
    cx: &mut Context<Settings>,
) -> Save {
    let state = runtime::snapshot();
    let ids: HashSet<_> = state.config.categories[category as usize]
        .items
        .iter()
        .filter_map(Item::id)
        .collect();
    let mut skipped = false;
    let mut icons = HashSet::new();
    for item in drafts {
        if !item.id().is_some_and(|id| ids.contains(id)) {
            skipped = true;
        } else if category == CategoryId::Websites && state.config.settings.search.favicons {
            if let Some(key) = crate::icons::Key::item(item) {
                icons.insert(key);
            }
        }
    }
    for key in icons {
        crate::ui::icons::refresh(key, cx);
    }
    Save::Feedback(if skipped { "skippedExisting" } else { "saved" })
}

impl Settings {
    fn scan_choices(&mut self, refresh: bool, cx: &mut Context<Self>) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        if picker.scanning.is_some() || picker.dirty() {
            return;
        }
        let exclude = runtime::snapshot().config.settings.search.exclude_uninstall;
        let source = picker.source;
        picker.scanning = Some(cx.spawn(async move |view, cx| {
            let choices = match source {
                Source::Folders => runtime::browse_folders().await.map(|paths| {
                    paths.map(|paths| paths.into_iter().map(Choice::folder).collect())
                }),
                Source::Html => runtime::browse_bookmarks()
                    .await
                    .map(|sites| sites.map(|sites| sites.into_iter().map(Choice::Site).collect()))
                    .map_err(|err| match err {
                        bookmarks::ImportError::TooLarge => "htmlTooLarge",
                        bookmarks::ImportError::Format => "htmlFormat",
                        bookmarks::ImportError::Read(_) => "htmlReadError",
                    }),
                Source::Profiles => Ok(Some(
                    cx.background_spawn(async {
                        bookmarks::scan().into_iter().map(Choice::Site).collect()
                    })
                    .await,
                )),
                Source::Apps => {
                    let current = runtime::catalog();
                    let apps = if refresh || current.is_empty() {
                        runtime::rescan().await
                    } else {
                        Some(current)
                    };
                    cx.background_spawn(async move {
                        apps.map(|apps| {
                            search::choices(&apps, exclude)
                                .into_iter()
                                .map(Choice::App)
                                .collect()
                        })
                    })
                    .await
                    .map(Some)
                    .ok_or("scanFailed")
                }
            };
            let choices = cx
                .background_spawn(async move {
                    let state = runtime::snapshot();
                    let existing = &state.config.categories[source.category() as usize].items;
                    choices.map(|rows| rows.map(|rows| Candidates::new(rows, existing)))
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                if let Some(picker) = &mut this.picker {
                    picker.scanning = None;
                    match choices {
                        Ok(Some(mut choices)) => {
                            let query = &picker.query.read(cx).line.text;
                            if !query.is_empty() {
                                choices.filter(query);
                            }
                            picker.transitions.clear();
                            picker.choices = choices;
                            picker.page = 0;
                        }
                        Ok(None) if picker.choices.is_empty() => this.picker = None,
                        Ok(None) => {}
                        Err(key) => {
                            this.save = Save::Feedback(key);
                            if picker.choices.is_empty() {
                                this.picker = None;
                            }
                        }
                    }
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn open_picker(&mut self, source: Source, w: &mut Window, cx: &mut Context<Self>) {
        let query = Input::new("", cx);
        w.focus(&query.read(cx).focus);
        cx.observe(&query, |this, input, cx| {
            if let Some(picker) = this.picker.as_mut().filter(|p| p.query == input) {
                picker.choices.filter(&input.read(cx).line.text);
                picker.page = 0;
                cx.notify();
            }
        })
        .detach();
        self.picker = Some(Picker {
            query,
            source,
            choices: Candidates::default(),
            transitions: HashMap::new(),
            page: 0,
            scanning: None,
        });
        self.save = Save::Idle;
        self.scan_choices(false, cx);
    }
}

impl Picker {
    pub(super) fn dirty(&self) -> bool {
        self.choices.count() != 0
    }

    pub(super) fn actions(&self, blocks: &Blocks, c: Palette, cx: &mut Context<Settings>) -> Div {
        let count = self.choices.count();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                blocks
                    .action("saveSelection", count > 0, c, cx)
                    .text_color(rgb(c.accent))
                    .child(format!("{} ({count})", label("saveSelection")))
                    .when(count > 0, |d| {
                        d.on_click(cx.listener(|this, _, _, cx| {
                            let Some(p) = &this.picker else { return };
                            if !p.dirty() || p.scanning.is_some() {
                                return;
                            }
                            let patch = Change {
                                base: runtime::snapshot().config.clone(),
                                category: p.source.category(),
                                action: Action::Import(p.choices.drafts()),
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
            )
            .when(count == 1, |row| {
                row.child(
                    blocks
                        .button("editSelection", false, c, cx)
                        .child(label("edit"))
                        .on_click(cx.listener(|this, _, w, cx| {
                            let Some(p) = &this.picker else { return };
                            if p.choices.count() != 1 {
                                return;
                            }
                            let base = runtime::snapshot().config.clone();
                            let cat = &base.categories[p.source.category() as usize];
                            this.form = Some(Form::open(
                                base.clone(),
                                cat,
                                p.choices.drafts().pop(),
                                w,
                                cx,
                            ));
                            this.save = Save::Idle;
                            cx.notify();
                        })),
                )
            })
            .child(
                blocks
                    .button("cancel", false, c, cx)
                    .child(label("cancel"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.picker = None;
                        this.save = Save::Idle;
                        w.focus(&this.focus);
                        cx.notify();
                    })),
            )
    }

    fn progress(&self, i: usize, motion: bool) -> f32 {
        let end = if self.choices.checked(i) { 1. } else { 0. };
        self.transitions.get(&i).map_or(end, |(start, from)| {
            from + (end - from) * crate::theme::section_progress(start.elapsed(), motion)
        })
    }

    pub(super) fn render(
        &mut self,
        blocks: &Blocks,
        c: Palette,
        motion: bool,
        w: &mut Window,
        cx: &mut Context<Settings>,
    ) -> Div {
        self.transitions
            .retain(|_, (start, _)| crate::theme::section_progress(start.elapsed(), motion) < 1.);
        if !self.transitions.is_empty() {
            w.request_animation_frame();
        }
        let category = self.source.category();
        let sites = category == CategoryId::Websites;
        let folders = self.source == Source::Folders;
        let matches = &self.choices.matches;
        let pages = matches.len().div_ceil(PAGE).max(1);
        let page = self.page.min(pages - 1);
        let mut controls = div().flex().flex_wrap().items_center().gap_2();
        if self.scanning.is_some() {
            controls = controls.child(label(if folders {
                "pickFolders"
            } else if sites {
                "readingBookmarks"
            } else {
                "scanning"
            }));
        } else {
            let refresh = match self.source {
                Source::Folders => "pickFolders",
                Source::Apps => "refreshIndex",
                Source::Profiles => "refreshBookmarks",
                Source::Html => "pickHtml",
            };
            controls = controls.child(
                blocks
                    .action(refresh, !self.dirty(), c, cx)
                    .child(label(refresh))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.save = Save::Idle;
                        this.scan_choices(true, cx);
                    })),
            );
        }
        if pages > 1 {
            controls = controls.child(
                div()
                    .text_color(rgb(c.muted))
                    .child(format!("{} / {pages}", page + 1)),
            );
            for (key, next) in [
                ("prevPage", page.checked_sub(1)),
                ("nextPage", (page + 1 < pages).then_some(page + 1)),
            ] {
                controls = controls.child(
                    blocks
                        .action(key, next.is_some(), c, cx)
                        .child(label(key))
                        .when_some(next, |d, next| {
                            d.on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(p) = &mut this.picker {
                                    p.page = next;
                                    cx.notify();
                                }
                            }))
                        }),
                );
            }
        }
        let mut list = card(
            c,
            if folders {
                "filterFolders"
            } else if sites {
                "filterBookmarks"
            } else {
                "filterApps"
            },
        )
        .child(blocks.input(&self.query, cx))
        .child(controls);
        if self.choices.skipped > 0 {
            list = list.child(div().text_xs().text_color(rgb(c.muted)).child(format!(
                "{} · {}",
                label("skippedExisting"),
                self.choices.skipped
            )));
            if self.choices.is_empty() {
                return list;
            }
        }
        if self.source == Source::Html && self.choices.is_empty() && self.scanning.is_none() {
            return list.child(label("htmlEmpty"));
        }
        if matches.is_empty() && self.scanning.is_none() {
            return list.child(label(if folders {
                "noFolders"
            } else if sites {
                "noBookmarks"
            } else {
                "noApps"
            }));
        }
        for &i in matches.iter().skip(page * PAGE).take(PAGE) {
            let choice = self.choices.row(i);
            let mut row = div()
                .when(blocks.active(("pickRow", i)), |d| {
                    d.text_color(rgb(c.accent))
                })
                .flex()
                .items_center()
                .gap_2()
                .border_t_1()
                .border_color(rgb(c.line))
                .pt_2();
            let (name, target) = choice.fields();
            let icon = match choice {
                Choice::App(a) if !a.packaged => {
                    crate::ui::icons::lookup(crate::icons::Key::Shell(a.launch.clone()), cx)
                }
                _ => None,
            }
            .map(crate::ui::icons::element)
            .unwrap_or_else(|| super::glyph(category as usize, c.accent).into_any_element());
            row = row
                .child(div().size(px(22.)).flex_none().child(icon))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(name.to_owned()))
                        .child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(rgb(c.muted))
                                .child(target.to_owned()),
                        ),
                )
                .child(
                    blocks
                        .action(("pickRow", i), self.scanning.is_none(), c, cx)
                        .h(px(40.))
                        .child(mark(c, self.progress(i, motion)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.picker.as_mut().filter(|p| p.scanning.is_none()) {
                                let from = p.progress(i, motion);
                                p.choices.toggle(i);
                                p.transitions.insert(i, (Instant::now(), from));
                                cx.notify();
                            }
                        })),
                );
            list = list.child(row);
        }
        list
    }
}

/// The two diagonal strokes meet at the heel of the tick. Reversing a
/// transition starts at the current geometry, including on rapid clicks.
fn mark(c: Palette, t: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let at = |x, y| bounds.origin + point(px(x), px(y));
            let mut path = PathBuilder::stroke(px(3.2));
            path.move_to(at(5. - 2. * t, 5. + 9. * t));
            path.line_to(at(23. - 12. * t, 23. - t));
            path.move_to(at(5. + 6. * t, 23. - t));
            path.line_to(at(23. + 2. * t, 5. + t));
            if let Ok(path) = path.build() {
                window.paint_path(path, super::tint(c.muted, c.accent, t));
            }
        },
    )
    .size(px(28.))
    .flex_none()
}
