//! Inline editor. The launcher remains the sole focus owner and the ring origin
//! is measured from the edge opposite the expanding controls.
use super::*;
use crate::{
    arrangement::{shortcut, spring, Drag, Landing, Order, Recovery, Resolution},
    config::{EditError, EditRequest},
    editor::{Action, Change, Focus, RingKey, Tool},
    layout::{EditArea, MAX_PANEL, TOOL_RAIL as RAIL, TOOL_WIDTH},
    ui::settings::Settings,
};
use data_logic::config::Config;
use gpui::{Entity, MouseUpEvent};
use std::sync::Arc;

const WIDTH: f32 = TOOL_WIDTH as f32;
const GAP: f32 = 52.;
const EXIT_TIME: Duration = Duration::from_millis(140);

pub(super) struct Editor {
    pub(super) area: EditArea,
    image: Option<crate::layout::DragImage>,
    image_failed: bool,
    width: u16,
    panel: Entity<Settings>,
    panel_reveal: Option<(Tool, ring::Reveal)>,
    exiting: Option<Instant>,
    focus: Focus,
    category: Option<CategoryId>,
    selection: Option<usize>,
    opened: Instant,
    selected: Instant,
    pub(super) drag: Option<Drag>,
    pub(super) landing: Option<Landing>,
    orbit: ring::Orbit,
    pinned: bool,
    keyboard_pointer: Option<Point<Pixels>>,
    pressed: Option<(FocusHandle, String)>,
    finish_after_save: bool,
    base: Option<Arc<Config>>,
    pub(super) preview: Option<Arc<Config>>,
    saving: bool,
    recovery: Option<Recovery>,
    feedback: Option<(&'static str, Instant)>,
}
impl Editor {
    pub(super) fn can_show_drag_image(&self) -> bool {
        !self.image_failed
            && (self.image.is_some() || self.drag.as_ref().is_some_and(|d| !d.is_click()))
    }

    pub(super) fn exit_progress(&self) -> f32 {
        self.exiting.map_or(0., |start| {
            (start.elapsed().as_secs_f32() / EXIT_TIME.as_secs_f32()).min(1.)
        })
    }

    pub(super) fn cancel_drag(&mut self) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        self.landing = Some(Landing::cancelled(&drag, self.orbit, Instant::now()));
        if self.preview.is_none() {
            self.base = None;
        }
        true
    }

    fn mouse_moved(&mut self, position: Point<Pixels>) -> bool {
        if self.keyboard_pointer == Some(position) {
            return false;
        }
        self.keyboard_pointer = None;
        true
    }

    fn tools(&self) -> &'static [Tool] {
        self.category.map_or(&[], Tool::for_category)
    }
    fn tool(&self) -> Option<Tool> {
        self.selection.and_then(|i| self.tools().get(i).copied())
    }
    fn blocked(&self, cx: &gpui::App) -> bool {
        self.exiting.is_some()
            || self.saving
            || self.recovery.is_some()
            || self.panel.read(cx).locked(cx)
    }
    fn show_group(&mut self, id: CategoryId) {
        if self.category != Some(id) {
            self.category = Some(id);
            self.opened = Instant::now();
            self.selection = None;
        }
        self.focus = Focus::Ring;
    }
    fn select(&mut self, index: usize, cx: &mut Context<RingView>) {
        let Some(&tool) = self.tools().get(index) else {
            return;
        };
        if self.selection != Some(index) || self.focus != Focus::Tools {
            self.pinned = false;
            if self.selection != Some(index) {
                self.selected = Instant::now();
            }
            self.selection = Some(index);
            self.focus = Focus::Tools;
            // Defaults is an action. Leave the outgoing content intact while it fades.
            if tool != Tool::Defaults {
                self.panel.update(cx, |panel, cx| panel.select(tool, cx));
            }
            cx.notify();
        }
    }
}

impl RingView {
    pub fn drag_failed(&mut self, cx: &mut Context<Self>) {
        if let Some(edit) = &mut self.editor {
            edit.image_failed = true;
            edit.image = None;
            cx.notify();
        }
    }

    pub fn drag_image(&self, slot: usize, w: &Window, cx: &mut Context<Self>) -> Div {
        let Some(image) = self
            .editor
            .as_ref()
            .and_then(|e| e.image)
            .filter(|i| i.slot == slot)
        else {
            return div();
        };
        let Some(config) = &self.shown else {
            return div();
        };
        let Some(index) = self.index_at(slot) else {
            return div();
        };
        let content = match self.ring_category {
            None => Capsule::category(
                &config.categories[config.settings.ring_order[index] as usize],
                index,
            ),
            Some(CategoryId::Settings) => Capsule::settings(index, config.settings.hub_first),
            Some(id) => {
                let category = &config.categories[id as usize];
                let Some(item) = category.items.iter().filter(launch::visible).nth(index) else {
                    return div();
                };
                Capsule::item(category, item, index, cx)
            }
        };
        let c = crate::ui::colors(w, cx);
        let material = c.capsule(self.lens_layout.is_some());
        // Even the initial hidden draw must use the pill's canvas, independent
        // of the default viewport Windows assigns before the first WM_SIZE.
        let (width, height) = image.logical_size();
        div()
            .w(px(width))
            .h(px(height))
            .flex()
            .items_center()
            .justify_center()
            .child(
                self.pill(c, content, slot, 1., None)
                    .w(px(image.width))
                    .h(px(image.height))
                    .shadow_xl()
                    .border_color(rgb(material.accent)),
            )
    }

    pub(super) fn sync_drag_image(&mut self, image: Option<crate::layout::DragImage>) {
        if let Some(edit) = &mut self.editor {
            if edit.image != image && !edit.image_failed {
                edit.image = image;
                self.send(Command::DragImage(image));
            }
        }
    }

    pub fn start_editor(
        &mut self,
        area: EditArea,
        conflicts: u8,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let panel = cx.new(|cx| Settings::new(conflicts, self.system_motion, cx));
        self.editor = Some(Editor {
            area,
            image: None,
            image_failed: false,
            width: 0,
            panel,
            panel_reveal: None,
            exiting: None,
            focus: Focus::Ring,
            category: None,
            selection: None,
            opened: Instant::now(),
            selected: Instant::now(),
            drag: None,
            landing: None,
            orbit: ring::Orbit {
                count: 6,
                child: false,
                radius: RADIUS,
            },
            pinned: false,
            keyboard_pointer: None,
            pressed: None,
            finish_after_save: false,
            base: None,
            preview: None,
            saving: false,
            recovery: None,
            feedback: None,
        });
        self.search_transition.advance(false, 1.);
        self.hot = None;
        w.focus(&self.focus);
        cx.notify();
    }

    pub fn refresh_editor(&mut self, conflicts: u8, cx: &mut Context<Self>) {
        if let Some(edit) = &mut self.editor {
            edit.panel.update(cx, |s, cx| s.refresh(conflicts, cx));
            edit.drag = None;
            if edit.preview.is_none() && self.ring_category.is_none() {
                self.hot = runtime::snapshot()
                    .config
                    .settings
                    .ring_order
                    .iter()
                    .position(|id| Some(*id) == edit.category);
            }
            cx.notify();
        }
    }

    pub(super) fn ring_origin(&self) -> f32 {
        self.editor.as_ref().map_or(0., |edit| edit.area.origin())
    }

    pub(super) fn index_at(&self, slot: usize) -> Option<usize> {
        let config = self.shown.as_ref()?;
        match self.ring_category {
            None => (slot < 6).then_some(slot),
            Some(id) => self
                .children
                .index(slot, ring::entries(&config.categories[id as usize]).len()),
        }
    }

    pub(super) fn repositioning(&self) -> bool {
        self.editor
            .as_ref()
            .is_some_and(|e| e.drag.is_some() || e.landing.is_some())
    }

    pub(super) fn wheel_blocked(&self) -> bool {
        self.editor
            .as_ref()
            .is_some_and(|edit| edit.saving || edit.recovery.is_some() || edit.drag.is_some())
    }

    pub(super) fn dragging(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.drag.is_some())
    }

    fn editor_page(&mut self, parent: Option<CategoryId>, cx: &mut Context<Self>) {
        let Some(edit) = &mut self.editor else { return };
        edit.drag = None;
        edit.landing = None;
        edit.pinned = false;
        edit.focus = Focus::Ring;
        edit.category = None;
        edit.selection = None;
        edit.preview = None;
        edit.base = None;
        edit.recovery = None;
        edit.feedback = None;
        self.set_page(
            parent.map_or(Page::Ring, Page::Children),
            "edit",
            self.session,
            0,
            self.system_motion,
        );
        cx.notify();
    }

    fn finish(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(edit) = &self.editor {
            if edit.blocked(cx) {
                self.send(Command::Notice("title", "unsaved"));
                return;
            }
            if self.ring_category.is_some() {
                self.editor_back(w, cx);
                return;
            }
            w.focus(&self.focus);
            self.leave_editor(cx);
        }
    }

    fn leave_editor(&mut self, cx: &mut Context<Self>) {
        if self.motion(runtime::snapshot().config.settings.theme.reduced_motion) {
            let Some(edit) = &mut self.editor else { return };
            edit.focus = Focus::Ring;
            edit.selection = None;
            edit.exiting = Some(Instant::now());
            cx.spawn(async move |view, cx| {
                cx.background_executor().timer(EXIT_TIME).await;
                let _ = view.update(cx, |this, cx| {
                    if this.editor.as_ref().is_some_and(|e| e.exiting.is_some()) {
                        this.editor = None;
                        this.send(Command::EditSize(None));
                        cx.notify();
                    }
                });
            })
            .detach();
        } else {
            self.editor = None;
            self.send(Command::EditSize(None));
        }
        cx.notify();
    }

    fn editor_back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &mut self.editor else { return };
        if edit.saving || edit.recovery.is_some() {
            return;
        }
        if edit.cancel_drag() {
            cx.notify();
            return;
        }
        if edit.panel.read(cx).locked(cx) {
            self.send(Command::Notice("title", "unsaved"));
            return;
        }
        w.focus(&self.focus);
        if self.ring_category.is_some() {
            if edit.preview.is_some() {
                self.save_order(false, cx)
            } else {
                self.editor_page(None, cx)
            }
            return;
        }
        match edit.focus {
            Focus::Panel => {
                edit.focus = Focus::Tools;
            }
            Focus::Tools => {
                edit.selection = None;
                edit.focus = Focus::Ring;
            }
            Focus::Ring => {
                edit.category = None;
                edit.pinned = false;
                self.hot = None;
            }
        }
        cx.notify();
    }

    fn activate_tool(&mut self, activate: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &mut self.editor else { return };
        if edit.blocked(cx) {
            return;
        }
        if edit.tool() == Some(Tool::Defaults) {
            if !activate {
                return;
            }
            let patch = Change {
                base: runtime::snapshot().config.clone(),
                category: CategoryId::Terminal,
                action: Action::AddTerminals,
            };
            edit.saving = true;
            cx.spawn(async move |view, cx| {
                let result = runtime::edit(EditRequest::Change {
                    patch: Arc::new(patch),
                    overwrite: false,
                })
                .await;
                let _ = view.update(cx, |this, cx| {
                    if let Some(e) = &mut this.editor {
                        e.saving = false;
                        e.feedback = Some((
                            if result.is_ok() {
                                "completed"
                            } else {
                                "saveFailedShort"
                            },
                            Instant::now(),
                        ));
                        cx.notify();
                    }
                });
                cx.background_executor()
                    .timer(Duration::from_millis(1800))
                    .await;
                let _ = view.update(cx, |_, cx| cx.notify());
            })
            .detach();
        } else if edit.tool().is_some() {
            edit.focus = Focus::Panel;
            if activate {
                edit.panel.update(cx, |panel, cx| panel.activate(w, cx));
            } else {
                w.focus(&edit.panel.read(cx).focus);
            }
        }
        cx.notify();
    }

    pub(super) fn editor_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let k = &event.keystroke;
        let key = k.key.as_str();
        let Some(edit) = &mut self.editor else { return };
        if edit.exiting.is_some() {
            cx.stop_propagation();
            return;
        }
        if !event.is_held && matches!(key, "enter" | "space") {
            edit.pressed = None;
        }
        if k.modifiers.alt || k.modifiers.platform || k.modifiers.function {
            return;
        }
        let child = self.ring_category.is_some();
        edit.keyboard_pointer = Some(w.mouse_position());
        self.pointer = None;
        if edit.saving {
            if key == "escape"
                && !event.is_held
                && !k.modifiers.modified()
                && edit.recovery.is_none()
                && edit.preview.is_some()
                && edit.focus.finish_on_escape(child, edit.drag.is_some())
            {
                edit.finish_after_save = true;
            }
            return;
        }
        let target = edit
            .focus
            .horizontal(edit.area.left, key, child, event.is_held);
        if edit.focus == Focus::Panel {
            if !k.modifiers.modified() && matches!(key, "enter" | "space") && !event.is_held {
                edit.pressed = w.focused(cx).map(|f| (f, k.key.clone()));
            }
            if !k.modifiers.modified()
                && matches!(key, "left" | "right" | "up" | "down" | "home" | "end")
                && edit.panel.read(cx).navigate(key, w, cx)
            {
                cx.stop_propagation();
                return;
            }
            if let Some(forward) =
                crate::editor::block_step(key, k.modifiers.shift, k.modifiers.control)
            {
                if forward {
                    w.focus_next()
                } else {
                    w.focus_prev()
                }
                cx.stop_propagation();
                return;
            }
            if !event.is_held
                && (key == "escape" || target == Focus::Tools)
                && !k.modifiers.modified()
            {
                self.editor_back(w, cx);
                cx.stop_propagation();
            }
            return;
        }
        cx.stop_propagation();
        let m = k.modifiers;
        if let Some(recovery) = &mut edit.recovery {
            if let Some(action) = recovery.key(key, m.control, m.shift, event.is_held) {
                self.resolve_order(action, cx);
            }
            cx.notify();
            return;
        }
        let Some(command) = crate::editor::ring_key(key, m.control, m.shift, event.is_held) else {
            return;
        };
        if command == RingKey::Plain("escape") {
            if edit.focus.finish_on_escape(child, edit.drag.is_some()) {
                self.finish(w, cx);
            } else {
                self.editor_back(w, cx);
            }
            return;
        }
        if edit.drag.is_some() {
            return;
        }
        let key = match command {
            RingKey::Finish => {
                self.finish(w, cx);
                return;
            }
            RingKey::Move(forward) => {
                if edit.focus != Focus::Ring {
                    return;
                }
                let from = if child {
                    (0..ring::LIMIT).find(|i| self.index_at(*i) == Some(self.children.selected))
                } else {
                    self.hot
                };
                if let Some(i) = from {
                    let to = if forward { i + 1 } else { i.saturating_sub(1) };
                    if self.index_at(to).is_some() {
                        self.reorder(i, to, cx);
                    }
                }
                return;
            }
            RingKey::Plain(key) => key,
        };
        if let Some(slot) = shortcut(key) {
            let Some(index) = self.index_at(slot) else {
                return;
            };
            if self.ring_category.is_some() {
                self.children.selected = index;
            } else if let Some(config) = &self.shown {
                let category = config.settings.ring_order[index];
                if category == CategoryId::Search {
                    self.hot = Some(index);
                    if let Some(edit) = &mut self.editor {
                        edit.show_group(category);
                        edit.select(0, cx);
                    }
                } else {
                    self.editor_page(Some(category), cx)
                }
            }
        } else if self.ring_category.is_some() {
            if matches!(key, "up" | "down") {
                self.advance(key == "down", false)
            }
        } else if edit.focus == Focus::Tools {
            if target == Focus::Ring {
                self.editor_back(w, cx)
            } else if matches!(key, "enter" | "tab") || target == Focus::Panel {
                self.activate_tool(key == "enter", w, cx)
            } else if matches!(key, "up" | "down") {
                if let Some(edit) = &mut self.editor {
                    if let Some(i) = ring::step(edit.selection, edit.tools().len(), key == "down") {
                        edit.select(i, cx)
                    }
                }
            }
        } else if matches!(key, "enter" | "tab") || target == Focus::Tools {
            if let Some(edit) = &mut self.editor {
                if edit.category.is_none() {
                    self.hot = Some(0);
                    edit.show_group(runtime::snapshot().config.settings.ring_order[0]);
                }
                edit.select(0, cx);
            }
        } else if matches!(key, "up" | "down") {
            self.advance(key == "down", false);
            if let (Some(i), Some(edit)) = (self.hot, &mut self.editor) {
                edit.show_group(runtime::snapshot().config.settings.ring_order[i]);
            }
        }
        cx.notify();
    }

    pub(super) fn edit_hover(
        &mut self,
        index: usize,
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) {
        let origin = self.ring_origin();
        let Some(edit) = &mut self.editor else { return };
        if edit.drag.is_some()
            || edit.pinned
            || edit.landing.is_some()
            || edit.focus == Focus::Panel
            || edit.blocked(cx)
            || event.dragging()
            || !edit.mouse_moved(event.position)
        {
            return;
        }
        if self.ring_category.is_none() {
            edit.show_group(runtime::snapshot().config.settings.ring_order[index]);
            edit.selection = None;
        }
        self.hover(
            gpui::point(event.position.x - px(origin), event.position.y),
            Some(index),
            cx,
        );
    }

    pub(super) fn begin_drag(
        &mut self,
        slot: usize,
        center: (f32, f32),
        pos: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let origin = self.ring_origin();
        let Some(index) = self.index_at(slot) else {
            return;
        };
        let Some(config) = self.shown.clone() else {
            return;
        };
        let Some(edit) = &mut self.editor else { return };
        if edit.blocked(cx) {
            self.send(Command::Notice("title", "unsaved"));
            return;
        }
        w.focus(&self.focus);
        edit.selection = None;
        edit.focus = Focus::Ring;
        if self.ring_category.is_none() {
            self.hot = Some(slot);
            edit.show_group(config.settings.ring_order[slot]);
        } else {
            // A real press wins even when there was no intervening mouse move.
            self.children.selected = index;
            self.keyboard_selection = false;
        }
        if edit.preview.is_none() {
            edit.base = Some(config);
        }
        edit.landing = None;
        edit.pinned = false;
        edit.drag = Some(Drag::new(
            slot,
            (f32::from(pos.x) - origin, pos.y.into()),
            center,
            Instant::now(),
        ));
        cx.notify();
    }

    pub(super) fn editor_events(&self, root: Div, cx: &mut Context<Self>) -> Div {
        // GPUI activates buttons on key-up. Enter used to open the panel
        // must not activate its newly focused first button on release.
        root.capture_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, w, _| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                if let Some(edit) = &mut this.editor {
                    let pressed = edit.pressed.take();
                    if edit.focus != Focus::Panel
                        || event.keystroke.modifiers.modified()
                        || !pressed
                            .is_some_and(|(f, key)| key == event.keystroke.key && f.is_focused(w))
                    {
                        w.prevent_default();
                    }
                }
            }
        }))
        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
            let origin = this.ring_origin();
            if let Some(edit) = &mut this.editor {
                if let Some(d) = &mut edit.drag {
                    if event.dragging() {
                        d.move_to((
                            f32::from(event.position.x) - origin,
                            event.position.y.into(),
                        ));
                    } else {
                        edit.cancel_drag();
                    }
                    cx.notify();
                }
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, event: &MouseUpEvent, _, cx| {
                let origin = this.ring_origin();
                if let Some(edit) = &mut this.editor {
                    if edit.drag.is_some()
                        && !edit.area.contains_drop(
                            edit.width,
                            event.position.x.into(),
                            event.position.y.into(),
                        )
                    {
                        edit.cancel_drag();
                        cx.notify();
                        return;
                    }
                    if let Some(mut d) = edit.drag.take() {
                        d.move_to((
                            f32::from(event.position.x) - origin,
                            event.position.y.into(),
                        ));
                        if let Some(category) = edit.category.filter(|&id| {
                            this.ring_category.is_none() && d.opens_children(event.click_count, id)
                        }) {
                            this.editor_page(Some(category), cx);
                            return;
                        }
                        // A single click holds the group while crossing other pills.
                        edit.pinned = this.ring_category.is_none() && d.is_click();
                        edit.landing = Some(Landing::new(&d, edit.orbit, Instant::now()));
                        this.reorder(d.from, d.gap, cx);
                        cx.notify();
                    }
                }
            }),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                if let Some(edit) = &mut this.editor {
                    if edit.cancel_drag() {
                        cx.notify()
                    }
                }
            }),
        )
    }

    pub(super) fn update_drag(
        &mut self,
        orbit: ring::Orbit,
        now: Instant,
        motion: bool,
        w: &mut Window,
    ) {
        let Some(edit) = &mut self.editor else { return };
        edit.orbit = orbit;
        if let Some(landing) = &edit.landing {
            if !motion || landing.finished(now) {
                edit.landing = None;
            } else {
                w.request_animation_frame();
            }
        }
        if let Some(d) = edit.drag.as_mut() {
            // Div mouse moves require a hit. The captured window position
            // also updates beyond the HWND and inside its clipped-out strip.
            let point = w.mouse_position();
            d.move_to((f32::from(point.x) - edit.area.origin(), point.y.into()));
            d.update(orbit, now);
            w.request_animation_frame();
        }
    }

    fn reorder(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let Some(edit) = &mut self.editor else { return };
        if edit.blocked(cx) {
            return;
        }
        if from == to {
            if edit.preview.is_none() {
                edit.base = None;
            }
            return;
        }
        let Some(shown) = self.shown.clone() else {
            return;
        };
        if edit.preview.is_none() {
            edit.base = Some(shown.clone());
        }
        let mut config = (*shown).clone();
        let mut order = Order::read(&config, self.ring_category);
        order.insert(self.children.offset, from, to);
        if order.apply(&mut config).is_err() {
            return;
        }
        edit.preview = Some(Arc::new(config));
        if self.ring_category.is_none() {
            self.hot = Some(to);
            edit.show_group(shown.settings.ring_order[from]);
            self.save_order(false, cx);
        } else if let Some(i) = self.index_at(to) {
            self.children.selected = i;
        }
        cx.notify();
    }

    fn resolve_order(&mut self, action: Resolution, cx: &mut Context<Self>) {
        if !self.editor.as_ref().is_some_and(|edit| {
            !edit.saving && edit.recovery.is_some_and(|r| r.actions.contains(&action))
        }) {
            return;
        }
        match action {
            Resolution::Reload => self.reload_order(cx),
            Resolution::Retry => self.save_order(false, cx),
            Resolution::Overwrite => self.save_order(true, cx),
        }
    }

    fn reload_order(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = &mut self.editor else { return };
        if edit.saving {
            return;
        }
        edit.saving = true;
        cx.spawn(async move |view, cx| {
            let result = runtime::edit(EditRequest::Reload).await;
            let _ = view.update(cx, |this, cx| {
                if let Some(edit) = &mut this.editor {
                    edit.saving = false;
                    if result.is_ok() {
                        this.editor_page(None, cx)
                    } else {
                        this.send(Command::Notice("title", "saveFailed"));
                        cx.notify()
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn save_order(&mut self, overwrite: bool, cx: &mut Context<Self>) {
        let Some(edit) = &mut self.editor else { return };
        let (Some(config), Some(base)) = (&edit.preview, &edit.base) else {
            return;
        };
        if edit.saving {
            return;
        }
        let order = Order::read(config, self.ring_category);
        let patch = Change {
            base: base.clone(),
            category: self.ring_category.unwrap_or(CategoryId::Settings),
            action: Action::Arrange(order),
        };
        edit.saving = true;
        cx.spawn(async move |view, cx| {
            let result = runtime::edit(EditRequest::Change {
                patch: Arc::new(patch),
                overwrite,
            })
            .await;
            let _ = view.update(cx, |this, cx| {
                let Some(edit) = &mut this.editor else { return };
                edit.saving = false;
                let finish = std::mem::take(&mut edit.finish_after_save);
                if let Err(error) = result {
                    edit.recovery = Some(Recovery::new(&error));
                    this.send(Command::Notice(
                        "title",
                        if matches!(error, EditError::Conflict) {
                            "editConflict"
                        } else {
                            "saveFailed"
                        },
                    ));
                } else {
                    edit.base = None;
                    edit.preview = None;
                    edit.recovery = None;
                    if this.ring_category.is_some() {
                        this.editor_page(None, cx)
                    } else if finish {
                        this.leave_editor(cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl RingView {
    pub(super) fn drag_overlay(&self, mut layer: Div, orbit: ring::Orbit, c: Palette) -> Div {
        let gap = self
            .editor
            .as_ref()
            .and_then(|e| e.drag.as_ref())
            .map(|d| d.gap);
        let centers = orbit.centers();
        for (i, &(x, y)) in centers.iter().enumerate().take(orbit.count) {
            let (width, height) = orbit.size(i, 0.);
            if Some(i) == gap {
                layer = layer.child(
                    super::super::orbit::vacancy(c, width, height)
                        .absolute()
                        .left(px(x - width / 2.))
                        .top(px(y - height / 2.))
                        .w(px(width))
                        .h(px(height)),
                );
            }
            layer = layer.child(
                Self::keycap(c, i, if Some(i) == gap { 1. } else { 0. })
                    .absolute()
                    .left(px(x + width / 2. - PILL_PADDING - KEY_WIDTH - 1.))
                    .top(px(y - 10.)),
            );
        }
        layer
    }

    pub(super) fn edit_hub(
        &self,
        mut layer: Div,
        c: Palette,
        glass: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(edit) = &self.editor else {
            return layer;
        };
        if edit.drag.is_some() {
            return layer;
        }
        let child = self.ring_category.is_some();
        if let Some(recovery) = edit.recovery.filter(|_| !edit.saving) {
            for (i, action) in recovery.actions.into_iter().enumerate() {
                let key = match action {
                    Resolution::Reload => "reload",
                    Resolution::Retry => "retrySave",
                    Resolution::Overwrite => "overwrite",
                };
                let active = recovery.selected == Some(i);
                layer = layer.child(
                    self.control(c, active, Control::Tool, glass)
                        .when(active, |d| d.border_2().border_color(rgb(c.accent)))
                        .hover(move |d| d.text_color(rgb(c.accent)))
                        .absolute()
                        .left(px(MID - 68.))
                        .top(px(MID - 39. + i as f32 * 42.))
                        .w(px(136.))
                        .h(px(36.))
                        .justify_center()
                        .text_sm()
                        .text_color(rgb(c.ink))
                        .cursor_pointer()
                        .child(label(key))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.resolve_order(action, cx)
                            }),
                        ),
                );
            }
            return layer;
        }
        let key = if edit.saving {
            "saving"
        } else if child {
            "saveBack"
        } else {
            "finishEdit"
        };
        let exit = edit.exit_progress();
        let width = 128. - 100. * exit * exit;
        let height = 38. - 10. * exit;
        layer.child(
            self.control(c, true, Control::Tool, glass)
                .absolute()
                .left(px(MID - width / 2.))
                .top(px(MID - height / 2.))
                .w(px(width))
                .h(px(height))
                .overflow_hidden()
                .opacity(1. - exit * exit)
                .justify_center()
                .gap_2()
                .text_sm()
                .text_color(rgb(c.ink))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(move |s| s.bg(tint(c.surface, c.accent, 0.12)))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .gap_2()
                        .items_center()
                        .opacity((1. - 2. * exit).max(0.))
                        .child(glyph(if child { 10 } else { 11 }, c.accent))
                        .child(label(key)),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, w, cx| {
                        cx.stop_propagation();
                        this.finish(w, cx)
                    }),
                ),
        )
    }

    pub(super) fn tools(
        &mut self,
        mut root: Div,
        c: Palette,
        glass: bool,
        motion: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(edit) = &mut self.editor else {
            return root;
        };
        let tools = edit.tools();
        let selected = edit.tool().filter(|tool| *tool != Tool::Defaults);
        // Keep the frame and native region until the reverse animation ends.
        let now = Instant::now();
        if let Some(tool) = selected {
            let (shown, reveal) = edit
                .panel_reveal
                .get_or_insert_with(|| (tool, ring::Reveal::new(now)));
            *shown = tool;
            if reveal.closing {
                reveal.reopen(now);
            }
        } else if let Some((_, reveal)) = &mut edit.panel_reveal {
            if !reveal.closing {
                reveal.close(now);
            }
            if !motion || reveal.progress(now) == 0. || edit.drag.is_some() {
                edit.panel_reveal = None;
            }
        }
        let displayed = edit.panel_reveal.as_ref().map(|(tool, _)| *tool);
        let panel_t = edit
            .panel_reveal
            .as_ref()
            .filter(|_| motion)
            .map_or(1., |(_, reveal)| reveal.progress(now));
        if panel_t < 1. || (displayed.is_some() && selected.is_none()) || edit.exiting.is_some() {
            w.request_animation_frame();
        }
        let (preferred, height) = match displayed {
            None => (0u16, 0.),
            Some(Tool::Language | Tool::Engine) => (350, 226.),
            Some(Tool::Startup) => (368, 276.),
            Some(_) => (MAX_PANEL, 454.),
        };
        let width = if tools.is_empty() && displayed.is_none() {
            0
        } else {
            RAIL + preferred
        };
        if edit.width != width && edit.drag.is_none() {
            edit.width = width;
            let _ = self.commands.try_send(Command::EditSize(Some(width)));
        }
        if (tools.is_empty() && displayed.is_none()) || edit.drag.is_some() {
            return root;
        }
        let Some(edit) = &self.editor else {
            return root;
        };
        let panel = edit.panel.clone();
        let left = edit.area.left;
        let focus = edit.focus;
        // Saving or cancelling may remove the focused button or text field.
        // Reattach focus after GPUI has built the replacement panel.
        if focus == Focus::Panel {
            cx.on_next_frame(w, |this, w, cx| {
                if let Some(edit) = &this.editor {
                    let panel = &edit.panel.read(cx).focus;
                    if edit.focus == Focus::Panel
                        && (panel.is_focused(w) || !panel.contains_focused(w, cx))
                    {
                        edit.panel.read(cx).restore_focus(w);
                    }
                }
            });
        }
        let rail_x = edit.area.rail();
        let center = (tools.len() as f32 - 1.) / 2.;
        for (i, &tool) in tools.iter().enumerate() {
            let distance = i as f32 - center;
            let t = if motion {
                let time = (edit.opened.elapsed().as_secs_f32()
                    - (distance.abs() - center.fract()) * 0.048)
                    .max(0.);
                (time / 0.21).min(1.)
            } else {
                1.
            };
            let active = edit.selection == Some(i);
            let lift = if active && motion {
                crate::theme::section_progress(edit.selected.elapsed(), true)
            } else {
                0.
            };
            if t < 1. || (active && motion && lift < 1.) {
                w.request_animation_frame()
            }
            let appear = spring(t);
            let offset = if i % 2 == 0 { 1. } else { -1. } * if left { 1. } else { -1. };
            let x = rail_x + 16. + offset * 8.;
            let y = MID + distance * GAP * appear - 21. - 4. * lift;
            let name = if tool == Tool::Defaults {
                if edit.saving {
                    "saving"
                } else {
                    edit.feedback
                        .filter(|(_, time)| time.elapsed() < Duration::from_millis(1800))
                        .map_or(tool.short_label(), |(key, _)| key)
                }
            } else {
                tool.short_label()
            };
            let light = if active { 1. } else { 0. };
            let body = if glass {
                self.control(c, active, Control::Tool, true)
            } else {
                capsule(c, light)
            };
            root = root.child(
                body.absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(WIDTH))
                    .h(px(42.))
                    .px(px(PILL_PADDING))
                    .gap(px(PILL_GAP))
                    .opacity(t * (1. - edit.exit_progress()))
                    .cursor_pointer()
                    .when(active, |d| {
                        d.border_2().border_color(rgb(if focus == Focus::Panel {
                            c.line
                        } else {
                            c.accent
                        }))
                    })
                    .child(pill_icon(c, glass, light, None, tool.glyph()))
                    .child(div().flex_1().min_w_0().child(caption(
                        label(name),
                        c.ink,
                        true,
                        (active && motion).then(|| edit.selected.elapsed().as_secs_f32()),
                    )))
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        if let Some(edit) = &mut this.editor {
                            if !event.dragging()
                                && edit.focus != Focus::Panel
                                && !edit.blocked(cx)
                                && edit.mouse_moved(event.position)
                            {
                                edit.select(i, cx);
                            }
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            if let Some(edit) = &mut this.editor {
                                if edit.blocked(cx) {
                                    this.send(Command::Notice("title", "unsaved"));
                                    return;
                                }
                                w.focus(&this.focus);
                                let back = edit.focus == Focus::Panel && edit.selection == Some(i);
                                edit.select(i, cx);
                                if !back {
                                    this.activate_tool(true, w, cx)
                                }
                            }
                        }),
                    ),
            );
        }
        if displayed.is_some() {
            let (x, width, compact) = edit.area.panel(preferred);
            let slide = if left != compact { 1. } else { -1. } * 10. * (1. - panel_t).powi(2);
            let opacity = panel_t * panel_t * (3. - 2. * panel_t);
            let back = panel
                .read(cx)
                .back_button(c, cx)
                .gap_1()
                .w(px(128.))
                .text_size(px(12.))
                .child(glyph(10, c.accent))
                .child(label("returnRing"))
                .on_click(cx.listener(|this, _, w, cx| {
                    cx.stop_propagation();
                    if let Some(edit) = &mut this.editor {
                        if edit.blocked(cx) {
                            this.send(Command::Notice("title", "unsaved"));
                            return;
                        }
                        edit.focus = Focus::Ring;
                        edit.selection = None;
                        edit.pinned = false;
                        w.focus(&this.focus);
                        cx.notify();
                    }
                }));
            let frame = if glass {
                crate::ui::glass::panel(c, self.controls.clone())
            } else {
                div()
                    .shadow_lg()
                    .bg(rgb(c.background))
                    .border_1()
                    .border_color(rgb(c.line))
            };
            root = root.child(
                frame
                    .track_focus(&panel.read(cx).focus)
                    .absolute()
                    .left(px(x + slide))
                    .opacity(opacity)
                    .top(px(MID - height / 2.))
                    .w(px(width))
                    .h(px(height))
                    .rounded_xl()
                    .overflow_hidden()
                    .occlude()
                    .border_2()
                    .when(focus == Focus::Panel, |d| d.border_color(rgb(c.accent)))
                    .capture_any_mouse_down(cx.listener(
                        |this, event: &gpui::MouseDownEvent, w, cx| {
                            if event.button != MouseButton::Left {
                                w.prevent_default();
                                return;
                            }
                            if let Some(edit) = &mut this.editor {
                                if edit.focus != Focus::Panel {
                                    edit.focus = Focus::Panel;
                                    w.focus(&edit.panel.read(cx).focus);
                                    cx.notify();
                                }
                            }
                        },
                    ))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                    .flex()
                    .flex_col()
                    .child(div().flex_1().min_h_0().child(panel))
                    .when(compact, |d| {
                        d.child(div().flex_none().flex().justify_center().pb_2().child(back))
                    }),
            );
            if selected.is_none() {
                root = root.child(
                    div()
                        .absolute()
                        .left(px(x + slide))
                        .top(px(MID - height / 2.))
                        .w(px(width))
                        .h(px(height))
                        .occlude(),
                );
            }
        }
        root.when(edit.exiting.is_some(), |d| {
            d.child(div().absolute().inset_0().occlude())
        })
    }
}
