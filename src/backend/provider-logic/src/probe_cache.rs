//! Provider probe cache / backoff state machine (pure logic).
//!
//! Phase 1a target: positive cache 30s, negative cache 5s, consecutive-failure
//! backoff 30s, per docs/SEARCH.md. Time is injected (no real clock in tests);
//! state transitions are pure and unit-tested hermetically on Linux.
//!
//! The cache is consulted before each file query: a fresh positive probe means
//! "provider is usable", a fresh negative probe means "skip the provider and
//! degrade". When a provider keeps failing, consecutive failures extend the
//! next probe to the backoff interval so a broken provider cannot be probed on
//! every keystroke.
//!
//! # Assumption
//!
//! docs/SEARCH.md fixes the TTLs (30s positive, 5s negative, 30s backoff) but
//! not the number of consecutive failures that trips the backoff. This module
//! uses [`FAILURE_THRESHOLD`] = 2: the first failure is cached for the short
//! negative TTL, and the second consecutive failure switches to the backoff.
//! Phase 1b can tune the constant without changing the state machine.
//!
//! Callers pass a monotonic millisecond timestamp (e.g. `Instant`-derived);
//! a wall clock that jumps backwards is out of scope here.

use std::collections::HashMap;

/// File-search providers, in fixed priority order (docs/SEARCH.md §4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Provider {
    /// Everything via `WM_COPYDATA` IPC.
    Everything,
    /// Listary via its manually enabled local HTTP API.
    Listary,
}

/// Provider status reported to settings / degradation logic (docs/SEARCH.md §8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderStatus {
    /// Provider is usable.
    Connected,
    /// Installed but not running (Everything).
    NotRunning,
    /// Listary's HTTP API is disabled.
    ApiDisabled,
    /// Everything denies IPC (e.g. running elevated / UIPI).
    IpcDenied,
    /// Provider is not installed.
    NotInstalled,
    /// Any other probe error.
    Error,
}

impl ProviderStatus {
    /// Whether this status means the provider can serve queries.
    pub fn is_usable(self) -> bool {
        matches!(self, Self::Connected)
    }
}

/// Positive (usable) probe cache TTL, per docs/SEARCH.md §8/§10.
pub const POSITIVE_TTL_MS: u64 = 30_000;

/// Negative (unusable) probe cache TTL, per docs/SEARCH.md §8/§10.
pub const NEGATIVE_TTL_MS: u64 = 5_000;

/// Backoff after repeated consecutive failures, per docs/SEARCH.md §8/§10.
pub const BACKOFF_MS: u64 = 30_000;

/// Consecutive failures that switch the negative cache to the backoff interval.
pub const FAILURE_THRESHOLD: u32 = 2;

/// Timing policy for [`ProbeCache`]; the defaults are the documented TTLs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbePolicy {
    /// How long a usable probe result is trusted.
    pub positive_ttl_ms: u64,
    /// How long an unusable probe result is trusted before the backoff trips.
    pub negative_ttl_ms: u64,
    /// Probe interval once [`ProbePolicy::failure_threshold`] is reached.
    pub backoff_ms: u64,
    /// Consecutive failures needed to apply `backoff_ms`.
    pub failure_threshold: u32,
}

impl Default for ProbePolicy {
    fn default() -> Self {
        Self {
            positive_ttl_ms: POSITIVE_TTL_MS,
            negative_ttl_ms: NEGATIVE_TTL_MS,
            backoff_ms: BACKOFF_MS,
            failure_threshold: FAILURE_THRESHOLD,
        }
    }
}

/// A recorded probe result plus its cache/backoff deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeRecord {
    /// Latest status.
    pub status: ProviderStatus,
    /// Injected timestamp of the probe.
    pub recorded_at_ms: u64,
    /// Consecutive failures ending with this probe (0 after a success).
    pub consecutive_failures: u32,
    /// Earliest injected timestamp at which another probe is allowed.
    pub next_probe_at_ms: u64,
}

impl ProbeRecord {
    /// Whether this record is still fresh at `now_ms` (strictly before the
    /// next-probe deadline; a record is stale exactly at the deadline).
    pub fn is_fresh_at(self, now_ms: u64) -> bool {
        now_ms < self.next_probe_at_ms
    }
}

/// Per-provider probe cache and backoff state.
#[derive(Debug, Clone)]
pub struct ProbeCache {
    policy: ProbePolicy,
    records: HashMap<Provider, ProbeRecord>,
}

impl Default for ProbeCache {
    fn default() -> Self {
        Self::with_policy(ProbePolicy::default())
    }
}

impl ProbeCache {
    /// A cache with the documented TTLs.
    pub fn new() -> Self {
        Self::default()
    }

    /// A cache with custom timings (tests, later settings tuning).
    ///
    /// A `failure_threshold` of 0 is allowed and trips the backoff on the first
    /// failure.
    pub fn with_policy(policy: ProbePolicy) -> Self {
        Self {
            policy,
            records: HashMap::new(),
        }
    }

    /// Whether `provider` should be probed at `now_ms`.
    ///
    /// Unknown providers are always probed. Force refresh on startup, settings
    /// open, and the Test button is implemented by calling [`ProbeCache::record`]
    /// with a fresh result, or by [`ProbeCache::invalidate`] first.
    pub fn should_probe(&self, provider: Provider, now_ms: u64) -> bool {
        match self.records.get(&provider) {
            None => true,
            Some(record) => now_ms >= record.next_probe_at_ms,
        }
    }

    /// Record a probe result and compute the next allowed probe time.
    ///
    /// Usable statuses reset the failure streak and cache for the positive TTL;
    /// unusable statuses increment the streak and cache for the negative TTL,
    /// switching to the backoff interval once the threshold is reached.
    pub fn record(
        &mut self,
        provider: Provider,
        status: ProviderStatus,
        now_ms: u64,
    ) -> ProbeRecord {
        let previous_failures = self
            .records
            .get(&provider)
            .map_or(0, |record| record.consecutive_failures);

        let (consecutive_failures, ttl_ms) = if status.is_usable() {
            (0, self.policy.positive_ttl_ms)
        } else {
            let failures = previous_failures.saturating_add(1);
            let ttl_ms = if failures >= self.policy.failure_threshold {
                self.policy.backoff_ms
            } else {
                self.policy.negative_ttl_ms
            };
            (failures, ttl_ms)
        };

        let record = ProbeRecord {
            status,
            recorded_at_ms: now_ms,
            consecutive_failures,
            next_probe_at_ms: now_ms.saturating_add(ttl_ms),
        };
        self.records.insert(provider, record);
        record
    }

    /// The latest recorded result for `provider`, fresh or stale.
    pub fn last(&self, provider: Provider) -> Option<ProbeRecord> {
        self.records.get(&provider).copied()
    }

    /// The recorded status if its cache entry has not expired at `now_ms`.
    pub fn status_if_fresh(&self, provider: Provider, now_ms: u64) -> Option<ProviderStatus> {
        self.records
            .get(&provider)
            .filter(|record| record.is_fresh_at(now_ms))
            .map(|record| record.status)
    }

    /// Drop the cached result so the next [`ProbeCache::should_probe`] is
    /// `true` (force refresh without recording yet).
    pub fn invalidate(&mut self, provider: Provider) {
        self.records.remove(&provider);
    }

    /// The policy in force.
    pub fn policy(&self) -> ProbePolicy {
        self.policy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache() -> ProbeCache {
        ProbeCache::new()
    }

    #[test]
    fn documented_constants_match_search_doc() {
        assert_eq!(POSITIVE_TTL_MS, 30_000);
        assert_eq!(NEGATIVE_TTL_MS, 5_000);
        assert_eq!(BACKOFF_MS, 30_000);
        assert_eq!(FAILURE_THRESHOLD, 2);
        let policy = cache().policy();
        assert_eq!(policy, ProbePolicy::default());
    }

    #[test]
    fn unknown_provider_is_always_probed() {
        let cache = cache();
        assert!(cache.should_probe(Provider::Everything, 0));
        assert!(cache.should_probe(Provider::Listary, u64::MAX));
        assert_eq!(cache.last(Provider::Everything), None);
        assert_eq!(cache.status_if_fresh(Provider::Everything, 0), None);
    }

    #[test]
    fn success_is_cached_for_positive_ttl() {
        let mut cache = cache();
        let record = cache.record(Provider::Everything, ProviderStatus::Connected, 1_000);

        assert_eq!(record.consecutive_failures, 0);
        assert_eq!(record.next_probe_at_ms, 31_000);
        assert!(!cache.should_probe(Provider::Everything, 1_000));
        assert!(!cache.should_probe(Provider::Everything, 30_999));
        assert!(cache.should_probe(Provider::Everything, 31_000));
        assert_eq!(
            cache.status_if_fresh(Provider::Everything, 30_999),
            Some(ProviderStatus::Connected)
        );
        assert_eq!(cache.status_if_fresh(Provider::Everything, 31_000), None);
    }

    #[test]
    fn first_failure_is_cached_for_negative_ttl() {
        let mut cache = cache();
        let record = cache.record(Provider::Everything, ProviderStatus::NotRunning, 1_000);

        assert_eq!(record.consecutive_failures, 1);
        assert_eq!(record.next_probe_at_ms, 6_000);
        assert!(!cache.should_probe(Provider::Everything, 5_999));
        assert!(cache.should_probe(Provider::Everything, 6_000));
    }

    #[test]
    fn second_consecutive_failure_trips_backoff() {
        let mut cache = cache();
        cache.record(Provider::Listary, ProviderStatus::ApiDisabled, 0);
        let record = cache.record(Provider::Listary, ProviderStatus::ApiDisabled, 5_000);

        assert_eq!(record.consecutive_failures, 2);
        assert_eq!(record.next_probe_at_ms, 35_000);
        assert!(!cache.should_probe(Provider::Listary, 34_999));
        assert!(cache.should_probe(Provider::Listary, 35_000));
    }

    #[test]
    fn failures_keep_backing_off_beyond_threshold() {
        let mut cache = cache();
        cache.record(Provider::Everything, ProviderStatus::IpcDenied, 0);
        cache.record(Provider::Everything, ProviderStatus::IpcDenied, 5_000);
        let third = cache.record(Provider::Everything, ProviderStatus::IpcDenied, 35_000);

        assert_eq!(third.consecutive_failures, 3);
        assert_eq!(third.next_probe_at_ms, 65_000);
    }

    #[test]
    fn success_resets_failure_streak() {
        let mut cache = cache();
        cache.record(Provider::Everything, ProviderStatus::Error, 0);
        cache.record(Provider::Everything, ProviderStatus::Connected, 5_000);
        assert_eq!(
            cache
                .last(Provider::Everything)
                .unwrap()
                .consecutive_failures,
            0
        );

        let failure = cache.record(Provider::Everything, ProviderStatus::Error, 35_000);
        assert_eq!(failure.consecutive_failures, 1);
        assert_eq!(failure.next_probe_at_ms, 40_000);
    }

    #[test]
    fn every_unusable_status_counts_as_failure() {
        for status in [
            ProviderStatus::NotRunning,
            ProviderStatus::ApiDisabled,
            ProviderStatus::IpcDenied,
            ProviderStatus::NotInstalled,
            ProviderStatus::Error,
        ] {
            assert!(!status.is_usable(), "{status:?} should be unusable");
            let mut cache = cache();
            let record = cache.record(Provider::Everything, status, 0);
            assert_eq!(record.consecutive_failures, 1);
        }
        assert!(ProviderStatus::Connected.is_usable());
    }

    #[test]
    fn providers_are_cached_independently() {
        let mut cache = cache();
        cache.record(Provider::Everything, ProviderStatus::Connected, 1_000);
        cache.record(Provider::Listary, ProviderStatus::ApiDisabled, 1_000);

        assert!(!cache.should_probe(Provider::Everything, 2_000));
        assert!(!cache.should_probe(Provider::Listary, 2_000));
        assert!(cache.should_probe(Provider::Everything, 31_000));
        assert!(cache.should_probe(Provider::Listary, 6_000));
        cache.invalidate(Provider::Everything);
        assert!(cache.should_probe(Provider::Everything, 2_000));
        assert!(!cache.should_probe(Provider::Listary, 2_000));
    }

    #[test]
    fn invalidate_forces_next_probe() {
        let mut cache = cache();
        cache.record(Provider::Everything, ProviderStatus::Connected, 0);
        assert!(!cache.should_probe(Provider::Everything, 1));
        cache.invalidate(Provider::Everything);
        assert!(cache.should_probe(Provider::Everything, 1));
        assert_eq!(cache.last(Provider::Everything), None);
    }

    #[test]
    fn custom_policy_overrides_documented_ttls() {
        let mut cache = ProbeCache::with_policy(ProbePolicy {
            positive_ttl_ms: 100,
            negative_ttl_ms: 20,
            backoff_ms: 500,
            failure_threshold: 3,
        });
        cache.record(Provider::Everything, ProviderStatus::Connected, 0);
        assert!(cache.should_probe(Provider::Everything, 100));

        cache.record(Provider::Everything, ProviderStatus::Error, 100);
        // First failure (streak 1) is cached for the 20ms negative TTL.
        assert_eq!(
            cache.last(Provider::Everything).unwrap().next_probe_at_ms,
            120
        );
        cache.record(Provider::Everything, ProviderStatus::Error, 120);
        // Second failure still short of the threshold of 3.
        assert_eq!(
            cache.last(Provider::Everything).unwrap().next_probe_at_ms,
            140
        );
        cache.record(Provider::Everything, ProviderStatus::Error, 140);
        // Third failure trips the custom 500ms backoff.
        assert_eq!(
            cache.last(Provider::Everything).unwrap().next_probe_at_ms,
            640
        );
    }

    #[test]
    fn zero_threshold_backs_off_on_first_failure() {
        let mut cache = ProbeCache::with_policy(ProbePolicy {
            failure_threshold: 0,
            ..ProbePolicy::default()
        });
        let record = cache.record(Provider::Everything, ProviderStatus::Error, 0);
        assert_eq!(record.next_probe_at_ms, BACKOFF_MS);
    }

    #[test]
    fn deadline_saturates_instead_of_overflowing() {
        let mut cache = cache();
        let record = cache.record(
            Provider::Everything,
            ProviderStatus::Connected,
            u64::MAX - 10,
        );
        assert_eq!(record.next_probe_at_ms, u64::MAX);
        assert!(!cache.should_probe(Provider::Everything, u64::MAX - 1));
        assert!(cache.should_probe(Provider::Everything, u64::MAX));
    }
}
