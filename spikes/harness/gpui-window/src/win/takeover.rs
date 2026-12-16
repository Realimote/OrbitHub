//! Tray-thread ownership of the process lock and optional keyboard worker.
use platform_logic::session_lock::{SessionGuard, SessionIdentity};
use std::path::PathBuf;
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
        let root =
            PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA unavailable")?)
                .join("OrbitHub")
                .join("gpui-window")
                .join(session.to_string());
        if !root.is_absolute() {
            return Err("LOCALAPPDATA is not absolute".into());
        }
        let files = Files::open(root, boot_ms)?;
        let (guard, report) =
            SessionGuard::start(files, SessionIdentity::new(pid, session, boot_ms), esc)?;
        eprintln!(
            "gpui-window: startup takeover={:?} previous_clean={}",
            report.takeover, report.clean_exit_found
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

    /// Only a deliberate menu action may leave safe mode.
    pub fn apply(&mut self, toggle: bool) -> Option<&'static str> {
        if toggle {
            if let Some(worker) = self.worker.take() {
                self.guard.pause();
                worker.stop();
                eprintln!("gpui-window: takeover paused");
                return Some("Win takeover paused. Use Alt+Space or the tray.");
            }
            self.guard.enable_takeover();
        }
        if !self.guard.is_takeover_enabled() {
            return Some(
                "Safe mode. Use Alt+Space or the tray. Select Enable Win takeover to resume.",
            );
        }
        if self.worker.is_none() {
            match hook::spawn(self.shared.clone(), self.commands.clone()) {
                Ok(worker) => {
                    self.worker = Some(worker);
                    eprintln!("gpui-window: takeover enabled");
                }
                Err(err) => {
                    eprintln!("gpui-window: hook unavailable: {err}");
                    return Some("Win takeover unavailable. Use Alt+Space or the tray.");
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

    pub fn finish(mut self) {
        if let Some(worker) = self.worker.take() {
            worker.stop();
        }
        match self.guard.end_clean() {
            Ok(()) => eprintln!("gpui-window: clean exit"),
            Err(err) => eprintln!("gpui-window: clean exit failed: {err}"),
        }
    }
}
