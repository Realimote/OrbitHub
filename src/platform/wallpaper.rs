//! Query the system wallpaper on a background worker. Never capture the desktop.
use crate::monet::{self, engine, Colors};
use std::{
    ffi::OsString,
    fs::File,
    io::{BufReader, Read},
    os::windows::{ffi::OsStringExt, fs::MetadataExt},
    path::{Path, PathBuf},
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::CloseHandle,
        Storage::FileSystem::{
            GetDriveTypeW, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_REPARSE_POINT,
        },
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            RemoteDesktop::ProcessIdToSessionId,
            WindowsProgramming::DRIVE_FIXED,
        },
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
    Some(PathBuf::from(OsString::from_wide(&path[..end])))
}

#[derive(PartialEq, Eq)]
struct Stamp(PathBuf, u64, u64);

fn local_file(path: &Path, limit: u64) -> Option<Stamp> {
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
    if path.components().any(|part| match part {
        std::path::Component::ParentDir => true,
        std::path::Component::Normal(name) => name.to_string_lossy().contains(':'),
        _ => false,
    }) {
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
    let meta = path.metadata().ok()?;
    (meta.is_file() && meta.len() <= limit)
        .then(|| Stamp(path.to_owned(), meta.last_write_time(), meta.len()))
}

// Discover the running engine in this session, including custom install locations.
// Do not run the engine CLI, scan Steam libraries or capture the desktop.
fn engine_config() -> Option<PathBuf> {
    let mut session = 0;
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: initialized outputs, one owned snapshot, closed on every loop exit.
    unsafe {
        ProcessIdToSessionId(std::process::id(), &mut session).ok()?;
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut result = None;
        let mut next = Process32FirstW(snapshot, &mut entry);
        while next.is_ok() {
            let len = entry
                .szExeFile
                .iter()
                .position(|&u| u == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = &entry.szExeFile[..len];
            let mut other = 0;
            if name.len() == "wallpaper32.exe".len()
                && matches!(
                    String::from_utf16_lossy(name).to_ascii_lowercase().as_str(),
                    "wallpaper32.exe" | "wallpaper64.exe"
                )
                && ProcessIdToSessionId(entry.th32ProcessID, &mut other).is_ok()
                && other == session
            {
                if let Some(image) = crate::platform::policy::process_image(entry.th32ProcessID) {
                    result = Some(
                        PathBuf::from(OsString::from_wide(&image)).with_file_name("config.json"),
                    );
                    break;
                }
            }
            next = Process32NextW(snapshot, &mut entry);
        }
        let _ = CloseHandle(snapshot);
        result
    }
}

fn json(stamp: &Stamp) -> Option<serde_json::Value> {
    let mut bytes = Vec::new();
    File::open(&stamp.0)
        .ok()?
        .take(stamp.2)
        .read_to_end(&mut bytes)
        .ok()?;
    serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes)).ok()
}

#[derive(Default)]
pub struct Wallpaper {
    selection: Option<(Stamp, Vec<String>)>,
    stamp: Option<Stamp>,
    pub colors: Option<Colors>,
    pub from_engine: bool,
}

impl Wallpaper {
    fn projects(&mut self) -> Option<Vec<String>> {
        let config = local_file(&engine_config()?, 16 * 1024 * 1024)?;
        if let Some((previous, paths)) = &self.selection {
            if *previous == config {
                return Some(paths.clone());
            }
        }
        let user = std::env::var("USERNAME").unwrap_or_default();
        let paths = engine::projects(&json(&config)?, &user);
        self.selection = Some((config, paths.clone()));
        Some(paths)
    }

    fn load(&mut self, path: &Path) -> bool {
        let Some(stamp) = local_file(path, 32 * 1024 * 1024) else {
            return false;
        };
        if self.stamp.as_ref() == Some(&stamp) {
            return true;
        }
        let Some(colors) = File::open(path)
            .ok()
            .and_then(|f| monet::extract(BufReader::new(f)))
        else {
            return false;
        };
        self.colors = Some(colors);
        self.stamp = Some(stamp);
        true
    }

    fn project(&mut self, selected: &str) -> bool {
        let path = Path::new(selected);
        if engine::image(selected) {
            return self.load(path);
        }
        let Some(dir) = path.parent() else {
            return false;
        };
        let preview = local_file(&dir.join("project.json"), 1024 * 1024)
            .and_then(|meta| json(&meta))
            .and_then(|project| engine::preview(&project));
        if preview.is_some_and(|name| self.load(&dir.join(name))) {
            return true;
        }
        ["preview.jpg", "preview.png", "preview.gif", "preview.webp"]
            .iter()
            .any(|name| self.load(&dir.join(name)))
    }

    pub fn refresh(mut self) -> Self {
        self.from_engine = self
            .projects()
            .is_some_and(|paths| paths.iter().any(|path| self.project(path)));
        if !self.from_engine && !local_wallpaper().is_some_and(|path| self.load(&path)) {
            self.stamp = None;
            self.colors = None;
        }
        self
    }
}
