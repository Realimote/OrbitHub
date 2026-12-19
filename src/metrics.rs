//! Count observed activations, never arbitrary keys. One frame sample per show.
use std::collections::VecDeque;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    WinTap,
    WinSearch,
    AltSpace,
    MainCombo,
    SearchCombo,
    Tray,
}

impl TriggerKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::WinTap => "WinTap",
            Self::WinSearch => "WinSearch",
            Self::AltSpace => "AltSpace",
            Self::MainCombo => "MainCombo",
            Self::SearchCombo => "SearchCombo",
            Self::Tray => "Tray",
        }
    }

    fn hook(self) -> bool {
        matches!(self, Self::WinTap | Self::WinSearch)
    }
}

#[derive(Default)]
pub struct Metrics {
    pub attempts: u64,
    pub shown: u64,
    pub hook_attempts: u64,
    pub hook_focused: u64,
    pub consecutive: u64,
    best: u64,
    missing_frames: u64,
    pub unconfirmed_returns: u64,
    skipped_requests: u64,
    pending_frame: Option<(u64, TriggerKind)>,
    samples: VecDeque<u64>,
}

impl Metrics {
    // The staged view becomes visible only on success. Use the same
    // calculation here and in record() so the counter matches the trace.
    pub fn streak_if_shown(&self, kind: TriggerKind) -> u64 {
        if kind.hook() {
            self.consecutive + 1
        } else {
            0
        }
    }

    // Includes rejected opens. Closing toggles do not call this method.
    pub fn record(&mut self, kind: TriggerKind, shown: bool) {
        self.attempts += 1;
        self.shown += u64::from(shown);
        self.pending_frame = shown.then_some((self.attempts, kind));
        if kind.hook() {
            self.hook_attempts += 1;
            self.hook_focused += u64::from(shown);
        }
        self.consecutive = if shown { self.streak_if_shown(kind) } else { 0 };
        self.best = self.best.max(self.consecutive);
    }

    pub fn close(&mut self) -> bool {
        let missed = self.pending_frame.take().is_some();
        self.missing_frames += u64::from(missed);
        missed
    }

    pub fn frame(&mut self, id: u64, elapsed: Duration) -> Option<TriggerKind> {
        let (expected, kind) = self.pending_frame?;
        if id != expected {
            return None;
        }
        self.pending_frame = None;
        if kind.hook() {
            if self.samples.len() == 100 {
                self.samples.pop_front();
            }
            self.samples.push_back(elapsed.as_micros().try_into().ok()?);
        }
        Some(kind)
    }

    // Outside clicks intentionally leave focus with the clicked application.
    pub fn skip_return(&mut self, requested: bool) {
        self.skipped_requests += u64::from(requested);
    }

    pub fn summary(&self) -> String {
        let mut us: Vec<_> = self.samples.iter().copied().collect();
        us.sort_unstable();
        let latency = if us.is_empty() {
            "p50_us=na p95_us=na".to_owned()
        } else {
            let percentile = |p: usize| us[(us.len() * p).div_ceil(100) - 1];
            format!("p50_us={} p95_us={}", percentile(50), percentile(95))
        };
        format!(
            "shown={}/{} hook_focus={}/{} consecutive={} best={} missing_frames={} return_unconfirmed={} return_requested_skipped={} hook_frames={} {latency}",
            self.shown, self.attempts, self.hook_focused, self.hook_attempts,
            self.consecutive, self.best, self.missing_frames, self.unconfirmed_returns, self.skipped_requests, us.len()
        )
    }
}

/// Three readings one second apart after five uninterrupted minutes hidden.
#[derive(Default)]
pub struct IdleSamples {
    next: Option<u64>,
    bytes: Vec<usize>,
}

impl IdleSamples {
    pub fn hidden(&mut self, now: u64) {
        self.next = Some(now.saturating_add(300_000));
        self.bytes.clear();
    }
    pub fn shown(&mut self) {
        self.next = None;
        self.bytes.clear();
    }
    pub fn due(&self, now: u64) -> bool {
        self.next.is_some_and(|at| now >= at)
    }
    pub fn sample(&mut self, now: u64, bytes: usize) -> Option<usize> {
        if !self.due(now) {
            return None;
        }
        self.bytes.push(bytes);
        if self.bytes.len() == 3 {
            self.next = None;
            self.bytes.sort_unstable();
            return self.bytes.get(1).copied();
        }
        self.next = Some(now.saturating_add(1000));
        None
    }
}

#[test]
fn idle_requires_uninterrupted_hidden_window() {
    let mut i = IdleSamples::default();
    i.hidden(5);
    assert!(!i.due(300004));
    assert_eq!(i.sample(300005, 100), None);
    i.shown();
    assert!(!i.due(400000));
    i.hidden(400000);
    assert_eq!(i.sample(700000, 30), None);
    assert_eq!(i.sample(700100, 90), None);
    assert_eq!(i.sample(701000, 10), None);
    assert_eq!(i.sample(702000, 20), Some(20));
    assert!(!i.due(703000));
}

#[cfg(test)]
mod tests {
    use super::*;
    use TriggerKind::*;

    #[test]
    fn tray_and_fallback_cannot_pad_hook_results() {
        let mut m = Metrics::default();
        for k in [WinTap, WinSearch, Tray, AltSpace, MainCombo, SearchCombo] {
            m.record(k, true);
            assert_eq!(m.frame(m.attempts, Duration::from_millis(5)), Some(k));
        }
        assert_eq!((m.hook_focused, m.hook_attempts, m.consecutive), (2, 2, 0));
        assert_eq!(m.samples.len(), 2);
    }

    #[test]
    fn failed_attempt_breaks_streak_and_does_not_measure_latency() {
        let mut m = Metrics::default();
        m.record(WinTap, true);
        m.record(WinSearch, false);
        assert!(m.frame(2, Duration::ZERO).is_none());
        assert!(m.summary().contains("hook_focus=1/2 consecutive=0"));
        assert!(m.summary().contains("p95_us=na"));
    }

    #[test]
    fn callbacks_must_belong_to_current_opening_and_are_counted_once() {
        let mut m = Metrics::default();
        m.record(WinSearch, true);
        assert!(m.close());
        m.record(WinTap, true);
        assert_eq!(m.frame(1, Duration::ZERO), None);
        assert_eq!(m.frame(2, Duration::ZERO), Some(WinTap));
        assert_eq!(m.frame(2, Duration::ZERO), None);
        assert!(!m.close());
        assert_eq!(m.samples.len(), 1);
    }

    #[test]
    fn summary_preserves_streak_and_early_close_after_later_failures() {
        let mut m = Metrics::default();
        for _ in 0..55 {
            m.record(WinTap, true);
            m.frame(m.attempts, Duration::ZERO);
            m.close();
        }
        m.record(Tray, true);
        m.close();
        m.record(WinSearch, false);
        assert!(m
            .summary()
            .contains("consecutive=0 best=55 missing_frames=1"));
    }

    #[test]
    fn retest_counter_shows_the_streak_instead_of_the_attempt_id() {
        let mut m = Metrics::default();
        for id in 1..=104 {
            m.record(WinTap, !matches!(id, 1 | 5..=8));
        }
        assert!(m
            .summary()
            .contains("hook_focus=99/104 consecutive=96 best=96"));
        assert_eq!(m.streak_if_shown(WinSearch), 97);
        assert_eq!(m.streak_if_shown(Tray), 0);
        assert_eq!(m.consecutive, 96);
    }

    #[test]
    fn skipped_requests_are_distinct_from_outside_clicks_and_failed_checks() {
        let mut m = Metrics::default();
        m.skip_return(false);
        m.skip_return(false);
        m.skip_return(true);
        assert!(m
            .summary()
            .contains("return_unconfirmed=0 return_requested_skipped=1"));
    }

    #[test]
    fn nearest_rank_uses_last_hundred_hook_frames() {
        let mut m = Metrics::default();
        for i in 1..=101 {
            m.record(WinTap, true);
            m.frame(i, Duration::from_micros(i));
        }
        assert!(m.summary().ends_with("hook_frames=100 p50_us=51 p95_us=96"));
    }
}
