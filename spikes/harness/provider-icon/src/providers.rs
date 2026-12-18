//! One explicit settings-style Test run. Probe the requested services independently,
//! then select a single source. A cached status never stands in for file rows.
pub use provider_logic::listary::DEFAULT_PORT;
pub use provider_logic::probe_cache::{ProbeCache, Provider, ProviderStatus};

// Include the underlying Win32 code only for HRESULT_FROM_WIN32 failures.
#[cfg(any(windows, test))]
pub(crate) fn explorer_error(stage: &str, code: u32) -> std::io::Error {
    let mut detail = format!("explorer stage={stage} hresult={code:#010x}");
    if code >> 16 == 0x8007 {
        detail.push_str(&format!(" win32={}", code & 0xffff));
    }
    std::io::Error::other(detail)
}

#[test]
fn explorer_diagnostics_distinguish_shell_and_com_failures() {
    assert_eq!(
        explorer_error("open", 0x80070483).to_string(),
        "explorer stage=open hresult=0x80070483 win32=1155"
    );
    assert_eq!(
        explorer_error("com", 0x80010106).to_string(),
        "explorer stage=com hresult=0x80010106"
    );
}

/// Keep S-003 as the first request. Only a missing path during dispatch
/// warrants trying the Shell's alternative spelling of the same scope.
#[cfg(any(windows, test))]
pub(crate) fn dispatch_explorer(
    query: &str,
    mut open: impl FnMut(&str) -> Result<(), u32>,
) -> std::io::Result<()> {
    use provider_logic::explorer::{build_search_ms_url, build_this_pc_retry_url};
    use std::io::Error;
    const PATH_NOT_FOUND: u32 = 0x8007_0003;
    let url = build_search_ms_url(query).map_err(Error::other)?;
    match open(&url) {
        Ok(()) => eprintln!("explorer scope=primary dispatched=true"),
        Err(PATH_NOT_FOUND) => {
            eprintln!("explorer scope=primary win32=3 retry=MyComputerFolder");
            let retry = build_this_pc_retry_url(query).map_err(Error::other)?;
            open(&retry).map_err(|code| explorer_error("open_known_folder", code))?;
            eprintln!("explorer scope=MyComputerFolder dispatched=true");
        }
        Err(code) => return Err(explorer_error("open", code)),
    }
    Ok(())
}

#[test]
fn missing_path_retries_once_with_the_same_query_and_this_pc() {
    let mut calls = Vec::new();
    dispatch_explorer("notepad.exe", |uri| {
        calls.push(uri.to_owned());
        if calls.len() == 1 {
            Err(0x80070003)
        } else {
            Ok(())
        }
    })
    .unwrap();
    assert_eq!(
        calls,
        [
            "search-ms:query=notepad.exe&crumb=location:shell%3A%2F%2FMyComputer",
            "search-ms:query=notepad.exe&crumb=location:shell%3AMyComputerFolder",
        ]
    );
}

#[test]
fn no_duplicate_launch_or_retry_on_denial_cancellation_or_missing_handler() {
    for result in [Ok(()), Err(0x80070005), Err(0x800704c7), Err(0x80070483)] {
        let mut count = 0;
        let dispatched = dispatch_explorer("sample", |_| {
            count += 1;
            result
        });
        assert_eq!(count, 1);
        assert_eq!(dispatched.is_ok(), result.is_ok());
    }
    assert!(dispatch_explorer("", |_| panic!()).is_err());
}

#[test]
fn repeated_path_failure_is_reported_without_a_third_attempt() {
    let mut count = 0;
    let error = dispatch_explorer("sample", |_| {
        count += 1;
        Err(0x80070003)
    })
    .unwrap_err();
    assert_eq!(count, 2);
    assert_eq!(
        error.to_string(),
        "explorer stage=open_known_folder hresult=0x80070003 win32=3"
    );
}

#[cfg(windows)]
pub const QUERY: &str = "notepad.exe";
pub const LIMIT: u32 = 8;
#[cfg(windows)]
pub const TIMEOUT_MS: u32 = 1500;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Outcome {
    Rows(usize),
    MissingWindow,
    Denied,
    Refused,
    ConnectTimeout,
    Timeout,
    Http(u16),
    InvalidReply,
    Failed,
}

impl Outcome {
    fn status(self) -> ProviderStatus {
        use ProviderStatus::*;
        match self {
            Self::Rows(_) => Connected,
            Self::MissingWindow => NotRunning,
            Self::Denied => IpcDenied,
            Self::Refused => ApiDisabled,
            Self::ConnectTimeout
            | Self::Timeout
            | Self::InvalidReply
            | Self::Http(_)
            | Self::Failed => Error,
        }
    }
}

pub fn everything_result(id: u32, bytes: Vec<u8>, names: &mut Vec<String>) -> Outcome {
    use provider_logic::everything_ipc::{decode_reply, CopyData};
    names.clear();
    // Check the row count before decoding any offsets from an untrusted reply.
    let Some(count) = bytes
        .get(20..24)
        .and_then(|n| n.try_into().ok())
        .map(u32::from_le_bytes)
    else {
        return Outcome::InvalidReply;
    };
    if count > LIMIT {
        return Outcome::InvalidReply;
    }
    match CopyData::new(id, bytes).and_then(|reply| decode_reply(&reply)) {
        Ok(rows) => {
            *names = rows.items.into_iter().map(|item| item.name).collect();
            Outcome::Rows(names.len())
        }
        Err(_) => Outcome::InvalidReply,
    }
}

#[derive(Clone, Copy)]
pub enum Scope {
    EverythingOnly,
    Both,
}

#[derive(Debug)]
pub struct Diagnostic {
    pub provider: Provider,
    pub status: ProviderStatus,
    /// None means only a cached status is available.
    pub outcome: Option<Outcome>,
    pub elapsed_ms: u64,
    pub ttl_ms: u64,
}

#[derive(Default)]
pub struct Report {
    pub checks: Vec<Diagnostic>,
    pub selected: Option<Provider>,
    /// Only populated by a fresh Everything query. Never log filenames.
    pub names: Vec<String>,
}

pub fn check(
    scope: Scope,
    cache: &mut ProbeCache,
    force: bool,
    now: impl Fn() -> u64,
    mut probe: impl FnMut(Provider) -> Outcome,
) -> Report {
    let mut report = Report::default();
    let providers: &[Provider] = match scope {
        Scope::EverythingOnly => &[Provider::Everything],
        Scope::Both => &[Provider::Everything, Provider::Listary],
    };
    for &provider in providers {
        let start = now();
        let (record, outcome, end) = match cache
            .last(provider)
            .filter(|r| !force && r.is_fresh_at(start))
        {
            Some(record) => (record, None, start),
            None => {
                let result = probe(provider);
                let end = now();
                (
                    cache.record(provider, result.status(), end),
                    Some(result),
                    end,
                )
            }
        };
        let elapsed_ms = end.saturating_sub(start);
        let ttl_ms = record.next_probe_at_ms.saturating_sub(end);
        let status = record.status;
        match outcome {
            Some(result) => println!("provider={provider:?} cached=false status={status:?} result={result:?} elapsed_ms={elapsed_ms} ttl_ms={ttl_ms}"),
            None => println!("provider={provider:?} cached=true status={status:?} ttl_ms={ttl_ms}"),
        }
        report.checks.push(Diagnostic {
            provider,
            status,
            outcome,
            elapsed_ms,
            ttl_ms,
        });
        if report.selected.is_none() && record.status.is_usable() {
            report.selected = Some(provider);
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use Outcome::*;
    use Provider::*;

    #[test]
    fn diagnostics_distinguish_cached_status_from_zero_rows() {
        let mut cache = ProbeCache::default();
        let clock = std::cell::Cell::new(10);
        let fresh = check(
            Scope::EverythingOnly,
            &mut cache,
            true,
            || clock.get(),
            |_| {
                clock.set(27);
                Rows(0)
            },
        );
        let result = &fresh.checks[0];
        assert_eq!(result.outcome, Some(Rows(0)));
        assert_eq!((result.elapsed_ms, result.ttl_ms), (17, 30_000));
        let cached = check(
            Scope::EverythingOnly,
            &mut cache,
            false,
            || 127,
            |_| panic!(),
        );
        assert_eq!(cached.selected, Some(Everything));
        assert_eq!(cached.checks[0].outcome, None);
        assert_eq!(cached.checks[0].ttl_ms, 29_900);
        assert!(cached.names.is_empty());
    }

    #[test]
    fn page_keeps_only_names_and_drops_stale_rows_on_failure() {
        let mut data = vec![0u8; 40];
        data[20] = 1;
        data[32] = 40;
        data[36] = 44;
        data.extend([b'a', 0, 0, 0, b'x', 0, 0, 0]);
        let mut names = Vec::new();
        assert_eq!(everything_result(1, data, &mut names), Rows(1));
        assert_eq!(names, ["a"]);
        assert_eq!(everything_result(1, vec![], &mut names), InvalidReply);
        assert!(names.is_empty());
    }

    #[test]
    fn everything_only_never_contacts_listary_or_selects_its_cached_status() {
        let mut cache = ProbeCache::default();
        cache.record(Listary, ProviderStatus::Connected, 0);
        for result in [Rows(0), Rows(8), MissingWindow, Denied, Timeout] {
            let mut calls = Vec::new();
            let selected = check(
                Scope::EverythingOnly,
                &mut cache,
                true,
                || 10,
                |p| {
                    calls.push(p);
                    result
                },
            )
            .selected;
            assert_eq!(calls, [Everything]);
            assert_eq!(selected, matches!(result, Rows(_)).then_some(Everything));
            assert_eq!(
                check(
                    Scope::EverythingOnly,
                    &mut cache,
                    false,
                    || 11,
                    |_| panic!()
                )
                .selected,
                selected
            );
        }
    }

    #[test]
    fn everything_rejects_invalid_and_oversized_pages() {
        assert_eq!(everything_result(1, vec![], &mut vec![]), InvalidReply);
        assert_eq!(everything_result(1, vec![0; 28], &mut vec![]), Rows(0));
        let mut bytes = vec![0; 28 + 12 * 9];
        bytes[20] = 9;
        assert_eq!(everything_result(1, bytes, &mut vec![]), InvalidReply);
    }

    #[test]
    fn connected_empty_results_do_not_fall_through() {
        let mut cache = ProbeCache::default();
        let mut calls = vec![];
        let selected = check(
            Scope::Both,
            &mut cache,
            false,
            || 0,
            |p| {
                calls.push(p);
                Rows(0)
            },
        )
        .selected;
        assert_eq!(calls, [Everything, Listary]);
        assert_eq!(selected, Some(Everything));
        assert_eq!(
            check(Scope::Both, &mut cache, false, || 29999, |_| panic!()).selected,
            selected
        );
    }

    #[test]
    fn access_denied_then_timeout_degrades_and_force_refresh_recovers() {
        let mut cache = ProbeCache::default();
        let selected = check(
            Scope::Both,
            &mut cache,
            false,
            || 0,
            |p| match p {
                Everything => Denied,
                Listary => Rows(1),
            },
        )
        .selected;
        assert_eq!(selected, Some(Listary));
        assert_eq!(
            cache.last(Everything).unwrap().status,
            ProviderStatus::IpcDenied
        );
        assert_eq!(
            check(
                Scope::Both,
                &mut cache,
                false,
                || 5000,
                |p| {
                    assert_eq!(p, Everything);
                    Timeout
                }
            )
            .selected,
            Some(Listary)
        );
        assert_eq!(cache.last(Everything).unwrap().next_probe_at_ms, 35000);
        assert_eq!(
            check(Scope::Both, &mut cache, true, || 5001, |_| Rows(1)).selected,
            Some(Everything)
        );
    }

    #[test]
    fn listary_connect_timeout_does_not_displace_everything_or_imply_disabled() {
        let mut cache = ProbeCache::default();
        let selected = check(
            Scope::Both,
            &mut cache,
            true,
            || 115,
            |p| match p {
                Everything => Rows(8),
                Listary => ConnectTimeout,
            },
        )
        .selected;
        assert_eq!(selected, Some(Everything));
        assert_eq!(cache.last(Listary).unwrap().status, ProviderStatus::Error);
        assert_eq!(cache.last(Listary).unwrap().next_probe_at_ms, 5115);
        assert_eq!(Refused.status(), ProviderStatus::ApiDisabled);
    }

    #[test]
    fn no_usable_service_leaves_only_the_explorer_action() {
        for error in [Refused, Timeout, Http(503), InvalidReply, Failed] {
            let mut cache = ProbeCache::default();
            assert_eq!(
                check(
                    Scope::Both,
                    &mut cache,
                    true,
                    || 0,
                    |p| match p {
                        Everything => MissingWindow,
                        Listary => error,
                    }
                )
                .selected,
                None
            );
            assert_eq!(
                check(Scope::Both, &mut cache, false, || 4999, |_| panic!()).selected,
                None
            );
        }
    }
}
