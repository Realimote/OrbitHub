//! Low-level keyboard and mouse hooks, on their own thread (T-003, AGENTS.md §3).
//!
//! The keyboard callback classifies each event, applies the Start mask when
//! needed, and queues launcher commands and diagnostics. UI and logging run
//! outside the callbacks.
//!
//! **Implemented, pending real-Windows verification** (A-004): the hook thread
//! is cross-compiled and linked, but was never executed on Windows here.

use std::cell::RefCell;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::Instant;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP, WM_QUIT};

use platform_logic::hook_classifier::{
    HookAction, HookClassifier, Key, KeyEvent, KeyTransition, Modifier,
};
use windows::Win32::Foundation::{ERROR_INVALID_HOOK_HANDLE, HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL,
    VK_RMENU, VK_RSHIFT, VK_RWIN, VK_S,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, KillTimer, SetTimer, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HC_ACTION, HHOOK, HOOKPROC, KBDLLHOOKSTRUCT,
    LLKHF_INJECTED, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WINDOWS_HOOK_ID, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
};

use super::command::{Command, TriggerKind};
use super::error::{PlatformError, PlatformResult};
use super::interop;
use super::state::SharedWindowState;

/// Thread-local state for the hook callbacks.
///
/// The callbacks execute on the thread that installed the hook, so a
/// `thread_local!` (not a mutex) gives lock-free access with no contention.
struct HookContext {
    stopped: Arc<AtomicBool>,
    classifier: HookClassifier,
    triggers: (bool, bool),
    state: Arc<SharedWindowState>,
    commands: flume::Sender<Command>,
}

thread_local! {
    static CONTEXT: RefCell<Option<HookContext>> = const { RefCell::new(None) };
}

/// Run `f` with the hook context; `None` if the hooks are not installed.
fn with_context<T>(f: impl FnOnce(&mut HookContext) -> T) -> Option<T> {
    CONTEXT.with(|cell| {
        cell.borrow_mut()
            .as_mut()
            .filter(|ctx| !ctx.stopped.load(Ordering::Acquire))
            .map(f)
    })
}

struct Hooks {
    keyboard: HHOOK,
    mouse: HHOOK,
    module: HINSTANCE,
    timer: usize,
}

const REFRESH: u32 = WM_APP + 2;

#[repr(usize)]
#[derive(Clone, Copy)]
pub enum Refresh {
    Show,
    Unlock,
    Resume,
    Display,
}

/// Owned by the tray thread. A pause stops the message loop and removes both
/// hooks. System notifications can only refresh an already running worker.
pub struct Worker {
    id: u32,
    thread: thread::JoinHandle<()>,
    stopped: Arc<AtomicBool>,
}

impl Worker {
    pub fn refresh(&self, reason: Refresh) {
        if self.thread.is_finished() {
            return;
        }
        // SAFETY: this worker created its message queue before reporting ready.
        if let Err(err) =
            unsafe { PostThreadMessageW(self.id, REFRESH, WPARAM(reason as usize), LPARAM(0)) }
        {
            diagnostic!(warn, "gpui-window: refresh request failed: {err}");
        }
    }

    pub fn stop(self) {
        self.stopped.store(true, Ordering::Release);
        // SAFETY: post only to our own worker. Never join from a hook callback.
        if !self.thread.is_finished()
            && unsafe { PostThreadMessageW(self.id, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_err()
        {
            // Fail open even if the thread queue is full. Its next message
            // will tear down the hooks without delaying the clean-exit marker.
            diagnostic!(warn, "gpui-window: hook worker disabled, quit post failed");
            return;
        }
        let _ = self.thread.join();
    }
}

/// Install the keyboard + mouse hooks on a dedicated thread and pump messages.
///
/// Returns once both hooks are installed; an `Err` means the hotkey path is
/// degraded and the caller must surface that (tray "Show launcher" still works).
pub fn spawn(
    state: Arc<SharedWindowState>,
    commands: flume::Sender<Command>,
) -> PlatformResult<Worker> {
    let (ready_tx, ready_rx) = mpsc::channel::<PlatformResult<u32>>();
    let stopped = Arc::new(AtomicBool::new(false));
    let worker_stop = stopped.clone();
    let thread = thread::Builder::new()
        .name("gpui-window-hook".to_owned())
        .spawn(
            move || match install(&state, &commands, worker_stop.clone()) {
                Ok(hooks) => {
                    // SAFETY: querying the id of the calling thread.
                    let _ = ready_tx.send(Ok(unsafe { GetCurrentThreadId() }));
                    pump(hooks, &worker_stop);
                }
                Err(err) => {
                    let _ = ready_tx.send(Err(err));
                }
            },
        )
        .map_err(|source| PlatformError::Thread {
            name: "gpui-window-hook",
            source,
        })?;

    let id = ready_rx.recv().map_err(|_| PlatformError::Thread {
        name: "gpui-window-hook",
        source: io::Error::other("hook thread exited before reporting installation"),
    })??;
    Ok(Worker {
        id,
        thread,
        stopped,
    })
}

/// Create the classifier and install both low-level hooks.
fn install(
    state: &Arc<SharedWindowState>,
    commands: &flume::Sender<Command>,
    stopped: Arc<AtomicBool>,
) -> PlatformResult<Hooks> {
    CONTEXT.with(|cell| {
        *cell.borrow_mut() = Some(HookContext {
            stopped,
            classifier: HookClassifier::default(),
            triggers: crate::runtime::triggers(),
            state: Arc::clone(state),
            commands: commands.clone(),
        });
    });

    // SAFETY: a null module name returns the executable containing both callbacks.
    let module = unsafe { GetModuleHandleW(None) }.map_err(|source| PlatformError::Win32 {
        call: "GetModuleHandleW(hooks)",
        source,
    })?;
    let module = HINSTANCE(module.0);
    // SAFETY: both callbacks are defined in this executable. This thread pumps messages.
    let keyboard =
        unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), Some(module), 0) }
            .map_err(|source| PlatformError::Win32 {
                call: "SetWindowsHookExW(WH_KEYBOARD_LL)",
                source,
            })?;
    // SAFETY: same as above.
    let mouse = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), Some(module), 0) }
        .map_err(|source| {
            // SAFETY: balancing the keyboard hook installed above.
            let _ = unsafe { UnhookWindowsHookEx(keyboard) };
            PlatformError::Win32 {
                call: "SetWindowsHookExW(WH_MOUSE_LL)",
                source,
            }
        })?;

    // SAFETY: Win32 assigns a timer ID on this thread, which consumes WM_TIMER.
    let timer = unsafe { SetTimer(None, 0, REINSTALL_INTERVAL_MS, None) };
    if timer == 0 {
        // SAFETY: balancing the hooks installed above.
        unsafe {
            let _ = UnhookWindowsHookEx(keyboard);
            let _ = UnhookWindowsHookEx(mouse);
        }
        return Err(PlatformError::False {
            call: "SetTimer(hook re-install)",
        });
    }

    reset_keyboard_state();
    Ok(Hooks {
        keyboard,
        mouse,
        module,
        timer,
    })
}

/// Message loop for the hook thread. Never returns on its own in normal
/// operation (the process exits first).
fn pump(mut hooks: Hooks, stopped: &AtomicBool) {
    let mut message = MSG::default();
    let mut refresh_failed = false;
    loop {
        // SAFETY: `message` is a valid out-parameter; None = this thread's queue.
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if result.0 <= 0 || stopped.load(Ordering::Acquire) {
            // 0 = WM_QUIT, -1 = error; either way stop pumping.
            break;
        }
        let timer = message.message == WM_TIMER && message.wParam.0 == hooks.timer;
        if timer || message.message == REFRESH {
            let keyboard = replace_hook(
                &mut hooks.keyboard,
                hooks.module,
                WH_KEYBOARD_LL,
                Some(keyboard_hook),
            );
            let mouse = replace_hook(
                &mut hooks.mouse,
                hooks.module,
                WH_MOUSE_LL,
                Some(mouse_hook),
            );
            if matches!(keyboard, Ok(true)) {
                reset_keyboard_state();
            }
            let failed = keyboard.is_err() || mouse.is_err();
            if failed {
                diagnostic!(warn,"gpui-window: hook refresh failed (keyboard: {:?}, mouse: {:?}); retrying in 60s", keyboard.as_ref().err(), mouse.as_ref().err());
                if !refresh_failed {
                    with_context(|context| {
                        let _ = context
                            .commands
                            .try_send(Command::Notice("hotkey", "retry"));
                    });
                }
            } else {
                let source = if timer {
                    "timer"
                } else {
                    match message.wParam.0 {
                        n if n == Refresh::Show as usize => "show",
                        n if n == Refresh::Unlock as usize => "unlock",
                        n if n == Refresh::Resume as usize => "resume",
                        n if n == Refresh::Display as usize => "display",
                        _ => "unknown",
                    }
                };
                with_context(|ctx| {
                    let _ = ctx.commands.try_send(Command::Refreshed {
                        source,
                        lost: matches!(keyboard, Ok(true)),
                    });
                });
            }
            refresh_failed = failed;
            continue;
        }
        // SAFETY: `message` was filled in by GetMessageW.
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    // SAFETY: unhooking hooks that this thread installed.
    unsafe {
        let _ = KillTimer(None, hooks.timer);
        let _ = UnhookWindowsHookEx(hooks.keyboard);
        let _ = UnhookWindowsHookEx(hooks.mouse);
    }
}

/// Install before removing the previous hook. Both callbacks run on this
/// thread, which processes no input between the two calls.
/// Returns true if Windows had already removed the old hook.
fn replace_hook(
    current: &mut HHOOK,
    module: HINSTANCE,
    kind: WINDOWS_HOOK_ID,
    callback: HOOKPROC,
) -> windows::core::Result<bool> {
    // SAFETY: same module, thread and callbacks as the first installation.
    let replacement = unsafe { SetWindowsHookExW(kind, callback, Some(module), 0) }?;
    // SAFETY: both handles were obtained on this thread.
    let old_hook_missing = match unsafe { UnhookWindowsHookEx(*current) } {
        Ok(()) => false,
        Err(err) if err.code() == ERROR_INVALID_HOOK_HANDLE.to_hresult() => true,
        Err(err) => {
            // Keep the old hook on an unexpected failure.
            let _ = unsafe { UnhookWindowsHookEx(replacement) };
            return Err(err);
        }
    };
    *current = replacement;
    Ok(old_hook_missing)
}

/// Snapshot keys whose original down events may have been missed. Only call
/// outside the hook callback, after installation or confirmed hook loss.
fn reset_keyboard_state() {
    with_context(|context| {
        context.classifier.reset();
        let now = interop::now_ms();
        for key in [
            VK_LCONTROL,
            VK_RCONTROL,
            VK_LMENU,
            VK_RMENU,
            VK_LSHIFT,
            VK_RSHIFT,
            VK_S,
        ] {
            // SAFETY: a documented virtual-key code. The sign bit means held.
            if unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0 {
                context.classifier.feed(KeyEvent::down(map_key(key.0), now));
            }
        }
    });
}

/// Map a virtual-key code to the classifier's key space.
fn map_key(vk: u16) -> Key {
    match VIRTUAL_KEY(vk) {
        VK_LWIN => Key::LeftWin,
        VK_RWIN => Key::RightWin,
        VK_S => Key::S,
        VK_LCONTROL => Key::Modifier(Modifier::LeftCtrl),
        VK_RCONTROL => Key::Modifier(Modifier::RightCtrl),
        VK_LMENU => Key::Modifier(Modifier::LeftAlt),
        VK_RMENU => Key::Modifier(Modifier::RightAlt),
        VK_LSHIFT => Key::Modifier(Modifier::LeftShift),
        VK_RSHIFT => Key::Modifier(Modifier::RightShift),
        _ => Key::Other(vk),
    }
}

/// Feed one key event to the classifier and act on the verdict.
///
/// Returns `true` when the OS event must be swallowed.
fn handle_key(vk: u16, transition: KeyTransition) -> bool {
    let started = Instant::now();
    let at_ms = interop::now_ms();
    let Some(action) = with_context(|context| {
        let key = map_key(vk);
        let pass_win = context.state.blocked(TriggerKind::WinTap);
        if pass_win
            && matches!(key, Key::LeftWin | Key::RightWin)
            && transition == KeyTransition::Down
            && !context.classifier.is_win_down()
        {
            // Aggregate only. The tray drains the counter outside the callback.
            context
                .state
                .native_win_presses
                .fetch_add(1, Ordering::Relaxed);
        }
        crate::activation::route_key(
            &mut context.classifier,
            context.triggers,
            KeyEvent {
                key,
                transition,
                at_ms,
            },
            pass_win,
        )
    }) else {
        return false;
    };

    let (kind, expected, mask) = match action {
        HookAction::ToggleRing => (
            TriggerKind::WinTap,
            3,
            interop::mask_start_and_release_win(vk),
        ),
        HookAction::OpenSearch => (TriggerKind::WinSearch, 2, interop::mask_start()),
        _ => return action.consumes_event(),
    };
    with_context(|context| match mask {
        Ok(()) => {
            let queued = context
                .commands
                .try_send(Command::Trigger { kind, started })
                .is_ok();
            if !queued && action == HookAction::OpenSearch {
                context.classifier.reject_search();
                return false;
            }
            // Bare Win already has a replacement key-up, even if the UI disconnected.
            true
        }
        Err(sent) => {
            if action == HookAction::OpenSearch {
                context.classifier.reject_search();
            }
            let _ = context.commands.try_send(Command::StartMaskFailed {
                kind,
                sent,
                expected,
            });
            false
        }
    })
    .unwrap_or(false)
}

/// `WH_KEYBOARD_LL` callback. Runs on the hook thread; must never block.
///
/// # Safety
/// Called by the OS with `lparam` pointing to a live `KBDLLHOOKSTRUCT` when
/// `code == HC_ACTION`.
unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code != HC_ACTION as i32 {
        // SAFETY: forwarding unchanged; required by the hook contract.
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }
    // SAFETY: see the function contract.
    let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
    if info.flags.contains(LLKHF_INJECTED) {
        // Our own Start-menu mask / Win release must not re-enter the classifier.
        // SAFETY: forwarding unchanged.
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }
    let Ok(message) = u32::try_from(wparam.0) else {
        // SAFETY: forwarding unchanged.
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    };
    let transition = match message {
        WM_KEYDOWN | WM_SYSKEYDOWN => KeyTransition::Down,
        WM_KEYUP | WM_SYSKEYUP => KeyTransition::Up,
        _ => {
            // SAFETY: forwarding unchanged.
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        }
    };

    let swallow = u16::try_from(info.vkCode).is_ok_and(|vk| handle_key(vk, transition));
    if swallow {
        LRESULT(1)
    } else {
        // SAFETY: forwarding unchanged.
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }
}

/// `LLMHF_INJECTED` flag of `MSLLHOOKSTRUCT::flags`.
const LLMHF_INJECTED: u32 = 0x01;

/// `WH_MOUSE_LL` callback: close the launcher when the user clicks outside it.
///
/// The click is never swallowed: "outside passes through" (T-004/U-010).
///
/// # Safety
/// Called by the OS with `lparam` pointing to a live `MSLLHOOKSTRUCT` when
/// `code == HC_ACTION`.
unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code != HC_ACTION as i32 {
        // SAFETY: forwarding unchanged.
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }
    let Ok(message) = u32::try_from(wparam.0) else {
        // SAFETY: forwarding unchanged.
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    };
    if !matches!(message, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
        // SAFETY: forwarding unchanged.
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }
    // SAFETY: see the function contract; code >= 0 means the struct is valid.
    let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
    if info.flags & LLMHF_INJECTED != 0 {
        // SAFETY: forwarding unchanged.
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    let outside = with_context(|context| {
        context.state.is_visible()
            && !context.state.contains(info.pt.x, info.pt.y)
            && context.state.claim_outside_click()
    })
    .unwrap_or(false);
    if outside {
        with_context(|context| {
            let _ = context.commands.try_send(Command::Close {
                restore_focus: false,
                reason: "outside click",
            });
        });
    }

    // SAFETY: forwarding unchanged: outside clicks must also reach the window
    // the user actually clicked.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// `WM_TIMER` period for the hook re-install (T-003: 60 s).
const REINSTALL_INTERVAL_MS: u32 = 60_000;
