//! One explicit settings-style Test run. Probe both services independently,
//! then select a single source. A cached status never stands in for file rows.
use provider_logic::probe_cache::{ProbeCache, Provider, ProviderStatus};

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
            Self::Timeout | Self::InvalidReply | Self::Http(_) | Self::Failed => Error,
        }
    }
}

pub fn everything_result(id: u32, bytes: Vec<u8>) -> Outcome {
    use provider_logic::everything_ipc::{decode_reply, CopyData};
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
        Ok(rows) => Outcome::Rows(rows.items.len()),
        Err(_) => Outcome::InvalidReply,
    }
}

pub fn check(
    cache: &mut ProbeCache,
    force: bool,
    now: impl Fn() -> u64,
    mut probe: impl FnMut(Provider) -> Outcome,
) -> Option<Provider> {
    let mut selected = None;
    for provider in [Provider::Everything, Provider::Listary] {
        let start = now();
        let status = match cache.status_if_fresh(provider, start).filter(|_| !force) {
            Some(status) => {
                println!("provider={provider:?} cached=true status={status:?}");
                status
            }
            None => {
                let result = probe(provider);
                let end = now();
                let record = cache.record(provider, result.status(), end);
                println!("provider={provider:?} cached=false status={:?} result={result:?} elapsed_ms={} ttl_ms={}",
                    record.status, end.saturating_sub(start), record.next_probe_at_ms.saturating_sub(end));
                record.status
            }
        };
        if selected.is_none() && status.is_usable() {
            selected = Some(provider);
        }
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use Outcome::*;
    use Provider::*;

    #[test]
    fn everything_rejects_invalid_and_oversized_pages() {
        assert_eq!(everything_result(1, vec![]), InvalidReply);
        assert_eq!(everything_result(1, vec![0; 28]), Rows(0));
        let mut bytes = vec![0; 28 + 12 * 9];
        bytes[20] = 9;
        assert_eq!(everything_result(1, bytes), InvalidReply);
    }

    #[test]
    fn connected_empty_results_do_not_fall_through() {
        let mut cache = ProbeCache::default();
        let mut calls = vec![];
        let selected = check(
            &mut cache,
            false,
            || 0,
            |p| {
                calls.push(p);
                Rows(0)
            },
        );
        assert_eq!(calls, [Everything, Listary]);
        assert_eq!(selected, Some(Everything));
        assert_eq!(check(&mut cache, false, || 29999, |_| panic!()), selected);
    }

    #[test]
    fn access_denied_then_timeout_degrades_and_force_refresh_recovers() {
        let mut cache = ProbeCache::default();
        let selected = check(
            &mut cache,
            false,
            || 0,
            |p| match p {
                Everything => Denied,
                Listary => Rows(1),
            },
        );
        assert_eq!(selected, Some(Listary));
        assert_eq!(
            cache.last(Everything).unwrap().status,
            ProviderStatus::IpcDenied
        );
        assert_eq!(
            check(
                &mut cache,
                false,
                || 5000,
                |p| {
                    assert_eq!(p, Everything);
                    Timeout
                }
            ),
            Some(Listary)
        );
        assert_eq!(cache.last(Everything).unwrap().next_probe_at_ms, 35000);
        assert_eq!(
            check(&mut cache, true, || 5001, |_| Rows(1)),
            Some(Everything)
        );
    }

    #[test]
    fn no_usable_service_leaves_only_the_explorer_action() {
        for error in [Refused, Timeout, Http(503), InvalidReply, Failed] {
            let mut cache = ProbeCache::default();
            assert_eq!(
                check(
                    &mut cache,
                    true,
                    || 0,
                    |p| match p {
                        Everything => MissingWindow,
                        Listary => error,
                    }
                ),
                None
            );
            assert_eq!(check(&mut cache, false, || 4999, |_| panic!()), None);
        }
    }
}
