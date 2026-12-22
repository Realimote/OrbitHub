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
    pub line: u32,
    pub shadow: u32,
    pub muted: u32,
}

impl Palette {
    /// Windows-style neutral layers. Preserve the wallpaper's tonal surfaces.
    pub fn settings(self, monet: bool) -> Self {
        if monet {
            self
        } else if self.dark {
            Self {
                background: 0x202020,
                surface: 0x2d2d2d,
                line: 0x484848,
                muted: 0xc8c8c8,
                ink: 0xf5f5f5,
                shadow: 0x000000,
                ..self
            }
        } else {
            Self {
                background: 0xf3f3f3,
                surface: 0xffffff,
                line: 0xd8d8d8,
                muted: 0x606060,
                ink: 0x1b1b1b,
                shadow: 0x000000,
                ..self
            }
        }
    }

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

pub fn accent_color(accent: ThemeAccent, dark: bool) -> u32 {
    let (light_accent, dark_accent) = match accent {
        ThemeAccent::Blue | ThemeAccent::Monet => (0x1456c5, 0x77cfff),
        ThemeAccent::Violet => (0x6734c9, 0xbba2ff),
        ThemeAccent::Emerald => (0x04705f, 0x59dfbf),
        ThemeAccent::Amber => (0x975000, 0xffca65),
        ThemeAccent::Rose => (0xad2053, 0xff92ae),
        ThemeAccent::Slate => (0x455970, 0xb3c9df),
    };
    if dark {
        dark_accent
    } else {
        light_accent
    }
}

pub fn palette(theme: &ThemeSettings, dark_system: bool) -> Palette {
    let dark = match theme.mode {
        ThemeMode::System => dark_system,
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
    };
    let accent = accent_color(theme.accent, dark);
    if dark {
        Palette {
            dark,
            background: 0x101827,
            surface: 0x1e2b42,
            ink: 0xf1f6ff,
            accent,
            line: 0x384963,
            shadow: 0x020812,
            muted: 0xb4c5df,
        }
    } else {
        Palette {
            dark,
            background: 0xf3f7fe,
            surface: 0xffffff,
            ink: 0x132445,
            accent,
            line: 0xc7d6eb,
            shadow: 0x213351,
            muted: 0x52617b,
        }
    }
}

pub fn tray_colors(theme: &ThemeSettings, system_dark: bool) -> [u32; 3] {
    let c = palette(theme, system_dark).settings(false);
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
