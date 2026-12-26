//! Phase 1.2 / 1.3 share one ordinary GPUI window and a session-local model.
use super::diagnostics::{self, Action, Event, SHELL_ROWS};
use crate::labels::label;
use gpui::{
    div, img, prelude::*, px, rgb, AsyncApp, Bounds, Context, Div, Entity, RenderImage, Window,
    WindowBounds, WindowHandle, WindowOptions,
};
use provider_icon::{
    providers::{Diagnostic, Outcome, Provider, ProviderStatus, Report},
    Pixels,
};
use std::{cell::Cell, rc::Rc, sync::Arc, time::Instant};

const BASE: u32 = 0x101720;
const PANEL: u32 = 0x1b2634;
const BUTTON: u32 = 0x304459;
const ACCENT: u32 = 0x74e1d6;
const TEXT: u32 = 0xeff5fa;
const MUTED: u32 = 0xa9bed1;

#[derive(Default)]
pub struct Session {
    window: Option<WindowHandle<Settings>>,
    model: Option<Entity<Settings>>,
    size: Rc<Cell<Option<gpui::Size<gpui::Pixels>>>>,
}

impl Session {
    pub fn refresh(&mut self, _cx: &mut AsyncApp, _conflicts: u8) {}
    pub fn show(
        &mut self,
        cx: &mut AsyncApp,
        _conflicts: u8,
        _system_motion: bool,
        _launcher: WindowHandle<super::view::RingView>,
        _area: Option<crate::layout::EditArea>,
    ) -> Result<(), String> {
        if let Some(handle) = self.window {
            if handle
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
            {
                return Ok(());
            }
        }
        let remembered = self.size.clone();
        let bounds = cx
            .update(|app| {
                let mut extent = remembered.get().unwrap_or(gpui::size(px(850.), px(690.)));
                if let Some(display) = app.primary_display() {
                    let available = display.bounds().size;
                    extent.width = extent.width.min(available.width - px(48.));
                    extent.height = extent.height.min(available.height - px(96.));
                }
                Bounds::centered(None, extent, app)
            })
            .map_err(|e| e.to_string())?;
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(gpui::size(px(640.), px(380.))),
            ..Default::default()
        };
        let handle = cx
            .open_window(options, |window, app| {
                window.set_window_title(label("title"));
                window.on_window_should_close(app, move |window, _| {
                    if let WindowBounds::Windowed(b) | WindowBounds::Maximized(b) =
                        window.window_bounds()
                    {
                        remembered.set(Some(b.size));
                        eprintln!("settings: saved_size={:?}", b.size);
                    }
                    true
                });
                let model = self.model.get_or_insert_with(|| app.new(Settings::new));
                model.update(app, |view, _| view.frame_start = None);
                model.clone()
            })
            .map_err(|e| e.to_string())?;
        self.window = Some(handle);
        eprintln!("settings: opened size={:?}", bounds.size);
        Ok(())
    }
}

type Picture = Option<Arc<RenderImage>>;

fn picture(pixels: Option<Pixels>) -> Picture {
    let p = pixels?;
    let image = image::RgbaImage::from_raw(p.width, p.height, p.bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(image)])))
}

#[derive(Default)]
struct Settings {
    requests: Option<flume::Sender<Action>>,
    busy: bool,
    failed: bool,
    report: Option<Report>,
    frame_start: Option<Instant>,
    icons: [Picture; SHELL_ROWS],
    site: Picture,
    site_status: Option<&'static str>,
}

impl Settings {
    fn new(cx: &mut Context<Self>) -> Self {
        let Ok((requests, events)) = diagnostics::start() else {
            return Self {
                failed: true,
                ..Self::default()
            };
        };
        cx.spawn(async move |view, cx| {
            while let Ok(event) = events.recv_async().await {
                if view.update(cx, |view, cx| view.receive(event, cx)).is_err() {
                    return;
                }
            }
            let _ = view.update(cx, |view, cx| {
                view.requests = None;
                view.busy = false;
                view.failed = true;
                cx.notify();
            });
        })
        .detach();
        Self {
            requests: Some(requests),
            ..Self::default()
        }
    }

    fn receive(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Result(report, start) => {
                let fresh_page = report.checks.len() == 1 && !report.names.is_empty();
                self.frame_start = fresh_page.then_some(start);
                self.report = Some(report);
            }
            Event::Icon(row, pixels) => self.icons[row] = picture(pixels),
            Event::Site(pixels, cached) => {
                if let Some(old) = self.site.take() {
                    cx.drop_image(old, None);
                }
                self.site = picture(pixels);
                self.site_status = Some(match (self.site.is_some(), cached) {
                    (true, true) => label("hit"),
                    (false, true) => label("miss"),
                    (true, false) => label("loaded"),
                    (false, false) => label("fallback"),
                });
            }
            Event::Done(ok) => {
                self.busy = false;
                self.failed = !ok;
            }
        }
        cx.notify();
    }

    fn button(&self, action: Action, text: &'static str, cx: &Context<Self>) -> impl IntoElement {
        let button = div()
            .id(action as usize)
            .rounded_md()
            .px_3()
            .py_2()
            .bg(rgb(BUTTON))
            .text_color(rgb(TEXT))
            .child(text);
        if self.busy || self.requests.is_none() {
            return button.opacity(0.5);
        }
        button
            .cursor_pointer()
            .hover(|style| style.bg(rgb(ACCENT)).text_color(rgb(BASE)))
            .on_click(cx.listener(move |view, _, window, cx| {
                if view.busy {
                    return;
                }
                view.busy = view
                    .requests
                    .as_ref()
                    .is_some_and(|tx| tx.try_send(action).is_ok());
                view.failed = !view.busy;
                if action == Action::Icons {
                    for old in view.icons.iter_mut().filter_map(Option::take) {
                        cx.drop_image(old, Some(window));
                    }
                }
                if matches!(
                    action,
                    Action::Everything | Action::Cache | Action::Empty | Action::Both
                ) {
                    view.report = None;
                    view.frame_start = None;
                }
                cx.notify();
            }))
    }
}

fn diagnosis(check: &Diagnostic) -> String {
    let detail = match check.outcome {
        Some(Outcome::ConnectTimeout) => label("connectTimeout").to_owned(),
        Some(Outcome::Timeout) => label("timeout").to_owned(),
        Some(Outcome::InvalidReply) => label("invalid").to_owned(),
        Some(Outcome::Http(code)) => format!("HTTP {code}"),
        Some(Outcome::Rows(n)) => format!("{} · {n} {}", label("connected"), label("count")),
        _ => match check.status {
            ProviderStatus::Connected => label("connected"),
            ProviderStatus::NotRunning | ProviderStatus::NotInstalled => label("missing"),
            ProviderStatus::IpcDenied => label("denied"),
            ProviderStatus::ApiDisabled => label("disabled"),
            ProviderStatus::Error => label("error"),
        }
        .to_owned(),
    };
    let source = if check.outcome.is_some() {
        format!("{} ms", check.elapsed_ms)
    } else {
        label("cached").to_owned()
    };
    format!(
        "{:?}    {detail}    ·    {source}    ·    {} {} ms",
        check.provider,
        label("ttl"),
        check.ttl_ms
    )
}

fn row() -> Div {
    div().flex().items_center().gap_2().flex_wrap()
}
fn panel() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap_3()
        .p_4()
        .rounded_lg()
        .bg(rgb(PANEL))
}
fn heading(text: &'static str) -> Div {
    div().text_lg().text_color(rgb(TEXT)).child(text)
}
fn preview(image: &Picture, initial: &'static str) -> Div {
    let tile = div()
        .size(px(44.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .bg(rgb(BASE))
        .text_lg()
        .text_color(rgb(ACCENT));
    if let Some(image) = image {
        tile.child(img(image.clone()).size(px(36.)))
    } else {
        tile.child(initial)
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(start) = self.frame_start.take() {
            window.on_next_frame(move |_, _| {
                eprintln!(
                    "settings: everything_page_frame_us={}",
                    start.elapsed().as_micros()
                )
            });
        }
        let status = if self.failed {
            label("failed")
        } else if self.busy {
            label("work")
        } else if self.report.is_some() {
            label("done")
        } else {
            label("ready")
        };
        let mut services = panel()
            .child(
                row()
                    .justify_between()
                    .child(heading(label("services")))
                    .child(label("noListary")),
            )
            .child(
                row()
                    .child(self.button(Action::Everything, label("test"), cx))
                    .child(self.button(Action::Cache, label("cache"), cx))
                    .child(self.button(Action::Empty, label("empty"), cx))
                    .child(self.button(Action::Both, label("both"), cx)),
            );
        if let Some(report) = &self.report {
            for check in &report.checks {
                services = services.child(div().child(diagnosis(check)));
            }
            if let Some(provider) = report.selected {
                services = services.child(div().text_color(rgb(ACCENT)).child(format!(
                    "{}  ·  {:?}",
                    label("chosen"),
                    provider
                )));
                if provider == Provider::Everything && !report.names.is_empty() {
                    let mut names = row();
                    for name in &report.names {
                        names = names.child(
                            div()
                                .w(px(135.))
                                .truncate()
                                .child(name.chars().take(64).collect::<String>()),
                        );
                    }
                    services = services.child(names);
                }
            } else {
                services = services.child(row().child(label("noProvider")).child(self.button(
                    Action::Explorer,
                    label("explorer"),
                    cx,
                )));
            }
        } else {
            services = services.child(label("sample"));
        }
        let mut samples = row().justify_between();
        let titles = [
            "Explorer",
            label("folder"),
            "UWP",
            label("missingFile"),
            label("shortcut"),
        ];
        for (image, title) in self.icons.iter().zip(titles) {
            samples = samples.child(
                div()
                    .flex()
                    .flex_col()
                    .w(px(104.))
                    .items_center()
                    .gap_1()
                    .child(preview(image, "·"))
                    .child(title),
            );
        }
        div()
            .id("settings")
            .size_full()
            .overflow_y_scroll()
            .bg(rgb(BASE))
            .text_color(rgb(MUTED))
            .text_sm()
            .flex()
            .flex_col()
            .gap_3()
            .p_5()
            .child(
                row()
                    .flex_shrink_0()
                    .justify_between()
                    .child(heading(label("title")))
                    .child(label("scope"))
                    .child(div().text_color(rgb(ACCENT)).child(status)),
            )
            .child(services)
            .child(
                panel()
                    .child(
                        row()
                            .justify_between()
                            .child(heading(label("icons")))
                            .child(self.button(Action::Icons, label("load"), cx)),
                    )
                    .child(samples),
            )
            .child(
                panel()
                    .child(
                        row()
                            .justify_between()
                            .child(heading(label("site")))
                            .child(self.site_status.unwrap_or(label("noCheck"))),
                    )
                    .child(
                        row()
                            .child(preview(&self.site, "R"))
                            .child(self.button(Action::RefreshSite, label("refresh"), cx))
                            .child(self.button(Action::CachedSite, label("read"), cx)),
                    )
                    .child(label("policy")),
            )
    }
}
