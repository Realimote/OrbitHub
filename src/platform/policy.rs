//! The tray STA watches the shell and the foreground app. The low-level hook
//! sees only atomic flags. No COM calls or process queries in the hook.
use super::{interop, SharedWindowState};
use crate::activation::{shell_host, GameHandoff};
use std::{
    cell::Cell,
    mem::size_of,
    sync::{atomic::Ordering, Arc},
};
use windows::core::{implement, w, BOOL, PWSTR};
use windows::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM},
    Globalization::{CompareStringOrdinal, CSTR_EQUAL},
    Graphics::Gdi::{
        ClientToScreen, GetMonitorInfoW, MonitorFromWindow, HMONITOR, MONITORINFO,
        MONITOR_DEFAULTTONULL,
    },
    System::{
        Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
    UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
        Controls::Dialogs::{
            GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
            OFN_PATHMUSTEXIST, OPENFILENAMEW,
        },
        Shell::{
            AppVisibility, IAppVisibility, IAppVisibilityEvents, IAppVisibilityEvents_Impl,
            MONITOR_APP_VISIBILITY,
        },
        WindowsAndMessaging::{
            GetClientRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW,
            EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT, WM_APP,
        },
    },
};

pub const CHANGED: u32 = WM_APP + 4;
thread_local! {
    static TRAY: Cell<HWND> = Cell::default();
}

// SAFETY: out-of-context events are delivered on the installing tray thread.
// Queue the observation so we don't re-enter the shell from the callback.
unsafe extern "system" fn foreground_changed(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    TRAY.with(|tray| {
        let _ = unsafe { PostMessageW(Some(tray.get()), CHANGED, WPARAM(0), LPARAM(0)) };
    });
}

#[implement(IAppVisibilityEvents)]
struct StartEvents(Arc<SharedWindowState>);

impl IAppVisibilityEvents_Impl for StartEvents_Impl {
    fn AppVisibilityOnMonitorChanged(
        &self,
        _: HMONITOR,
        _: MONITOR_APP_VISIBILITY,
        _: MONITOR_APP_VISIBILITY,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn LauncherVisibilityChange(&self, visible: BOOL) -> windows::core::Result<()> {
        self.0
            .launcher_visible
            .store(visible.as_bool(), Ordering::Release);
        Ok(())
    }
}

pub struct Policy {
    pub shared: Arc<SharedWindowState>,
    pub enabled: bool,
    pub games: Vec<Vec<u16>>,
    shell: Option<(IAppVisibility, Option<u32>)>,
    events: HWINEVENTHOOK,
    last_check: u64,
    reconcile_until: u64,
    logged_start: Option<(bool, bool)>,
    foreground: Option<HWND>,
    listed: bool,
    handoff: GameHandoff,
    holding: bool,
}

impl Policy {
    pub fn new(hwnd: HWND, shared: Arc<SharedWindowState>) -> Self {
        TRAY.with(|t| t.set(hwnd));
        // SAFETY: the tray pumps messages for the lifetime of the registration.
        let events = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(foreground_changed),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if events.is_invalid() {
            diagnostic!(
                warn,
                "gpui-window: foreground events unavailable, using timer"
            );
        }
        Self {
            shared,
            enabled: false,
            games: Vec::new(),
            shell: None,
            events,
            last_check: 0,
            reconcile_until: 0,
            logged_start: None,
            foreground: None,
            listed: false,
            handoff: GameHandoff::default(),
            holding: false,
        }
    }

    pub fn reconnect(&mut self) {
        self.disconnect();
        // SAFETY: creation, observation and teardown all live on the tray STA.
        let shell: windows::core::Result<IAppVisibility> =
            unsafe { CoCreateInstance(&AppVisibility, None, CLSCTX_INPROC_SERVER) };
        if let Ok(shell) = shell {
            let sink: IAppVisibilityEvents = StartEvents(self.shared.clone()).into();
            // SAFETY: the connection retains the sink until Unadvise.
            let cookie = unsafe { shell.Advise(&sink) }.ok();
            self.shell = Some((shell, cookie));
        }
        diagnostic!(
            "gpui-window: start_observer={} subscribed={}",
            self.shell.is_some(),
            self.shell.as_ref().is_some_and(|(_, c)| c.is_some())
        );
    }

    fn disconnect(&mut self) {
        if let Some((shell, Some(cookie))) = self.shell.take() {
            // SAFETY: the cookie belongs to this observer.
            let _ = unsafe { shell.Unadvise(cookie) };
        }
    }

    /// Notifications handle transitions. Periodically reconcile after a missed
    /// event or shell restart, including changes to fullscreen in the same HWND.
    pub fn refresh(&mut self, force: bool) -> Option<bool> {
        let now = interop::now_ms();
        let due = now.saturating_sub(self.last_check) >= 1000;
        if due {
            self.last_check = now;
            if self.shell.is_none() {
                self.reconnect();
            }
        }
        if force {
            // The foreground can change before the Start animation settles.
            self.reconcile_until = now.saturating_add(300);
        }
        let foreground = interop::foreground_window();
        // Search can own the foreground even when IsLauncherVisible succeeds
        // and reports false. Keep this evidence independent of COM callbacks.
        if force || due || foreground != self.foreground {
            self.foreground = foreground;
            let path = foreground.and_then(image);
            let host = path.as_deref().is_some_and(shell_host);
            self.listed = path
                .as_ref()
                .is_some_and(|path| self.games.iter().any(|item| same_path(item, path)));
            self.shared.shell_foreground.store(host, Ordering::Release);
        }
        if now <= self.reconcile_until || due || !matches!(self.shell, Some((_, Some(_)))) {
            // SAFETY: the interface stays in its creating apartment.
            let visible = self
                .shell
                .as_ref()
                .and_then(|(s, _)| unsafe { s.IsLauncherVisible().ok() });
            if visible.is_none() {
                self.disconnect();
            }
            self.shared
                .launcher_visible
                .store(visible.is_some_and(|v| v.as_bool()), Ordering::Release);
        }
        let d3d = self.enabled && interop::fullscreen();
        let full = self.enabled && !d3d && self.listed && foreground.is_some_and(covers_monitor);
        let fullscreen = crate::activation::game_active(self.enabled, d3d, self.listed, full);
        // Drain after the shell queries so a Win delivered during those
        // queries protects this transition. Publish before doing any logging.
        let start = self.shared.start_visible();
        let passed = self.shared.native_win_presses.swap(0, Ordering::Relaxed);
        let active = self.handoff.update(
            interop::now_ms(),
            self.enabled,
            fullscreen,
            start,
            passed > 0,
        );
        let changed = self.shared.game_active.swap(active, Ordering::AcqRel) != active;
        let host = self.shared.shell_foreground.load(Ordering::Acquire);
        if self.logged_start.replace((start, host)) != Some((start, host)) {
            diagnostic!(
                "gpui-window: start_visible={start} shell_foreground={host} t_ms={}",
                super::elapsed_ms()
            );
        }
        if passed > 0 {
            diagnostic!(
                "gpui-window: native_win_presses={passed} t_ms={}",
                super::elapsed_ms()
            );
        }
        let holding = active && !fullscreen;
        if holding != self.holding {
            self.holding = holding;
            diagnostic!(
                "gpui-window: game_handoff={holding} t_ms={}",
                super::elapsed_ms()
            );
        }
        if changed {
            diagnostic!(
                "gpui-window: game_active={active} d3d={d3d} custom={full} t_ms={}",
                super::elapsed_ms()
            );
            return Some(active);
        }
        None
    }

    pub fn load_games(&mut self) {
        let (enabled, paths) = crate::runtime::game_settings();
        self.enabled = enabled;
        self.games = paths
            .iter()
            .map(|p| p.replace('/', r"\").encode_utf16().collect())
            .collect();
        diagnostic!(
            "gpui-window: game_mode={} custom_games={}",
            enabled,
            self.games.len()
        );
    }

    pub fn add(&mut self, path: Vec<u16>) {
        if !self.games.iter().any(|p| same_path(p, &path)) {
            self.games.push(path);
        }
        self.enabled = true;
    }
}

impl Drop for Policy {
    fn drop(&mut self) {
        self.disconnect();
        if !self.events.is_invalid() {
            // SAFETY: released on the thread that installed it.
            let _ = unsafe { UnhookWinEvent(self.events) };
        }
    }
}

fn covers_monitor(hwnd: HWND) -> bool {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut client = RECT::default();
    let mut origin = POINT::default();
    // SAFETY: read-only queries with initialized outputs. Compare client area
    // against the entire monitor, not the work area of a maximized window.
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
        if monitor.is_invalid()
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || !GetMonitorInfoW(monitor, &mut info).as_bool()
            || GetClientRect(hwnd, &mut client).is_err()
            || !ClientToScreen(hwnd, &mut origin).as_bool()
        {
            return false;
        }
    }
    use crate::layout::PhysicalRect;
    let screen = info.rcMonitor;
    PhysicalRect::new(origin.x, origin.y, client.right, client.bottom).covers(&PhysicalRect::new(
        screen.left,
        screen.top,
        screen.right.saturating_sub(screen.left),
        screen.bottom.saturating_sub(screen.top),
    ))
}

fn image(hwnd: HWND) -> Option<Vec<u16>> {
    let mut pid = 0;
    // SAFETY: only requesting the PID of the observed foreground window.
    if unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) } == 0 {
        return None;
    }
    process_image(pid)
}

pub(crate) fn process_image(pid: u32) -> Option<Vec<u16>> {
    let mut buffer = vec![0; 32768];
    let mut len = buffer.len() as u32;
    // SAFETY: limited read-only access to the process image. No path logging.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        result.ok()?;
    }
    buffer.truncate(len as usize);
    Some(buffer)
}

fn same_path(a: &[u16], b: &[u16]) -> bool {
    // SAFETY: both slices remain live and are length-delimited.
    unsafe { CompareStringOrdinal(a, b, true) == CSTR_EQUAL }
}

/// Called on a dedicated thread in the app or on the probe tray STA.
pub fn pick_game(hwnd: HWND) -> Option<Vec<u16>> {
    let mut buffer = vec![0; 32768];
    let title = windows::core::HSTRING::from(crate::labels::label("browseGame"));
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrTitle: windows::core::PCWSTR(title.as_ptr()),
        lpstrFilter: w!("*.exe\0*.exe\0"),
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_DONTADDTORECENT | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: the filter is double-NUL terminated and the output buffer lives
    // until the dialog returns. Only the path is stored, never executed.
    if !unsafe { GetOpenFileNameW(&mut dialog) }.as_bool() {
        return None;
    }
    buffer.truncate(buffer.iter().position(|&c| c == 0)?);
    let extension = buffer.get(buffer.len().checked_sub(4)?..)?;
    same_path(extension, &".exe".encode_utf16().collect::<Vec<_>>()).then_some(buffer)
}
