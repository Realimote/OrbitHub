//! Tray-thread ownership of the process lock and optional keyboard worker.
use crate::labels::label;
use platform_logic::session_lock::{SessionGuard, SessionIdentity};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};

use super::{hook, interop, Command, SharedWindowState};
use crate::session::Files;

pub struct Takeover {
    guard: SessionGuard<Files>,
    worker: Option<hook::Worker>,
    shared: Arc<SharedWindowState>,
    commands: flume::Sender<Command>,
}

impl Takeover {
    pub fn start(
        shared: Arc<SharedWindowState>,
        commands: flume::Sender<Command>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let pid = std::process::id();
        let mut session = 0;
        // SAFETY: current PID and writable output. Only sample Esc at startup.
        let esc = unsafe {
            ProcessIdToSessionId(pid, &mut session)?;
            GetAsyncKeyState(i32::from(VK_ESCAPE.0)) < 0
        };
        let now = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
        let boot_ms = now.saturating_sub(interop::now_ms());
        let root = crate::runtime::session_dir()
            .ok_or("session directory unavailable")?
            .join(session.to_string());
        if !root.is_absolute() {
            return Err("LOCALAPPDATA is not absolute".into());
        }
        let files = Files::open(root, boot_ms)?;
        let (guard, report) =
            SessionGuard::start(files, SessionIdentity::new(pid, session, boot_ms), esc)?;
        diagnostic!(
            "gpui-window: startup takeover={:?} previous_clean={} had_lock={} abnormal={} consecutive_abnormal={} esc_held={} pid={pid}",
            report.takeover, report.clean_exit_found, report.had_lock, report.abnormal_exit_detected,
            report.consecutive_abnormal_exits, report.esc_held
        );
        Ok(Self {
            guard,
            worker: None,
            shared,
            commands,
        })
    }

    pub fn active(&self) -> bool {
        self.worker.is_some()
    }

    pub fn safe_mode(&self) -> bool {
        self.guard.takeover().is_safe_mode()
    }

    /// Only a deliberate menu action may leave safe mode.
    pub fn apply(&mut self, toggle: bool) -> Option<&'static str> {
        if crate::runtime::triggers() == (false, false) {
            return toggle.then(|| label("disabled"));
        }
        if toggle {
            if let Some(worker) = self.worker.take() {
                self.guard.pause();
                worker.stop();
                diagnostic!("gpui-window: takeover paused");
                return Some(label("paused"));
            }
            self.guard.enable_takeover();
        }
        if !self.guard.is_takeover_enabled() {
            return self.safe_mode().then(|| label("safe"));
        }
        if self.worker.is_none() {
            match hook::spawn(self.shared.clone(), self.commands.clone()) {
                Ok(worker) => {
                    self.worker = Some(worker);
                    diagnostic!("gpui-window: takeover enabled");
                }
                Err(err) => {
                    diagnostic!(warn, "gpui-window: hook unavailable: {err}");
                    return Some(label("fallback"));
                }
            }
        }
        None
    }

    pub fn refresh(&self, reason: hook::Refresh) {
        if let Some(worker) = &self.worker {
            worker.refresh(reason);
        }
    }

    pub fn stop_worker(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.stop();
        }
    }
    pub fn finish(mut self) {
        self.stop_worker();
        match self.guard.end_clean() {
            Ok(()) => diagnostic!("gpui-window: clean exit"),
            Err(err) => diagnostic!(warn, "gpui-window: clean exit failed: {err}"),
        }
    }
}
