#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod activation;
mod config;
#[cfg(windows)]
#[path = "platform/instance.rs"]
mod instance;
mod labels;
mod layout;
mod metrics;
#[cfg(windows)]
mod platform;
mod session;
mod theme;
#[cfg(windows)]
mod ui;

#[cfg(windows)]
mod runtime {
    use super::*;
    use std::{path::PathBuf, sync::OnceLock};
    pub const PROBE: bool = false;
    pub const CLASS: &str = "OrbitHub.Tray.1";
    pub struct Startup {
        pub config: data_logic::config::Config,
        pub recovered: bool,
        pub local: PathBuf,
    }
    static STARTUP: OnceLock<Startup> = OnceLock::new();
    pub fn snapshot() -> &'static Startup {
        STARTUP.get().expect("startup precedes native workers")
    }
    pub fn session_dir() -> Option<PathBuf> {
        Some(snapshot().local.join("sessions"))
    }
    pub fn triggers() -> (bool, bool) {
        let t = &snapshot().config.settings.takeover;
        (t.win_tap, t.win_s)
    }
    pub fn alt_space() -> bool {
        snapshot()
            .config
            .settings
            .hotkeys
            .open_main_fallback
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("Alt+Space"))
    }
    pub fn start() -> Result<(), Box<dyn std::error::Error>> {
        use std::env;
        let settings = env::args_os().nth(1).as_deref() == Some("--settings".as_ref());
        let Some(_instance) = instance::acquire(settings)? else {
            return Ok(());
        };
        let exe = env::current_exe()?;
        let paths = config::Paths::resolve(
            exe.parent().ok_or("executable directory")?,
            env::var_os("APPDATA").map(PathBuf::from),
            env::var_os("LOCALAPPDATA").map(PathBuf::from),
        )?;
        let (config, recovered) = config::startup(&paths.config)?;
        labels::select(config.settings.language, instance::system_chinese());
        STARTUP
            .set(Startup {
                config,
                recovered,
                local: paths.local,
            })
            .map_err(|_| "duplicate startup")?;
        platform::run()?;
        Ok(())
    }
}

#[cfg(windows)]
fn main() {
    if let Err(error) = runtime::start() {
        eprintln!("OrbitHub: {error}");
        instance::show_failure();
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Orbit Hub requires Windows 11 x64.");
}
