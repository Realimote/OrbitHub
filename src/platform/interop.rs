//! Small, documented Win32 wrappers for the A-007 spike.
//!
//! The launcher-window Win32 wrappers live here (AGENTS.md §7: "no unsafe
//! outside small documented Win32 wrappers"); the `hook` and `tray` modules
//! carry their own documented `unsafe` Win32 call sites. Each function either
//! returns a typed [`PlatformError`] or degrades visibly at the call site.
//!
//! See the crate README for 24H2 results and pending native checks.

use std::mem::size_of;

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND,
};
use windows::Win32::Graphics::Gdi::{
    CreateRectRgn, DeleteObject, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint,
    SetWindowRgn, HDC, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SendInput, SetFocus, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    IsWindow, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE,
    GWL_STYLE, HWND_NOTOPMOST, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_THICKFRAME,
};

use crate::layout::{self, PhysicalRect};

use super::error::{PlatformError, PlatformResult};

/// Virtual key with no function assigned (`VK_UNASSIGNED`, `0xE8`).
///
/// Used to resolve the Win-key state machine in Explorer after we swallow a Win
/// key-up, so the Start menu does not open. The scan code is left at zero.
const VK_UNASSIGNED: u16 = 0xE8;

/// Run a Win32 call that reports failure through `windows::core::Error`.
fn check<T>(call: &'static str, result: windows::core::Result<T>) -> PlatformResult<T> {
    result.map_err(|source| PlatformError::Win32 { call, source })
}

/// Run a Win32 call that reports failure through a `false`/`0` `BOOL`.
fn check_bool(call: &'static str, result: BOOL) -> PlatformResult<()> {
    if result.as_bool() {
        Ok(())
    } else {
        Err(PlatformError::False { call })
    }
}

/// Monotonic millisecond clock (`GetTickCount64`), shared with the hook/tray threads.
pub fn now_ms() -> u64 {
    // SAFETY: GetTickCount64 has no preconditions.
    unsafe { GetTickCount64() }
}

/// Cursor position in physical pixels.
pub fn cursor_position() -> PlatformResult<(i32, i32)> {
    let mut point = POINT::default();
    // SAFETY: `point` is a valid out-parameter for GetCursorPos.
    check("GetCursorPos", unsafe { GetCursorPos(&mut point) })?;
    Ok((point.x, point.y))
}

/// Monitor under a physical point (nearest monitor if the point is between them).
pub fn monitor_from_point(x: i32, y: i32) -> HMONITOR {
    // SAFETY: MonitorFromPoint only reads the POINT; invalid points fall back to
    // the nearest monitor because of MONITOR_DEFAULTTONEAREST.
    unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) }
}

/// Monitor work area (`rcWork`, excludes taskbar) in physical pixels.
pub fn monitor_work_area(monitor: HMONITOR) -> PlatformResult<PhysicalRect> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info.cbSize` is set as required and the struct is stack-owned.
    check_bool("GetMonitorInfoW", unsafe {
        GetMonitorInfoW(monitor, &mut info)
    })?;
    let work = info.rcWork;
    Ok(PhysicalRect::new(
        work.left,
        work.top,
        work.right.saturating_sub(work.left),
        work.bottom.saturating_sub(work.top),
    ))
}

/// Per-monitor effective scale factor (125% => 1.25), from `GetDpiForMonitor`.
pub fn monitor_scale_factor(monitor: HMONITOR) -> PlatformResult<f32> {
    let mut dpi_x = 0u32;
    let mut dpi_y = 0u32;
    // SAFETY: both DPI out-parameters are valid stack values.
    check("GetDpiForMonitor", unsafe {
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y)
    })?;
    // Effective DPI is reported per axis; the spike trusts the x axis like GPUI does.
    Ok(layout::scale_factor_from_dpi(dpi_x))
}

/// Position of `monitor` in the `EnumDisplayMonitors` enumeration order.
///
/// GPUI's Windows backend builds `cx.displays()` from `EnumDisplayMonitors` and
/// resolves a `DisplayId` by index into that vector, so the spike must reproduce
/// the same enumeration order to place the window on the cursor's monitor.
pub fn display_index_for_monitor(monitor: HMONITOR) -> PlatformResult<usize> {
    // SAFETY: the callback only pushes into the Vec borrowed by `data`; the Vec
    // outlives the synchronous EnumDisplayMonitors call.
    unsafe extern "system" fn collect_monitor(
        monitor: HMONITOR,
        _hdc: HDC,
        _clip: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let monitors = &mut *(data.0 as *mut Vec<HMONITOR>);
        monitors.push(monitor);
        BOOL(1)
    }

    let mut monitors: Vec<HMONITOR> = Vec::new();
    let data = LPARAM(&mut monitors as *mut Vec<HMONITOR> as isize);
    // SAFETY: see `collect_monitor`; `None` HDC/clip means "all monitors".
    check_bool("EnumDisplayMonitors", unsafe {
        EnumDisplayMonitors(None, None, Some(collect_monitor), data)
    })?;
    monitors
        .iter()
        .position(|candidate| *candidate == monitor)
        .ok_or(PlatformError::NoDisplay)
}

/// Raw `HWND` behind a GPUI window.
///
/// `Window::window_handle()` (inherent) returns a GPUI id, so the
/// `raw_window_handle::HasWindowHandle` trait method is called explicitly.
pub fn window_hwnd(window: &Window) -> PlatformResult<HWND> {
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|err| PlatformError::Gpui(format!("raw window handle unavailable: {err}")))?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Ok(HWND(win32.hwnd.get() as *mut core::ffi::c_void)),
        other => Err(PlatformError::Gpui(format!(
            "unexpected raw window handle on Windows: {other:?}"
        ))),
    }
}

/// Windows may give GPUI's zero-style overlapped window a caption.
/// Remove it while hidden, then recalculate the full client area without
/// changing activation or the rectangular input region.
pub fn apply_launcher_styles(hwnd: HWND) -> PlatformResult<()> {
    ensure_tool_window(hwnd)?;
    // SAFETY: GPUI owns this newly created launcher on the calling thread.
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    let frameless = style & !(WS_CAPTION.0 | WS_THICKFRAME.0);
    if style != frameless {
        // SAFETY: same HWND. The previous style is known to be nonzero.
        if unsafe { SetWindowLongPtrW(hwnd, GWL_STYLE, frameless as isize) } == 0 {
            return Err(PlatformError::False {
                call: "SetWindowLongPtrW(GWL_STYLE)",
            });
        }
    }
    set_topmost(hwnd)?;
    remove_round_corners(hwnd);
    // SAFETY: DWM copies the 32-bit COLORREF during the call.
    if let Err(err) = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&DWMWA_COLOR_NONE as *const u32).cast(),
            size_of::<u32>() as u32,
        )
    } {
        diagnostic!(warn, "launcher: DWM border suppression unavailable: {err}");
    }
    Ok(())
}

/// Add `WS_EX_TOOLWINDOW` and drop `WS_EX_APPWINDOW` so the window stays out of
/// the taskbar and Alt+Tab.
pub fn ensure_tool_window(hwnd: HWND) -> PlatformResult<()> {
    // SAFETY: GetWindowLongPtrW/SetWindowLongPtrW with GWL_EXSTYLE on a valid HWND
    // that GPUI just created and still owns.
    let current = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    let wanted = (current | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
    if wanted == current {
        return Ok(());
    }
    // SAFETY: same as above; setting the ex-style of our own window.
    let previous = unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted as isize) };
    if previous == 0 {
        // SetWindowLongPtrW returns the previous value, which may legitimately be
        // zero; only a last-error is authoritative. The window is still usable, so
        // this is downgraded to a logged warning by the caller.
        return Err(PlatformError::False {
            call: "SetWindowLongPtrW(GWL_EXSTYLE)",
        });
    }
    Ok(())
}

/// Put the window in the topmost band (`HWND_TOPMOST`), without moving or
/// activating it.
pub fn set_topmost(hwnd: HWND) -> PlatformResult<()> {
    // SAFETY: our own HWND; zero x/y/cx/cy are ignored with SWP_NOMOVE|SWP_NOSIZE.
    check("SetWindowPos(HWND_TOPMOST)", unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )
    })
}

/// Best-effort `DWMWA_WINDOW_CORNER_PREFERENCE = DONOTROUND` (Windows 11 22000+).
/// Older builds fail the call; the spike logs and continues.
pub fn remove_round_corners(hwnd: HWND) {
    let preference = DWMWCP_DONOTROUND;
    // SAFETY: DWM copies `cbattribute` bytes from a valid reference to `preference`.
    let result = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &preference as *const _ as *const core::ffi::c_void,
            size_of::<i32>() as u32,
        )
    };
    if let Err(err) = result {
        diagnostic!(warn, "gpui-window: DWM no-round-corners unavailable: {err}");
    }
}

/// Currently focused top-level window, or `None` if the desktop has focus.
pub fn foreground_window() -> Option<HWND> {
    // SAFETY: GetForegroundWindow has no preconditions.
    let window = unsafe { GetForegroundWindow() };
    (!window.is_invalid()).then_some(window)
}

/// Whether `hwnd` is the OS foreground window (criterion 4 is checked here).
fn is_foreground(hwnd: HWND) -> bool {
    foreground_window() == Some(hwnd)
}

/// Only the owner thread can verify native keyboard focus after detaching.
pub fn keyboard_focus(hwnd: HWND) -> bool {
    if !is_foreground(hwnd) {
        return false;
    }
    // SAFETY: the verified foreground HWND belongs to the calling thread.
    unsafe {
        if GetFocus() != hwnd {
            let _ = SetFocus(Some(hwnd));
        }
        GetFocus() == hwnd && is_foreground(hwnd)
    }
}

pub fn request_focus(hwnd: HWND) -> bool {
    // SAFETY: the caller owns this staged window.
    is_foreground(hwnd) || unsafe { SetForegroundWindow(hwnd) }.as_bool()
}

pub fn retry_focus(hwnd: HWND, previous: Option<HWND>, id: u64) -> bool {
    use windows::Win32::Foundation::GetLastError;
    let now = foreground_window();
    let target = crate::activation::retry_target(previous, now, hwnd);
    if now.is_some() && now != previous && now != Some(hwnd) {
        diagnostic!("gpui-window: id={id} focus_retry skipped=foreground_changed");
        return false;
    }
    // SAFETY: a disappeared foreground window yields thread id zero.
    let foreground = target
        .map(|window| unsafe { GetWindowThreadProcessId(window, None) })
        .unwrap_or(0);
    // SAFETY: no early return, logging, await or GPUI calls while attached.
    let (status, error, accepted, detached) = unsafe {
        let current = GetCurrentThreadId();
        let eligible = foreground != 0 && foreground != current;
        let attached = eligible && AttachThreadInput(current, foreground, true).as_bool();
        let (status, error) = if attached {
            ("attached", 0)
        } else if eligible {
            ("failed", GetLastError().0)
        } else if foreground == current {
            ("same_thread", 0)
        } else {
            ("unavailable", 0)
        };
        let accepted = SetForegroundWindow(hwnd).as_bool();
        let detached = !attached || AttachThreadInput(current, foreground, false).as_bool();
        (status, error, accepted, detached)
    };
    diagnostic!(warn,"gpui-window: id={id} focus_retry attach={status} error={error} accepted={accepted} detached={detached}");
    detached
}

/// Respect the shell's fullscreen Direct3D signal before touching foreground.
pub fn fullscreen() -> bool {
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
    // SAFETY: the shell supplies the state, no caller-owned pointers.
    matches!(
        unsafe { SHQueryUserNotificationState() },
        Ok(QUNS_RUNNING_D3D_FULL_SCREEN)
    )
}

#[derive(Debug)]
pub enum ReturnSkip {
    NotRequested,
    NoPrevious,
    Launcher,
    InvalidTarget,
    NoForeground,
    ForegroundChanged,
}

/// Request transfer while the launcher still owns the foreground. Hiding first
/// can activate a different window, making a later transfer race user input.
pub fn return_target(launcher: HWND, previous: Option<HWND>) -> Result<HWND, ReturnSkip> {
    let target = previous.ok_or(ReturnSkip::NoPrevious)?;
    if target == launcher {
        return Err(ReturnSkip::Launcher);
    }
    // SAFETY: IsWindow accepts arbitrary handles. Never request a transfer
    // after another application has already acquired the foreground.
    if !unsafe { IsWindow(Some(target)) }.as_bool() {
        return Err(ReturnSkip::InvalidTarget);
    }
    if is_foreground(launcher) {
        // SAFETY: this is the previously recorded foreground window.
        let _ = unsafe { SetForegroundWindow(target) };
    } else if foreground_window().ok_or(ReturnSkip::NoForeground)? != target {
        return Err(ReturnSkip::ForegroundChanged);
    }
    Ok(target)
}

/// A foreign thread's focus may be a child control. Observe without attaching.
pub fn return_confirmed(target: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetGUIThreadInfo, IsChild, GUITHREADINFO};
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: thread id 0 queries the current foreground input queue.
    unsafe {
        GetGUIThreadInfo(0, &mut info).is_ok()
            && info.hwndActive == target
            && (info.hwndFocus == target || IsChild(target, info.hwndFocus).as_bool())
    }
}

pub fn working_set() -> windows::core::Result<usize> {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    // SAFETY: current-process pseudo handle, valid writable counters buffer.
    unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )?
    };
    Ok(counters.WorkingSetSize)
}

/// Position the launcher with an empty drawing region until focus is verified.
pub fn stage_launcher_window(hwnd: HWND, rect: &PhysicalRect) -> PlatformResult<()> {
    // SAFETY: equal bounds create a valid empty region.
    let region = unsafe { CreateRectRgn(0, 0, 0, 0) };
    if region.is_invalid() {
        return Err(PlatformError::False {
            call: "CreateRectRgn(launcher)",
        });
    }
    // SAFETY: hwnd is our hidden window. A successful call owns the region.
    if unsafe { SetWindowRgn(hwnd, Some(region), false) } == 0 {
        // SAFETY: ownership stays with the caller on failure.
        let _ = unsafe { DeleteObject(region.into()) };
        return Err(PlatformError::False {
            call: "SetWindowRgn(stage launcher)",
        });
    }
    position_launcher(hwnd, rect)
}

fn window_band(topmost: bool) -> HWND {
    if topmost {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    }
}

/// A config event can also signal unrelated changes. Leave the z-order alone
/// in that case, especially when the editor is behind the user's current app.
pub(super) fn sync_editor_topmost(hwnd: HWND, enabled: bool) -> PlatformResult<()> {
    // SAFETY: controller owns this live window on the calling thread.
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    if (style & WS_EX_TOPMOST.0 != 0) == enabled {
        return Ok(());
    }
    // SAFETY: only z-order changes. The editor keeps its region and focus.
    check("SetWindowPos(editor z-order)", unsafe {
        SetWindowPos(
            hwnd,
            Some(window_band(enabled)),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    })
}

/// Ordinary rings and the temporary drag image always use the topmost band.
pub fn position_launcher(hwnd: HWND, rect: &PhysicalRect) -> PlatformResult<()> {
    position_window(hwnd, rect, true)
}

pub(super) fn position_window(
    hwnd: HWND,
    rect: &PhysicalRect,
    topmost: bool,
) -> PlatformResult<()> {
    check(
        "SetWindowPos(launcher)",
        // SAFETY: our own HWND. Only a drag image may extend past the work area.
        unsafe {
            SetWindowPos(
                hwnd,
                Some(window_band(topmost)),
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            )
        },
    )
}

/// Clip the unused strip without moving or resizing the GPUI swap chain.
pub fn clip_editor(hwnd: HWND, window: PhysicalRect, visible: PhysicalRect) -> PlatformResult<()> {
    let x = visible.x - window.x;
    // SAFETY: both rectangles are derived from the same monitor and ring.
    let region = unsafe { CreateRectRgn(x, 0, x + visible.width, visible.height) };
    if region.is_invalid() {
        return Err(PlatformError::False {
            call: "CreateRectRgn(editor)",
        });
    }
    // SAFETY: Windows takes ownership on success only.
    if unsafe { SetWindowRgn(hwnd, Some(region), true) } == 0 {
        let _ = unsafe { DeleteObject(region.into()) };
        return Err(PlatformError::False {
            call: "SetWindowRgn(editor)",
        });
    }
    Ok(())
}

/// Restore the normal launcher region after acquiring foreground keyboard input.
pub fn reveal_launcher_window(hwnd: HWND) -> PlatformResult<()> {
    // SAFETY: hwnd is our staged window. None restores the window's default region.
    if unsafe { SetWindowRgn(hwnd, None, true) } == 0 {
        return Err(PlatformError::False {
            call: "SetWindowRgn(reveal launcher)",
        });
    }
    Ok(())
}

/// Hide the launcher. `ShowWindow`'s return value is the *previous* visibility,
/// not a success flag, so there is nothing meaningful to fail on here.
pub fn hide_launcher_window(hwnd: HWND) {
    // SAFETY: our own HWND; hiding a window cannot fail in a way the spike can act on.
    let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
}

/// Physical window rectangle (`GetWindowRect`, inclusive device pixels).
pub fn window_physical_rect(hwnd: HWND) -> PlatformResult<PhysicalRect> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out-parameter for GetWindowRect.
    check("GetWindowRect", unsafe { GetWindowRect(hwnd, &mut rect) })?;
    Ok(PhysicalRect::new(
        rect.left,
        rect.top,
        rect.right.saturating_sub(rect.left),
        rect.bottom.saturating_sub(rect.top),
    ))
}

/// Mask Start while Win is held. The physical Win release is passed through.
pub fn mask_start() -> Result<(), u32> {
    send_start_mask(&[
        key_input(VK_UNASSIGNED, KEYBD_EVENT_FLAGS(0)),
        key_input(VK_UNASSIGNED, KEYEVENTF_KEYUP),
    ])
}

/// Mask Start and replace the bare Win release in a single serialized batch.
/// The hook must pass the physical release through if this batch is incomplete.
pub fn mask_start_and_release_win(virtual_key: u16) -> Result<(), u32> {
    send_start_mask(&[
        key_input(VK_UNASSIGNED, KEYBD_EVENT_FLAGS(0)),
        key_input(VK_UNASSIGNED, KEYEVENTF_KEYUP),
        key_input(virtual_key, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
    ])
}

fn send_start_mask(inputs: &[INPUT]) -> Result<(), u32> {
    let input_size = size_of::<INPUT>() as i32;
    // SAFETY: each entry is an initialized keyboard INPUT. The injected events
    // pass through our own keyboard hook without entering the classifier.
    let sent = unsafe { SendInput(inputs, input_size) };
    if sent as usize == inputs.len() {
        return Ok(());
    }
    if sent == 1 {
        // SAFETY: both callers place the mask key-up second. Best effort release
        // if Windows accepted only the mask key-down.
        let _ = unsafe { SendInput(&inputs[1..2], input_size) };
    }
    Err(sent)
}

/// Synthesise one keyboard `INPUT` record.
fn key_input(virtual_key: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(virtual_key),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Read the desktop animation preference once per opening, conservatively
/// disabling animation if Windows cannot report it.
pub fn client_animations() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
    };
    let mut enabled = BOOL::default();
    // SAFETY: GETCLIENTAREAANIMATION writes one BOOL into this live stack slot.
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::from_mut(&mut enabled).cast()),
            Default::default(),
        )
        .is_ok()
            && enabled.as_bool()
    }
}

pub(crate) fn picker_owner() -> Option<HWND> {
    foreground_window().filter(|window| {
        let mut pid = 0;
        // SAFETY: pid is a live out-parameter. A stale HWND leaves it zero.
        unsafe { GetWindowThreadProcessId(*window, Some(&mut pid)) };
        pid == std::process::id()
    })
}

/// Run from a dedicated picker thread or the tray STA. Both the label and
/// extension pattern are supplied by the application, never by the file.
pub(crate) fn pick_file(hwnd: HWND, title: &'static str, pattern: &str) -> Option<Vec<u16>> {
    use windows::core::PWSTR;
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
        OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    // The inline editor may be topmost. Own the dialog so it appears above
    // the editor and returns focus there. Keep an explicit tray owner intact.
    let owner = if hwnd.is_invalid() {
        picker_owner().unwrap_or_default()
    } else {
        hwnd
    };
    let filter: Vec<u16> = format!("{pattern}\0{pattern}\0\0").encode_utf16().collect();
    let mut buffer = vec![0; 32768];
    let title = windows::core::HSTRING::from(crate::labels::label(title));
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrTitle: windows::core::PCWSTR(title.as_ptr()),
        lpstrFilter: windows::core::PCWSTR(filter.as_ptr()),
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
    Some(buffer)
}

/// The drag image never takes input, even during its return animation.
pub(super) fn prepare_drag_image(window: &Window) -> PlatformResult<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetLayeredWindowAttributes, LWA_ALPHA, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
    };
    let hwnd = window_hwnd(window)?;
    apply_launcher_styles(hwnd)?;
    // SAFETY: this is the hidden GPUI popup just created on this thread.
    // WS_EX_LAYERED + WS_EX_TRANSPARENT forwards hit tests to underlying windows.
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let flags = WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        if SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (ex | flags.0) as isize) == 0 {
            return Err(PlatformError::False {
                call: "SetWindowLongPtrW(drag image)",
            });
        }
        check(
            "SetLayeredWindowAttributes",
            SetLayeredWindowAttributes(hwnd, Default::default(), 255, LWA_ALPHA),
        )?;
    }
    Ok(hwnd)
}
