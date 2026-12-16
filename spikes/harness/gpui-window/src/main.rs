//! Phase 1b-0 stack-decision spike (DECISIONS **A-007**): a minimal Rust + GPUI
//! ring window that proves the Orbit Hub launcher window semantics on Windows 11.
//!
//! This is throwaway spike code, **not** the app scaffold. A-001 (Tauri) stays
//! locked until the A-007 criteria pass on real Windows 11 24H2 and the
//! maintainer declares the result (Q-009).
//!
//! On Linux the crate is a stub: GPUI and the `windows` crate are Windows-only
//! dependencies, so `cargo test --workspace` stays fast and green (A-004).

// The pure geometry (and its tests) is only wired to the Windows path here.
#![cfg_attr(not(windows), allow(dead_code))]

mod activation;
mod layout;
mod metrics;
mod session;

#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    if let Err(err) = win::run() {
        eprintln!("gpui-window: fatal: {err}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    println!("gpui-window: run on Windows 11 24H2 (A-007 spike)");
}
