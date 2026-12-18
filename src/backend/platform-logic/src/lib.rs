//! Platform-independent Orbit Hub backend. Native adapters live in the application.
//!
//! Modules:
//! - [`hook_classifier`]: bare-Win / Win+S key-event classification state machine.
//! - [`session_lock`]: session.lock / clean-exit / safe-mode decision logic.
//! - [`command_line`]: `CommandLineBuilder` (argv escaping + cmd metacharacters).

pub mod command_line;
pub mod hook_classifier;
pub mod session_lock;
