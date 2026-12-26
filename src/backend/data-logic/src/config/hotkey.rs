//! Configured RegisterHotKey actions. Win triggers belong to the hook.
use super::HotkeySettings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combo {
    pub modifiers: u32,
    pub key: u32,
}

impl Combo {
    pub const ALT_SPACE: Self = Self {
        modifiers: 1,
        key: 0x20,
    };

    /// WM_HOTKEY packs the key in the high word and the modifiers in the low word.
    pub fn matches_message(self, packed: u32) -> bool {
        packed >> 16 == self.key && packed & 0xffff == self.modifiers
    }

    /// A legacy binding may be read and displayed, but must not take the
    /// keystroke away from the foreground application via RegisterHotKey.
    pub fn reserved(self) -> bool {
        match self.modifiers {
            // Ctrl: finish, elevate, reorder, select all and clipboard.
            2 => matches!(self.key, 13 | 0x26 | 0x28 | 0x41 | 0x43 | 0x56 | 0x58),
            // Shift: navigation, locate result, text selection and typing.
            4 => matches!(self.key, 9 | 13 | 0x20 | 0x23..=0x28 | 0x30..=0x39 | 0x41..=0x5a),
            // Ctrl+Shift+C copies the selected search result.
            6 => self.key == 0x43,
            _ => false,
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let text = text.to_ascii_uppercase();
        let mut parts = text.split('+').map(str::trim);
        let name = parts.next_back()?;
        let mut modifiers = 0;
        for part in parts {
            // MOD_ALT, MOD_CONTROL and MOD_SHIFT.
            let bit = match part {
                "ALT" => 1,
                "CTRL" | "CONTROL" => 2,
                "SHIFT" => 4,
                _ => return None,
            };
            if modifiers & bit != 0 {
                return None;
            }
            modifiers |= bit;
        }
        if modifiers == 0 {
            return None;
        }
        let key = match name {
            "SPACE" => 0x20,
            "TAB" => 9,
            "ENTER" => 13,
            "ESC" | "ESCAPE" => 27,
            "HOME" => 0x24,
            "END" => 0x23,
            "INSERT" => 0x2d,
            "DELETE" => 0x2e,
            "LEFT" => 0x25,
            "UP" => 0x26,
            "RIGHT" => 0x27,
            "DOWN" => 0x28,
            "PAGEUP" => 0x21,
            "PAGEDOWN" => 0x22,
            _ if name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric() => {
                u32::from(name.as_bytes()[0])
            }
            _ => {
                let n = name.strip_prefix('F')?.parse::<u32>().ok()?;
                if !(1..=24).contains(&n) || n == 12 {
                    return None;
                }
                0x6f + n
            }
        };
        Some(Self { modifiers, key })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Main,
    Search,
    Settings,
    Pause,
}
impl Action {
    pub const ALL: [Self; 4] = [Self::Main, Self::Search, Self::Settings, Self::Pause];
    pub fn binding(self, keys: &HotkeySettings) -> (Option<&str>, &'static str) {
        match self {
            Self::Main => (
                keys.open_main_fallback.as_deref(),
                "settings.hotkeys.openMainFallback",
            ),
            Self::Search => (
                keys.open_search_fallback.as_deref(),
                "settings.hotkeys.openSearchFallback",
            ),
            Self::Settings => (
                keys.open_settings.as_deref(),
                "settings.hotkeys.openSettings",
            ),
            Self::Pause => (
                keys.pause_takeover.as_deref(),
                "settings.hotkeys.pauseTakeover",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discards_messages_queued_before_rebinding() {
        let old = (0x20 << 16) | 1;
        assert!(Combo::ALT_SPACE.matches_message(old));
        assert!(!Combo::parse("Ctrl+Space").unwrap().matches_message(old));
        assert!(!Combo::parse("Alt+F").unwrap().matches_message(old));
    }

    #[test]
    fn parses_only_modified_combinations() {
        assert_eq!(Combo::parse(" alt + SPACE "), Some(Combo::ALT_SPACE));
        assert_eq!(
            Combo::parse("Shift+Ctrl+F10"),
            Some(Combo {
                modifiers: 6,
                key: 0x79
            })
        );
        for bad in [
            "Win+S",
            "Win",
            "Ctrl+Ctrl+A",
            "Alt+",
            "X",
            "0",
            "Alt+F12",
            "Ctrl+F25",
            "Alt+A+B",
        ] {
            assert_eq!(Combo::parse(bad), None, "{bad}");
        }
    }
}
