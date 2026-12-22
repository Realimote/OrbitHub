//! Browse the catalog without launching anything or touching the config.
use super::{button, card, label, runtime, Form, Palette, Save, Settings};
use crate::{search, ui::input::Input};
use gpui::{div, prelude::*, px, rgb, Div, Entity, Task, Window};

const PAGE: usize = 8;
pub(super) struct Picker {
    query: Entity<Input>,
    apps: Vec<search::App>,
    page: usize,
    scanning: Option<Task<()>>,
}

impl Settings {
    fn scan_apps(&mut self, refresh: bool, cx: &mut Context<Self>) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        let exclude = runtime::snapshot().config.settings.search.exclude_uninstall;
        picker.scanning = Some(cx.spawn(async move |view, cx| {
            let current = runtime::catalog();
            let apps = if refresh || current.is_empty() {
                runtime::rescan().await
            } else {
                Some(current)
            };
            let choices = cx
                .background_spawn(async move { apps.map(|apps| search::choices(&apps, exclude)) })
                .await;
            let _ = view.update(cx, |this, cx| {
                if let Some(picker) = &mut this.picker {
                    picker.scanning = None;
                    if let Some(apps) = choices {
                        picker.apps = apps;
                        picker.page = 0;
                    } else {
                        this.save = Save::Feedback("scanFailed");
                    }
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn open_picker(&mut self, w: &mut Window, cx: &mut Context<Self>) {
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
            apps: vec![],
            page: 0,
            scanning: None,
        });
        self.save = Save::Idle;
        self.scan_apps(false, cx);
    }
}

impl Picker {
    pub(super) fn render(&self, c: Palette, cx: &mut Context<Settings>) -> Div {
        let query = self.query.read(cx).line.text.trim().to_lowercase();
        let matches: Vec<_> = self
            .apps
            .iter()
            .filter(|app| {
                query.is_empty()
                    || app.name.to_lowercase().contains(&query)
                    || app.launch.to_lowercase().contains(&query)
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
            controls = controls.child(label("scanning"));
        } else {
            controls = controls.child(
                button("refreshIndex", false, c)
                    .child(label("refreshIndex"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.save = Save::Idle;
                        this.scan_apps(true, cx);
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
        let mut list = card(c, "filterApps")
            .child(self.query.clone())
            .child(controls);
        if matches.is_empty() && self.scanning.is_none() {
            return list.child(label("noApps"));
        }
        for (i, app) in matches.into_iter().skip(page * PAGE).take(PAGE).enumerate() {
            let app = app.clone();
            let mut row = div()
                .flex()
                .items_center()
                .gap_2()
                .border_t_1()
                .border_color(rgb(c.line))
                .pt_2();
            let icon = (!app.packaged)
                .then(|| crate::icons::Key::Shell(app.launch.clone()))
                .and_then(|key| crate::ui::icons::lookup(key, cx))
                .map(crate::ui::icons::element)
                .unwrap_or_else(|| super::glyph(2, c.accent).into_any_element());
            row = row
                .child(div().size(px(22.)).flex_none().child(icon))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(app.name.clone()))
                        .child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(rgb(c.muted))
                                .child(app.launch.clone()),
                        ),
                )
                .child(
                    button(("chooseApp", i), false, c)
                        .child(label("chooseApp"))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            let base = runtime::snapshot().config.clone();
                            if let Some(cat) = base
                                .categories
                                .iter()
                                .find(|cat| cat.id == data_logic::config::CategoryId::Applications)
                            {
                                this.form =
                                    Some(Form::open(base.clone(), cat, Some(app.draft()), w, cx));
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
