use data_logic::config::{ThemeAccent, ThemeMode, ThemeSettings};

pub const GLINT: u32 = 0xffffff;
pub const CARD_RADIUS: f32 = 15.;
pub const CONTROL_RADIUS: f32 = 9.;

#[derive(Clone, Copy)]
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
pub fn accent_color(accent: ThemeAccent, dark: bool) -> u32 {
    let (light_accent, dark_accent) = match accent {
        ThemeAccent::Blue => (0x1456c5, 0x77cfff),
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

#[cfg(test)]
mod tests {
    use super::*;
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
