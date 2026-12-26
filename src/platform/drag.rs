//! A small input-transparent surface only while the lifted pill overhangs
//! the launcher. GPUI keeps mouse capture on the original editor HWND.
use super::{interop, view::RingView, PlatformError, PlatformResult};
use crate::layout::DragImage;
use gpui::{
    px, size, App, AppContext, AsyncApp, Bounds, Context, Entity, Render, Window, WindowBounds,
    WindowHandle, WindowKind, WindowOptions,
};
use windows::Win32::Foundation::HWND;

struct ImageView {
    source: Entity<RingView>,
    slot: usize,
}

impl Render for ImageView {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        self.source
            .update(cx, |ring, cx| ring.drag_image(self.slot, w, cx))
    }
}

pub(super) struct Surface {
    window: WindowHandle<ImageView>,
    hwnd: HWND,
}

impl Surface {
    fn open(
        cx: &mut App,
        launcher: WindowHandle<RingView>,
        image: DragImage,
    ) -> PlatformResult<Self> {
        let source = launcher
            .entity(cx)
            .map_err(|e| PlatformError::Gpui(e.to_string()))?;
        let (width, height) = image.logical_size();
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                        Default::default(),
                        size(px(width), px(height)),
                    ))),
                    show: false,
                    focus: false,
                    kind: WindowKind::PopUp,
                    window_background: gpui::WindowBackgroundAppearance::Transparent,
                    is_movable: false,
                    is_resizable: false,
                    is_minimizable: false,
                    ..Default::default()
                },
                |w, cx| {
                    w.disable_focus();
                    cx.new(|_| ImageView {
                        source,
                        slot: image.slot,
                    })
                },
            )
            .map_err(|e| PlatformError::Gpui(e.to_string()))?;
        let hwnd = window
            .update(cx, |_, w, _| {
                let result = interop::prepare_drag_image(w);
                if result.is_err() {
                    w.remove_window();
                }
                result
            })
            .map_err(|e| PlatformError::Gpui(e.to_string()))??;
        Ok(Self { window, hwnd })
    }

    fn show(&self, cx: &mut AsyncApp, image: DragImage) -> PlatformResult<()> {
        let monitor = interop::monitor_from_point(image.x, image.y);
        let scale = interop::monitor_scale_factor(monitor)?;
        self.window
            .update(cx, |view, w, _| {
                view.slot = image.slot;
                w.refresh();
            })
            .map_err(|e| PlatformError::Gpui(e.to_string()))?;
        // SetWindowPos synchronously dispatches WM_SIZE / WM_MOVE. GPUI's
        // callbacks need to borrow App to update the logical viewport before
        // centering the pill. Never hold an App borrow across this call.
        interop::position_launcher(self.hwnd, &image.bounds(scale))
    }

    pub fn hide(&self) {
        interop::hide_launcher_window(self.hwnd);
    }

    pub fn close(self, cx: &mut App) {
        self.hide();
        let _ = self.window.update(cx, |_, w, _| w.remove_window());
    }
}

/// Reuse a single surface across edge crossings until the edit session ends.
pub(super) fn show(
    surface: &mut Option<Surface>,
    cx: &mut AsyncApp,
    launcher: WindowHandle<RingView>,
    image: DragImage,
) -> PlatformResult<()> {
    let surface = match surface {
        Some(s) => s,
        None => surface.insert(
            cx.update(|cx| Surface::open(cx, launcher, image))
                .map_err(|e| PlatformError::Gpui(e.to_string()))??,
        ),
    };
    surface.show(cx, image)
}
