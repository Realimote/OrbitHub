mod glass;
mod icons;
mod input;
mod orbit;
pub mod settings;
pub mod view;

use crate::{monet::Colors, runtime, theme};
use data_logic::config::ThemeAccent;
use gpui::{App, AppContext, Global, Task, Window, WindowAppearance};

// One cancellable worker shared by the launcher, editor and input fields.
struct Monet {
    colors: Option<Colors>,
    loaded: bool,
    from_engine: bool,
    _worker: Task<()>,
}
impl Global for Monet {}

fn colors(window: &Window, cx: &mut App) -> theme::Palette {
    let config = runtime::snapshot();
    let settings = &config.config.settings.theme;
    let dark = matches!(
        window.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    );
    let base = theme::palette(settings, dark);
    if settings.accent != ThemeAccent::Monet {
        if cx.has_global::<Monet>() {
            cx.remove_global::<Monet>();
        }
        return base;
    }
    if !cx.has_global::<Monet>() {
        let worker = cx.spawn(async |cx| {
            let mut wallpaper = runtime::Wallpaper::default();
            loop {
                wallpaper = cx
                    .background_spawn(async move { wallpaper.refresh() })
                    .await;
                if cx
                    .update(|app| {
                        let state = app.global_mut::<Monet>();
                        if !state.loaded
                            || state.colors != wallpaper.colors
                            || state.from_engine != wallpaper.from_engine
                        {
                            state.from_engine = wallpaper.from_engine;
                            state.loaded = true;
                            state.colors = wallpaper.colors;
                            app.refresh_windows();
                        }
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(5))
                    .await;
                if runtime::snapshot().config.settings.theme.accent != ThemeAccent::Monet {
                    let _ = cx.update(|app| app.remove_global::<Monet>());
                    break;
                }
            }
        });
        cx.set_global(Monet {
            colors: None,
            loaded: false,
            from_engine: false,
            _worker: worker,
        });
    }
    cx.global::<Monet>()
        .colors
        .map_or(base, |colors| colors[base.dark as usize])
}

fn settings_colors(window: &Window, cx: &mut App) -> theme::Palette {
    let palette = colors(window, cx);
    palette.settings(
        cx.try_global::<Monet>()
            .is_some_and(|state| state.colors.is_some()),
    )
}
