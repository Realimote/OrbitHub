//! Commands exchanged between the Win32 threads (hook, tray), the GPUI view and
//! the main-thread controller.
//!
//! The hook callback only ever *sends* on this channel; it never runs UI or
//! blocking work (AGENTS.md §3, T-003).

pub use crate::metrics::TriggerKind;
use std::time::{Duration, Instant};

/// Message from a Win32 thread or the view to the main-thread controller.
#[derive(Debug, Clone)]
pub enum Command {
    /// Open (or toggle) the launcher.
    Trigger {
        /// What asked for the launcher.
        kind: TriggerKind,
        /// Monotonic QPC clock on Windows.
        started: Instant,
    },
    Frame {
        id: u64,
        elapsed: Duration,
    },
    CheckReturn {
        id: u64,
        confirmed: bool,
    },
    Deactivated,
    OutsideClick,
    /// A category enters its page. None backs out one level.
    Navigate(Option<data_logic::config::CategoryId>),
    /// Windows accepted only part of a Start-mask batch. The key passed through.
    StartMaskFailed {
        kind: TriggerKind,
        sent: u32,
        expected: u32,
    },
    /// Fixed catalog keys resolved by the controller, never by a hook or worker.
    Notice(&'static str, &'static str),
    Refreshed {
        source: &'static str,
        lost: bool,
    },
    /// Close the launcher.
    Close {
        /// A successful launch leaves focus with the new target.
        restore_focus: bool,
        /// Short reason recorded in the stderr trace.
        reason: &'static str,
    },
    /// Ignore a timer that belongs to a cancelled dismissal.
    FinishClose {
        started: Instant,
        reason: &'static str,
    },
    ConfigChanged,
    SetGameMode(bool),
    Settings,
    /// Visible logical width beside the ring, within the fixed editor window. None finishes editing.
    EditSize(Option<u16>),
    DragImage(Option<crate::layout::DragImage>),
    /// Exit the process.
    Quit,
}
