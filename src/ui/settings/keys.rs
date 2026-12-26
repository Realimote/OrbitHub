use super::{card, style, Save, Settings};
use crate::{
    config::EditRequest, editor::Hotkeys, labels::label, theme::Palette, ui::input::Input,
};
use gpui::{div, prelude::*, App, Context, Div, Entity};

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
    game_mode: bool,
    games: Vec<Entity<Input>>,
    picker: Option<gpui::Task<()>>,
}
impl Keys {
    fn open(base: Hotkeys, cx: &mut App) -> Self {
        let bindings = base
            .bindings
            .each_ref()
            .map(|value| Input::new(value.as_deref().unwrap_or_default(), cx));
        Self {
            win: base.win,
            search: base.search,
            game_mode: base.game_mode,
            picker: None,
            games: base.games.iter().map(|path| Input::new(path, cx)).collect(),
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
            game_mode: self.game_mode,
            games: self
                .games
                .iter()
                .filter_map(|input| {
                    let path = input.read(cx).line.text.trim().trim_matches('"');
                    (!path.is_empty()).then(|| path.to_owned())
                })
                .collect(),
        }
    }
    pub fn request(&self, overwrite: bool, cx: &App) -> EditRequest {
        EditRequest::Hotkeys {
            expected: (!overwrite).then(|| Box::new(self.base.clone())),
            value: self.value(cx),
        }
    }
}
impl Settings {
    fn browse_game(&mut self, cx: &mut Context<Self>) {
        let Some(keys) = &mut self.keys else { return };
        if keys.picker.is_some() {
            return;
        }
        keys.picker = Some(cx.spawn(async move |view, cx| {
            let path = crate::runtime::browse_game().await;
            let _ = view.update(cx, |this, cx| {
                let Some(keys) = &mut this.keys else { return };
                keys.picker = None;
                if let Some(path) = path {
                    if !keys
                        .games
                        .iter()
                        .any(|input| input.read(cx).line.text.eq_ignore_ascii_case(&path))
                    {
                        keys.games.push(Input::new(&path, cx));
                    }
                    keys.game_mode = true;
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn keys_page(&self, current: Hotkeys, c: Palette, cx: &mut Context<Self>) -> Div {
        let mut body = card(c, "systemKeys");
        if let Some(keys) = &self.keys {
            for (key, active) in [
                ("tapWin", keys.win),
                ("winSearch", keys.search),
                ("gameMode", keys.game_mode),
            ] {
                body = body.child(self.blocks.toggle(key, active, true, c, cx).on_click(
                    cx.listener(move |this, _, _, cx| {
                        if let Some(k) = &mut this.keys {
                            if key == "tapWin" {
                                k.win = !k.win;
                            } else if key == "winSearch" {
                                k.search = !k.search;
                            } else {
                                k.game_mode = !k.game_mode;
                            }
                        }
                        cx.notify();
                    }),
                ));
            }
            body = body.child(label("gameHelp"));
            for (i, input) in keys.games.iter().enumerate() {
                body = body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(self.blocks.input(input, cx)))
                        .child(
                            self.blocks
                                .button(("removeGame", i), false, c, cx)
                                .child(label("remove"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(keys) = &mut this.keys {
                                        if i < keys.games.len() {
                                            keys.games.remove(i);
                                        }
                                        cx.notify();
                                    }
                                })),
                        ),
                );
            }
            body = body
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            self.blocks
                                .action("browseGame", keys.picker.is_none(), c, cx)
                                .child(label("browseGame"))
                                .on_click(cx.listener(|this, _, _, cx| this.browse_game(cx))),
                        )
                        .child(
                            self.blocks
                                .button("addGame", false, c, cx)
                                .child(label("addGame"))
                                .on_click(cx.listener(|this, _, w, cx| {
                                    if let Some(keys) = &mut this.keys {
                                        let input = Input::new("", cx);
                                        w.focus(&input.read(cx).focus);
                                        keys.games.push(input);
                                        keys.game_mode = true;
                                        cx.notify();
                                    }
                                })),
                        ),
                )
                .child(label("comboHelp"));
            for (key, input) in NAMES.into_iter().zip(&keys.bindings) {
                body = body.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(label(key))
                        .child(self.blocks.input(input, cx))
                        .when(
                            data_logic::config::hotkey::Combo::parse(&input.read(cx).line.text)
                                .is_some_and(|k| k.reserved()),
                            |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .text_color(gpui::rgb(c.accent))
                                        .child(label("reservedCombo")),
                                )
                            },
                        ),
                );
            }
            body.child(
                self.blocks
                    .button("defaultKeys", false, c, cx)
                    .child(label("defaultKeys"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        if let Some(k) = &mut this.keys {
                            let base = k.base.clone();
                            let mut defaults = Hotkeys::read(&Default::default());
                            defaults.games = k.value(cx).games;
                            defaults.game_mode = k.game_mode;
                            w.focus(&this.focus);
                            *k = Keys::open(defaults, cx);
                            k.base = base;
                            cx.notify();
                        }
                    })),
            )
        } else {
            for (key, active) in [
                ("tapWin", current.win),
                ("winSearch", current.search),
                ("gameMode", current.game_mode),
            ] {
                body = body.child(
                    div()
                        .flex()
                        .justify_between()
                        .child(label(key))
                        .child(label(if active { "on" } else { "off" })),
                );
            }
            body = body.child(label("gameHelp"));
            for path in &current.games {
                body = body.child(div().truncate().child(path.clone()));
            }
            for (key, binding) in NAMES.into_iter().zip(&current.bindings) {
                body = body.child(div().flex().justify_between().child(label(key)).child(
                    style::keycap(
                        c,
                        binding.clone().unwrap_or_else(|| label("unbound").into()),
                    ),
                ));
            }
            body.child(
                self.blocks
                    .primary("editKeys", c, cx)
                    .child(label("edit"))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        w.focus(&this.focus);
                        this.keys = Some(Keys::open(current.clone(), cx));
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
                self.blocks
                    .primary("save", c, cx)
                    .child(label("save"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(keys) = &this.keys {
                            this.edit(keys.request(false, cx), cx);
                        }
                    })),
            )
            .child(
                self.blocks
                    .button("cancel", false, c, cx)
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
