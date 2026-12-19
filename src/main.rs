#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
macro_rules! diagnostic {
    (warn, $($arg:tt)*) => {tracing::warn!($($arg)*)};
    ($($arg:tt)*) => {tracing::info!($($arg)*)};
}

mod activation;
mod config;
#[cfg(windows)]
#[path = "platform/instance.rs"]
mod instance;
mod labels;
mod layout;
mod logging;
mod metrics;
#[cfg(windows)]
mod platform;
mod ring;
mod session;
mod theme;
#[cfg(windows)]
mod ui;

#[cfg(windows)]
mod runtime {
    use super::*;
    use data_logic::config::{Config, ConfigPaths, HotkeySettings};
    use platform::ConfigSink;
    use std::{
        path::PathBuf,
        sync::{Arc, OnceLock, RwLock},
        time::{Duration, Instant},
    };
    pub const PROBE: bool = false;
    pub const CLASS: &str = "OrbitHub.Tray.1";
    pub struct Snapshot {
        pub config: Arc<Config>,
        pub recovered: bool,
    }
    static LIVE: OnceLock<RwLock<Arc<Snapshot>>> = OnceLock::new();
    static LOCAL: OnceLock<PathBuf> = OnceLock::new();
    fn live() -> &'static RwLock<Arc<Snapshot>> {
        LIVE.get().expect("startup precedes native workers")
    }
    pub fn snapshot() -> Arc<Snapshot> {
        live().read().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn publish(config: Arc<Config>, recovered: bool) {
        labels::select(config.settings.language, instance::system_chinese());
        logging::level(config.settings.logging.level);
        *live().write().unwrap_or_else(|e| e.into_inner()) =
            Arc::new(Snapshot { config, recovered });
    }
    pub fn session_dir() -> Option<PathBuf> {
        LOCAL.get().map(|p| p.join("sessions"))
    }
    pub fn triggers() -> (bool, bool) {
        let t = &snapshot().config.settings.takeover;
        (t.win_tap, t.win_s)
    }
    pub fn hotkeys() -> HotkeySettings {
        snapshot().config.settings.hotkeys.clone()
    }

    fn watch(paths: ConfigPaths, publish: ConfigSink, stop: flume::Receiver<()>) {
        let mut watch = config::Watch::default();
        let start = Instant::now();
        let initial = snapshot();
        let mut current = initial.config.clone();
        let mut recovered = initial.recovered;
        while !stop.is_disconnected() {
            if let Some((next, invalid)) = watch.poll(
                &paths,
                start.elapsed().as_millis() as u64,
                &current,
                recovered,
            ) {
                recovered = invalid;
                current = next;
                publish(current.clone(), recovered);
            }
            let _ = stop.recv_timeout(Duration::from_millis(150));
        }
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
        let _logs = logging::start(paths.logs)?;
        let (config, recovered) = config::startup(&paths.config)?;
        labels::select(config.settings.language, instance::system_chinese());
        logging::level(config.settings.logging.level);
        LOCAL.set(paths.local).map_err(|_| "duplicate startup")?;
        LIVE.set(RwLock::new(Arc::new(Snapshot {
            config: Arc::new(config),
            recovered,
        })))
        .map_err(|_| "duplicate startup")?;
        let (stop, receiver) = flume::bounded(0);
        let mut worker = None;
        let result = platform::run(|sink| {
            worker = Some(
                std::thread::Builder::new()
                    .name("orbit-config".into())
                    .spawn(move || watch(paths.config, sink, receiver))?,
            );
            Ok(())
        });
        drop(stop);
        if let Some(worker) = worker {
            let _ = worker.join();
        }
        result?;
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
