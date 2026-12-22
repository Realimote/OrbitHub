//! Browse the catalog without launching anything or touching the config.
use super::{button, card, label, runtime, Form, Palette, Save, Settings};
use crate::{bookmarks, search, ui::input::Input};
use data_logic::config::{CategoryId, Item};
use gpui::{div, prelude::*, px, rgb, Div, Entity, Task, Window};

const PAGE: usize = 8;
#[derive(Clone)]
enum Choice {
    App(search::App),
    Site(bookmarks::Bookmark),
}
impl Choice {
    fn fields(&self) -> (&str, &str) {
        match self {
            Self::App(app) => (&app.name, &app.launch),
            Self::Site(site) => (&site.name, &site.url),
        }
    }
    fn draft(&self) -> Option<Item> {
        match self {
            Self::App(app) => Some(app.draft()),
            Self::Site(site) => site.draft(),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    Apps,
    Profiles,
    Html,
}

pub(super) struct Picker {
    pub(super) source: Source,
    query: Entity<Input>,
    choices: Vec<Choice>,
    page: usize,
    scanning: Option<Task<()>>,
}

impl Settings {
    fn scan_choices(&mut self, refresh: bool, cx: &mut Context<Self>) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        let exclude = runtime::snapshot().config.settings.search.exclude_uninstall;
        let source = picker.source;
        picker.scanning = Some(cx.spawn(async move |view, cx| {
            let choices = match source {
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
            let _ = view.update(cx, |this, cx| {
                if let Some(picker) = &mut this.picker {
                    picker.scanning = None;
                    match choices {
                        Ok(Some(choices)) => {
                            picker.choices = choices;
                            picker.page = 0;
                        }
                        Ok(None) if picker.choices.is_empty() => this.picker = None,
                        Ok(None) => {}
                        Err(key) => {
                            this.save = Save::Feedback(key);
                            if source == Source::Html {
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
        cx.observe(&query, |this, _, cx| {
            if let Some(picker) = &mut this.picker {
                picker.page = 0;
                cx.notify();
            }
        })
        .detach();
        self.picker = Some(Picker {
            query,
            source,
            choices: vec![],
            page: 0,
            scanning: None,
        });
        self.save = Save::Idle;
        self.scan_choices(false, cx);
    }
}

impl Picker {
    pub(super) fn render(&self, c: Palette, cx: &mut Context<Settings>) -> Div {
        let sites = self.source != Source::Apps;
        let query = self.query.read(cx).line.text.trim().to_lowercase();
        let matches: Vec<_> = self
            .choices
            .iter()
            .filter(|choice| {
                let (name, target) = choice.fields();
                query.is_empty()
                    || name.to_lowercase().contains(&query)
                    || target.to_lowercase().contains(&query)
            })
            .collect();
        let pages = matches.len().div_ceil(PAGE).max(1);
        let page = self.page.min(pages - 1);
        let mut controls = div().flex().flex_wrap().items_center().gap_2().child(
            button("cancel", false, c)
                .child(label("cancel"))
                .on_click(cx.listener(|this, _, w, cx| {
                    this.picker = None;
                    this.save = Save::Idle;
                    w.focus(&this.focus);
                    cx.notify();
                })),
        );
        if self.scanning.is_some() {
            controls = controls.child(label(if sites {
                "readingBookmarks"
            } else {
                "scanning"
            }));
        } else {
            let refresh = match self.source {
                Source::Apps => "refreshIndex",
                Source::Profiles => "refreshBookmarks",
                Source::Html => "pickHtml",
            };
            controls = controls.child(button(refresh, false, c).child(label(refresh)).on_click(
                cx.listener(|this, _, _, cx| {
                    this.save = Save::Idle;
                    this.scan_choices(true, cx);
                }),
            ));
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
                    button(key, false, c)
                        .child(label(key))
                        .when_some(next, |d, next| {
                            d.on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(p) = &mut this.picker {
                                    p.page = next;
                                    cx.notify();
                                }
                            }))
                        })
                        .when(next.is_none(), |d| d.opacity(0.5)),
                );
            }
        }
        let mut list = card(
            c,
            if sites {
                "filterBookmarks"
            } else {
                "filterApps"
            },
        )
        .child(self.query.clone())
        .child(controls);
        if self.source == Source::Html && self.choices.is_empty() && self.scanning.is_none() {
            return list.child(label("htmlEmpty"));
        }
        if matches.is_empty() && self.scanning.is_none() {
            return list.child(label(if sites { "noBookmarks" } else { "noApps" }));
        }
        for (i, choice) in matches.into_iter().skip(page * PAGE).take(PAGE).enumerate() {
            let choice = choice.clone();
            let mut row = div()
                .flex()
                .items_center()
                .gap_2()
                .border_t_1()
                .border_color(rgb(c.line))
                .pt_2();
            let (name, target) = choice.fields();
            let category = if sites {
                CategoryId::Websites
            } else {
                CategoryId::Applications
            };
            let icon = match &choice {
                Choice::App(a) if !a.packaged => {
                    crate::ui::icons::lookup(crate::icons::Key::Shell(a.launch.clone()), cx)
                }
                _ => None,
            }
            .map(crate::ui::icons::element)
            .unwrap_or_else(|| {
                super::glyph(if sites { 1 } else { 2 }, c.accent).into_any_element()
            });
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
                    button(("chooseApp", i), false, c)
                        .child(label("chooseApp"))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            let base = runtime::snapshot().config.clone();
                            if let Some(cat) = base.categories.iter().find(|cat| cat.id == category)
                            {
                                this.form =
                                    Some(Form::open(base.clone(), cat, choice.draft(), w, cx));
                                this.picker = None;
                                this.save = Save::Idle;
                                cx.notify();
                            }
                        })),
                );
            list = list.child(row);
        }
        list
    }
}
