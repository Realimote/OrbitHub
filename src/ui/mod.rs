mod glass;
mod input;
mod orbit;
pub mod settings;
pub mod view;

fn colors(window: &gpui::Window) -> crate::theme::Palette {
    use gpui::WindowAppearance::{Dark, VibrantDark};
    crate::theme::palette(
        &crate::runtime::snapshot().config.settings.theme,
        matches!(window.appearance(), Dark | VibrantDark),
    )
}
