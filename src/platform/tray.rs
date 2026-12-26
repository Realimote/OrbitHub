//! Tray icon and configurable global shortcuts, on their own thread.
//!
//! The tray is the always-available degradation path required by AGENTS.md §3:
//! the user can always show the launcher or quit from it, even when the
//! keyboard hook or the `Alt+Space` registration failed.
//!
//! **Implemented, pending real-Windows verification** (A-004).

mod menu;
use super::{
    hook::Refresh,
    policy::{self, Policy},
    takeover::Takeover,
    SharedWindowState,
};
use crate::{labels::label, runtime};
use std::cell::{Cell, RefCell};
use std::io;
use std::mem::size_of;
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Instant;
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ENDSESSION_LOGOFF, PBT_APMRESUMEAUTOMATIC, WM_DISPLAYCHANGE, WM_ENDSESSION, WM_POWERBROADCAST,
    WM_QUERYENDSESSION, WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK,
};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_WARNING, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetMessageW, LoadIconW, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SetForegroundWindow, SetTimer, TrackPopupMenu, TranslateMessage,
    IDI_APPLICATION, MF_CHECKED, MF_STRING, MSGF_MENU, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_RETURNCMD, WM_APP, WM_COMMAND, WM_DESTROY, WM_ENTERIDLE, WM_HOTKEY, WM_LBUTTONUP, WM_NULL,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};

use super::command::{Command, TriggerKind};
use super::error::{PlatformError, PlatformResult};
use super::interop;
use data_logic::config::{
    hotkey::{Action, Combo},
    Config,
};

/// Control messages from GPUI and the configuration worker.
pub enum TrayControl {
    /// Show a balloon notification (used for visible focus failures, A-005).
    Toast {
        title: String,
        body: String,
    },
    ConfigChanged {
        config: Arc<Config>,
        recovered: bool,
    },
    Ready,
    Shown,
    Hidden,
}

/// Thread-local tray state (the window procedure runs on the tray thread).
struct TrayContext {
    commands: flume::Sender<Command>,
    control: flume::Receiver<TrayControl>,
    taskbar_created: u32,
    icon_retry_at: Cell<Option<u64>>,
    idle: RefCell<crate::metrics::IdleSamples>,
}

thread_local! {
    static POLICY: RefCell<Option<Policy>> = const { RefCell::new(None) };
    static REGISTERED: Cell<[Option<Combo>; 4]> = const { Cell::new([None; 4]) };
    static TAKEOVER: RefCell<Option<Takeover>> = const { RefCell::new(None) };
    static CONTEXT: RefCell<Option<TrayContext>> = const { RefCell::new(None) };
}

/// Read-only diagnostic for the settings summary. Only the tray writes it.
static CONFLICTS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn conflicts() -> u8 {
    CONFLICTS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Start the tray thread. It can register Alt+Space and retry the icon
/// independently when Explorer is temporarily unavailable.
pub fn spawn(
    commands: flume::Sender<Command>,
    shared: Arc<SharedWindowState>,
) -> PlatformResult<flume::Sender<TrayControl>> {
    let (control_tx, control_rx) = flume::unbounded::<TrayControl>();
    let (ready_tx, ready_rx) = mpsc::channel::<PlatformResult<()>>();
    thread::Builder::new()
        .name("gpui-window-tray".to_owned())
        .spawn(move || run(commands, control_rx, ready_tx, shared))
        .map_err(|source| PlatformError::Thread {
            name: "gpui-window-tray",
            source,
        })?;

    ready_rx.recv().map_err(|_| PlatformError::Thread {
        name: "gpui-window-tray",
        source: io::Error::other("tray thread exited before reporting readiness"),
    })??;
    Ok(control_tx)
}

/// Thread entry point: initialise, then pump messages.
fn run(
    commands: flume::Sender<Command>,
    control: flume::Receiver<TrayControl>,
    ready: mpsc::Sender<PlatformResult<()>>,
    shared: Arc<SharedWindowState>,
) {
    let hwnd = match init(&commands, &control) {
        Ok(hwnd) => hwnd,
        Err(err) => {
            let _ = ready.send(Err(err));
            return;
        }
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    // SAFETY: this fresh tray thread pumps STA messages until teardown.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut policy = Policy::new(hwnd, shared.clone());
    policy.load_games();
    policy.reconnect();
    POLICY.with(|slot| slot.replace(Some(policy)));
    refresh_policy(hwnd, true);
    set_hotkeys(hwnd, !shared.blocked(TriggerKind::AltSpace));
    match Takeover::start(shared, commands.clone()) {
        Ok(state) => TAKEOVER.with(|slot| slot.replace(Some(state))),
        Err(err) => {
            diagnostic!(
                warn,
                "gpui-window: session unavailable, takeover disabled: {err}"
            );
            None
        }
    };
    // SAFETY: this top-level HWND remains valid until pump cleanup.
    if let Err(err) = unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) } {
        diagnostic!(warn, "gpui-window: unlock notifications unavailable: {err}");
    }
    let _ = ready.send(Ok(()));
    pump(hwnd);
    finish();
    POLICY.with(|slot| slot.take());
    if com.is_ok() {
        // SAFETY: all shell subscriptions and interfaces have been released.
        unsafe { CoUninitialize() };
    }
    let _ = commands.send(Command::Quit);
}

/// Create the hidden top-level tray window and register its input and broadcasts.
fn init(
    commands: &flume::Sender<Command>,
    control: &flume::Receiver<TrayControl>,
) -> PlatformResult<HWND> {
    // SAFETY: a static, nul-terminated name shared with Explorer.
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    if taskbar_created == 0 {
        return Err(PlatformError::False {
            call: "RegisterWindowMessageW(TaskbarCreated)",
        });
    }
    CONTEXT.with(|cell| {
        *cell.borrow_mut() = Some(TrayContext {
            commands: commands.clone(),
            control: control.clone(),
            taskbar_created,
            icon_retry_at: Cell::new(None),
            idle: RefCell::default(),
        });
    });

    // SAFETY: a null module name means "the current executable".
    let module = unsafe { GetModuleHandleW(None) }.map_err(|source| PlatformError::Win32 {
        call: "GetModuleHandleW",
        source,
    })?;
    // SAFETY: the pointer fields of the class name strings stay valid for the
    // duration of RegisterClassW/CreateWindowExW (both copy the string).
    let class_name: Vec<u16> = runtime::CLASS.encode_utf16().chain([0]).collect();

    let window_class = WNDCLASSW {
        lpfnWndProc: Some(tray_window_proc),
        hInstance: HINSTANCE(module.0),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };
    // SAFETY: `window_class` is fully initialised and stays alive for the call.
    let registered = unsafe { RegisterClassW(&window_class) };
    if registered == 0 {
        return Err(PlatformError::False {
            call: "RegisterClassW(tray)",
        });
    }

    // SAFETY: this thread owns the hidden top-level window. Explorer broadcasts
    // TaskbarCreated to top-level windows.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(class_name.as_ptr()),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(HINSTANCE(module.0)),
            None,
        )
    }
    .map_err(|source| PlatformError::Win32 {
        call: "CreateWindowExW(tray)",
        source,
    })?;
    if hwnd.is_invalid() {
        return Err(PlatformError::False {
            call: "CreateWindowExW(tray)",
        });
    }

    refresh_icon(hwnd);

    // SAFETY: an id'd timer posts WM_TIMER to the tray window; used to drain
    // `TrayControl` without blocking the message loop.
    let timer = unsafe { SetTimer(Some(hwnd), CONTROL_TIMER_ID, CONTROL_POLL_MS, None) };
    if timer == 0 {
        // SAFETY: undo resources owned by this window and thread.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &notify_icon_data(hwnd));
            let _ = DestroyWindow(hwnd);
        }
        return Err(PlatformError::False {
            call: "SetTimer(tray control poll)",
        });
    }

    Ok(hwnd)
}

fn blocked() -> bool {
    POLICY.with(|slot| {
        slot.try_borrow().map_or(true, |p| {
            p.as_ref()
                .is_some_and(|p| p.shared.blocked(TriggerKind::AltSpace))
        })
    })
}

fn set_hotkeys(hwnd: HWND, enabled: bool) {
    let keys = runtime::hotkeys();
    let mut failures = 0u8;
    let desired: [Option<Combo>; 4] = if enabled {
        std::array::from_fn(|i| {
            let combo = Action::ALL[i].binding(&keys).0.and_then(Combo::parse)?;
            if combo.reserved() {
                failures |= 1 << i;
                None
            } else {
                Some(combo)
            }
        })
    } else {
        [None; 4]
    };
    let mut active = REGISTERED.get();
    // Release changed keys first so two actions can exchange bindings.
    for (i, slot) in active.iter_mut().enumerate() {
        if slot.is_some() && *slot != desired[i] {
            // SAFETY: this thread owns the tray window and IDs.
            if unsafe { UnregisterHotKey(Some(hwnd), HOTKEY_ID + i as i32) }.is_err() {
                diagnostic!(warn, "gpui-window: hotkey release failed action={i}");
                failures |= 1 << i;
            } else {
                *slot = None;
            }
        }
    }
    for (i, wanted) in desired.into_iter().enumerate() {
        let Some(combo) = wanted else { continue };
        if active[i].is_some() {
            continue;
        }
        // SAFETY: register on this thread's hidden window.
        match unsafe {
            RegisterHotKey(
                Some(hwnd),
                HOTKEY_ID + i as i32,
                HOT_KEY_MODIFIERS(combo.modifiers) | MOD_NOREPEAT,
                combo.key,
            )
        } {
            Ok(()) => {
                active[i] = Some(combo);
                diagnostic!("gpui-window: registered action={i}");
            }
            Err(err) => {
                failures |= 1 << i;
                diagnostic!(warn, "gpui-window: unavailable action={i} ({err})");
            }
        }
    }
    REGISTERED.set(active);
    let old = CONFLICTS.swap(failures, std::sync::atomic::Ordering::Relaxed);
    if failures != old {
        if failures != 0 {
            show_toast(hwnd, label("conflict"), label("alternatives"), true);
        }
        send_command(Command::ConfigChanged);
    }
}

fn dispatch_hotkey(hwnd: HWND, id: i32, message: LPARAM) {
    let Some(i) = id
        .checked_sub(HOTKEY_ID)
        .and_then(|n| usize::try_from(n).ok())
    else {
        return;
    };
    let Some(&action) = Action::ALL.get(i) else {
        return;
    };
    let Some(combo) = REGISTERED.get()[i] else {
        return;
    };
    // Ignore queued messages from a previous registration or failed release.
    if blocked() || conflicts() & (1 << i) != 0 || !combo.matches_message(message.0 as u32) {
        return;
    }
    match action {
        Action::Main => send_trigger(if combo == Combo::ALT_SPACE {
            TriggerKind::AltSpace
        } else {
            TriggerKind::MainCombo
        }),
        Action::Search => send_trigger(TriggerKind::SearchCombo),
        Action::Settings => send_command(Command::Settings),
        Action::Pause => {
            // Leaving crash/ESC safe mode requires the explicit tray action.
            if TAKEOVER.with(|slot| slot.borrow().as_ref().is_some_and(Takeover::safe_mode)) {
                show_toast(hwnd, label("app"), label("safe"), true);
            } else {
                apply_takeover(hwnd, true);
            }
        }
    }
}

fn refresh_policy(hwnd: HWND, force: bool) {
    let changed = POLICY.with(|slot| slot.try_borrow_mut().ok()?.as_mut()?.refresh(force));
    if let Some(active) = changed {
        set_hotkeys(hwnd, !active);
    }
}

fn change_game_mode(hwnd: HWND, action: usize) {
    let path = if action == MENU_ADD_GAME {
        let Some(path) = policy::pick_game(hwnd) else {
            return;
        };
        Some(path)
    } else {
        None
    };
    POLICY.with(|slot| {
        let Ok(mut state) = slot.try_borrow_mut() else {
            return;
        };
        if let Some(policy) = state.as_mut() {
            if let Some(path) = path {
                policy.add(path);
            } else if action == MENU_CLEAR_GAMES {
                policy.games.clear();
            } else {
                policy.enabled = !policy.enabled;
            }
            diagnostic!(
                "gpui-window: game_mode={} custom_games={}",
                policy.enabled,
                policy.games.len()
            );
        }
    });
    refresh_policy(hwnd, true);
}

/// Message loop of the tray thread; returns after the quit message.
fn pump(hwnd: HWND) {
    let mut message = windows::Win32::UI::WindowsAndMessaging::MSG::default();
    loop {
        // SAFETY: valid out-parameter; None = this thread's messages only.
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if result.0 <= 0 {
            break;
        }
        // SAFETY: `message` was filled in by GetMessageW.
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    set_hotkeys(hwnd, false);
    // SAFETY: removing our own icon and destroying our own window.
    unsafe {
        let _ = WTSUnRegisterSessionNotification(hwnd);
        let data = notify_icon_data(hwnd);
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        let _ = DestroyWindow(hwnd);
    }
}

/// Update the tooltip / show a balloon through `NIM_MODIFY` + `NIF_INFO`.
fn show_toast(hwnd: HWND, title: &str, body: &str, warning: bool) {
    let mut data = notify_icon_data(hwnd);
    data.uFlags = NIF_INFO;
    copy_wide(&mut data.szInfoTitle, title);
    copy_wide(&mut data.szInfo, body);
    data.dwInfoFlags = if warning { NIIF_WARNING } else { NIIF_INFO };
    // SAFETY: `data` is fully initialised and `hWnd` identifies our icon.
    if !(unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }).as_bool() {
        diagnostic!(
            warn,
            "gpui-window: toast could not be shown: {title} / {body}"
        );
    }
}

/// Add the icon after startup or a TaskbarCreated broadcast. NIM_MODIFY
/// also covers a DPI-related broadcast when Explorer retained the icon.
fn refresh_icon(hwnd: HWND) {
    // SAFETY: 101 is the icon resource compiled by build.rs. Use shared
    // handles only. The diagnostic harness has no custom icon.
    let icon = unsafe {
        GetModuleHandleW(None)
            .and_then(|m| LoadIconW(Some(HINSTANCE(m.0)), PCWSTR(101usize as *const u16)))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
    }
    .unwrap_or_default();
    let mut data = notify_icon_data(hwnd);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = TRAY_CALLBACK_MESSAGE;
    data.hIcon = icon;
    copy_wide(&mut data.szTip, label("app"));
    // SAFETY: both requests use our window and the same icon id.
    let registered = unsafe {
        Shell_NotifyIconW(NIM_ADD, &data).as_bool()
            || Shell_NotifyIconW(NIM_MODIFY, &data).as_bool()
    };
    CONTEXT.with(|cell| {
        if let Some(context) = cell.borrow().as_ref() {
            if !registered && context.icon_retry_at.get().is_none() {
                diagnostic!(
                    warn,
                    "gpui-window: tray icon unavailable, waiting for Explorer"
                );
            }
            context
                .icon_retry_at
                .set((!registered).then(|| interop::now_ms().saturating_add(ICON_RETRY_MS)));
        }
    });
}

/// Base `NOTIFYICONDATAW` for our single icon.
fn notify_icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        ..Default::default()
    }
}

/// Copy `value` into a fixed-size, NUL-terminated Win32 UTF-16 buffer.
fn copy_wide(target: &mut [u16], value: &str) {
    let encoded: Vec<u16> = value.encode_utf16().collect();
    let length = encoded.len().min(target.len().saturating_sub(1));
    if let Some(head) = target.get_mut(..length) {
        head.copy_from_slice(&encoded[..length]);
    }
    if let Some(last) = target.get_mut(length) {
        *last = 0;
    }
}

/// Show the tray context menu and dispatch the picked item.
///
/// # Safety
/// `hwnd` must be the live tray window created by this thread.
unsafe fn show_menu(hwnd: HWND) {
    // SAFETY: creating/destroying our own menu; both are balanced below.
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };
    let active = TAKEOVER.with(|slot| slot.borrow().as_ref().is_some_and(Takeover::active));
    let mut entries = vec![
        (MENU_SHOW, label("show").to_owned()),
        (MENU_SETTINGS, label("tray").to_owned()),
        (
            MENU_TOGGLE,
            label(if active { "pause" } else { "resume" }).to_owned(),
        ),
    ];
    let (enabled, count) = POLICY.with(|slot| {
        slot.try_borrow()
            .ok()
            .and_then(|state| state.as_ref().map(|p| (p.enabled, p.games.len())))
            .unwrap_or_default()
    });
    entries.push((MENU_GAME, label("gameMode").to_owned()));
    if runtime::PROBE {
        entries.push((MENU_ADD_GAME, "Add game EXE...".into()));
        entries.push((MENU_CLEAR_GAMES, format!("Clear custom games ({count})")));
    }
    entries.push((MENU_QUIT, label("quit").to_owned()));
    let appended = entries.iter().try_for_each(|&(id, ref text)| {
        let title = windows::core::HSTRING::from(text.as_str());
        let flags = if id == MENU_GAME && enabled {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        // SAFETY: AppendMenuW copies the terminated string during the call.
        unsafe { AppendMenuW(menu, flags, id, &title) }
    });
    if appended.is_err() {
        // SAFETY: balancing CreatePopupMenu above.
        let _ = unsafe { DestroyMenu(menu) };
        return;
    }

    let Ok((cursor_x, cursor_y)) = interop::cursor_position() else {
        // SAFETY: balancing CreatePopupMenu above.
        let _ = unsafe { DestroyMenu(menu) };
        return;
    };
    let scale = interop::monitor_scale_factor(interop::monitor_from_point(cursor_x, cursor_y))
        .unwrap_or(1.);
    let _style = menu::apply(hwnd, menu, entries, scale);
    // Foregrounding before TrackPopupMenu lets the menu dismiss on outside click;
    // the posted WM_NULL afterwards is the documented companion workaround.
    // SAFETY: our own window.
    let previous = interop::foreground_window();
    let _ = unsafe { SetForegroundWindow(hwnd) };
    // SAFETY: `menu` is a live popup menu and `hwnd` is our tray window.
    let picked = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
            cursor_x,
            cursor_y,
            None,
            hwnd,
            None,
        )
    };
    // SAFETY: balancing CreatePopupMenu above.
    let _ = unsafe { DestroyMenu(menu) };
    // SAFETY: WM_NULL with null params is the documented menu-dismissal nudge.
    let _ = unsafe { PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0)) };

    // Avoid recording our invisible menu owner as the launcher's return target.
    if interop::foreground_window() == Some(hwnd) {
        if let Err(reason) = interop::return_target(hwnd, previous) {
            diagnostic!("gpui-window: tray_menu_restore_skipped={reason:?}");
        }
    }
    let picked = usize::try_from(picked.0).unwrap_or(0);
    match picked {
        MENU_SHOW => send_trigger(TriggerKind::Tray),
        MENU_SETTINGS => send_command(Command::Settings),
        MENU_TOGGLE => apply_takeover(hwnd, true),
        MENU_GAME if !runtime::PROBE => send_command(Command::SetGameMode(!enabled)),
        MENU_GAME | MENU_ADD_GAME | MENU_CLEAR_GAMES => change_game_mode(hwnd, picked),
        MENU_QUIT => request_quit(),
        _ => {}
    }
}

/// Send a launch trigger to the GPUI thread (unbounded channel, never blocks).
fn send_trigger(kind: TriggerKind) {
    send_command(Command::Trigger {
        kind,
        started: Instant::now(),
    });
}

fn apply_takeover(hwnd: HWND, toggle: bool) {
    let notice = TAKEOVER.with(|slot| match slot.borrow_mut().as_mut() {
        Some(state) => state.apply(toggle),
        None => Some(label("lock")),
    });
    if let Some(body) = notice {
        show_toast(hwnd, label("app"), body, true);
    }
}

fn refresh(reason: Refresh) {
    TAKEOVER.with(|slot| {
        if let Some(state) = slot.borrow().as_ref() {
            state.refresh(reason);
        }
    });
}

fn finish() {
    if let Some(state) = TAKEOVER.with(|slot| slot.take()) {
        state.finish();
    }
}

fn request_quit() {
    // SAFETY: end this tray thread's own message pump.
    unsafe { PostQuitMessage(0) };
}

/// Send a command to the GPUI thread if the tray context is available.
fn send_command(command: Command) {
    CONTEXT.with(|cell| {
        if let Some(context) = cell.borrow().as_ref() {
            let _ = context.commands.send(command);
        }
    });
}

/// Window procedure of the tray window.
///
/// # Safety
/// Standard `WNDPROC` contract: called by the OS for our tray window.
unsafe extern "system" fn tray_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let taskbar_created = CONTEXT.with(|cell| {
        cell.borrow()
            .as_ref()
            .is_some_and(|context| message == context.taskbar_created)
    });
    if taskbar_created {
        if let Some(mut slot) = POLICY.with(|p| p.try_borrow_mut().ok()?.take()) {
            slot.reconnect();
            POLICY.with(|p| p.replace(Some(slot)));
        }
        refresh_policy(hwnd, true);
        refresh_icon(hwnd);
        return LRESULT(0);
    }
    match message {
        WM_ENTERIDLE if wparam.0 == MSGF_MENU as usize => {
            menu::round_popup(hwnd, HWND(lparam.0 as *mut _));
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_MEASUREITEM
        | windows::Win32::UI::WindowsAndMessaging::WM_DRAWITEM
            if wparam.0 == 0 && unsafe { menu::handle(message, lparam) } =>
        {
            LRESULT(1)
        }
        FORWARD if !runtime::PROBE => {
            match wparam.0 {
                0 => send_trigger(TriggerKind::Tray),
                1 => send_command(Command::Settings),
                _ => {}
            }
            LRESULT(0)
        }
        policy::CHANGED => {
            refresh_policy(hwnd, true);
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            diagnostic!(
                "gpui-window: session=query_end logoff={}",
                lparam.0 as u32 & ENDSESSION_LOGOFF != 0
            );
            LRESULT(1)
        }
        WM_ENDSESSION => {
            diagnostic!(
                "gpui-window: session=end confirmed={} logoff={}",
                wparam.0 != 0,
                lparam.0 as u32 & ENDSESSION_LOGOFF != 0
            );
            // A cancelled logoff leaves the live session and its lock intact.
            if wparam.0 != 0 {
                finish();
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            refresh(Refresh::Display);
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE if wparam.0 == WTS_SESSION_UNLOCK as usize => {
            refresh_policy(hwnd, true);
            refresh(Refresh::Unlock);
            LRESULT(0)
        }
        WM_POWERBROADCAST if wparam.0 == PBT_APMRESUMEAUTOMATIC as usize => {
            refresh_policy(hwnd, true);
            refresh(Refresh::Resume);
            LRESULT(1)
        }
        TRAY_CALLBACK_MESSAGE => {
            let event = u32::try_from(lparam.0).unwrap_or(0) & 0xFFFF;
            if event == WM_LBUTTONUP || event == WM_RBUTTONUP {
                // SAFETY: `hwnd` is the window this procedure belongs to.
                unsafe { show_menu(hwnd) };
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            let id = i32::try_from(wparam.0).unwrap_or(0);
            refresh_policy(hwnd, true);
            dispatch_hotkey(hwnd, id, lparam);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            match id {
                MENU_SHOW => send_trigger(TriggerKind::Tray),
                MENU_SETTINGS => send_command(Command::Settings),
                MENU_QUIT => request_quit(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == CONTROL_TIMER_ID {
                refresh_policy(hwnd, false);
                drain_control(hwnd);
                let should_retry = CONTEXT.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .and_then(|context| context.icon_retry_at.get())
                        .is_some_and(|retry_at| interop::now_ms() >= retry_at)
                });
                if should_retry {
                    refresh_icon(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: standard WM_DESTROY handling for our own window.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => {
            // SAFETY: default processing for messages we do not handle.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
    }
}

/// Apply pending `TrayControl` messages. Runs on the tray thread.
fn drain_control(hwnd: HWND) {
    CONTEXT.with(|cell| {
        if let Some(context) = cell.borrow().as_ref() {
            while let Ok(control) = context.control.try_recv() {
                match control {
                    TrayControl::Toast { title, body } => {
                        show_toast(hwnd, &title, &body, false);
                    }
                    TrayControl::ConfigChanged { config, recovered } => {
                        let old = runtime::triggers();
                        runtime::publish(config, recovered);
                        if recovered {
                            diagnostic!(warn, "config reload rejected");
                            show_toast(hwnd, label("app"), label("recovered"), true);
                        } else {
                            diagnostic!("config-changed");
                            if !runtime::PROBE {
                                POLICY.with(|slot| {
                                    if let Some(policy) = slot.borrow_mut().as_mut() {
                                        policy.load_games();
                                    }
                                });
                                refresh_policy(hwnd, true);
                            }
                            if old != runtime::triggers() {
                                TAKEOVER.with(|slot| {
                                    if let Some(t) = slot.borrow_mut().as_mut() {
                                        t.stop_worker();
                                    }
                                });
                                apply_takeover(hwnd, false);
                            }
                            set_hotkeys(hwnd, !blocked());
                        }
                        send_command(Command::ConfigChanged);
                    }
                    TrayControl::Ready => {
                        apply_takeover(hwnd, false);
                        context.idle.borrow_mut().hidden(interop::now_ms());
                    }
                    TrayControl::Shown => {
                        context.idle.borrow_mut().shown();
                        refresh(Refresh::Show);
                    }
                    TrayControl::Hidden => context.idle.borrow_mut().hidden(interop::now_ms()),
                }
            }
            let now = interop::now_ms();
            let mut idle = context.idle.borrow_mut();
            if idle.due(now) {
                match interop::working_set() {
                    Ok(bytes) => {
                        diagnostic!("gpui-window: idle_rss_bytes={bytes}");
                        if let Some(median) = idle.sample(now, bytes) {
                            diagnostic!("gpui-window: idle_rss_median_bytes={median}");
                        }
                    }
                    Err(err) => {
                        idle.shown();
                        diagnostic!(warn, "gpui-window: RSS unavailable: {err}");
                    }
                }
            }
        }
    });
}

/// Id of our tray icon inside the tray window.
const TRAY_ICON_ID: u32 = 1;

/// A second Orbit Hub invocation requests the ring (0) or settings (1).
pub const FORWARD: u32 = WM_APP + 9;
/// Callback message the shell sends for our icon.
const TRAY_CALLBACK_MESSAGE: u32 = WM_APP + 1;

/// Id of the `Alt+Space` hotkey and of the control-poll timer.
const HOTKEY_ID: i32 = 1;
const CONTROL_TIMER_ID: usize = 1;
const CONTROL_POLL_MS: u32 = 100;
const ICON_RETRY_MS: u64 = 1_000;

/// Menu item ids.
const MENU_SETTINGS: usize = 7;
const MENU_SHOW: usize = 1;
const MENU_QUIT: usize = 2;
const MENU_TOGGLE: usize = 3;
const MENU_GAME: usize = 4;
const MENU_ADD_GAME: usize = 5;
const MENU_CLEAR_GAMES: usize = 6;
