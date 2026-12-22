//! Keep native menu tracking, command IDs, labels and check states. Only replace
//! the item painting, and defer to Windows entirely in high contrast mode.
use std::{cell::RefCell, mem::size_of};
use windows::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, SIZE},
    Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUNDSMALL},
    Graphics::Gdi::{
        CreateRoundRectRgn, CreateSolidBrush, DeleteObject, DrawTextW, FillRect, FillRgn, GetDC,
        GetTextExtentPoint32W, ReleaseDC, SetBkMode, SetTextColor, DT_LEFT, DT_NOPREFIX,
        DT_SINGLELINE, DT_VCENTER, HBRUSH, TRANSPARENT,
    },
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_CHECKED, ODS_SELECTED, ODT_MENU},
        WindowsAndMessaging::{
            GetWindowThreadProcessId, SetMenuInfo, SetMenuItemInfoW, SystemParametersInfoW, HMENU,
            MENUINFO, MENUITEMINFOW, MFT_OWNERDRAW, MIIM_FTYPE, MIM_BACKGROUND,
            SPI_GETHIGHCONTRAST, WM_DRAWITEM, WM_MEASUREITEM,
        },
    },
};

struct Paint {
    entries: Vec<(usize, String)>,
    background: HBRUSH,
    selected: HBRUSH,
    ink: COLORREF,
    scale: f32,
    item_size: (u32, u32),
    rounded: bool,
}
thread_local! {
    static ACTIVE: RefCell<Option<Paint>> = const { RefCell::new(None) };
}

impl Drop for Paint {
    fn drop(&mut self) {
        for brush in [self.background, self.selected] {
            if !brush.is_invalid() {
                // SAFETY: owned solid brushes, released after DestroyMenu.
                unsafe {
                    let _ = DeleteObject(brush.into());
                }
            }
        }
    }
}

fn color(rgb: u32) -> COLORREF {
    COLORREF(rgb.swap_bytes() >> 8)
}

pub(super) struct Style;
impl Drop for Style {
    fn drop(&mut self) {
        ACTIVE.with(|slot| slot.take());
    }
}

/// WM_ENTERIDLE supplies the popup window, distinct from the hidden owner.
/// Windows may retain its default frame when DWM rounding is unavailable.
pub(super) fn round_popup(owner: HWND, popup: HWND) {
    if popup.is_invalid() || popup == owner {
        return;
    }
    // SAFETY: only target a popup on this tray thread. No window data is retained.
    unsafe {
        if GetWindowThreadProcessId(popup, None) != GetWindowThreadProcessId(owner, None) {
            return;
        }
    }
    let first = ACTIVE.with(|slot| {
        slot.borrow_mut()
            .as_mut()
            .is_some_and(|p| !std::mem::replace(&mut p.rounded, true))
    });
    if first {
        let pref = DWMWCP_ROUNDSMALL;
        // SAFETY: DWM copies the preference synchronously.
        unsafe {
            let _ = DwmSetWindowAttribute(
                popup,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const pref).cast(),
                size_of_val(&pref) as u32,
            );
        }
    }
}

/// Caller keeps the guard until the native menu has been destroyed.
pub(super) fn apply(
    hwnd: HWND,
    menu: HMENU,
    entries: Vec<(usize, String)>,
    scale: f32,
) -> Option<Style> {
    let [bg, hover, ink] = crate::runtime::tray_colors()?;
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: both handles are live on the owner thread. The system copies
    // menu metadata synchronously. Brushes stay alive in ACTIVE.
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&raw mut contrast).cast()),
            Default::default(),
        )
        .ok()?;
        if contrast.dwFlags.contains(HCF_HIGHCONTRASTON) || ACTIVE.with(|s| s.borrow().is_some()) {
            return None;
        }
        let dc = GetDC(Some(hwnd));
        let mut width = 0;
        let mut height = 0;
        if !dc.is_invalid() {
            for (_, title) in &entries {
                let mut size = SIZE::default();
                if GetTextExtentPoint32W(dc, &title.encode_utf16().collect::<Vec<_>>(), &mut size)
                    .as_bool()
                {
                    width = width.max(size.cx);
                    height = height.max(size.cy);
                }
            }
            ReleaseDC(Some(hwnd), dc);
        }
        let paint = Paint {
            entries,
            background: CreateSolidBrush(color(bg)),
            selected: CreateSolidBrush(color(hover)),
            ink: color(ink),
            scale,
            item_size: crate::layout::tray_item_size(scale, width as u32, height as u32),
            rounded: false,
        };
        if paint.background.is_invalid() || paint.selected.is_invalid() {
            return None;
        }
        let info = MENUINFO {
            cbSize: size_of::<MENUINFO>() as u32,
            fMask: MIM_BACKGROUND,
            hbrBack: paint.background,
            ..Default::default()
        };
        let mut item = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE,
            fType: MFT_OWNERDRAW,
            ..Default::default()
        };
        for (index, (id, _)) in paint.entries.iter().enumerate() {
            if SetMenuItemInfoW(menu, *id as u32, false, &item).is_err() {
                item.fType = Default::default();
                for (id, _) in &paint.entries[..index] {
                    let _ = SetMenuItemInfoW(menu, *id as u32, false, &item);
                }
                return None;
            }
        }
        let _ = SetMenuInfo(menu, &info);
        ACTIVE.with(|s| s.replace(Some(paint)));
    }
    Some(Style)
}

/// SAFETY: only called with the original parameters from the tray WNDPROC.
pub(super) unsafe fn handle(msg: u32, param: LPARAM) -> bool {
    ACTIVE.with(|slot| {
        let active = slot.borrow();
        let Some(p) = active.as_ref() else {
            return false;
        };
        let scaled = |n: f32| (n * p.scale).round() as i32;
        if param.0 == 0 {
            return false;
        }
        // SAFETY: WM_MEASUREITEM/WM_DRAWITEM provide the corresponding struct
        // for this synchronous call. No application pointers cross the boundary.
        unsafe {
            if msg == WM_MEASUREITEM {
                let m = &mut *(param.0 as *mut MEASUREITEMSTRUCT);
                if m.CtlType != ODT_MENU {
                    return false;
                }
                (m.itemWidth, m.itemHeight) = p.item_size;
                return true;
            }
            if msg != WM_DRAWITEM {
                return false;
            }
            let d = &*(param.0 as *const DRAWITEMSTRUCT);
            if d.CtlType != ODT_MENU {
                return false;
            }
            let Some((_, title)) = p.entries.iter().find(|(id, _)| *id == d.itemID as usize) else {
                return false;
            };
            FillRect(d.hDC, &d.rcItem, p.background);
            if d.itemState.0 & ODS_SELECTED.0 != 0 {
                let r = d.rcItem;
                let (x, y, diameter) = (scaled(3.), scaled(1.), scaled(8.));
                let region = CreateRoundRectRgn(
                    r.left + x,
                    r.top + y,
                    r.right - x + 1,
                    r.bottom - y + 1,
                    diameter,
                    diameter,
                );
                if region.is_invalid() {
                    FillRect(d.hDC, &r, p.selected);
                } else {
                    let filled = FillRgn(d.hDC, region, p.selected);
                    let _ = DeleteObject(region.into());
                    if !filled.as_bool() {
                        FillRect(d.hDC, &r, p.selected);
                    }
                }
            }
            let old_color = SetTextColor(d.hDC, p.ink);
            let old_mode = SetBkMode(d.hDC, TRANSPARENT);
            let flags = DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
            let mut rect = d.rcItem;
            if d.itemState.0 & ODS_CHECKED.0 != 0 {
                rect.left += scaled(7.);
                DrawTextW(d.hDC, &mut [0x2713], &mut rect, flags);
            }
            rect.left = d.rcItem.left + scaled(24.);
            DrawTextW(
                d.hDC,
                &mut title.encode_utf16().collect::<Vec<_>>(),
                &mut rect,
                flags,
            );
            SetTextColor(d.hDC, old_color);
            SetBkMode(
                d.hDC,
                windows::Win32::Graphics::Gdi::BACKGROUND_MODE(old_mode as u32),
            );
            true
        }
    })
}
