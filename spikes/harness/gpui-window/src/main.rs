//! Phase 1b hook and window probe on the selected Rust + GPUI stack (A-007).
//! Shares the native controller with OrbitHub and supplies diagnostic views.
//!
//! On Linux the crate is a stub: GPUI and the `windows` crate are Windows-only
//! dependencies, so `cargo test --workspace` stays fast and green (A-004).

#[cfg(windows)]
macro_rules! diagnostic {
    (warn, $($arg:tt)*) => {eprintln!($($arg)*)};
    ($($arg:tt)*) => {eprintln!($($arg)*)};
}

// Shared controller tests run in the product crate.

#[cfg(windows)]
#[path = "../../../../src/activation.rs"]
mod activation;
#[cfg(any(windows, test))]
mod favicon;
#[cfg(any(windows, test))]
mod labels;
#[cfg(windows)]
#[path = "../../../../src/layout.rs"]
mod layout;
#[cfg(windows)]
#[path = "../../../../src/metrics.rs"]
mod metrics;
#[cfg(any(windows, test))]
mod requests;
#[cfg(windows)]
#[path = "../../../../src/session.rs"]
mod session;

#[cfg(windows)]
#[path = "../../../../src/platform/mod.rs"]
mod platform;
#[cfg(windows)]
mod ui;

#[cfg(windows)]
fn main() {
    if let Err(err) = platform::run(|_| Ok(())) {
        eprintln!("gpui-window: fatal: {err}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    println!("gpui-window: run on Windows 11 24H2 (A-007 spike)");
}

#[cfg(windows)]
mod runtime {
    pub const PROBE: bool = true;
    pub fn tray_colors() -> Option<[u32; 3]> {
        None
    }
    pub const CLASS: &str = "OrbitHubGpuiSpikeTray";
    // The probe handles its session-only toggle directly on the tray thread.
    pub async fn set_game_mode(_: bool) -> bool {
        false
    }
    pub fn game_settings() -> (bool, Vec<String>) {
        (
            std::env::args_os().skip(1).any(|arg| arg == "--game-mode"),
            vec![],
        )
    }
    pub fn triggers() -> (bool, bool) {
        (true, true)
    }
    pub fn editor_always_on_top() -> bool {
        true
    }
    pub fn show_on_start() -> bool {
        false
    }
    pub fn hotkeys() -> data_logic::config::HotkeySettings {
        Default::default()
    }
    pub fn publish(_: std::sync::Arc<data_logic::config::Config>, _: bool) {}
    pub fn session_dir() -> Option<std::path::PathBuf> {
        std::env::var_os("LOCALAPPDATA")
            .map(|v| std::path::PathBuf::from(v).join("OrbitHub/gpui-window"))
    }
}
