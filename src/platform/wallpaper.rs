//! Query the system wallpaper on a background worker. Never capture the desktop.
use crate::monet::{self, Colors};
use std::{
    ffi::OsString,
    fs::File,
    io::BufReader,
    os::windows::{ffi::OsStringExt, fs::MetadataExt},
    path::PathBuf,
};
use windows::{
    core::PCWSTR,
    Win32::{
        Storage::FileSystem::{
            GetDriveTypeW, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_REPARSE_POINT,
        },
        System::WindowsProgramming::DRIVE_FIXED,
        UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETDESKWALLPAPER},
    },
};

fn local_wallpaper() -> Option<PathBuf> {
    let mut path = [0u16; 260];
    // SAFETY: the buffer holds the advertised number of UTF-16 code units.
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            path.len() as u32,
            Some(path.as_mut_ptr().cast()),
            Default::default(),
        )
        .ok()?;
    }
    let end = path.iter().position(|&u| u == 0)?;
    let path = PathBuf::from(OsString::from_wide(&path[..end]));
    let std::path::Component::Prefix(prefix) = path.components().next()? else {
        return None;
    };
    let std::path::Prefix::Disk(letter) = prefix.kind() else {
        return None;
    };
    let root = [letter as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: root is a NUL-terminated drive root and remains alive during the call.
    if !path.is_absolute() || unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_FIXED {
        return None;
    }
    // Reject junctions and cloud placeholders before opening the image.
    let mut part = PathBuf::new();
    for component in path.components() {
        part.push(component);
        if matches!(component, std::path::Component::Normal(_))
            && part.symlink_metadata().ok()?.file_attributes()
                & (FILE_ATTRIBUTE_OFFLINE.0 | FILE_ATTRIBUTE_REPARSE_POINT.0)
                != 0
        {
            return None;
        }
    }
    Some(path)
}

#[derive(Default)]
pub struct Wallpaper {
    stamp: Option<(PathBuf, u64, u64)>,
    pub colors: Option<Colors>,
}

impl Wallpaper {
    pub fn refresh(mut self) -> Self {
        let Some(path) = local_wallpaper() else {
            return Self::default();
        };
        let Ok(meta) = path.metadata() else {
            return Self::default();
        };
        if !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
            return Self::default();
        }
        let stamp = (path, meta.last_write_time(), meta.len());
        if self.stamp.as_ref() != Some(&stamp) {
            self.colors = File::open(&stamp.0)
                .ok()
                .and_then(|f| monet::extract(BufReader::new(f)));
            self.stamp = Some(stamp);
        }
        self
    }
}
