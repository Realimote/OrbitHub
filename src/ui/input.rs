//! A single-line field with native text and IME input through GPUI.
use crate::text::Line;
use gpui::{
    canvas, div, fill, point, prelude::*, px, rgb, rgba, size, Bounds, ClipboardItem, Context,
    ElementInputHandler, Entity, EntityInputHandler, FocusHandle, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, ShapedLine, TextRun, UTF16Selection, Window,
};
use std::ops::Range;

pub struct Input {
    pub line: Line,
    pub launcher: bool,
    pub focus: FocusHandle,
    layout: Option<(ShapedLine, Point<Pixels>)>,
    scroll: Pixels,
}
impl Input {
    pub fn new(text: &str, cx: &mut gpui::App) -> Entity<Self> {
        cx.new(|cx| Self {
            launcher: false,
            focus: cx.focus_handle().tab_stop(true),
            line: Line {
                text: text.to_owned(),
                anchor: text.len(),
                caret: text.len(),
                mark: None,
            },
            scroll: px(0.),
            layout: None,
        })
    }

    fn index(&self, x: Pixels) -> usize {
        self.layout
            .as_ref()
            .map_or(0, |(line, pos)| line.closest_index_for_x(x - pos.x))
    }

    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if self.line.mark.is_some() {
            cx.stop_propagation();
            return;
        }
        if k.modifiers.alt || k.modifiers.platform {
            return;
        }
        let shift = k.modifiers.shift;
        if (k.modifiers.control && shift)
            || (self.launcher
                && self.line.text.is_empty()
                && matches!(k.key.as_str(), "left" | "right" | "backspace"))
        {
            return;
        }
        let l = &mut self.line;
        match (k.modifiers.control, k.key.as_str()) {
            (true, "a") => {
                l.anchor = 0;
                l.caret = l.text.len();
            }
            (true, "c" | "x") => {
                let r = l.selection();
                if !r.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(l.text[r].to_owned()));
                    if k.key == "x" {
                        l.replace(None, "", false, None);
                    }
                }
            }
            (true, "v") => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    l.replace(None, &text, false, None);
                }
            }
            (false, "home") => l.move_to(0, shift),
            (false, "end") => l.move_to(l.text.len(), shift),
            (false, "left" | "right") => l.step(k.key == "right", shift),
            (false, "backspace" | "delete") => {
                if l.selection().is_empty() {
                    l.step(k.key == "delete", true);
                }
                l.replace(None, "", false, None);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl EntityInputHandler for Input {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let b = self.line.bytes(r);
        *actual = Some(self.line.utf16(b.clone()));
        Some(self.line.text[b].to_owned())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.line.utf16(self.line.selection()),
            reversed: self.line.caret < self.line.anchor,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.line.mark.clone().map(|r| self.line.utf16(r))
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.line.mark = None;
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.line.replace(r, text, false, None);
        cx.notify();
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        s: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.line.replace(r, text, true, s);
        cx.notify();
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        b: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (line, pos) = self.layout.as_ref()?;
        let r = self.line.bytes(r);
        Some(Bounds::from_corners(
            point(pos.x + line.x_for_index(r.start), b.top()),
            point(pos.x + line.x_for_index(r.end), b.bottom()),
        ))
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let i = self.line.text.floor_char_boundary(self.index(p.x));
        Some(self.line.utf16(0..i).end)
    }
}

impl Render for Input {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let glass =
            crate::runtime::glass_enabled(&crate::runtime::snapshot().config.settings.theme);
        let c = super::colors(window, cx).capsule(glass);
        let launcher = self.launcher;
        let entity = cx.entity();
        let focus = self.focus.clone();
        div()
            .h(px(34.))
            .w_full()
            .flex_none()
            .px_2()
            .flex()
            .items_center()
            .bg(if !launcher {
                rgba(0)
            } else if glass {
                rgba((c.surface << 8) | 0x62)
            } else {
                super::orbit::tint(c.surface, c.ink, 0.035)
            })
            .rounded(px(crate::theme::CONTROL_RADIUS))
            .border_1()
            .border_color(if glass { rgba(0xFFFFFF55) } else { rgb(c.line) })
            .track_focus(&focus)
            .border_b_2()
            .focus(move |s| {
                (if glass || !launcher {
                    s
                } else {
                    s.bg(rgb(c.surface))
                })
                .border_color(rgb(c.accent))
            })
            .cursor_text()
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, w, cx| {
                    w.focus(&this.focus);
                    if e.click_count > 1 {
                        this.line.anchor = 0;
                        this.line.caret = this.line.text.len();
                    } else {
                        this.line
                            .move_to(this.index(e.position.x), e.modifiers.shift);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, w, cx| {
                if e.dragging() && this.focus.is_focused(w) {
                    this.line.move_to(this.index(e.position.x), true);
                    cx.notify();
                }
            }))
            .child(
                div().w_full().overflow_hidden().child(
                    canvas(
                        {
                            let field = focus.clone();
                            move |bounds, w, _| {
                                if !launcher && field.is_focused(w) {
                                    let mut target = bounds.dilate(px(10.));
                                    target.origin.y -= px(22.);
                                    target.size.height += px(22.);
                                    w.request_autoscroll(target);
                                }
                            }
                        },
                        move |bounds, _, window, cx| {
                            window.handle_input(
                                &focus,
                                ElementInputHandler::new(bounds, entity.clone()),
                                cx,
                            );
                            let active = focus.is_focused(window);
                            if entity.read(cx).launcher && entity.read(cx).line.text.is_empty() {
                                let placeholder = crate::labels::label("searchTitle");
                                let hint = window.text_system().shape_line(
                                    placeholder.into(),
                                    px(14.),
                                    &[TextRun {
                                        len: placeholder.len(),
                                        font: window.text_style().font(),
                                        color: rgb(c.muted).into(),
                                        background_color: None,
                                        underline: None,
                                        strikethrough: None,
                                    }],
                                    None,
                                );
                                let _ = hint.paint(
                                    bounds.origin + point(px(4.), px(0.)),
                                    bounds.size.height,
                                    window,
                                    cx,
                                );
                            }
                            let input = entity.read(cx);
                            let text = &input.line;
                            let run = TextRun {
                                len: text.text.len(),
                                font: window.text_style().font(),
                                color: rgb(c.ink).into(),
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            };
                            // Hand-edited JSON can contain line breaks. Keep offsets
                            // and the saved string intact while shaping one visual line.
                            let line = window.text_system().shape_line(
                                text.text.replace(['\n', '\r', '\t', '\0'], " ").into(),
                                px(14.),
                                &[run],
                                None,
                            );
                            let x = line.x_for_index(text.caret);
                            let visible = (bounds.size.width - px(2.)).max(px(0.));
                            let scroll = if active {
                                input
                                    .scroll
                                    .min(x)
                                    .max(x - visible)
                                    .min((line.width - visible).max(px(0.)))
                            } else {
                                px(0.)
                            };
                            let origin = bounds.origin - point(scroll, px(0.));
                            if active {
                                let range = text.selection();
                                let rect = |r: Range<usize>, y: Pixels| {
                                    Bounds::from_corners(
                                        point(origin.x + line.x_for_index(r.start), y),
                                        point(origin.x + line.x_for_index(r.end), bounds.bottom()),
                                    )
                                };
                                if !range.is_empty() {
                                    window.paint_quad(fill(
                                        rect(range, bounds.top()),
                                        rgba((c.accent << 8) | 70),
                                    ));
                                }
                                if let Some(mark) = text.mark.clone() {
                                    window.paint_quad(fill(
                                        rect(mark, bounds.bottom() - px(1.)),
                                        rgb(c.accent),
                                    ));
                                }
                                window.paint_quad(fill(
                                    Bounds::new(
                                        origin + point(x, px(0.)),
                                        size(px(1.5), bounds.size.height),
                                    ),
                                    rgb(c.accent),
                                ));
                            }
                            let _ = line.paint(origin, bounds.size.height, window, cx);
                            entity.update(cx, |this, _| {
                                this.layout = Some((line, origin));
                                this.scroll = scroll;
                            });
                        },
                    )
                    .w_full()
                    .h(px(21.)),
                ),
            )
    }
}
