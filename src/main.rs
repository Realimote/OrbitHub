#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
macro_rules! diagnostic {
    (warn, $($arg:tt)*) => {tracing::warn!($($arg)*)};
    ($($arg:tt)*) => {tracing::info!($($arg)*)};
}

mod activation;
mod arrangement;
mod bookmarks;
#[cfg(windows)]
#[path = "platform/catalog.rs"]
mod catalog;
mod config;
mod editor;
#[cfg(windows)]
#[path = "platform/everything.rs"]
mod everything;
#[cfg(windows)]
#[path = "platform/files.rs"]
mod files;
#[cfg(windows)]
#[path = "platform/folders.rs"]
mod folders;
mod icons;
mod import;
#[cfg(windows)]
#[path = "platform/instance.rs"]
mod instance;
mod labels;
mod launch;
mod layout;
mod lens;
mod logging;
mod metrics;
mod monet;
#[cfg(windows)]
#[path = "platform/launch.rs"]
mod native_launch;
#[cfg(windows)]
mod platform;
mod ring;
mod search;
mod session;
mod text;
mod theme;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
#[path = "platform/wallpaper.rs"]
mod wallpaper;

#[cfg(windows)]
mod runtime {
    use super::*;
    pub use catalog::{refresh as refresh_catalog, rescan, snapshot as catalog};
    use data_logic::config::{Config, ConfigPaths, HotkeySettings};
    pub fn icon_dir() -> Option<PathBuf> {
        LOCAL.get().map(|p| p.join("icons"))
    }
    pub use files::{query as file_search, statuses as providers};
    pub use folders::browse as browse_folders;
    pub use icons::worker::load as load_icon;
    use platform::ConfigSink;
    use std::{
        path::PathBuf,
        sync::{Arc, OnceLock, RwLock},
        time::{Duration, Instant},
    };
    pub use wallpaper::Wallpaper;
    pub const PROBE: bool = false;
    pub fn tray_colors() -> Option<[u32; 3]> {
        let state = snapshot();
        let theme = &state.config.settings.theme;
        let system_dark =
            theme.mode == data_logic::config::ThemeMode::System && crate::instance::system_dark();
        Some(crate::theme::tray_colors(theme, system_dark))
    }
    pub const CLASS: &str = "OrbitHub.Tray.1";
    pub struct Snapshot {
        pub config: Arc<Config>,
        pub recovered: bool,
    }
    // The legacy smoke shortcut previews glass until the first explicit switch edit.
    static GLASS_PREVIEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    pub fn glass_enabled(theme: &data_logic::config::ThemeSettings) -> bool {
        theme.liquid_glass || GLASS_PREVIEW.load(std::sync::atomic::Ordering::Relaxed)
    }
    static LIVE: OnceLock<RwLock<Arc<Snapshot>>> = OnceLock::new();
    static LOGS: OnceLock<PathBuf> = OnceLock::new();
    static PORTABLE: OnceLock<bool> = OnceLock::new();
    pub fn portable() -> bool {
        PORTABLE.get() == Some(&true)
    }
    pub fn log_dir() -> Option<String> {
        LOGS.get()?.to_str().map(str::to_owned)
    }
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
    pub fn editor_always_on_top() -> bool {
        snapshot().config.settings.editor_always_on_top
    }
    pub fn show_on_start() -> bool {
        snapshot().config.settings.startup.show_on_start
    }
    static STARTUP_ERROR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    pub fn startup_error() -> bool {
        STARTUP_ERROR.load(std::sync::atomic::Ordering::Acquire)
    }
    pub async fn browse_bookmarks(
    ) -> Result<Option<Vec<bookmarks::Bookmark>>, bookmarks::ImportError> {
        use std::{ffi::OsString, os::windows::ffi::OsStringExt};
        let (tx, rx) = flume::bounded(1);
        std::thread::Builder::new()
            .name("orbit-bookmark-picker".into())
            .spawn(move || {
                let result =
                    platform::interop::pick_file(Default::default(), "pickHtml", "*.html;*.htm")
                        .map(|wide| {
                            bookmarks::read_html(&PathBuf::from(OsString::from_wide(&wide)))
                        })
                        .transpose();
                let _ = tx.send(result);
            })?;
        rx.recv_async().await.map_err(std::io::Error::other)?
    }

    pub async fn browse_game() -> Option<String> {
        let (tx, rx) = flume::bounded(1);
        std::thread::Builder::new()
            .name("orbit-game-picker".into())
            .spawn(move || {
                let path = platform::policy::pick_game(Default::default())
                    .and_then(|s| String::from_utf16(&s).ok());
                let _ = tx.send(path);
            })
            .ok()?;
        rx.recv_async().await.ok()?
    }

    pub async fn set_game_mode(enabled: bool) -> bool {
        use config::Preference::GameMode;
        edit(config::EditRequest::Set {
            expected: Some(GameMode(!enabled)),
            value: GameMode(enabled),
        })
        .await
        .is_ok()
    }

    pub fn game_settings() -> (bool, Vec<String>) {
        let t = &snapshot().config.settings.takeover;
        (t.game_mode, t.game_executables.clone())
    }
    pub fn triggers() -> (bool, bool) {
        let t = &snapshot().config.settings.takeover;
        (t.win_tap, t.win_s)
    }
    pub fn hotkeys() -> HotkeySettings {
        snapshot().config.settings.hotkeys.clone()
    }

    pub async fn launch(request: launch::Request) -> launch::Outcome {
        use std::sync::atomic::{AtomicBool, Ordering};
        static BUSY: AtomicBool = AtomicBool::new(false);
        if BUSY.swap(true, Ordering::AcqRel) {
            return Err(launch::Failure::Busy);
        }
        let (tx, rx) = flume::bounded(1);
        let worker = std::thread::Builder::new()
            .name("orbit-launch".into())
            .spawn(move || {
                let result = native_launch::run(request);
                if let Err(ref error) = result {
                    if *error != launch::Failure::Cancelled {
                        tracing::warn!(%error, "launch failed");
                    }
                }
                BUSY.store(false, Ordering::Release);
                let _ = tx.send(result);
            });
        if worker.is_err() {
            BUSY.store(false, Ordering::Release);
            return Err(launch::Failure::Dispatch);
        }
        rx.recv_async()
            .await
            .unwrap_or(Err(launch::Failure::Dispatch))
    }

    struct Edit {
        request: config::EditRequest,
        reply: flume::Sender<Result<(), config::EditError>>,
    }
    // A shutdown sentinel follows already accepted edits in FIFO order.
    static EDITS: OnceLock<flume::Sender<Option<Edit>>> = OnceLock::new();

    pub async fn edit(request: config::EditRequest) -> Result<(), config::EditError> {
        let (reply, result) = flume::bounded(1);
        EDITS
            .get()
            .ok_or(config::EditError::Unavailable)?
            .try_send(Some(Edit { request, reply }))
            .map_err(|_| config::EditError::Unavailable)?;
        result
            .recv_async()
            .await
            .unwrap_or(Err(config::EditError::Unavailable))
    }

    fn watch(paths: ConfigPaths, publish: ConfigSink, edits: flume::Receiver<Option<Edit>>) {
        let mut registered = None;
        let mut watch = config::Watch::default();
        let start = Instant::now();
        let initial = snapshot();
        let mut current = initial.config.clone();
        let mut recovered = initial.recovered;
        loop {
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
            let desired = current.settings.startup.autostart;
            if !portable() && !recovered && registered != Some(desired) {
                STARTUP_ERROR.store(
                    instance::autostart(desired).is_err(),
                    std::sync::atomic::Ordering::Release,
                );
                registered = Some(desired);
                if startup_error() {
                    tracing::warn!("failed to update autostart");
                }
            }
            match edits.recv_timeout(Duration::from_millis(150)) {
                Ok(Some(edit)) => {
                    let result = match edit.request {
                        config::EditRequest::Set { expected, value } => {
                            watch.edit(&paths, expected, value, &current).map(|next| {
                                if matches!(value, config::Preference::LiquidGlass(_)) {
                                    GLASS_PREVIEW
                                        .store(false, std::sync::atomic::Ordering::Relaxed);
                                }
                                Some((next, false))
                            })
                        }
                        config::EditRequest::Change { patch, overwrite } => watch
                            .update(&paths, &current, overwrite, |next| {
                                patch.apply(next, overwrite)
                            })
                            .map(|next| Some((next, false))),
                        config::EditRequest::Hotkeys { expected, value } => watch
                            .update(&paths, &current, expected.is_none(), |next| {
                                value.apply(next, expected.as_deref())
                            })
                            .map(|next| Some((next, false))),
                        config::EditRequest::Reload => {
                            Ok(config::Watch::reload(&paths, &current, recovered))
                        }
                    };
                    let _ = edit.reply.send(result.map(|change| {
                        if let Some((next, invalid)) = change {
                            current = next;
                            recovered = invalid;
                            publish(current.clone(), recovered);
                        }
                    }));
                }
                Err(flume::RecvTimeoutError::Timeout) => continue,
                _ => break,
            }
        }
    }
    pub fn start() -> Result<(), Box<dyn std::error::Error>> {
        use std::env;
        GLASS_PREVIEW.store(
            env::args_os().nth(1).as_deref() == Some("--liquid-glass".as_ref()),
            std::sync::atomic::Ordering::Relaxed,
        );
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
        let _ = PORTABLE.set(paths.portable);
        let _ = LOGS.set(paths.logs.clone());
        let _logs = logging::start(paths.logs)?;
        labels::select(
            data_logic::config::Language::System,
            instance::system_chinese(),
        );
        let (config, recovered) = config::startup(&paths.config)?;
        labels::select(config.settings.language, instance::system_chinese());
        logging::level(config.settings.logging.level);
        LOCAL.set(paths.local).map_err(|_| "duplicate startup")?;
        LIVE.set(RwLock::new(Arc::new(Snapshot {
            config: Arc::new(config),
            recovered,
        })))
        .map_err(|_| "duplicate startup")?;
        catalog::start();
        files::start(snapshot().config.settings.search.clone());
        let (edits, receiver) = flume::bounded(8);
        EDITS.set(edits.clone()).map_err(|_| "duplicate editor")?;
        let mut worker = None;
        let result = platform::run(|sink| {
            worker = Some(
                std::thread::Builder::new()
                    .name("orbit-config".into())
                    .spawn(move || watch(paths.config, sink, receiver))?,
            );
            Ok(())
        });
        let _ = edits.send(None);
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
