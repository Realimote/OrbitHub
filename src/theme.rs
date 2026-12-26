use data_logic::config::{ReducedMotion, ThemeAccent, ThemeMode, ThemeSettings};
use std::time::Duration;

pub const GLINT: u32 = 0xffffff;
pub const CARD_RADIUS: f32 = 8.;
pub const CONTROL_RADIUS: f32 = 4.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    pub background: u32,
    pub surface: u32,
    pub ink: u32,
    pub accent: u32,
    /// Small location marks only. Text and actions use ink and accent.
    pub mark: u32,
    pub line: u32,
    pub shadow: u32,
    pub muted: u32,
}

impl Palette {
    /// Resolve the entire pill, including glyphs and keycaps, independently of the track.
    pub fn capsule(self, glass: bool) -> Self {
        if !glass {
            return self;
        }
        Self {
            dark: false,
            background: 0xd0d0d0,
            surface: 0xfafafa,
            ink: 0x050505,
            accent: 0x363636,
            mark: 0x363636,
            line: 0xbcbcbc,
            shadow: 0x000000,
            muted: 0x121212,
        }
    }
}

pub fn motion_enabled(preference: ReducedMotion, system_motion: bool) -> bool {
    match preference {
        ReducedMotion::Reduce => false,
        ReducedMotion::Allow => true,
        ReducedMotion::System => system_motion,
    }
}

pub fn section_progress(elapsed: Duration, motion: bool) -> f32 {
    if !motion {
        return 1.;
    }
    let t = (elapsed.as_secs_f32() / 0.18).min(1.);
    1. - (1. - t).powi(3)
}

pub fn palette(theme: &ThemeSettings, dark_system: bool) -> Palette {
    let dark = match theme.mode {
        ThemeMode::System => dark_system,
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
    };
    preset(theme.accent, dark)
}

/// The blog's Xuan paper, celadon and ink tokens. Keep the existing config IDs.
/// The second paper tone sits behind controls and under the keycaps.
pub fn preset(accent: ThemeAccent, dark: bool) -> Palette {
    let (day, night) = match accent {
        ThemeAccent::Blue | ThemeAccent::Monet => (0x275f63, 0x8fb8c7),
        ThemeAccent::Violet => (0x674477, 0xc6add8),
        ThemeAccent::Emerald => (0x1f5a56, 0x91c6b2),
        ThemeAccent::Amber => (0x854c17, 0xe3b87c),
        ThemeAccent::Rose => (0x953653, 0xe798a5),
        ThemeAccent::Slate => (0x445668, 0xadbdcc),
    };
    if dark {
        Palette {
            dark,
            background: 0x151419,
            surface: 0x1c1b21,
            ink: 0xece5d7,
            muted: 0xb7b0a3,
            accent: night,
            mark: 0xd8574a,
            line: 0x504c4e,
            shadow: 0x060509,
        }
    } else if accent == ThemeAccent::Emerald {
        Palette {
            dark,
            background: 0xdde8e1,
            surface: 0xe8efe9,
            ink: 0x1a2220,
            muted: 0x3f4b47,
            accent: day,
            mark: 0xa33a41,
            line: 0xbbc2bd,
            shadow: 0x1c302d,
        }
    } else {
        Palette {
            dark,
            background: 0xefe8da,
            surface: 0xf7f3e9,
            ink: 0x1c1916,
            muted: 0x4a453d,
            accent: day,
            mark: 0xa3342b,
            line: 0xc7c3bb,
            shadow: 0x322921,
        }
    }
}

pub fn tray_colors(theme: &ThemeSettings, system_dark: bool) -> [u32; 3] {
    let c = palette(theme, system_dark);
    [c.surface, c.line, c.ink]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tray_tracks_explicit_and_system_modes() {
        let mut theme = ThemeSettings::default();
        let light = tray_colors(&theme, false);
        let dark = tray_colors(&theme, true);
        assert_ne!(light, dark);
        for [bg, hover, ink] in [light, dark] {
            assert_ne!(bg, hover);
            assert_ne!(bg, ink);
            assert_ne!(hover, ink);
        }
        theme.mode = ThemeMode::Light;
        assert_eq!(tray_colors(&theme, true), light);
        theme.mode = ThemeMode::Dark;
        assert_eq!(tray_colors(&theme, false), dark);
    }

    #[test]
    fn section_animation_respects_user_and_system_preferences() {
        for system in [false, true] {
            assert_eq!(motion_enabled(ReducedMotion::System, system), system);
            assert!(motion_enabled(ReducedMotion::Allow, system));
            assert!(!motion_enabled(ReducedMotion::Reduce, system));
        }
        assert_eq!(section_progress(Duration::ZERO, false), 1.);
        let at = |ms| section_progress(Duration::from_millis(ms), true);
        assert_eq!(at(0), 0.);
        assert!(at(45) < at(90) && at(90) < 1.);
        assert_eq!(at(180), 1.);
        assert_eq!(at(300), 1.);
    }

    #[test]
    fn glass_is_neutral_and_switching_back_restores_the_latest_theme() {
        let mut settings = ThemeSettings::default();
        let glass = palette(&settings, false).capsule(true);
        for color in [
            glass.background,
            glass.surface,
            glass.ink,
            glass.accent,
            glass.mark,
            glass.line,
            glass.shadow,
            glass.muted,
        ] {
            assert_eq!(color, (color & 255) * 0x010101);
        }
        for dark in [false, true] {
            for accent in [
                ThemeAccent::Blue,
                ThemeAccent::Violet,
                ThemeAccent::Emerald,
                ThemeAccent::Amber,
                ThemeAccent::Rose,
                ThemeAccent::Slate,
                ThemeAccent::Monet,
            ] {
                settings.accent = accent;
                let ui = palette(&settings, dark);
                assert_eq!(ui.capsule(true), glass);
                assert_eq!(ui.capsule(false), ui);
                assert_ne!(ui.accent, glass.accent);
            }
        }
    }

    #[test]
    fn paper_and_ink_follow_the_mode_and_preserve_the_monet_fallback() {
        use ThemeAccent::*;
        assert_eq!(preset(Blue, false).surface, 0xf7f3e9);
        assert_eq!(preset(Emerald, false).surface, 0xe8efe9);
        for dark in [false, true] {
            assert_eq!(preset(Monet, dark), preset(Blue, dark));
            for accent in [Blue, Violet, Emerald, Amber, Rose, Slate] {
                let p = preset(accent, dark);
                if dark {
                    assert_eq!(p.background, 0x151419);
                }
                let theme = ThemeSettings {
                    accent,
                    ..Default::default()
                };
                assert_eq!(tray_colors(&theme, dark), [p.surface, p.line, p.ink]);
            }
        }
    }

    #[test]
    fn fixed_text_colors_keep_contrast_on_both_layers() {
        use material_colors::color::{y_from_lstar, Rgb};
        use ThemeAccent::*;
        let y = |rgb| y_from_lstar(Rgb::from_u32(rgb).as_lstar()) + 5.;
        for dark in [false, true] {
            for accent in [Blue, Violet, Emerald, Amber, Rose, Slate] {
                let p = preset(accent, dark);
                for bg in [p.surface, p.background] {
                    for fg in [p.ink, p.muted, p.accent, p.mark] {
                        let r = y(fg) / y(bg);
                        let min = if fg == p.mark { 3. } else { 4.5 };
                        assert!(r.max(1. / r) >= min, "{fg:x} on {bg:x}");
                    }
                }
                assert!(y(p.ink).max(y(p.line)) / y(p.ink).min(y(p.line)) >= 4.5);
            }
        }
    }

    #[test]
    fn overrides_system_and_keeps_text_distinct() {
        let mut settings = ThemeSettings::default();
        let light = palette(&settings, false);
        let dark = palette(&settings, true);
        assert_ne!(light.background, dark.background);
        settings.mode = ThemeMode::Light;
        assert_eq!(palette(&settings, true).accent, light.accent);
        assert_ne!(light.surface, light.ink);
        assert_ne!(dark.surface, dark.ink);
    }
}
