//! Dedicated detail page. Text stays local until the user saves.
use super::{card, style, Save, Settings};
use crate::{
    config::EditRequest,
    editor::{Action, Change},
    labels::label,
    theme::Palette,
    ui::{input::Input, orbit::glyph},
};
use data_logic::config::{self, Category, CategoryId, Config, Icon, Item, Shell};
use gpui::{div, prelude::*, App, Context, Div, Entity, Window};
use std::sync::Arc;

pub(super) struct Form {
    base: Arc<Config>,
    category: CategoryId,
    name: Entity<Input>,
    icon: Icon,
    item: Option<Box<Item>>,
    target: Entity<Input>,
    cwd: Entity<Input>,
    args: Vec<Entity<Input>>,
    enabled: bool,
    admin: bool,
    new_window: bool,
    shell: Shell,
    delete: bool,
}

fn optional(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

impl Form {
    pub(super) fn open(
        base: Arc<Config>,
        cat: &Category,
        item: Option<Item>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let mut target = "";
        let mut cwd = None;
        let mut args: &[String] = &[];
        let mut admin = false;
        let mut new_window = false;
        let mut shell = Shell::Powershell;
        let name = if let Some(entry) = &item {
            match entry {
                Item::Folder {
                    path,
                    open_in_new_window,
                    ..
                } => {
                    target = path;
                    new_window = *open_in_new_window;
                }
                Item::Url { url, .. } => target = url,
                Item::App {
                    target: path,
                    aumid,
                    args: values,
                    cwd: dir,
                    run_as_admin,
                    ..
                } => {
                    target = path.as_deref().or(aumid.as_deref()).unwrap_or_default();
                    cwd = dir.as_deref();
                    args = values;
                    admin = *run_as_admin;
                }
                Item::Command {
                    shell: kind,
                    args: values,
                    cwd: dir,
                    run_as_admin,
                    ..
                } => {
                    shell = *kind;
                    cwd = dir.as_deref();
                    args = values;
                    admin = *run_as_admin;
                }
                _ => {}
            }
            entry.name()
        } else {
            cat.name.as_deref()
        };
        let name = Input::new(name.unwrap_or_default(), cx);
        window.focus(&name.read(cx).focus);
        Self {
            base,
            category: cat.id,
            name,
            icon: cat.icon.clone(),
            target: Input::new(target, cx),
            cwd: Input::new(cwd.unwrap_or_default(), cx),
            args: args.iter().map(|v| Input::new(v, cx)).collect(),
            enabled: item.as_ref().is_none_or(Item::enabled),
            admin,
            new_window,
            shell,
            delete: false,
            item: item.map(Box::new),
        }
    }

    pub(super) fn change(&self, cx: &App) -> Change {
        let name = self.name.read(cx).line.text.trim().to_owned();
        let action = if let Some(mut item) = self.item.clone() {
            let target = self.target.read(cx).line.text.trim().to_owned();
            let args = || {
                self.args
                    .iter()
                    .map(|a| a.read(cx).line.text.clone())
                    .collect()
            };
            let directory = || optional(&self.cwd.read(cx).line.text);
            match item.as_mut() {
                Item::Folder {
                    name: n,
                    enabled,
                    path,
                    open_in_new_window,
                    ..
                } => {
                    *n = name;
                    *enabled = self.enabled;
                    *path = target;
                    *open_in_new_window = self.new_window;
                }
                Item::Url {
                    name: n,
                    enabled,
                    url,
                    ..
                } => {
                    *n = name;
                    *enabled = self.enabled;
                    *url = target;
                }
                Item::App {
                    name: n,
                    enabled,
                    target: path,
                    aumid,
                    args: values,
                    cwd,
                    run_as_admin,
                    ..
                } => {
                    *n = name;
                    *enabled = self.enabled;
                    if path.is_none() && aumid.is_some() {
                        *aumid = optional(&target);
                    } else {
                        *path = optional(&target);
                    }
                    *values = args();
                    *cwd = directory();
                    *run_as_admin = self.admin;
                }
                Item::Command {
                    name: n,
                    enabled,
                    shell,
                    args: values,
                    cwd,
                    run_as_admin,
                    ..
                } => {
                    *n = name;
                    *enabled = self.enabled;
                    *shell = self.shell;
                    *values = args();
                    *cwd = directory();
                    *run_as_admin = self.admin;
                }
                _ => {}
            }
            Action::Put(item)
        } else {
            Action::Capsule {
                name: optional(&name),
                icon: self.icon.clone(),
            }
        };
        Change {
            base: self.base.clone(),
            category: self.category,
            action,
        }
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        match self.change(cx).action {
            Action::Put(item) => self.item.as_ref() != Some(&item),
            Action::Capsule { name, icon } => self
                .base
                .categories
                .iter()
                .find(|c| c.id == self.category)
                .is_none_or(|c| c.name != name || c.icon != icon),
            _ => false,
        }
    }

    pub(super) fn conflicts(&self, config: &Config, cx: &App) -> bool {
        !std::ptr::eq(self.base.as_ref(), config) && self.change(cx).conflicts(config)
    }

    pub(super) fn render(
        &self,
        blocks: &style::Blocks,
        c: Palette,
        cx: &mut Context<Settings>,
    ) -> Div {
        let title = if self.item.is_none() {
            "editCapsule"
        } else {
            "editItem"
        };
        let field = |cx: &App, key: &'static str, input: &Entity<Input>| {
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_sm().child(label(key)))
                .child(blocks.input(input, cx))
        };
        let mut body = card(c, title).child(field(
            cx,
            if self.item.is_none() {
                "defaultName"
            } else {
                "itemName"
            },
            &self.name,
        ));
        match self.item.as_deref() {
            None => {
                let mut icons = div().flex().flex_wrap().gap_2();
                for (i, id) in CategoryId::ALL.into_iter().enumerate() {
                    let key = id.default_icon();
                    icons = icons.child(
                        blocks
                            .button(("icon", i), self.icon.name.as_deref() == Some(key), c, cx)
                            .child(glyph(i, c.accent))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(f) = &mut this.form {
                                    f.icon.kind = config::IconKind::Lucide;
                                    f.icon.name = Some(key.into());
                                    f.icon.id = None;
                                }
                                cx.notify();
                            })),
                    );
                }
                body = body.child(label("iconChoice")).child(icons).child(
                    blocks
                        .button("resetCapsule", false, c, cx)
                        .child(label("resetCapsule"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(f) = &mut this.form {
                                f.name = Input::new("", cx);
                                let mut icon = Icon::lucide(f.category.default_icon());
                                icon.unknown = std::mem::take(&mut f.icon.unknown);
                                f.icon = icon;
                            }
                            cx.notify();
                        })),
                );
            }
            Some(Item::Folder { .. }) => {
                body = body
                    .child(field(cx, "folderPath", &self.target))
                    .child(toggle(blocks, "newWindow", self.new_window, c, cx, |f| {
                        f.new_window = !f.new_window
                    }));
            }
            Some(Item::Url { .. }) => body = body.child(field(cx, "webAddress", &self.target)),
            Some(Item::App { target, aumid, .. }) => {
                body = body.child(field(
                    cx,
                    if target.is_none() && aumid.is_some() {
                        "aumid"
                    } else {
                        "appPath"
                    },
                    &self.target,
                ));
            }
            Some(Item::Command { .. }) => {
                let mut shells = div().flex().flex_wrap().gap_2();
                for (key, shell) in [
                    ("cmd", Shell::Cmd),
                    ("powershell", Shell::Powershell),
                    ("pwsh", Shell::Pwsh),
                ] {
                    if shell == Shell::Pwsh
                        && !matches!(
                            self.item.as_deref(),
                            Some(Item::Command {
                                shell: Shell::Pwsh,
                                ..
                            })
                        )
                    {
                        continue;
                    }
                    shells = shells.child(
                        blocks
                            .button(key, self.shell == shell, c, cx)
                            .child(label(key))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(f) = &mut this.form {
                                    f.shell = shell;
                                }
                                cx.notify();
                            })),
                    );
                }
                body = body.child(label("shell")).child(shells);
            }
            _ => {}
        }
        if matches!(
            self.item.as_deref(),
            Some(Item::App { .. } | Item::Command { .. })
        ) {
            body = body
                .child(field(cx, "cwd", &self.cwd))
                .child(label("arguments"));
            for (i, arg) in self.args.iter().enumerate() {
                body = body.child(
                    div()
                        .flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(blocks.input(arg, cx)))
                        .child(
                            blocks
                                .button(("removeArg", i), false, c, cx)
                                .child(label("remove"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(f) = &mut this.form {
                                        if i < f.args.len() {
                                            f.args.remove(i);
                                        }
                                    }
                                    cx.notify();
                                })),
                        ),
                );
            }
            body = body
                .child(
                    blocks
                        .button("addArg", false, c, cx)
                        .child(label("addArg"))
                        .on_click(cx.listener(|this, _, w, cx| {
                            if let Some(f) = &mut this.form {
                                let arg = Input::new("", cx);
                                w.focus(&arg.read(cx).focus);
                                f.args.push(arg);
                            }
                            cx.notify();
                        })),
                )
                .child(toggle(blocks, "admin", self.admin, c, cx, |f| {
                    f.admin = !f.admin
                }));
        }
        if self.item.is_some() {
            body = body
                .child(toggle(blocks, "enabled", self.enabled, c, cx, |f| {
                    f.enabled = !f.enabled
                }))
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui::rgb(c.muted))
                        .child(label("testHint")),
                );
            if matches!(
                self.item.as_deref(),
                Some(Item::App {
                    target: None,
                    aumid: Some(_),
                    ..
                })
            ) {
                body = body.child(
                    div()
                        .text_xs()
                        .text_color(gpui::rgb(c.muted))
                        .child(label("appIdHelp")),
                );
            }
        }
        body
    }
}

fn toggle(
    blocks: &style::Blocks,
    key: &'static str,
    selected: bool,
    c: Palette,
    cx: &mut Context<Settings>,
    flip: fn(&mut Form),
) -> impl IntoElement {
    blocks
        .toggle(key, selected, true, c, cx)
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(f) = &mut this.form {
                flip(f);
            }
            cx.notify();
        }))
}

impl Settings {
    pub(super) fn form_actions(&self, form: &Form, c: Palette, cx: &mut Context<Self>) -> Div {
        let mut row = div().flex().flex_wrap().gap_2().flex_none();
        if matches!(self.save, Save::Pending | Save::Testing) {
            return row;
        }
        if form.delete {
            return row
                .child(
                    self.blocks
                        .primary("confirmDelete", c, cx)
                        .child(label("confirmDelete"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(f) = &this.form {
                                if let Some(id) = f.item.as_deref().and_then(Item::id) {
                                    let patch = Change {
                                        base: f.base.clone(),
                                        category: f.category,
                                        action: Action::Delete(id.to_owned()),
                                    };
                                    this.edit(
                                        EditRequest::Change {
                                            patch: Arc::new(patch),
                                            overwrite: false,
                                        },
                                        cx,
                                    );
                                }
                            }
                        })),
                )
                .child(
                    self.blocks
                        .button("cancelDelete", false, c, cx)
                        .child(label("cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(f) = &mut this.form {
                                f.delete = false;
                            }
                            cx.notify();
                        })),
                );
        }
        row = row
            .child(
                self.blocks
                    .primary("save", c, cx)
                    .child(label("save"))
                    .on_click(cx.listener(|this, _, _, cx| this.submit(false, cx))),
            )
            .child(
                self.blocks
                    .button("check", false, c, cx)
                    .child(label("check"))
                    .on_click(cx.listener(|this, _, _, cx| this.submit(true, cx))),
            )
            .child(
                self.blocks
                    .button("cancel", false, c, cx)
                    .child(label("cancel"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.form = None;
                        this.save = Save::Idle;
                        w.focus(&this.focus);
                        cx.notify();
                    })),
            );
        if form.item.is_some() {
            row = row.child(
                self.blocks
                    .button("testLaunch", false, c, cx)
                    .when(form.admin, |d| d.child(glyph(9, c.accent)))
                    .child(label(if form.admin {
                        "testAdmin"
                    } else {
                        "testLaunch"
                    }))
                    .on_click(cx.listener(|this, _, _, cx| this.test_launch(cx))),
            );
        }
        if let Some(id) = form.item.as_deref().and_then(Item::id) {
            if form
                .base
                .categories
                .iter()
                .any(|cat| cat.items.iter().any(|item| item.id() == Some(id)))
            {
                row = row.child(div().flex_1()).child(
                    self.blocks
                        .button("delete", false, c, cx)
                        .child(label("delete"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(f) = &mut this.form {
                                f.delete = true;
                            }
                            cx.notify();
                        })),
                );
            }
        }
        row
    }

    fn test_launch(&mut self, cx: &mut Context<Self>) {
        if matches!(self.save, Save::Testing | Save::Pending | Save::Conflict(_)) {
            return;
        }
        let Some(form) = &self.form else { return };
        let patch = form.change(cx);
        if let Err(key) = check_fields(&patch) {
            self.save = Save::Feedback(key);
            cx.notify();
            return;
        }
        let Action::Put(item) = patch.action else {
            return;
        };
        // Reopening even the same item creates new input entities. A late
        // launch result belongs only to the form that submitted it.
        let draft = form.name.entity_id();
        self.save = Save::Testing;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let outcome = crate::runtime::launch(crate::launch::Request::Test(item)).await;
            let _ = view.update(cx, |this, cx| {
                if matches!(this.save, Save::Testing)
                    && this
                        .form
                        .as_ref()
                        .is_some_and(|f| f.name.entity_id() == draft)
                {
                    this.save = Save::Feedback(crate::launch::feedback(&outcome));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn submit(&mut self, check: bool, cx: &mut Context<Self>) {
        let Some(f) = &self.form else { return };
        let mut change = f.change(cx);
        if !check && self.picker.is_some() {
            if let Action::Put(item) = change.action {
                change.action = Action::Import(vec![*item]);
            }
        }
        let patch = Arc::new(change);
        if check {
            self.save = Save::Feedback(match check_fields(&patch) {
                Ok(true) => "duplicateTarget",
                Ok(false) => "checkOk",
                Err(key) => key,
            });
            cx.notify();
        } else {
            self.edit(
                EditRequest::Change {
                    patch,
                    overwrite: false,
                },
                cx,
            );
        }
    }
}

fn check_fields(patch: &Change) -> Result<bool, &'static str> {
    let mut candidate = (*patch.base).clone();
    patch
        .apply(&mut candidate, false)
        .map_err(|_| "saveFailed")?;
    let report = config::validate(&candidate, &config::ValidationContext::empty());
    if let Some(error) = report.errors().next() {
        return Err(super::issue_label(error.code));
    }
    Ok(patch.duplicate(&candidate))
}
