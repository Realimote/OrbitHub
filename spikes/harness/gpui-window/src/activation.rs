//! Decisions shared by the native probe and Linux tests.
use crate::metrics::TriggerKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Ring,
    Search,
}

impl Page {
    pub fn for_trigger(kind: TriggerKind) -> Self {
        match kind {
            TriggerKind::WinSearch => Self::Search,
            _ => Self::Ring,
        }
    }

    /// X-011. Search is empty in this probe. None closes the window.
    pub fn back(self) -> Option<Self> {
        (self == Self::Search).then_some(Self::Ring)
    }

    pub fn trigger(self, kind: TriggerKind) -> Option<Self> {
        match kind {
            TriggerKind::WinSearch => Some(Self::Search),
            TriggerKind::WinTap => self.back(),
            TriggerKind::AltSpace | TriggerKind::Tray => Some(Self::Ring),
        }
    }
}

pub fn start_host(windows: &str, image: &str) -> bool {
    !windows.is_empty() && image.eq_ignore_ascii_case(&format!(
        r"{windows}\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe"
    ))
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

#[cfg(test)]
mod tests {
    use super::*;
    use Page::*;
    use TriggerKind::*;

    #[test]
    fn repeated_search_refocuses_without_toggling() {
        assert_eq!(Page::for_trigger(WinSearch), Search);
        assert_eq!(Ring.trigger(WinSearch), Some(Search));
        assert_eq!(Search.trigger(WinSearch), Some(Search));
        assert_eq!(Search.trigger(WinTap), Some(Ring));
        assert_eq!(Ring.trigger(WinTap), None);
        assert_eq!(Search.back(), Some(Ring));
        assert_eq!(Ring.back(), None);
    }

    #[test]
    fn start_detection_requires_the_system_path() {
        let path = r"C:\Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe";
        assert!(start_host(r"c:\WINDOWS", path));
        assert!(!start_host(
            r"C:\Windows",
            r"C:\Users\StartMenuExperienceHost.exe"
        ));
        assert!(!start_host(r"C:\Windows", &format!("{path}.other")));
        assert!(!start_host("", path));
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
