//! Console-only probe. No listener, redirects, proxy, app startup or query logging.
use crate::providers::{check, Outcome, LIMIT, QUERY, TIMEOUT_MS};
use provider_logic::listary::{parse_search_response, ListaryEndpoint, SearchRequest};
use provider_logic::probe_cache::{ProbeCache, Provider};
use std::io::{self, BufRead};
use std::time::{Duration, Instant};

pub fn run(port: u16) -> io::Result<()> {
    let endpoint = ListaryEndpoint::new(port).map_err(io::Error::other)?;
    let mut cache = ProbeCache::default();
    let start = Instant::now();
    let mut lines = io::stdin().lock().lines();
    let mut force = true;
    loop {
        let selected = check(
            &mut cache,
            force,
            || start.elapsed().as_millis() as u64,
            |provider| match provider {
                Provider::Everything => super::windows_everything::probe(),
                Provider::Listary => listary(endpoint),
            },
        );
        match selected {
            Some(provider) => println!("selected={provider:?}"),
            None => println!("selected=ExplorerAction (manual only)"),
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
        ureq::Error::Timeout(_) => Outcome::Timeout,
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

/// Separate explicit action. The status probe never calls ShellExecute.
pub fn explorer() -> io::Result<()> {
    use provider_logic::explorer::build_search_ms_url;
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let url = HSTRING::from(build_search_ms_url(QUERY).map_err(io::Error::other)?);
    // SAFETY: fixed action and internally generated search-ms URI, no shell command.
    let result = unsafe { ShellExecuteW(None, w!("open"), &url, None, None, SW_SHOWNORMAL) };
    if result.0 as isize <= 32 {
        return Err(io::Error::other("Explorer action failed"));
    }
    Ok(())
}
