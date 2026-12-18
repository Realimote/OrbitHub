//! All blocking probe work lives here, outside GPUI and the hook.
pub use crate::requests::Action;
use flume::{Receiver, Sender};
use provider_icon::{
    providers::Report,
    windows_icons,
    windows_providers::{self, Diagnostics},
    Pixels,
};
use std::{
    io,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

pub const SHELL_ROWS: usize = 5;

pub enum Event {
    Result(Report, Instant),
    Icon(usize, Option<Pixels>),
    Site(Option<Pixels>, bool),
    Done(bool),
}

pub fn start() -> io::Result<(Sender<Action>, Receiver<Event>)> {
    let (requests, jobs) = flume::bounded(1);
    let (events, results) = flume::unbounded();
    thread::Builder::new()
        .name("settings-tests".into())
        .spawn(move || {
            let mut diagnostics = Diagnostics::default();
            let mut site = None;
            while let Ok(action) = jobs.recv() {
                let start = Instant::now();
                eprintln!(
                    "settings: test={action:?} t_ms={}",
                    crate::platform::elapsed_ms()
                );
                let ok = match action {
                    Action::Explorer => windows_providers::explorer()
                        .inspect_err(|err| eprintln!("settings: {err}"))
                        .is_ok(),
                    Action::Icons => shell_samples(&events, start).is_ok(),
                    Action::RefreshSite | Action::CachedSite => {
                        let cache_only = action == Action::CachedSite;
                        let success = action.update_site(&mut site, fetch_site);
                        eprintln!(
                            "settings: favicon_cache_only={cache_only} cache_hit={} loaded={}",
                            cache_only && site.is_some(),
                            site.is_some()
                        );
                        // Send the fallback even if the explicit refresh failed.
                        events.send(Event::Site(site.clone(), cache_only)).is_ok() && success
                    }
                    Action::Everything | Action::Cache | Action::Empty | Action::Both => {
                        let port = action.listary_port();
                        diagnostics
                            .run(port, action != Action::Cache, action == Action::Empty)
                            .is_ok_and(|report| {
                                eprintln!("settings: selected={:?}", report.selected);
                                events.send(Event::Result(report, start)).is_ok()
                            })
                    }
                };
                eprintln!(
                    "settings: test={action:?} completed={ok} elapsed_ms={}",
                    start.elapsed().as_millis()
                );
                if events.send(Event::Done(ok)).is_err() {
                    break;
                }
            }
        })?;
    Ok((requests, results))
}

fn shell_samples(events: &Sender<Event>, start: Instant) -> io::Result<()> {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("missing system root"))?;
    let shortcut = std::env::args_os().skip(1).collect::<Vec<_>>();
    let extra = match shortcut.as_slice() {
        [flag, path] if flag == "--settings" => PathBuf::from(path),
        _ => std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join(
                r"Microsoft\Windows\Start Menu\Programs\Windows PowerShell\Windows PowerShell.lnk",
            ),
    };
    let paths: [PathBuf; SHELL_ROWS] = [
        root.join("explorer.exe"),
        root,
        r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(),
        ".\\missing-sample.txt".into(),
        extra,
    ];
    windows_icons::load(&paths, |row, status, pixels| {
        eprintln!(
            "settings: icon_row={} status={status} elapsed_ms={}",
            row + 1,
            start.elapsed().as_millis()
        );
        events
            .send(Event::Icon(row, pixels))
            .map_err(|_| io::Error::other("closed"))
    })
}

// The sample origin is fixed and shown on the refresh button. No discovery,
// proxy, connection on open, or request on cache miss.
fn fetch_site() -> Option<Pixels> {
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .proxy(None)
            .https_only(true)
            .http_status_as_error(false)
            .max_redirects(3)
            .timeout_global(Some(Duration::from_secs(3)))
            .build(),
    );
    let mut response = agent
        .get("https://www.rust-lang.org/favicon.ico")
        .call()
        .inspect_err(|err| {
            // Never log the response body, redirected URL or raw transport error.
            let reason = match err {
                ureq::Error::Timeout(_) => "timeout",
                ureq::Error::HostNotFound => "dns",
                ureq::Error::Tls(_) | ureq::Error::Rustls(_) => "tls",
                ureq::Error::TooManyRedirects
                | ureq::Error::RedirectFailed
                | ureq::Error::RequireHttpsOnly(_) => "redirect",
                _ => "transport",
            };
            eprintln!("settings: favicon stage=request reason={reason}");
        })
        .ok()?;
    if response.status().as_u16() != 200 {
        eprintln!(
            "settings: favicon stage=http status={}",
            response.status().as_u16()
        );
        return None;
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(1_048_576)
        .read_to_vec()
        .inspect_err(|_| eprintln!("settings: favicon stage=body"))
        .ok()?;
    let pixels = crate::favicon::decode(bytes);
    if pixels.is_none() {
        eprintln!("settings: favicon stage=decode");
    }
    pixels
}
