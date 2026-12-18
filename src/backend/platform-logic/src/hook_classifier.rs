//! Bare-Win / Win+S key-event classification state machine (pure logic).
//!
//! Phase 1a target: classify a stream of synthetic key events into actions
//! (toggle ring, open search, pass-through combo, etc.) per DECISIONS
//! T-001..T-004 and docs/ARCHITECTURE.md hook rules. Detect bare-Win tap vs
//! Win+combo, Win+S, stuck-Win. No Win32 calls; the hook adapter applies the
//! returned action and queues the corresponding launcher command.
//!
//! # Rules implemented
//!
//! - A bare Win tap (Win down, Win up with no chord key in between) toggles the
//!   main ring. The Win key-up must be swallowed and Start masked (the caller
//!   injects an unassigned VK; see [`HookAction::ToggleRing`]).
//! - Win+S opens Search: the `S` key-down is swallowed and Start is masked
//!   ([`HookAction::OpenSearch`]). The paired `S` key-up and any auto-repeat `S`
//!   downs are swallowed too. The Win key-up is *passed through*: Start was
//!   already masked while Win was held, and swallowing the release would risk a
//!   stuck Win key.
//! - Any other key pressed while Win is held is a chord (`Win+E`, `Win+L`,
//!   `Win+Shift+S`, ...). Chords are passed through untouched: the Win key is
//!   never swallowed for a chord ([`HookAction::ComboPassThrough`]).
//! - Left and right Win are tracked separately. Ctrl, Alt and Shift held before
//!   Win also disqualify the tap. A captured `S` stays captured through its
//!   release, even when Win is released first.
//! - If the Win key-up is lost (hook detached, focus change), [`poll`] reports
//!   one [`HookAction::StuckWin`] after [`ClassifierConfig::stuck_timeout_ms`]
//!   and clears the tracking state, so the next tap classifies from scratch.
//!   [`feed`] silently self-heals the same stale state before classifying a new
//!   event.
//! - [`reset`] drops all state after pause/resume, unlock, sleep/resume or hook
//!   re-install.
//!
//! The classifier returns *intent*, not UI state: whether the ring is open or
//! the coordinator should close it instead (DECISIONS X-011) is handled by the
//! coordinator. Timestamps are caller-supplied monotonic milliseconds (e.g.
//! `GetTickCount64`); arithmetic saturates, so backward clocks cannot panic.
//!
//! Assumption (docs give no number, tuned in Phase 1b): the default stuck-Win
//! timeout is [`DEFAULT_STUCK_TIMEOUT_MS`].
//!
//! [`poll`]: HookClassifier::poll
//! [`feed`]: HookClassifier::feed
//! [`reset`]: HookClassifier::reset

/// Default stuck-Win timeout: a Win key-down without a matching key-up for this
/// long is treated as a lost key-up. Not specified by the docs; tune in the
/// Phase 1b Windows hook spike.
pub const DEFAULT_STUCK_TIMEOUT_MS: u64 = 5_000;

/// A key that matters to bare-Win / Win+S classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// Left Windows key.
    LeftWin,
    /// Right Windows key.
    RightWin,
    /// A modifier that disqualifies a bare Win tap or Win+S.
    Modifier(Modifier),
    /// The `S` key (`VK_S`). Win+S opens Search (DECISIONS T-001).
    S,
    /// Any other key, carrying its virtual-key code for diagnostics/logging.
    Other(u16),
}

/// Each modifier is tracked independently, including when both sides are held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Modifier {
    LeftCtrl,
    RightCtrl,
    LeftAlt,
    RightAlt,
    LeftShift,
    RightShift,
}

/// Key down or key up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyTransition {
    /// Key pressed (`WM_KEYDOWN` / `WM_SYSKEYDOWN`).
    Down,
    /// Key released (`WM_KEYUP` / `WM_SYSKEYUP`).
    Up,
}

/// One key event as enqueued by the low-level hook callback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyEvent {
    /// Which key.
    pub key: Key,
    /// Down or up.
    pub transition: KeyTransition,
    /// Caller-supplied monotonic timestamp in milliseconds.
    pub at_ms: u64,
}

impl KeyEvent {
    /// Build a key-down event.
    #[must_use]
    pub const fn down(key: Key, at_ms: u64) -> Self {
        Self {
            key,
            transition: KeyTransition::Down,
            at_ms,
        }
    }

    /// Build a key-up event.
    #[must_use]
    pub const fn up(key: Key, at_ms: u64) -> Self {
        Self {
            key,
            transition: KeyTransition::Up,
            at_ms,
        }
    }
}

/// What the hook callback should do with the current event.
///
/// "Swallow" means return `1` from the `WH_KEYBOARD_LL` callback so Windows
/// never sees the event; "mask Start" means injecting an unassigned virtual key
/// with `SendInput` before the Win key-up (docs/ARCHITECTURE.md §4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HookAction {
    /// Forward the event unchanged. The default for every non-trigger event.
    PassThrough,
    /// Swallow the event without triggering anything and without masking Start.
    /// Used for the `S` key-up paired with a swallowed Win+S and for repeated
    /// `S` downs inside the same trigger.
    Consume,
    /// Swallow the Win key-up and mask Start, then toggle the main ring.
    ToggleRing,
    /// Swallow the `S` key-down and mask Start, then open Search.
    OpenSearch,
    /// A chord key was pressed while Win was held. Forward it; never swallow
    /// the Win key for a chord (docs/ARCHITECTURE.md §4.1 rule 2).
    ComboPassThrough,
    /// Reported once by [`HookClassifier::poll`] when a tracked Win key-down had
    /// no matching key-up for the stuck timeout. The tracking state was reset;
    /// the hook should log this and may re-install itself.
    StuckWin,
}

impl HookAction {
    /// Whether the current event must be swallowed from Windows.
    #[must_use]
    pub const fn consumes_event(self) -> bool {
        matches!(self, Self::Consume | Self::ToggleRing | Self::OpenSearch)
    }

    /// Whether the action asks the caller to mask the Start menu for this event.
    #[must_use]
    pub const fn masks_start(self) -> bool {
        matches!(self, Self::ToggleRing | Self::OpenSearch)
    }
}

/// Classifier tuning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClassifierConfig {
    /// A Win key-down without a key-up for at least this many milliseconds is
    /// treated as a stuck/lost Win key. Must be greater than zero.
    pub stuck_timeout_ms: u64,
}

impl Default for ClassifierConfig {
    fn default() -> Self {
        Self {
            stuck_timeout_ms: DEFAULT_STUCK_TIMEOUT_MS,
        }
    }
}

/// Why a classifier configuration is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ClassifierConfigError {
    /// A zero timeout would report every Win press as stuck immediately.
    #[error("stuck-Win timeout must be greater than zero milliseconds")]
    ZeroTimeout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WinPress {
    down_at_ms: u64,
    combo_seen: bool,
    search_triggered: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchKey {
    Up,
    Forwarded,
    Captured,
}

/// Pure state machine that turns [`KeyEvent`]s into [`HookAction`]s.
///
/// The hook thread owns one instance and feeds it the events it dequeues; the
/// instance is cheap (`Copy`) and holds no OS handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookClassifier {
    stuck_timeout_ms: u64,
    win: [Option<WinPress>; 2],
    modifiers: u8,
    search_key: SearchKey,
}

impl Default for HookClassifier {
    fn default() -> Self {
        Self {
            stuck_timeout_ms: DEFAULT_STUCK_TIMEOUT_MS,
            win: [None; 2],
            modifiers: 0,
            search_key: SearchKey::Up,
        }
    }
}

impl HookClassifier {
    /// Create a classifier from an explicit configuration.
    ///
    /// # Errors
    ///
    /// Returns [`ClassifierConfigError::ZeroTimeout`] when the configured
    /// timeout is zero.
    pub fn new(config: ClassifierConfig) -> Result<Self, ClassifierConfigError> {
        if config.stuck_timeout_ms == 0 {
            return Err(ClassifierConfigError::ZeroTimeout);
        }
        Ok(Self {
            stuck_timeout_ms: config.stuck_timeout_ms,
            ..Self::default()
        })
    }

    /// The configured stuck-Win timeout in milliseconds.
    #[must_use]
    pub const fn stuck_timeout_ms(&self) -> u64 {
        self.stuck_timeout_ms
    }

    /// Whether a Win key-down is currently tracked.
    #[must_use]
    pub const fn is_win_down(&self) -> bool {
        self.win[0].is_some() || self.win[1].is_some()
    }

    /// Earliest timestamp of a tracked Win key-down, if any.
    #[must_use]
    pub const fn win_down_since_ms(&self) -> Option<u64> {
        match self.win {
            [Some(left), Some(right)] if right.down_at_ms < left.down_at_ms => {
                Some(right.down_at_ms)
            }
            [Some(press), _] | [None, Some(press)] => Some(press.down_at_ms),
            [None, None] => None,
        }
    }

    /// Drop all tracked state after an input discontinuity.
    pub fn reset(&mut self) {
        self.win = [None; 2];
        self.modifiers = 0;
        self.search_key = SearchKey::Up;
    }

    /// Pass the rest of this S press through after the adapter rejected
    /// `OpenSearch` and forwarded the original key-down.
    pub fn reject_search(&mut self) {
        self.search_key = SearchKey::Forwarded;
        self.mark_combo();
    }

    /// Time-based stuck-Win check. Call from the hook thread's timer.
    ///
    /// Returns `Some(HookAction::StuckWin)` at most once per stuck episode (the
    /// tracking state is reset as a side effect), otherwise `None`.
    pub fn poll(&mut self, now_ms: u64) -> Option<HookAction> {
        let mut expired = false;
        for press in &mut self.win {
            if press
                .is_some_and(|held| now_ms.saturating_sub(held.down_at_ms) >= self.stuck_timeout_ms)
            {
                *press = None;
                expired = true;
            }
        }
        expired.then_some(HookAction::StuckWin)
    }

    /// While Start or a fullscreen game owns the shortcuts, disqualify the
    /// whole Win press, even if the policy changes before key-up. Keep feeding
    /// events to pair a previously captured S and track held modifiers.
    pub fn feed_routed(&mut self, event: KeyEvent, pass_win: bool) -> HookAction {
        if pass_win {
            self.mark_combo();
        }
        let action = self.feed(event);
        if pass_win {
            self.mark_combo();
        }
        action
    }

    /// Classify one key event.
    ///
    /// Before classifying, stale tracking (Win key-down older than the stuck
    /// timeout, i.e. a lost key-up) is dropped silently; use
    /// [`HookClassifier::poll`] to observe that as [`HookAction::StuckWin`].
    pub fn feed(&mut self, event: KeyEvent) -> HookAction {
        self.poll(event.at_ms);
        match event.key {
            Key::LeftWin => self.feed_win(0, event),
            Key::RightWin => self.feed_win(1, event),
            Key::S => self.feed_s(event.transition),
            Key::Modifier(modifier) => {
                let bit = 1 << modifier as u8;
                match event.transition {
                    KeyTransition::Down => self.modifiers |= bit,
                    KeyTransition::Up => self.modifiers &= !bit,
                }
                self.feed_other(event.transition)
            }
            Key::Other(_) => self.feed_other(event.transition),
        }
    }

    fn feed_win(&mut self, side: usize, event: KeyEvent) -> HookAction {
        match event.transition {
            KeyTransition::Down => {
                if let Some(press) = self.win[side].as_mut() {
                    // Refresh the timestamp without losing the chord state.
                    press.down_at_ms = event.at_ms;
                } else {
                    let other_win_held = self.mark_combo();
                    self.win[side] = Some(WinPress {
                        down_at_ms: event.at_ms,
                        combo_seen: other_win_held
                            || self.modifiers != 0
                            || self.search_key != SearchKey::Up,
                        search_triggered: false,
                    });
                }
                HookAction::PassThrough
            }
            KeyTransition::Up => match self.win[side].take() {
                None => HookAction::PassThrough,
                // Chords and Win+S: Start was masked while Win was held, so the
                // release passes through (never swallow it: a swallowed key-up
                // can leave the Win modifier stuck for other apps).
                Some(press) if press.combo_seen || press.search_triggered => {
                    HookAction::PassThrough
                }
                // Bare Win tap: swallow the release and mask Start.
                Some(_) => HookAction::ToggleRing,
            },
        }
    }

    fn feed_s(&mut self, transition: KeyTransition) -> HookAction {
        let state = self.search_key;
        if transition == KeyTransition::Up {
            self.search_key = SearchKey::Up;
        }
        if state == SearchKey::Captured {
            return HookAction::Consume;
        }
        if state == SearchKey::Forwarded || transition == KeyTransition::Up {
            return HookAction::PassThrough;
        }

        self.search_key = SearchKey::Forwarded;
        let Some(press) = self.win.iter_mut().flatten().next() else {
            return HookAction::PassThrough;
        };
        if press.combo_seen {
            return HookAction::ComboPassThrough;
        }
        self.search_key = SearchKey::Captured;
        if std::mem::replace(&mut press.search_triggered, true) {
            return HookAction::Consume;
        }
        HookAction::OpenSearch
    }

    fn feed_other(&mut self, transition: KeyTransition) -> HookAction {
        if transition == KeyTransition::Down && self.mark_combo() {
            HookAction::ComboPassThrough
        } else {
            HookAction::PassThrough
        }
    }

    fn mark_combo(&mut self) -> bool {
        let mut win_held = false;
        for press in self.win.iter_mut().flatten() {
            press.combo_seen = true;
            win_held = true;
        }
        win_held
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Key::LeftWin as Win;

    fn classifier() -> HookClassifier {
        HookClassifier::default()
    }

    fn down(classifier: &mut HookClassifier, key: Key, at_ms: u64) -> HookAction {
        classifier.feed(KeyEvent::down(key, at_ms))
    }

    fn up(classifier: &mut HookClassifier, key: Key, at_ms: u64) -> HookAction {
        classifier.feed(KeyEvent::up(key, at_ms))
    }

    #[test]
    fn native_win_press_cannot_be_recaptured_halfway() {
        let mut c = classifier();
        for win in [Win, Key::RightWin] {
            for (start, end) in [(true, true), (true, false), (false, true)] {
                assert!(!c
                    .feed_routed(KeyEvent::down(win, 0), start)
                    .consumes_event());
                assert!(!c.feed_routed(KeyEvent::up(win, 1), end).consumes_event());
            }
            c.feed_routed(KeyEvent::down(win, 2), true);
            for event in [
                KeyEvent::down(Key::S, 3),
                KeyEvent::down(Key::S, 4),
                KeyEvent::up(win, 5),
                KeyEvent::up(Key::S, 6),
            ] {
                assert!(!c.feed_routed(event, false).consumes_event());
            }
            c.feed_routed(KeyEvent::down(win, 7), false);
            assert_eq!(
                c.feed_routed(KeyEvent::up(win, 8), false),
                HookAction::ToggleRing
            );
        }
    }

    #[test]
    fn switching_policy_preserves_s_pairs_and_modifiers() {
        let mut c = classifier();
        down(&mut c, Win, 0);
        assert_eq!(down(&mut c, Key::S, 1), HookAction::OpenSearch);
        assert_eq!(
            c.feed_routed(KeyEvent::up(Win, 2), true),
            HookAction::PassThrough
        );
        assert_eq!(
            c.feed_routed(KeyEvent::up(Key::S, 3), true),
            HookAction::Consume
        );
        c.feed_routed(KeyEvent::down(Key::Modifier(Modifier::LeftShift), 4), true);
        down(&mut c, Win, 5);
        assert!(!up(&mut c, Win, 6).consumes_event());
        up(&mut c, Key::Modifier(Modifier::LeftShift), 7);
        down(&mut c, Win, 8);
        assert!(!c
            .feed_routed(KeyEvent::down(Key::S, 9), true)
            .consumes_event());
        assert!(!up(&mut c, Key::S, 10).consumes_event());
        assert!(!up(&mut c, Win, 11).consumes_event());
    }

    #[test]
    fn bare_win_tap_toggles_ring() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        assert!(classifier.is_win_down());
        assert_eq!(classifier.win_down_since_ms(), Some(0));
        let action = up(&mut classifier, Win, 90);
        assert_eq!(action, HookAction::ToggleRing);
        assert!(action.consumes_event());
        assert!(action.masks_start());
        assert!(!classifier.is_win_down());
    }

    #[test]
    fn win_s_opens_search_and_swallows_the_pair() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        assert_eq!(down(&mut classifier, Key::S, 40), HookAction::OpenSearch);
        assert_eq!(up(&mut classifier, Key::S, 90), HookAction::Consume);
        // Win is released normally: Start was masked when S was swallowed.
        assert_eq!(up(&mut classifier, Win, 130), HookAction::PassThrough);
        assert!(!classifier.is_win_down());
    }

    #[test]
    fn s_up_after_win_up_is_still_swallowed() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        assert_eq!(down(&mut classifier, Key::S, 10), HookAction::OpenSearch);
        assert_eq!(up(&mut classifier, Win, 20), HookAction::PassThrough);
        assert_eq!(down(&mut classifier, Key::S, 30), HookAction::Consume);
        assert_eq!(up(&mut classifier, Key::S, 40), HookAction::Consume);
        assert_eq!(down(&mut classifier, Key::S, 50), HookAction::PassThrough);
    }

    #[test]
    fn rejected_search_passes_s_through_until_release() {
        let mut classifier = classifier();
        down(&mut classifier, Win, 0);
        assert_eq!(down(&mut classifier, Key::S, 10), HookAction::OpenSearch);
        classifier.reject_search();
        assert_eq!(down(&mut classifier, Key::S, 20), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Key::S, 30), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Win, 40), HookAction::PassThrough);
        down(&mut classifier, Key::RightWin, 50);
        assert_eq!(down(&mut classifier, Key::S, 60), HookAction::OpenSearch);
    }

    #[test]
    fn win_s_masks_start_at_the_trigger_not_at_win_release() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        let trigger = down(&mut classifier, Key::S, 10);
        assert_eq!(trigger, HookAction::OpenSearch);
        assert!(
            trigger.masks_start(),
            "Start must be masked while Win is held"
        );
        assert!(trigger.consumes_event());
        let release = up(&mut classifier, Win, 20);
        assert_eq!(release, HookAction::PassThrough);
        assert!(
            !release.masks_start(),
            "the Win release must not need a second mask"
        );
        assert!(!release.consumes_event());
    }

    #[test]
    fn new_win_press_keeps_a_captured_s_until_its_release() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        assert_eq!(down(&mut classifier, Key::S, 10), HookAction::OpenSearch);
        assert_eq!(up(&mut classifier, Win, 20), HookAction::PassThrough);
        // A new Win press does not prove S was released.
        assert_eq!(down(&mut classifier, Win, 1_000), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Win, 1_050), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Key::S, 2_000), HookAction::Consume);
    }

    #[test]
    fn win_e_chord_passes_through_without_toggle() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        assert_eq!(
            down(&mut classifier, Key::Other(0x45), 30),
            HookAction::ComboPassThrough
        );
        assert_eq!(
            up(&mut classifier, Key::Other(0x45), 120),
            HookAction::PassThrough
        );
        assert_eq!(up(&mut classifier, Win, 160), HookAction::PassThrough);
        assert!(!classifier.is_win_down());
    }

    #[test]
    fn win_shift_s_is_a_chord_not_search() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        assert_eq!(
            down(&mut classifier, Key::Modifier(Modifier::LeftShift), 10),
            HookAction::ComboPassThrough
        );
        assert_eq!(
            down(&mut classifier, Key::S, 20),
            HookAction::ComboPassThrough
        );
        assert_eq!(up(&mut classifier, Key::S, 30), HookAction::PassThrough);
        assert_eq!(
            up(&mut classifier, Key::Modifier(Modifier::LeftShift), 40),
            HookAction::PassThrough
        );
        assert_eq!(up(&mut classifier, Win, 50), HookAction::PassThrough);
    }

    #[test]
    fn preheld_modifiers_pass_through_until_both_sides_release() {
        for (left, right) in [
            (Modifier::LeftShift, Modifier::RightShift),
            (Modifier::LeftCtrl, Modifier::RightCtrl),
            (Modifier::LeftAlt, Modifier::RightAlt),
        ] {
            let mut classifier = classifier();
            down(&mut classifier, Key::Modifier(left), 0);
            down(&mut classifier, Key::Modifier(right), 10);
            up(&mut classifier, Key::Modifier(left), 20);
            down(&mut classifier, Key::RightWin, 30);
            assert_eq!(
                down(&mut classifier, Key::S, 40),
                HookAction::ComboPassThrough
            );
            assert_eq!(up(&mut classifier, Key::S, 50), HookAction::PassThrough);
            up(&mut classifier, Key::Modifier(right), 60);
            assert_eq!(
                up(&mut classifier, Key::RightWin, 70),
                HookAction::PassThrough
            );
            down(&mut classifier, Key::RightWin, 80);
            assert_eq!(
                up(&mut classifier, Key::RightWin, 90),
                HookAction::ToggleRing
            );
        }
    }

    #[test]
    fn overlapping_win_keys_pass_through_in_both_release_orders() {
        for (first, second) in [(Win, Key::RightWin), (Key::RightWin, Key::LeftWin)] {
            let mut classifier = classifier();
            down(&mut classifier, Win, 0);
            down(&mut classifier, Key::RightWin, 10);
            assert_eq!(up(&mut classifier, first, 20), HookAction::PassThrough);
            assert!(classifier.is_win_down());
            assert_eq!(up(&mut classifier, second, 30), HookAction::PassThrough);
            assert!(!classifier.is_win_down());
        }
    }

    #[test]
    fn s_held_before_win_passes_through_including_repeat() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Key::S, 0), HookAction::PassThrough);
        down(&mut classifier, Win, 10);
        assert_eq!(down(&mut classifier, Key::S, 20), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Key::S, 30), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Win, 40), HookAction::PassThrough);
    }

    #[test]
    fn quick_double_tap_toggles_twice() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Win, 50), HookAction::ToggleRing);
        assert_eq!(down(&mut classifier, Win, 100), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Win, 140), HookAction::ToggleRing);
    }

    #[test]
    fn stuck_win_is_reported_once_by_poll() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 1_000), HookAction::PassThrough);
        assert_eq!(classifier.poll(5_999), None);
        assert_eq!(classifier.poll(6_000), Some(HookAction::StuckWin));
        assert_eq!(classifier.poll(7_000), None);
        assert!(!classifier.is_win_down());
        // The Win key-up that arrives late is a stray event now.
        assert_eq!(up(&mut classifier, Win, 7_100), HookAction::PassThrough);
    }

    #[test]
    fn feed_self_heals_a_stale_win_press() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        // A key-up after the timeout must not toggle; the press is stale.
        assert_eq!(up(&mut classifier, Win, 6_000), HookAction::PassThrough);
        assert!(!classifier.is_win_down());
        // And the next tap is classified cleanly.
        assert_eq!(down(&mut classifier, Win, 6_100), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Win, 6_150), HookAction::ToggleRing);
    }

    #[test]
    fn duplicate_win_down_is_auto_repeat() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        assert_eq!(down(&mut classifier, Win, 400), HookAction::PassThrough);
        assert_eq!(classifier.win_down_since_ms(), Some(400));
        assert_eq!(up(&mut classifier, Win, 500), HookAction::ToggleRing);
    }

    #[test]
    fn auto_repeat_win_down_keeps_chord_state() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        assert_eq!(
            down(&mut classifier, Key::Other(0x45), 20),
            HookAction::ComboPassThrough
        );
        // Auto-repeat of Win while the chord is held must not forget the combo.
        assert_eq!(down(&mut classifier, Win, 400), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Win, 500), HookAction::PassThrough);
    }

    #[test]
    fn repeated_s_down_after_trigger_is_swallowed() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        assert_eq!(down(&mut classifier, Key::S, 10), HookAction::OpenSearch);
        assert_eq!(down(&mut classifier, Key::S, 60), HookAction::Consume);
        assert_eq!(down(&mut classifier, Key::S, 110), HookAction::Consume);
        assert_eq!(up(&mut classifier, Key::S, 160), HookAction::Consume);
        assert_eq!(up(&mut classifier, Win, 200), HookAction::PassThrough);
    }

    #[test]
    fn unrelated_keys_alone_pass_through() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Key::S, 0), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Key::S, 20), HookAction::PassThrough);
        assert_eq!(
            down(&mut classifier, Key::Other(0x41), 40),
            HookAction::PassThrough
        );
        assert_eq!(
            up(&mut classifier, Key::Other(0x41), 60),
            HookAction::PassThrough
        );
    }

    #[test]
    fn s_after_win_tap_is_not_search() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Win, 50), HookAction::ToggleRing);
        assert_eq!(down(&mut classifier, Key::S, 100), HookAction::PassThrough);
    }

    #[test]
    fn reset_drops_tracking_and_pending_swallow() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        assert_eq!(down(&mut classifier, Key::S, 10), HookAction::OpenSearch);
        classifier.reset();
        assert!(!classifier.is_win_down());
        assert_eq!(up(&mut classifier, Key::S, 20), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Win, 30), HookAction::PassThrough);
        // Fresh tap still toggles.
        assert_eq!(down(&mut classifier, Win, 100), HookAction::PassThrough);
        assert_eq!(up(&mut classifier, Win, 150), HookAction::ToggleRing);
    }

    #[test]
    fn stray_win_up_passes_through() {
        let mut classifier = classifier();
        assert_eq!(up(&mut classifier, Win, 0), HookAction::PassThrough);
        assert_eq!(classifier.win_down_since_ms(), None);
        assert_eq!(classifier.poll(10_000), None);
    }

    #[test]
    fn combo_then_release_order_does_not_toggle() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 0), HookAction::PassThrough);
        assert_eq!(
            down(&mut classifier, Key::Other(0x09), 10),
            HookAction::ComboPassThrough
        );
        // Win released before the chord key: still a chord, no toggle.
        assert_eq!(up(&mut classifier, Win, 20), HookAction::PassThrough);
        assert_eq!(
            up(&mut classifier, Key::Other(0x09), 30),
            HookAction::PassThrough
        );
        assert!(!classifier.is_win_down());
    }

    #[test]
    fn zero_timeout_config_is_rejected() {
        let error = HookClassifier::new(ClassifierConfig {
            stuck_timeout_ms: 0,
        })
        .expect_err("zero timeout must be rejected");
        assert_eq!(error, ClassifierConfigError::ZeroTimeout);
        let default = classifier();
        assert_eq!(default.stuck_timeout_ms(), DEFAULT_STUCK_TIMEOUT_MS);
        assert_eq!(default, HookClassifier::default());
    }

    #[test]
    fn non_monotonic_timestamps_do_not_panic() {
        let mut classifier = classifier();
        assert_eq!(down(&mut classifier, Win, 1_000), HookAction::PassThrough);
        // Clock goes backwards: saturating arithmetic treats elapsed as zero.
        assert_eq!(up(&mut classifier, Win, 500), HookAction::ToggleRing);
        assert_eq!(classifier.poll(0), None);
    }

    #[test]
    fn action_flags_are_explicit() {
        assert!(!HookAction::PassThrough.consumes_event());
        assert!(!HookAction::ComboPassThrough.consumes_event());
        assert!(!HookAction::StuckWin.consumes_event());
        assert!(HookAction::Consume.consumes_event());
        assert!(HookAction::ToggleRing.consumes_event());
        assert!(HookAction::OpenSearch.consumes_event());
        assert!(!HookAction::Consume.masks_start());
        assert!(HookAction::ToggleRing.masks_start());
        assert!(HookAction::OpenSearch.masks_start());
    }
}
