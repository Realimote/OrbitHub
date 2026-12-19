//! Read-only configuration summary for the first scaffold build.
use crate::{
    labels::{self, label},
    runtime,
};
use gpui::{
    div, prelude::*, px, rgb, size, AsyncApp, Bounds, Window, WindowBounds, WindowHandle,
    WindowOptions,
};

#[derive(Default)]
pub struct Session(Option<WindowHandle<Settings>>);
impl Session {
    pub fn refresh(&mut self, cx: &mut AsyncApp, conflicts: u8) {
        if let Some(handle) = self.0 {
            let _ = handle.update(cx, |settings, window, cx| {
                settings.conflicts = conflicts;
                window.set_window_title(label("title"));
                cx.notify();
            });
        }
    }
    pub fn show(&mut self, cx: &mut AsyncApp, conflicts: u8) -> Result<(), String> {
        if self.0.is_some_and(|handle| {
            handle
                .update(cx, |settings, window, cx| {
                    settings.conflicts = conflicts;
                    cx.notify();
                    window.activate_window();
                })
                .is_ok()
        }) {
            return Ok(());
        }
        let bounds = cx
            .update(|app| Bounds::centered(None, size(px(540.), px(480.)), app))
            .map_err(|e| e.to_string())?;
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        self.0 = Some(
            cx.open_window(options, |window, app| {
                window.set_window_title(label("title"));
                app.new(|_| Settings { conflicts })
            })
            .map_err(|e| e.to_string())?,
        );
        Ok(())
    }
}

struct Settings {
    conflicts: u8,
}
impl Render for Settings {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let colors = super::colors(window);
        let state = runtime::snapshot();
        let mut panel = div()
            .id("settings")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .p_6()
            .bg(rgb(colors.background))
            .text_color(rgb(colors.ink))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(colors.accent))
                    .child(format!(
                        "{} · {}",
                        label("preview"),
                        env!("CARGO_PKG_VERSION")
                    )),
            )
            .child(div().text_xl().child(label("title")))
            .child(div().text_sm().child(label(if state.recovered {
                "recovered"
            } else {
                "info"
            })));
        for (i, action) in data_logic::config::hotkey::Action::ALL
            .into_iter()
            .enumerate()
        {
            if self.conflicts & (1 << i) != 0 {
                let (combo, field) = action.binding(&state.config.settings.hotkeys);
                panel = panel.child(div().text_color(rgb(colors.accent)).child(format!(
                    "{} · {} · {} · {}",
                    label("conflict"),
                    field,
                    combo.unwrap_or_default(),
                    label("alternatives")
                )));
            }
        }
        for (index, c) in state.config.categories.iter().enumerate() {
            panel = panel.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_3()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(colors.surface))
                    .child(
                        div()
                            .text_color(rgb(colors.accent))
                            .child((index + 1).to_string()),
                    )
                    .child(div().truncate().child(labels::category(c).to_owned())),
            );
        }
        panel
    }
}
