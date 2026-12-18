//! Shared diagnostics for the GPUI settings window and the standalone console.
pub mod providers;
#[cfg(windows)]
mod windows_everything;
#[cfg(windows)]
pub mod windows_icons;
#[cfg(windows)]
pub mod windows_providers;

/// Only owned, top-down BGRA pixels leave the COM worker.
#[derive(Clone)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}
