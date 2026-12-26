use super::*;
use crate::{launch, ui::input::Input};
use data_logic::config::{SearchEngine, Settings as Preferences};
use provider_logic::probe_cache::ProviderStatus;

#[derive(Default)]
pub(super) struct Controls {
    pub(super) port: Option<(u16, gpui::Entity<Input>)>,
    testing: bool,
    tested: Option<(bool, bool, u16)>,
}

fn status(state: Option<ProviderStatus>) -> &'static str {
    use ProviderStatus::*;
    match state {
        Some(Connected) => "connected",
        Some(NotRunning) => "notRunning",
        Some(ApiDisabled) => "apiDisabled",
        Some(IpcDenied) => "denied",
        Some(NotInstalled) => "notInstalled",
        Some(Error) => "probeFailed",
        None => "untested",
    }
}

fn note(c: Palette, key: &'static str) -> Div {
    div().text_sm().text_color(rgb(c.muted)).child(label(key))
}
impl Settings {
    pub(super) fn switch(
        &self,
        key: &'static str,
        enabled: bool,
        value: Preference,
        c: Palette,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let control = self.blocks.toggle(key, enabled, !locked, c, cx);
        if locked {
            return control;
        }
        let expected = Some(value.current(&runtime::snapshot().config.settings));
        control.on_click(
            cx.listener(move |this, _, _, cx| this.edit(EditRequest::Set { expected, value }, cx)),
        )
    }

    pub(super) fn startup(
        &self,
        settings: &Preferences,
        c: Palette,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let startup = &settings.startup;
        let mut section = card(c, "startup");
        if runtime::portable() {
            section = section.child(note(c, "portable"));
        } else {
            section = section
                .child(self.switch(
                    "autostart",
                    startup.autostart,
                    Preference::Autostart(!startup.autostart),
                    c,
                    locked,
                    cx,
                ))
                .when(runtime::startup_error(), |d| {
                    d.child(note(c, "startupError"))
                });
        }
        section.child(self.switch(
            "showOnStart",
            startup.show_on_start,
            Preference::Show(!startup.show_on_start),
            c,
            locked,
            cx,
        ))
    }

    fn open_link(
        &self,
        key: &'static str,
        url: &'static str,
        c: Palette,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        self.blocks
            .button(key, false, c, cx)
            .child(label(key))
            .on_click(cx.listener(move |this, _, _, cx| this.open(launch::Request::Link(url), cx)))
    }
    fn open(&self, request: launch::Request, cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            let result = runtime::launch(request).await;
            if result.is_err() {
                let _ = view.update(cx, |this, cx| {
                    if matches!(this.save, Save::Idle | Save::Feedback(_)) {
                        this.save = Save::Feedback(launch::feedback(&result));
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }
    pub(super) fn about(&self, c: Palette, cx: &mut Context<Self>) -> Div {
        let build = format!(
            "{} {} · Windows x64 · MIT",
            label("app"),
            env!("CARGO_PKG_VERSION")
        );
        let diagnostics = format!(
            "{}\n{} · {} / {}\n{} · {}",
            build,
            label(if runtime::portable() {
                "portableMode"
            } else {
                "installedMode"
            }),
            label(status(runtime::providers()[0])),
            label(status(runtime::providers()[1])),
            label("catalog"),
            runtime::catalog().len()
        );
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                card(c, "app")
                    .child(build)
                    .child(note(c, "credits"))
                    .child(self.open_link(
                        "github",
                        "https://github.com/Realimote/OrbitHub",
                        c,
                        cx,
                    )),
            )
            .child(
                card(c, "diagnostics").child(note(c, "privacy")).child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            self.blocks
                                .button("logs", false, c, cx)
                                .child(label("logs"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(path) = runtime::log_dir() {
                                        this.open(launch::Request::LogFolder(path), cx);
                                    }
                                })),
                        )
                        .child(
                            self.blocks
                                .button("copyInfo", false, c, cx)
                                .child(label("copyInfo"))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        diagnostics.clone(),
                                    ))
                                })),
                        ),
                ),
            )
            .child(card(c, "hotkeys").child(note(c, "keyReference")))
    }

    pub(super) fn test_providers(&mut self, cx: &mut Context<Self>) {
        if self.search.testing {
            return;
        }
        self.search.testing = true;
        let settings = runtime::snapshot().config.settings.search.clone();
        self.search.tested = Some((
            settings.everything.enabled,
            settings.listary.enabled,
            settings.listary.port,
        ));
        cx.spawn(async move |view, cx| {
            runtime::file_search(settings, None).await;
            let _ = view.update(cx, |this, cx| {
                this.search.testing = false;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn search_page(
        &mut self,
        settings: &Preferences,
        c: Palette,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let s = &settings.search;
        if self.tool == Tool::Engine {
            let engines = [
                SearchEngine::Bing,
                SearchEngine::Google,
                SearchEngine::DuckDuckGo,
                SearchEngine::Baidu,
            ]
            .map(|e| (crate::search::engine_key(e), Preference::Engine(e)));
            return self.choices(c, settings, "engine", &engines, cx);
        }
        if self.tool == Tool::Index {
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    card(c, "catalog")
                        .child(self.switch(
                            "exclude",
                            s.exclude_uninstall,
                            Preference::Exclude(!s.exclude_uninstall),
                            c,
                            locked,
                            cx,
                        ))
                        .child(
                            self.blocks
                                .action("refreshIndex", !locked, c, cx)
                                .child(label("refreshIndex"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if !matches!(this.save, Save::Pending | Save::Conflict(_)) {
                                        this.save = Save::Feedback(if runtime::refresh_catalog() {
                                            "queued"
                                        } else {
                                            "probeFailed"
                                        });
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(note(c, "limits")),
                )
                .child(
                    card(c, "websites")
                        .child(self.switch(
                            "favicons",
                            s.favicons,
                            Preference::Favicons(!s.favicons),
                            c,
                            locked,
                            cx,
                        ))
                        .child(note(c, "faviconsHelp")),
                );
        }
        let flags = (s.everything.enabled, s.listary.enabled, s.listary.port);
        if self.search.tested != Some(flags) {
            self.test_providers(cx);
        }
        if self.search.port.as_ref().is_some_and(|(base, input)| {
            *base != s.listary.port && input.read(cx).line.text == base.to_string()
        }) {
            self.search.port = None;
        }
        let testing = self.search.testing;
        let disabled = locked || testing;
        let mut providers = card(c, "providers");
        for (i, (name, on, value, help, link, url)) in [
            (
                "everything",
                s.everything.enabled,
                Preference::Everything(!s.everything.enabled),
                "everythingHelp",
                "getEverything",
                "https://www.voidtools.com/",
            ),
            (
                "listary",
                s.listary.enabled,
                Preference::Listary(!s.listary.enabled),
                "listaryHelp",
                "getListary",
                "https://www.listary.com/",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let state = if on {
                status(runtime::providers()[i])
            } else {
                "disabledItem"
            };
            providers = providers
                .child(self.switch(name, on, value, c, disabled, cx))
                .child(note(c, help))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(label(state))
                        .child(self.open_link(link, url, c, cx)),
                );
        }
        let (base, port) = self
            .search
            .port
            .get_or_insert_with(|| (s.listary.port, Input::new(&s.listary.port.to_string(), cx)));
        let base = *base;
        let port = port.clone();
        providers = providers
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(label("port"))
                    .child(div().w(px(96.)).child(self.blocks.input(&port, cx)))
                    .child(
                        self.blocks
                            .action("savePort", !disabled, c, cx)
                            .child(label("save"))
                            .when(!disabled, |d| {
                                d.on_click(cx.listener(move |this, _, _, cx| {
                                    let line = &port.read(cx).line;
                                    if line.mark.is_some() {
                                        return;
                                    }
                                    match line.text.trim().parse::<u16>() {
                                        Ok(value) if value != 0 => this.edit(
                                            EditRequest::Set {
                                                expected: Some(Preference::Port(base)),
                                                value: Preference::Port(value),
                                            },
                                            cx,
                                        ),
                                        _ => {
                                            this.save = Save::Feedback("badPort");
                                            cx.notify();
                                        }
                                    }
                                }))
                            }),
                    )
                    .child(
                        self.blocks
                            .action("testProviders", !disabled, c, cx)
                            .text_color(rgb(c.accent))
                            .child(label(if testing {
                                "testingProviders"
                            } else {
                                "testProviders"
                            }))
                            .when(!disabled, |d| {
                                d.on_click(
                                    cx.listener(move |this, _, _, cx| this.test_providers(cx)),
                                )
                            }),
                    ),
            )
            .child(
                self.blocks
                    .action("resetPort", !locked, c, cx)
                    .child(label("cancel"))
                    .when(!locked, |d| {
                        d.on_click(cx.listener(|this, _, w, cx| {
                            this.search.port = None;
                            this.save = Save::Idle;
                            w.focus(&this.focus);
                            cx.notify();
                        }))
                    }),
            )
            .child(note(c, "explorerHelp"));
        providers
    }
}
