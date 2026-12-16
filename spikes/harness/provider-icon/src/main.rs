//! Orbit Hub Phase 1b spike harness: provider + icon extraction (throwaway).
//!
//! The Windows console probe checks Shell icon extraction independently of the
//! provider integration. See README.md and LOG-TEMPLATE.md.

#[cfg(any(windows, test))]
mod providers;
#[cfg(windows)]
mod windows_everything;
#[cfg(windows)]
mod windows_icons;
#[cfg(windows)]
mod windows_providers;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("provider-icon: {err}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn run() -> std::io::Result<()> {
    let mut args = std::env::args_os().skip(1).peekable();
    let count = args.len();
    match args.peek().and_then(|s| s.to_str()) {
        Some("--providers") => {
            args.next();
            let port = match args.next() {
                Some(arg) => arg
                    .to_str()
                    .and_then(|s| s.parse::<u16>().ok())
                    .filter(|p| *p != 0)
                    .ok_or_else(|| std::io::Error::other("expected port 1..65535"))?,
                None => provider_logic::listary::DEFAULT_PORT,
            };
            if args.next().is_some() {
                return Err(std::io::Error::other("usage: --providers [port]"));
            }
            windows_providers::run(port)
        }
        Some("--explorer") if count == 1 => windows_providers::explorer(),
        _ => windows_icons::probe(args.map(std::path::PathBuf::from).collect()),
    }
}

#[cfg(not(windows))]
fn main() {
    println!(
        "provider-icon spike must run on Windows 11 24H2 (Phase 1b). \
         On Linux run `cargo test -p provider-logic` for the pure logic."
    );
}
