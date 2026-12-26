//! Activation rules shared by Orbit Hub, the probe and Linux tests.
use crate::metrics::TriggerKind;
use std::time::Instant;

pub struct Dismissal {
    started: Instant,
    restore: bool,
}

impl Dismissal {
    pub fn new(started: Instant, restore: bool) -> Self {
        Self { started, restore }
    }

    // Focus loss during an intentional close revokes the pending return.
    pub fn restrict_focus(&mut self, restore: bool) {
        self.restore &= restore;
    }

    pub fn finish(&self, started: Instant) -> Option<bool> {
        (self.started == started).then_some(self.restore)
    }
}

#[test]
fn outside_click_during_exit_never_returns_focus_or_restarts_the_timer() {
    let start = Instant::now();
    let mut close = Dismissal::new(start, true);
    assert_eq!(close.finish(start), Some(true));
    close.restrict_focus(false);
    close.restrict_focus(true);
    assert_eq!(close.finish(start), Some(false));
    assert_eq!(
        close.finish(start + std::time::Duration::from_millis(1)),
        None
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Ring,
    Children(data_logic::config::CategoryId),
    Search,
}

impl Page {
    pub fn for_trigger(kind: TriggerKind) -> Self {
        match kind {
            TriggerKind::WinSearch | TriggerKind::SearchCombo => Self::Search,
            _ => Self::Ring,
        }
    }

    pub fn category(id: data_logic::config::CategoryId) -> Self {
        match id {
            data_logic::config::CategoryId::Search => Self::Search,
            _ => Self::Children(id),
        }
    }

    /// None closes the window.
    pub fn back(self) -> Option<Self> {
        (self != Self::Ring).then_some(Self::Ring)
    }

    pub fn trigger(self, kind: TriggerKind) -> Option<Self> {
        match kind {
            TriggerKind::WinSearch | TriggerKind::SearchCombo => Some(Self::Search),
            TriggerKind::WinTap => self.back(),
            TriggerKind::AltSpace | TriggerKind::MainCombo | TriggerKind::Tray => Some(Self::Ring),
        }
    }
}

/// Tray activation is deliberate. The existing exclusive-fullscreen guard
/// still runs separately for every entry point (T-004).
pub fn blocked(kind: TriggerKind, start: bool, game: bool) -> bool {
    match kind {
        TriggerKind::WinTap | TriggerKind::WinSearch => start || game,
        TriggerKind::AltSpace | TriggerKind::MainCombo | TriggerKind::SearchCombo => game,
        TriggerKind::Tray => false,
    }
}

pub fn game_active(enabled: bool, d3d: bool, listed: bool, covers_monitor: bool) -> bool {
    enabled && (d3d || (listed && covers_monitor))
}

/// The shell can drop the fullscreen signal before Start or Search has
/// acquired the foreground. Only bridge a transition out of a known game.
#[derive(Default)]
pub enum GameHandoff {
    #[default]
    Idle,
    Fullscreen {
        native_win: bool,
    },
    Switching {
        until: u64,
    },
}

impl GameHandoff {
    pub fn update(
        &mut self,
        now: u64,
        enabled: bool,
        fullscreen: bool,
        shell: bool,
        passed_win: bool,
    ) -> bool {
        // Remember a forwarded Win even if held before release. Only confirmed
        // shell activity can renew the grace period during a transition.
        let forwarded = matches!(self, Self::Fullscreen { native_win: true });
        if !enabled {
            *self = Self::Idle;
        } else if fullscreen {
            *self = Self::Fullscreen {
                native_win: forwarded || passed_win,
            };
        } else if !matches!(self, Self::Idle) {
            if shell || forwarded || (passed_win && matches!(self, Self::Fullscreen { .. })) {
                *self = Self::Switching {
                    until: now.saturating_add(500),
                };
            } else if !matches!(self, Self::Switching { until } if now < *until) {
                *self = Self::Idle;
            }
        }
        !matches!(self, Self::Idle)
    }
}

pub fn shell_host(path: &[u16]) -> bool {
    let name = path
        .rsplit(|&ch| ch == u16::from(b'\\'))
        .next()
        .unwrap_or_default();
    let name = String::from_utf16_lossy(name);
    name.eq_ignore_ascii_case("SearchHost.exe")
        || name.eq_ignore_ascii_case("StartMenuExperienceHost.exe")
}

/// A temporary null foreground is possible during activation. Never attach to a
/// different application that has since become the foreground window.
pub fn retry_target<T: Copy + Eq>(
    previous: Option<T>,
    current: Option<T>,
    launcher: T,
) -> Option<T> {
    previous.filter(|&old| old != launcher && current.is_none_or(|now| now == old))
}

/// Disable only the corresponding trigger. Never suppress the Win-down
/// needed to classify a chord, or drop the matching release of a captured S.
pub fn route_key(
    classifier: &mut platform_logic::hook_classifier::HookClassifier,
    (win_tap, win_s): (bool, bool),
    event: platform_logic::hook_classifier::KeyEvent,
    blocked: bool,
) -> platform_logic::hook_classifier::HookAction {
    use platform_logic::hook_classifier::{Key, KeyTransition};
    let disabled = match (event.key, event.transition) {
        (Key::LeftWin | Key::RightWin, KeyTransition::Up) => !win_tap,
        (Key::S, KeyTransition::Down) => !win_s,
        _ => false,
    };
    classifier.feed_routed(event, blocked || disabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Page::*;
    use TriggerKind::*;

    #[test]
    fn independent_triggers_do_not_swallow_disabled_chords() {
        use platform_logic::hook_classifier::{HookAction, HookClassifier, Key, KeyEvent};
        for flags in [(false, false), (false, true), (true, false), (true, true)] {
            let mut keys = HookClassifier::default();
            let mut send = |event| route_key(&mut keys, flags, event, false);
            send(KeyEvent::down(Key::LeftWin, 0));
            assert_eq!(
                send(KeyEvent::up(Key::LeftWin, 1)) == HookAction::ToggleRing,
                flags.0
            );
            send(KeyEvent::down(Key::RightWin, 2));
            assert_eq!(
                send(KeyEvent::down(Key::S, 3)) == HookAction::OpenSearch,
                flags.1
            );
            assert_eq!(send(KeyEvent::up(Key::S, 4)).consumes_event(), flags.1);
            assert!(!send(KeyEvent::up(Key::RightWin, 5)).consumes_event());
        }
    }

    #[test]
    fn repeated_search_refocuses_without_toggling() {
        assert_eq!(Page::for_trigger(WinSearch), Search);
        assert_eq!(Page::for_trigger(SearchCombo), Search);
        assert_eq!(Ring.trigger(SearchCombo), Some(Search));
        assert_eq!(Ring.trigger(WinSearch), Some(Search));
        assert_eq!(Search.trigger(WinSearch), Some(Search));
        assert_eq!(Search.trigger(WinTap), Some(Ring));
        assert_eq!(Ring.trigger(WinTap), None);
        assert_eq!(Search.back(), Some(Ring));
        assert_eq!(Ring.back(), None);
        for id in data_logic::config::CategoryId::ALL {
            let page = Page::category(id);
            assert_eq!(page == Search, id == data_logic::config::CategoryId::Search);
            assert_eq!(page.trigger(WinTap), Some(Ring));
            assert_eq!(page.trigger(WinSearch), Some(Search));
        }
    }

    #[test]
    fn start_releases_only_win_triggers_game_releases_all_hotkeys() {
        for kind in [WinTap, WinSearch, AltSpace, MainCombo, SearchCombo, Tray] {
            assert!(!blocked(kind, false, false));
            assert_eq!(
                blocked(kind, true, false),
                matches!(kind, WinTap | WinSearch)
            );
            for start in [true, false] {
                assert_eq!(blocked(kind, start, true), kind != Tray);
            }
        }
    }

    #[test]
    fn game_mode_requires_automatic_signal_or_fullscreen_custom_game() {
        assert!(!game_active(false, true, true, true));
        assert!(game_active(true, true, false, false));
        assert!(game_active(true, false, true, true));
        assert!(!game_active(true, false, false, true));
        assert!(!game_active(true, false, true, false));
    }

    #[test]
    fn game_to_shell_with_late_or_missing_visibility_keeps_native_keys() {
        for host in [r"C:\Windows\SearchHost.exe", "STARTMENUEXPERIENCEHOST.EXE"] {
            let mut guard = GameHandoff::default();
            assert!(guard.update(0, true, true, false, false));
            assert!(guard.update(100, true, true, false, true));
            assert!(guard.update(200, true, false, false, false));
            for now in [400, 1500, 20_000] {
                let active = guard.update(
                    now,
                    true,
                    false,
                    shell_host(&host.encode_utf16().collect::<Vec<_>>()),
                    false,
                );
                for key in [WinTap, WinSearch, AltSpace] {
                    assert!(blocked(key, false, active));
                }
            }
            assert!(guard.update(20_100, true, false, false, true));
            assert!(guard.update(20_300, true, true, false, false));
            assert!(!guard.update(20_400, false, true, true, false));
        }
    }

    #[test]
    fn handoff_expires_without_a_shell_and_does_not_start_on_the_desktop() {
        let mut guard = GameHandoff::default();
        assert!(!shell_host(
            &"MySearchHost.exe".encode_utf16().collect::<Vec<_>>()
        ));
        assert!(!guard.update(0, true, false, true, true));
        assert!(guard.update(10, true, true, false, false));
        assert!(!guard.update(20, true, false, false, false)); // Alt+Tab
        assert!(guard.update(30, true, true, false, false));
        assert!(guard.update(40, true, false, false, true)); // same tick
        assert!(guard.update(520, true, false, false, true));
        assert!(!guard.update(540, true, false, false, true));
    }

    #[test]
    fn visible_menu_then_desktop_restores_hotkeys_without_another_press() {
        let mut guard = GameHandoff::default();
        assert!(guard.update(0, true, true, false, false));
        assert!(guard.update(100, true, false, true, false));
        assert!(guard.update(6_000, true, false, true, false));
        assert!(guard.update(6_100, true, false, false, false));
        assert!(!guard.update(6_500, true, false, false, false));
        assert!(!guard.update(6_600, true, false, true, true));
    }

    #[test]
    fn repeated_native_win_and_search_never_queue_a_launcher_during_handoff() {
        use platform_logic::hook_classifier::{HookAction, HookClassifier, Key, KeyEvent};

        let mut guard = GameHandoff::default();
        let mut keys = HookClassifier::default();
        // Game, second press before shell detection, then Search still open.
        for (time, fullscreen, shell, passed) in [
            (0, true, false, false),
            (100, false, false, true),
            (300, false, true, true),
            (3_000, false, true, true),
        ] {
            let active = guard.update(time, true, fullscreen, shell, passed);
            let pass = blocked(WinTap, shell, active);
            for event in [
                KeyEvent::down(Key::LeftWin, time),
                KeyEvent::up(Key::LeftWin, time + 10),
                KeyEvent::down(Key::RightWin, time + 20),
                KeyEvent::down(Key::S, time + 30),
                KeyEvent::up(Key::S, time + 40),
                KeyEvent::up(Key::RightWin, time + 50),
            ] {
                assert!(!keys.feed_routed(event, pass).consumes_event());
            }
        }
        let active = guard.update(4_000, true, false, false, false);
        let pass = blocked(WinTap, false, active);
        keys.feed_routed(KeyEvent::down(Key::LeftWin, 4_010), pass);
        assert_eq!(
            keys.feed_routed(KeyEvent::up(Key::LeftWin, 4_020), pass),
            HookAction::ToggleRing
        );
    }

    #[test]
    fn retry_tracks_the_original_queue_only() {
        assert_eq!(retry_target(Some(1), None, 3), Some(1));
        assert_eq!(retry_target(Some(1), Some(1), 3), Some(1));
        assert_eq!(retry_target(Some(1), Some(2), 3), None);
        assert_eq!(retry_target(Some(1), Some(3), 3), None);
        assert_eq!(retry_target(None, Some(2), 3), None);
        assert_eq!(retry_target(Some(3), Some(3), 3), None);
    }
}
