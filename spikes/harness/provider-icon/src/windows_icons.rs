use crate::Pixels;
use std::collections::VecDeque;
use std::io::{self, Write};
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SHGetFileInfoW, SHFILEINFOW, SHGFI_FLAGS,
    SHGFI_ICON, SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

const WORKER_COUNT: usize = 2;
const ICON_WAIT: Duration = Duration::from_secs(3);

/// Display result rows first, then report each Shell icon as it becomes ready.
/// The console stands in for the future search view during the Windows spike.
pub fn probe(paths: Vec<PathBuf>) -> io::Result<()> {
    if paths.is_empty() {
        println!("Usage: provider-icon.exe <path> [<path> ...]");
        return Ok(());
    }

    let start = Instant::now();
    let mut stdout = io::stdout().lock();
    for index in 0..paths.len() {
        writeln!(stdout, "{:>3}  placeholder", index + 1)?;
    }
    stdout.flush()?;
    load(&paths, |row, status, _| {
        writeln!(
            stdout,
            "{:>3}  {status}  {} ms",
            row + 1,
            start.elapsed().as_millis()
        )?;
        stdout.flush()
    })
}

pub fn load(
    paths: &[PathBuf],
    mut emit: impl FnMut(usize, &'static str, Option<Pixels>) -> io::Result<()>,
) -> io::Result<()> {
    let deadline = Instant::now() + ICON_WAIT;

    let jobs = Arc::new(Mutex::new(
        paths.iter().cloned().enumerate().collect::<VecDeque<_>>(),
    ));
    let (results, receiver) = mpsc::channel();
    for index in 0..WORKER_COUNT.min(paths.len()) {
        let jobs = Arc::clone(&jobs);
        let results = results.clone();
        thread::Builder::new()
            .name(format!("shell-icon-{index}"))
            .spawn(move || {
                // SAFETY: each fresh worker owns its COM apartment.
                let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok();
                loop {
                    // Release the queue lock before calling into the Shell.
                    let job = jobs.lock().ok().and_then(|mut jobs| jobs.pop_front());
                    let Some((row, path)) = job else { break };
                    let status = match &initialized {
                        Ok(()) => extract_icon(&path),
                        Err(_) => ("COM unavailable", None),
                    };
                    if results.send((row, status)).is_err() {
                        break;
                    }
                }
                if initialized.is_ok() {
                    // SAFETY: balances this worker's successful CoInitializeEx.
                    unsafe { CoUninitialize() };
                }
            })?;
    }
    drop(results);

    let mut pending = vec![true; paths.len()];
    for _ in 0..paths.len() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let Ok((row, (status, pixels))) = receiver.recv_timeout(remaining) else {
            break;
        };
        pending[row] = false;
        emit(row, status, pixels)?;
    }
    for (row, pending) in pending.into_iter().enumerate() {
        if pending {
            emit(row, "placeholder retained (icon did not return)", None)?;
        }
    }
    Ok(())
}

fn extract_icon(path: &Path) -> (&'static str, Option<Pixels>) {
    if let Some(icon) = factory_icon(path) {
        return ("IShellItemImageFactory (256 requested)", Some(icon));
    }
    if let Some(icon) = shell_icon(path, FILE_FLAGS_AND_ATTRIBUTES(0), SHGFI_FLAGS(0)) {
        return ("Shell icon", Some(icon));
    }
    let generic = path.file_name().and_then(|name| {
        shell_icon(
            Path::new(name),
            FILE_ATTRIBUTE_NORMAL,
            SHGFI_USEFILEATTRIBUTES,
        )
    });
    if generic.is_some() {
        ("generic file icon", generic)
    } else {
        ("placeholder retained (no icon)", None)
    }
}

/// D-006. Request only an icon, never a document thumbnail.
fn factory_icon(path: &Path) -> Option<Pixels> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.is_empty() || wide.contains(&0) {
        return None;
    }
    wide.push(0);
    // SAFETY: the worker initialized COM, and wide lives through parsing.
    let factory: windows::core::Result<IShellItemImageFactory> =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) };
    let Ok(factory) = factory else { return None };
    // SAFETY: the interface is used only in its owning apartment.
    let Ok(bitmap) = (unsafe { factory.GetImage(SIZE { cx: 256, cy: 256 }, SIIGBF_ICONONLY) })
    else {
        return None;
    };
    if bitmap.is_invalid() {
        return None;
    }
    let pixels = read_bitmap(bitmap);
    // SAFETY: GetImage transfers ownership of a newly allocated HBITMAP.
    let _ = unsafe { DeleteObject(bitmap.into()) };
    pixels
}

fn shell_icon(
    path: &Path,
    attributes: FILE_FLAGS_AND_ATTRIBUTES,
    flags: SHGFI_FLAGS,
) -> Option<Pixels> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    // SHGetFileInfoW takes a NUL-terminated path up to MAX_PATH.
    if wide.is_empty() || wide.len() >= 260 || wide.contains(&0) {
        return None;
    }
    wide.push(0);
    let mut info = SHFILEINFOW::default();
    // SAFETY: initialized COM on this thread, terminated path and writable output.
    let result = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            attributes,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_SMALLICON | flags,
        )
    };
    if info.hIcon.is_invalid() {
        return None;
    }
    let mut icon = ICONINFO::default();
    // SAFETY: valid HICON and writable struct. GetIconInfo creates two
    // independent bitmaps. Delete both, even if conversion fails.
    let pixels = unsafe {
        if result != 0 && GetIconInfo(info.hIcon, &mut icon).is_ok() {
            let pixels = read_bitmap(icon.hbmColor);
            for bitmap in [icon.hbmColor, icon.hbmMask] {
                if !bitmap.is_invalid() {
                    let _ = DeleteObject(bitmap.into());
                }
            }
            pixels
        } else {
            None
        }
    };
    // SAFETY: SHGFI_ICON transfers ownership of the HICON.
    let _ = unsafe { DestroyIcon(info.hIcon) };
    pixels
}

fn read_bitmap(bitmap: HBITMAP) -> Option<Pixels> {
    if bitmap.is_invalid() {
        return None;
    }
    let mut source = BITMAP::default();
    let len = size_of::<BITMAP>() as i32;
    // SAFETY: the worker owns the bitmap and provides a complete BITMAP.
    if unsafe {
        GetObjectW(
            bitmap.into(),
            len,
            Some(std::ptr::from_mut(&mut source).cast()),
        )
    } != len
    {
        return None;
    }
    let (w, h) = (source.bmWidth, source.bmHeight);
    if !(1..=512).contains(&w) || !(1..=512).contains(&h) {
        return None;
    }
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    // SAFETY: 32-bit scanlines are DWORD aligned, buffer holds h complete
    // rows, bitmap is not selected into a DC, DC is owned by this thread.
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let rows = GetDIBits(
            dc,
            bitmap,
            0,
            h as u32,
            Some(bgra.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        if rows != h {
            return None;
        }
    }
    // Legacy Shell bitmaps may have no alpha channel.
    if bgra.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0) {
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
    }
    Some(Pixels {
        width: w as u32,
        height: h as u32,
        bgra,
    })
}
