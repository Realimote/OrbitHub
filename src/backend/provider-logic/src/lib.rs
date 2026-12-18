//! Platform-independent Orbit Hub backend. Native adapters live in the application.
//!
//! Modules:
//! - [`everything_ipc`]: Everything WM_COPYDATA / COPYDATASTRUCT message framing.
//! - [`listary`]: Listary request/response types + URL (default port 38431).
//! - [`explorer`]: Explorer `search-ms:` fallback URL builder (an action, not a
//!   result source).
//! - [`probe_cache`]: provider probe cache / backoff state machine.

#![forbid(unsafe_code)]

pub mod everything_ipc;
pub mod explorer;
pub mod listary;
pub mod probe_cache;
