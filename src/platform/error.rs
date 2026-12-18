//! Typed errors for the Windows platform. No `unwrap`/`expect` on OS results.

use thiserror::Error;

/// Everything that can go wrong while setting up or showing the launcher.
#[derive(Debug, Error)]
pub enum PlatformError {
    /// A Win32 call reported failure (`Error::from_win32`).
    #[error("Win32 call `{call}` failed: {source}")]
    Win32 {
        /// Name of the Win32 API that failed.
        call: &'static str,
        /// Win32 error, including the system message.
        #[source]
        source: windows::core::Error,
    },

    /// A Win32 call that signals failure with `false`/`0`.
    #[error("Win32 call `{call}` returned failure")]
    False {
        /// Name of the Win32 API that failed.
        call: &'static str,
    },

    /// GPUI reported an error (window creation/update).
    #[error("gpui error: {0}")]
    Gpui(String),

    /// The cursor's monitor could not be matched to a GPUI display.
    #[error("cursor monitor has no matching GPUI display")]
    NoDisplay,

    /// A worker thread could not be started.
    #[error("cannot start thread `{name}`: {source}")]
    Thread {
        /// Thread name.
        name: &'static str,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },
}

/// Platform operation result.
pub type PlatformResult<T> = Result<T, PlatformError>;
