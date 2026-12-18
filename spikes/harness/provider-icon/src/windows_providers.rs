//! Explicit probe. No listener, redirects, proxy, app startup or query logging.
use crate::providers::{check, Outcome, Report, Scope, LIMIT, QUERY, TIMEOUT_MS};
use provider_logic::listary::{parse_search_response, ListaryEndpoint, SearchRequest};
use provider_logic::probe_cache::{ProbeCache, Provider};
use std::io::{self, BufRead, IsTerminal};
use std::time::{Duration, Instant};

pub struct Diagnostics {
    cache: ProbeCache,
    start: Instant,
}

impl Default for Diagnostics {
    fn default() -> Self {
        Self {
            cache: ProbeCache::default(),
            start: Instant::now(),
        }
    }
}

impl Diagnostics {
    /// A missing port guarantees no Listary request. The empty-result sample
    /// uses an improbable filename and always bypasses cached status.
    pub fn run(&mut self, port: Option<u16>, force: bool, empty: bool) -> io::Result<Report> {
        let endpoint = port
            .map(ListaryEndpoint::new)
            .transpose()
            .map_err(io::Error::other)?;
        let scope = if endpoint.is_some() {
            Scope::Both
        } else {
            Scope::EverythingOnly
        };
        let sample = if empty {
            "orbithub-no-match-b4d126d7783b.exe"
        } else {
            QUERY
        };
        let mut names = Vec::new();
        let mut report = check(
            scope,
            &mut self.cache,
            force || empty,
            || self.start.elapsed().as_millis() as u64,
            |provider| match provider {
                Provider::Everything => super::windows_everything::probe(sample, &mut names),
                Provider::Listary => endpoint.map_or(Outcome::Failed, listary),
            },
        );
        report.names = names;
        Ok(report)
    }
}

pub fn run(port: Option<u16>) -> io::Result<()> {
    let mut diagnostics = Diagnostics::default();
    let mut lines = io::stdin().lock().lines();
    let mut force = true;
    loop {
        match diagnostics.run(port, force, false)?.selected {
            Some(provider) => println!("selected={provider:?}"),
            None => println!("selected=ExplorerAction (manual only)"),
        }
        if !io::stdin().is_terminal() {
            return Ok(());
        }
        println!("Enter: cached check | t: force test | q: quit");
        match lines.next().transpose()?.as_deref() {
            Some("") => force = false,
            Some("t") => force = true,
            _ => return Ok(()),
        }
    }
}

fn transport_error(error: ureq::Error) -> Outcome {
    match error {
        ureq::Error::Timeout(ureq::Timeout::Connect) => Outcome::ConnectTimeout,
        ureq::Error::Timeout(phase) => {
            println!("provider=Listary timeout_phase={phase:?}");
            Outcome::Timeout
        }
        ureq::Error::Io(e) if e.kind() == io::ErrorKind::ConnectionRefused => Outcome::Refused,
        ureq::Error::Io(e) if e.kind() == io::ErrorKind::TimedOut => Outcome::Timeout,
        _ => Outcome::Failed,
    }
}

fn listary(endpoint: ListaryEndpoint) -> Outcome {
    let config = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_millis(100)))
        .timeout_global(Some(Duration::from_millis(TIMEOUT_MS.into())))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let Ok(request) = SearchRequest::new(QUERY, LIMIT) else {
        return Outcome::Failed;
    };
    let Ok(body) = serde_json::to_string(&request) else {
        return Outcome::Failed;
    };
    let mut response = match agent
        .post(endpoint.search_url())
        .header("Content-Type", "application/json")
        .send(body.as_str())
    {
        Ok(response) => response,
        Err(error) => return transport_error(error),
    };
    if response.status().as_u16() != 200 {
        return Outcome::Http(response.status().as_u16());
    }
    let body = match response
        .body_mut()
        .with_config()
        .limit(1_048_576)
        .read_to_string()
    {
        Ok(text) => text,
        Err(error) => return transport_error(error),
    };
    match parse_search_response(&body) {
        Ok(rows)
            if rows.items.len() <= LIMIT as usize
                && rows.items.iter().all(|item| !item.path.trim().is_empty()) =>
        {
            Outcome::Rows(rows.items.len())
        }
        _ => Outcome::InvalidReply,
    }
}

/// Explicit action on the settings worker or console thread. No shell command.
pub fn explorer() -> io::Result<()> {
    use crate::providers::{dispatch_explorer, explorer_error};
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::{
        Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW},
        WindowsAndMessaging::SW_SHOWNORMAL,
    };

    // SAFETY: shell extensions may require STA. Balance S_OK and S_FALSE
    // on the same thread after both possible dispatches.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
        .ok()
        .map_err(|err| explorer_error("com", err.code().0 as u32))?;
    let result = dispatch_explorer(QUERY, |uri| {
        let url = HSTRING::from(uri);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
            lpFile: PCWSTR(url.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: the validated URI stays alive through this call. No
        // executable, verb or extra parameters are supplied by the query.
        unsafe { ShellExecuteExW(&mut info) }.map_err(|err| err.code().0 as u32)
    });
    // SAFETY: this thread successfully initialized COM above.
    unsafe { CoUninitialize() };
    result
}
