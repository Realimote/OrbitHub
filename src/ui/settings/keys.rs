use super::{button, card, Save, Settings};
use crate::{
    config::EditRequest, editor::Hotkeys, labels::label, theme::Palette, ui::input::Input,
};
use gpui::{div, prelude::*, App, Context, Div, Entity, Window};

pub(super) const NAMES: [&str; 4] = [
    "mainBinding",
    "searchBinding",
    "settingsBinding",
    "pauseBinding",
];
pub(super) struct Keys {
    pub base: Hotkeys,
    bindings: [Entity<Input>; 4],
    win: bool,
    search: bool,
}
impl Keys {
    fn open(base: Hotkeys, w: &mut Window, cx: &mut App) -> Self {
        let bindings = base
            .bindings
            .each_ref()
            .map(|value| Input::new(value.as_deref().unwrap_or_default(), cx));
        w.focus(&bindings[0].read(cx).focus);
        Self {
            win: base.win,
            search: base.search,
            base,
            bindings,
        }
    }
    pub fn value(&self, cx: &App) -> Hotkeys {
        let bindings = self.bindings.each_ref().map(|i| {
            let v = i.read(cx).line.text.trim();
            (!v.is_empty()).then(|| v.to_owned())
        });
        Hotkeys {
            bindings,
            win: self.win,
            search: self.search,
        }
    }
    pub fn request(&self, overwrite: bool, cx: &App) -> EditRequest {
        EditRequest::Hotkeys {
            expected: (!overwrite).then(|| self.base.clone()),
            value: self.value(cx),
        }
    }
}
impl Settings {
    pub(super) fn keys_page(&self, current: Hotkeys, c: Palette, cx: &mut Context<Self>) -> Div {
        let mut body = card(c, "systemKeys");
        if let Some(keys) = &self.keys {
            for (key, active) in [("tapWin", keys.win), ("winSearch", keys.search)] {
                body = body.child(
                    button(key, active, c)
                        .justify_between()
                        .child(label(key))
                        .child(label(if active { "on" } else { "off" }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(k) = &mut this.keys {
                                if key == "tapWin" {
                                    k.win = !k.win;
                                } else {
                                    k.search = !k.search;
                                }
                            }
                            cx.notify();
                        })),
                );
            }
            body = body.child(label("comboHelp"));
            for (key, input) in NAMES.into_iter().zip(&keys.bindings) {
                body = body.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(label(key))
                        .child(input.clone()),
                );
            }
            body.child(
                button("defaultKeys", false, c)
                    .child(label("defaultKeys"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        if let Some(k) = &mut this.keys {
                            let base = k.base.clone();
                            *k = Keys::open(Hotkeys::read(&Default::default()), w, cx);
                            k.base = base;
                            cx.notify();
                        }
                    })),
            )
        } else {
            for (key, active) in [("tapWin", current.win), ("winSearch", current.search)] {
                body = body.child(
                    div()
                        .flex()
                        .justify_between()
                        .child(label(key))
                        .child(label(if active { "on" } else { "off" })),
                );
            }
            for (key, binding) in NAMES.into_iter().zip(&current.bindings) {
                body = body.child(
                    div()
                        .flex()
                        .justify_between()
                        .child(label(key))
                        .child(binding.clone().unwrap_or_else(|| label("unbound").into())),
                );
            }
            body.child(
                button("editKeys", true, c)
                    .child(label("edit"))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.keys = Some(Keys::open(current.clone(), w, cx));
                        this.save = Save::Idle;
                        cx.notify();
                    })),
            )
        }
    }
    pub(super) fn key_actions(&self, c: Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .gap_2()
            .child(
                button("save", true, c)
                    .child(label("save"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(keys) = &this.keys {
                            this.edit(keys.request(false, cx), cx);
                        }
                    })),
            )
            .child(
                button("cancel", false, c)
                    .child(label("cancel"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.keys = None;
                        this.save = Save::Idle;
                        w.focus(&this.focus);
                        cx.notify();
                    })),
            )
    }
}
