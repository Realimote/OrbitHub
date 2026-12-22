//! X-013. Local kernel names are scoped to the interactive session.
//! The second process forwards only a fixed action, never arbitrary arguments.
use std::{thread, time::Duration};
use windows::{
    core::{w, HSTRING},
    Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, LPARAM, WPARAM},
        Globalization::GetUserDefaultUILanguage,
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{FindWindowW, MessageBoxW, PostMessageW, MB_ICONERROR},
    },
};
pub struct Instance(HANDLE);
impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: the owned mutex handle is closed exactly once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub fn acquire(settings: bool) -> windows::core::Result<Option<Instance>> {
    // SAFETY: static terminated name, no custom security descriptor.
    let handle = unsafe { CreateMutexW(None, false, w!("Local\\OrbitHub.Instance.1"))? };
    // SAFETY: read on this thread immediately after CreateMutexW.
    let existing = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let guard = Instance(handle);
    if !existing {
        return Ok(Some(guard));
    }
    let class = HSTRING::from(crate::runtime::CLASS);
    // A simultaneous first launch may still be loading its configuration.
    for attempt in 0..=40 {
        // SAFETY: class stays alive. No pointers cross process boundaries.
        match unsafe { FindWindowW(&class, None) } {
            Ok(hwnd) => {
                unsafe {
                    PostMessageW(
                        Some(hwnd),
                        crate::platform::tray::FORWARD,
                        WPARAM(usize::from(settings)),
                        LPARAM(0),
                    )?
                };
                return Ok(None);
            }
            Err(err) if attempt == 40 => return Err(err),
            _ => thread::sleep(Duration::from_millis(50)),
        }
    }
    unreachable!()
}

pub fn system_chinese() -> bool {
    // SAFETY: returns the display LANGID. Primary language occupies the low ten bits.
    (unsafe { GetUserDefaultUILanguage() } & 0x3ff) == 4
}

pub fn show_failure() {
    let body = HSTRING::from(crate::labels::label("startupFailed"));
    // SAFETY: standalone startup notification, no owner or retained pointer.
    unsafe {
        MessageBoxW(None, &body, w!("Orbit Hub"), MB_ICONERROR);
    }
}

/// This runs on the configuration worker only. Never adopt another copy's Run entry.
pub fn autostart(enable: bool) -> std::io::Result<()> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let exe = std::env::current_exe()?;
    let command = format!("\"{}\"", exe.display());
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
    let previous = match key.get_value::<String, _>("OrbitHub") {
        Ok(value) => Some(value),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    if enable {
        if previous.as_deref() != Some(&command) {
            key.set_value("OrbitHub", &command)?;
        }
    } else if previous.as_deref() == Some(&command) {
        key.delete_value("OrbitHub")?;
    }
    Ok(())
}

pub fn system_dark() -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .is_ok_and(|light| light == 0)
}
