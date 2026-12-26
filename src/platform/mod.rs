//! Windows implementation of the A-007 minimal GPUI launcher window.
//!
//! One GPUI window is created hidden at startup and kept alive for the whole
//! process life, so GPUI's message-based executor always has a window to deliver
//! wake-ups to. Each trigger repositions it under the cursor (cursor monitor,
//! per-monitor DPI, work-area clamp) and verifies keyboard focus before
//! revealing it. Closing hides the launcher and returns focus when appropriate.
//!
//! Everything here is **implemented, pending real-Windows verification**
//! (A-004: this box is Linux; the exe is cross-compiled, not executed).

pub mod command;
mod drag;
pub mod error;
pub mod hook;
pub mod interop;
pub(crate) mod policy;
use crate::ui::{settings, view};

pub mod state;
mod takeover;
pub mod tray;

use crate::activation::Page;
use crate::labels::label;
use crate::metrics::Metrics;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    point, px, size, App, AppContext, Application, AsyncApp, Bounds, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowKind, WindowOptions,
};
use windows::Win32::Foundation::HWND;

use command::{Command, TriggerKind};
use error::{PlatformError, PlatformResult};
use state::SharedWindowState;
use tray::TrayControl;
use view::RingView;

use crate::layout::{self, RING_DIAMETER_LOGICAL};

/// Shared monotonic origin for the tray, policy transitions and launcher.
pub(crate) fn elapsed_ms() -> u128 {
    static ORIGIN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed().as_millis()
}

pub type ConfigSink = Box<dyn Fn(Arc<data_logic::config::Config>, bool) + Send>;

/// Run until the user quits from the tray.
pub fn run(watch: impl FnOnce(ConfigSink) -> std::io::Result<()>) -> PlatformResult<()> {
    elapsed_ms();
    let outcome = Rc::new(RefCell::new(None::<PlatformError>));
    let outcome_slot = Rc::clone(&outcome);
    let (tx, rx) = flume::unbounded();
    let shared = Arc::new(SharedWindowState::new());
    let tray = tray::spawn(tx.clone(), shared.clone())?;
    let control = tray.clone();
    watch(Box::new(move |config, recovered| {
        let _ = control.send(TrayControl::ConfigChanged { config, recovered });
    }))
    .map_err(|source| PlatformError::Thread {
        name: "orbit-config",
        source,
    })?;
    Application::new().run(move |cx: &mut App| {
        if let Err(err) = start(cx, tx, rx, shared, tray) {
            *outcome_slot.borrow_mut() = Some(err);
            cx.quit();
        }
    });

    let init_error = outcome.borrow_mut().take();
    match init_error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

fn start(
    cx: &mut App,
    command_tx: flume::Sender<Command>,
    command_rx: flume::Receiver<Command>,
    shared: Arc<SharedWindowState>,
    tray: flume::Sender<TrayControl>,
) -> PlatformResult<()> {
    let (window, hwnd) = create_window(cx, command_tx.clone())?;
    let _ = tray.send(TrayControl::Ready);
    if std::env::args_os().nth(1).as_deref() == Some("--settings".as_ref()) {
        let _ = command_tx.try_send(Command::Settings);
    } else if crate::runtime::show_on_start() {
        let _ = command_tx.try_send(Command::Trigger {
            kind: TriggerKind::Tray,
            started: Instant::now(),
        });
    }
    let launcher = Launcher {
        window,
        hwnd,
        shared,
        previous_foreground: None,
        tray,
        commands: command_tx,
        metrics: Metrics::default(),
        page: None,
        closing: None,
    };

    cx.spawn(async move |cx: &mut AsyncApp| {
        run_controller(cx, launcher, command_rx).await;
    })
    .detach();

    Ok(())
}

/// Create the hidden launcher window on the cursor's monitor.
fn create_window(
    cx: &mut App,
    commands: flume::Sender<Command>,
) -> PlatformResult<(WindowHandle<RingView>, HWND)> {
    let (cursor_x, cursor_y) = interop::cursor_position()?;
    let monitor = interop::monitor_from_point(cursor_x, cursor_y);
    let scale = interop::monitor_scale_factor(monitor)?;
    let work = interop::monitor_work_area(monitor)?;
    let display_index = interop::display_index_for_monitor(monitor)?;
    let display_id = cx
        .displays()
        .get(display_index)
        .ok_or(PlatformError::NoDisplay)?
        .id();

    let physical = layout::physical_ring_size(RING_DIAMETER_LOGICAL, scale);
    let rect = layout::place_at_cursor(cursor_x, cursor_y, physical, &work);
    let logical = layout::to_logical(&rect, scale);
    let bounds = Bounds::new(
        point(px(logical.x), px(logical.y)),
        size(px(logical.width), px(logical.height)),
    );

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        // Skip GPUI 0.2.2's custom WM_NCCALCSIZE insets. The launcher
        // strips the native caption before showing its first frame.
        titlebar: Some(gpui::TitlebarOptions::default()),
        // Focus is acquired manually when the window is shown (criterion 4).
        focus: false,
        // Never flash up at startup: only a hotkey/tray trigger shows it.
        show: false,
        // `PopUp` maps to a borderless overlapped window with WS_EX_TOOLWINDOW
        // (no WS_POPUP, so the Zed #14063 crash mode is avoided).
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: Some(display_id),
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: None,
        window_min_size: None,
        window_decorations: None,
        tabbing_identifier: None,
    };

    let window = cx
        .open_window(options, move |window, cx| {
            cx.new(|cx| RingView::new(cx, window, commands))
        })
        .map_err(|err| PlatformError::Gpui(err.to_string()))?;

    let hwnd = window
        .update(cx, |_view, window, _cx| interop::window_hwnd(window))
        .map_err(|err| PlatformError::Gpui(err.to_string()))??;

    interop::apply_launcher_styles(hwnd)?;
    window
        .update(cx, |view, window, _cx| {
            window.set_background_appearance(WindowBackgroundAppearance::Transparent);
            window.focus(view.focus_handle());
            window.refresh();
        })
        .map_err(|err| PlatformError::Gpui(err.to_string()))?;

    Ok((window, hwnd))
}

/// The launcher window plus the state needed to show/close it on triggers.
struct Launcher {
    window: WindowHandle<RingView>,
    hwnd: HWND,
    shared: Arc<SharedWindowState>,
    previous_foreground: Option<HWND>,
    tray: flume::Sender<TrayControl>,
    commands: flume::Sender<Command>,
    metrics: Metrics,
    page: Option<Page>,
    closing: Option<crate::activation::Dismissal>,
}

impl Launcher {
    /// Reposition under the cursor and reveal after acquiring focus.
    ///
    /// `Ok(false)` means focus failed. The window stays visually hidden and a
    /// toast reports the failed activation.
    async fn open(
        &mut self,
        cx: &mut AsyncApp,
        kind: TriggerKind,
        started: Instant,
    ) -> PlatformResult<bool> {
        let (cursor_x, cursor_y) = interop::cursor_position()?;
        let monitor = interop::monitor_from_point(cursor_x, cursor_y);
        let scale = interop::monitor_scale_factor(monitor)?;
        let work = interop::monitor_work_area(monitor)?;
        let physical = layout::physical_ring_size(RING_DIAMETER_LOGICAL, scale);
        let rect = layout::place_at_cursor(cursor_x, cursor_y, physical, &work);

        let id = self.metrics.attempts + 1;
        let previous = interop::foreground_window();
        self.previous_foreground = previous;
        if let Err(err) = interop::stage_launcher_window(self.hwnd, &rect) {
            self.hide(cx, false);
            return Err(err);
        }

        let acquired = self.acquire_focus(cx, previous, id, kind).await;
        if self.shared.blocked(kind) {
            self.hide(cx, false);
            diagnostic!("gpui-window: id={id} suppressed=policy_changed");
            return Ok(false);
        }
        if !acquired {
            self.hide(cx, true);
            self.notify(label("focus"), label("fallback"));
            return Ok(false);
        }
        let page = Page::for_trigger(kind);
        let tx = self.commands.clone();
        let focused = self.window.update(cx, |view, window, _cx| {
            view.set_page(
                page,
                kind.label(),
                id,
                self.metrics.streak_if_shown(kind),
                interop::client_animations(),
            );
            window.on_next_frame(move |_, _| {
                let _ = tx.try_send(Command::Frame {
                    id,
                    elapsed: started.elapsed(),
                });
            });
            window.focus(view.focus_handle());
            window.refresh();
        });
        if let Err(err) = focused {
            self.hide(cx, true);
            return Err(PlatformError::Gpui(err.to_string()));
        }
        if !interop::keyboard_focus(self.hwnd) {
            self.hide(cx, true);
            self.notify(label("focus"), label("fallback"));
            return Ok(false);
        }
        if let Err(err) = interop::reveal_launcher_window(self.hwnd) {
            self.hide(cx, true);
            return Err(err);
        }
        // Trust the real window rectangle rather than the requested one:
        // DWM may adjust the invisible frame. The hook and the state must
        // see the same rectangle the OS actually gave us.
        let actual = interop::window_physical_rect(self.hwnd).unwrap_or_else(|err| {
            diagnostic!(warn, "gpui-window: GetWindowRect failed: {err}");
            rect
        });
        diagnostic!(
            "gpui-window: id={id} scale={scale} requested={rect:?} actual={actual:?} work={work:?}"
        );
        self.shared.set_rect(&actual);
        self.shared.set_visible(true);
        self.page = Some(page);
        let _ = self.tray.send(TrayControl::Shown);
        Ok(true)
    }

    async fn acquire_focus(
        &self,
        cx: &AsyncApp,
        previous: Option<HWND>,
        id: u64,
        kind: TriggerKind,
    ) -> bool {
        let accepted = interop::request_focus(self.hwnd);
        if interop::keyboard_focus(self.hwnd) {
            return true;
        }
        // Let the message pump run before spending the single retry.
        let settle = Duration::from_millis(12);
        cx.background_executor().timer(settle).await;
        let focused = interop::keyboard_focus(self.hwnd);
        diagnostic!("gpui-window: id={id} focus_initial accepted={accepted} settled={focused}");
        if focused {
            return true;
        }
        if self.shared.blocked(kind)
            || interop::fullscreen()
            || !interop::retry_focus(self.hwnd, previous, id)
        {
            return false;
        }
        if interop::keyboard_focus(self.hwnd) {
            return true;
        }
        cx.background_executor().timer(settle).await;
        interop::keyboard_focus(self.hwnd)
    }

    // A new trigger (including Settings) may arrive while a passive exit
    // is animating or before GPUI has even delivered the activation change.
    fn finish_deactivated_session(&mut self, cx: &AsyncApp) {
        if self.page.is_some() && interop::foreground_window() != Some(self.hwnd) {
            self.close(cx, false, "deactivated");
        }
    }

    fn switch_page(&mut self, cx: &mut AsyncApp, page: Page, source: &'static str) {
        let id = self.metrics.attempts;
        if !interop::keyboard_focus(self.hwnd) {
            self.close(cx, false, "deactivated");
            return;
        }
        if let Err(err) = self.window.update(cx, |view, window, cx| {
            if page != Page::Search {
                view.clear_search(cx);
            }
            view.set_page(
                page,
                source,
                id,
                self.metrics.consecutive,
                interop::client_animations(),
            );
            window.focus(view.focus_handle());
            window.refresh();
        }) {
            self.close(cx, true, "update failed");
            diagnostic!(warn, "update failed: {err}");
            self.notify(label("app"), label("failed"));
            return;
        }
        if self.closing.take().is_some() {
            self.shared.set_visible(true);
        }
        self.page = Some(page);
        diagnostic!("gpui-window: id={id} page={page:?} source={source}");
    }

    fn hide(&mut self, cx: &AsyncApp, restore: bool) {
        let previous = self.previous_foreground.take();
        let aborted = self.page.is_none();
        let target = if restore && (!aborted || interop::foreground_window() == Some(self.hwnd)) {
            interop::return_target(self.hwnd, previous)
        } else {
            Err(interop::ReturnSkip::NotRequested)
        };
        interop::hide_launcher_window(self.hwnd);
        let _ = self
            .window
            .update(&mut cx.clone(), |view, _, cx| view.clear_search(cx));
        self.shared.set_visible(false);
        // An aborted open is reported to Metrics after cleanup.
        let id = self.metrics.attempts + u64::from(self.page.is_none());
        self.page = None;
        let _ = self.tray.send(TrayControl::Hidden);
        let target = match target {
            Ok(target) => target,
            Err(reason) => {
                if aborted {
                    diagnostic!("gpui-window: id={id} cleanup=hidden");
                } else {
                    self.metrics.skip_return(restore);
                    diagnostic!(
                        "gpui-window: id={id} return=skipped requested={restore} reason={reason:?}"
                    );
                }
                return;
            }
        };
        if aborted {
            diagnostic!("gpui-window: id={id} cleanup=restore_requested");
            return;
        }
        if interop::return_confirmed(target) {
            diagnostic!("gpui-window: id={id} return=immediate");
            return;
        }
        // Observe asynchronous foreground changes once. Never retry the transfer
        // here: another app or a newer launcher session may now own the focus.
        let tx = self.commands.clone();
        let timer = cx.background_executor().timer(Duration::from_millis(100));
        cx.spawn(async move |_| {
            timer.await;
            let _ = tx.try_send(Command::CheckReturn {
                id,
                confirmed: interop::return_confirmed(target),
            });
        })
        .detach();
        diagnostic!("gpui-window: id={id} return=pending");
    }

    /// An outside click and activation loss can arrive in either order.
    fn dismiss(&mut self, cx: &mut AsyncApp, restore: bool, reason: &'static str) {
        if let Some(pending) = &mut self.closing {
            pending.restrict_focus(restore);
            return;
        }
        if self.page.is_none() {
            return;
        }
        let duration = self.window.update(cx, |view, window, _| {
            let duration = view.begin_close()?;
            window.refresh();
            Some(duration)
        });
        let Ok(Some(delay)) = duration else {
            return self.close(cx, restore, reason);
        };
        let started = Instant::now();
        self.closing = Some(crate::activation::Dismissal::new(started, restore));
        let tx = self.commands.clone();
        let timer = cx.background_executor().timer(delay);
        cx.spawn(async move |_| {
            timer.await;
            let _ = tx.try_send(Command::FinishClose { started, reason });
        })
        .detach();
    }

    fn close(&mut self, cx: &AsyncApp, restore_focus: bool, reason: &'static str) {
        if self.page.is_none() {
            return;
        }
        self.closing = None;
        let missed = self.metrics.close();
        diagnostic!(
            "gpui-window: id={} close={reason} frame_missing={missed}",
            self.metrics.attempts
        );
        self.hide(cx, restore_focus);
    }

    fn notify(&self, title: &str, body: &str) {
        let _ = self.tray.send(TrayControl::Toast {
            title: title.to_owned(),
            body: body.to_owned(),
        });
    }
}

/// Command loop: one trigger/toggle per command. Runs on the GPUI thread.
async fn run_controller(
    cx: &mut AsyncApp,
    mut launcher: Launcher,
    commands: flume::Receiver<Command>,
) {
    let mut settings = settings::Session::default();
    let mut surface: Option<drag::Surface> = None;
    let mut editing: Option<layout::EditArea> = None;
    let mut last_mask_notice: Option<u64> = None;
    while let Ok(command) = commands.recv_async().await {
        // Losing capture during a drag must also dismiss its topmost image.
        let command = match command {
            Command::Deactivated if editing.is_some() => Command::DragImage(None),
            command => command,
        };
        match command {
            Command::Trigger {
                kind: TriggerKind::Tray,
                ..
            }
            | Command::Settings
                if editing.is_some() =>
            {
                // Reactivate the same HWND without replaying GPUI's initial
                // window placement or promoting an unpinned editor.
                if !launcher
                    .acquire_focus(
                        cx,
                        interop::foreground_window(),
                        launcher.metrics.attempts,
                        TriggerKind::Tray,
                    )
                    .await
                {
                    launcher.notify(label("focus"), label("fallback"));
                }
            }
            Command::Trigger { .. }
            | Command::Navigate(_)
            | Command::Close { .. }
            | Command::OutsideClick
                if editing.is_some() =>
            {
                continue
            }
            Command::Trigger { kind, started } => {
                if launcher.shared.blocked(kind) {
                    diagnostic!("gpui-window: suppressed=policy source={kind:?}");
                    continue;
                }
                launcher.finish_deactivated_session(cx);
                if let Some(page) = launcher.page {
                    if launcher.closing.is_some() {
                        launcher.switch_page(cx, Page::for_trigger(kind), kind.label());
                    } else if let Some(next) = page.trigger(kind) {
                        launcher.switch_page(cx, next, kind.label());
                    } else {
                        launcher.dismiss(cx, true, "toggle");
                    }
                    continue;
                }
                if interop::fullscreen() {
                    diagnostic!("gpui-window: suppressed=fullscreen source={kind:?}");
                    launcher.metrics.consecutive = 0;
                    continue;
                }
                let result = launcher.open(cx, kind, started).await;
                launcher.metrics.record(kind, matches!(result, Ok(true)));
                diagnostic!(
                    "gpui-window: id={} source={kind:?} focused={} {} t_ms={}",
                    launcher.metrics.attempts,
                    launcher.page.is_some(),
                    launcher.metrics.summary(),
                    elapsed_ms()
                );
                if let Err(err) = result {
                    diagnostic!(warn, "gpui-window: could not open launcher: {err}");
                    launcher.notify(label("app"), label("failed"));
                }
            }
            Command::Frame { id, elapsed } => {
                if let Some(kind) = launcher.metrics.frame(id, elapsed) {
                    diagnostic!(
                        "gpui-window: id={id} source={kind:?} first_frame_us={} {}",
                        elapsed.as_micros(),
                        launcher.metrics.summary()
                    );
                }
            }
            Command::CheckReturn { id, confirmed } => {
                let status = if id != launcher.metrics.attempts {
                    "superseded"
                } else if confirmed {
                    "delayed"
                } else {
                    launcher.metrics.unconfirmed_returns += 1;
                    "unconfirmed"
                };
                diagnostic!("gpui-window: id={id} return={status}");
            }
            Command::OutsideClick => launcher.dismiss(cx, false, "outside click"),
            Command::Deactivated => {
                if interop::foreground_window() != Some(launcher.hwnd) {
                    launcher.dismiss(cx, false, "deactivated");
                }
            }
            Command::Refreshed { source, lost } => {
                if lost {
                    launcher.metrics.consecutive = 0;
                }
                diagnostic!("gpui-window: hooks refreshed source={source} keyboard_lost={lost}");
            }
            Command::StartMaskFailed {
                kind,
                sent,
                expected,
            } => {
                if launcher.page.is_none() {
                    launcher.metrics.record(kind, false);
                }
                diagnostic!(
                    warn,
                    "gpui-window: source={kind:?} mask_failed={sent}/{expected} {}",
                    launcher.metrics.summary()
                );
                let now = interop::now_ms();
                if last_mask_notice.is_none_or(|last| now.saturating_sub(last) >= 60_000) {
                    last_mask_notice = Some(now);
                    launcher.notify(label("hotkey"), label("fallback"));
                }
            }
            Command::Notice(title, body) => launcher.notify(label(title), label(body)),
            Command::Navigate(_) if launcher.closing.is_some() => (),
            Command::Navigate(Some(category)) => {
                if launcher.page.is_some() {
                    launcher.switch_page(cx, Page::category(category), "Category");
                }
            }
            Command::Navigate(None) => {
                if let Some(next) = launcher.page.and_then(Page::back) {
                    launcher.switch_page(cx, next, "Escape");
                } else {
                    launcher.dismiss(cx, true, "escape");
                }
            }
            Command::Close {
                restore_focus: true,
                reason,
            } => launcher.dismiss(cx, true, reason),
            Command::Close {
                restore_focus: false,
                reason,
            } => launcher.close(cx, false, reason),
            Command::FinishClose { started, reason } => {
                if let Some(restore) = launcher.closing.as_ref().and_then(|d| d.finish(started)) {
                    launcher.close(cx, restore, reason);
                }
            }
            Command::SetGameMode(enabled) => {
                let tx = launcher.commands.clone();
                cx.spawn(async move |_| {
                    if !crate::runtime::set_game_mode(enabled).await {
                        let _ = tx.try_send(Command::Notice("gameMode", "saveFailed"));
                    }
                })
                .detach();
            }
            Command::ConfigChanged => {
                if editing.is_some() {
                    if let Err(err) = interop::sync_editor_topmost(
                        launcher.hwnd,
                        crate::runtime::editor_always_on_top(),
                    ) {
                        diagnostic!(warn, "editor z-order update failed: {err}");
                        launcher.notify(label("app"), label("editorTopmostFailed"));
                    }
                }
                let _ = launcher.window.update(cx, |_, window, _| window.refresh());
                settings.refresh(cx, tray::conflicts());
            }
            Command::DragImage(image) => {
                if let Some(image) = image.filter(|_| editing.is_some()) {
                    if let Err(err) = drag::show(&mut surface, cx, launcher.window, image) {
                        diagnostic!(warn, "drag image unavailable: {err}");
                        let _ = launcher
                            .window
                            .update(cx, |view, _, cx| view.drag_failed(cx));
                        if let Some(surface) = surface.take() {
                            let _ = cx.update(|cx| surface.close(cx));
                        }
                    }
                } else if let Some(surface) = &surface {
                    surface.hide();
                }
            }
            Command::EditSize(size) => {
                let Some(area) = editing else { continue };
                if let Some(width) = size {
                    let bounds = area.bounds(width);
                    if let Err(err) = interop::clip_editor(launcher.hwnd, area.window(), bounds) {
                        diagnostic!(warn, "editor clip failed: {err}");
                        launcher.notify(label("app"), label("failed"));
                    } else {
                        launcher.shared.set_rect(&bounds);
                    }
                } else {
                    editing = None;
                    if let Some(surface) = surface.take() {
                        let _ = cx.update(|cx| surface.close(cx));
                    }
                    // Keep this activation (and its original focus return target).
                    // The region is relative to the expanded HWND, so reset it too.
                    let ring = area.bounds(0);
                    if let Err(err) = interop::position_launcher(launcher.hwnd, &ring)
                        .and_then(|()| interop::reveal_launcher_window(launcher.hwnd))
                    {
                        diagnostic!(warn, "restore ring failed: {err}");
                        launcher.close(cx, true, "restore ring failed");
                        launcher.notify(label("app"), label("failed"));
                    } else {
                        launcher.shared.set_rect(&ring);
                        launcher.shared.set_visible(true);
                        launcher.switch_page(cx, Page::Ring, "finished editing");
                    }
                }
            }
            Command::Settings => {
                if crate::runtime::PROBE {
                    launcher.close(cx, false, "settings");
                } else {
                    launcher.finish_deactivated_session(cx);
                    if launcher.page.is_none() {
                        if interop::fullscreen() {
                            continue;
                        }
                        let result = launcher.open(cx, TriggerKind::Tray, Instant::now()).await;
                        launcher
                            .metrics
                            .record(TriggerKind::Tray, matches!(result, Ok(true)));
                        if !matches!(result, Ok(true)) {
                            if result.is_err() {
                                launcher.notify(label("app"), label("failed"));
                            }
                            continue;
                        }
                    } else {
                        launcher.switch_page(cx, Page::Ring, "edit");
                        if launcher.page.is_none() {
                            continue;
                        }
                    }
                    let area = interop::window_physical_rect(launcher.hwnd).and_then(|r| {
                        let monitor =
                            interop::monitor_from_point(r.x + r.width / 2, r.y + r.height / 2);
                        Ok(layout::EditArea::new(
                            r,
                            interop::monitor_work_area(monitor)?,
                            interop::monitor_scale_factor(monitor)?,
                        ))
                    });
                    let Ok(area) = area else {
                        launcher.notify(label("app"), label("failed"));
                        continue;
                    };
                    let window = area.window();
                    if let Err(err) = interop::position_window(
                        launcher.hwnd,
                        &window,
                        crate::runtime::editor_always_on_top(),
                    ) {
                        diagnostic!(warn, "editor placement failed: {err}");
                        launcher.close(cx, true, "editor placement failed");
                        launcher.notify(label("app"), label("failed"));
                        continue;
                    }
                    editing = Some(area);
                    let _ = launcher.commands.try_send(Command::EditSize(Some(0)));
                }
                if let Err(err) = settings.show(
                    cx,
                    tray::conflicts(),
                    interop::client_animations(),
                    launcher.window,
                    editing,
                ) {
                    editing = None;
                    launcher.close(cx, true, "settings error");
                    diagnostic!(warn, "gpui-window: settings_error={err}");
                    launcher.notify(
                        crate::labels::label("title"),
                        crate::labels::label("failed"),
                    );
                }
            }
            Command::Quit => {
                diagnostic!("gpui-window: summary {}", launcher.metrics.summary());
                let _ = cx.update(|cx| cx.quit());
                break;
            }
        }
    }
}
