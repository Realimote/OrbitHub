//! Catalog ownership stays on a single STA. Only immutable strings cross to search.
use crate::{launch::literal_path, search::App};
use notify::{RecursiveMode, Watcher};
use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock, RwLock},
    time::Duration,
};
use windows::{
    core::{Interface, HSTRING},
    Win32::{
        Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
        },
        UI::Shell::{
            BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellLinkW,
            SHGetKnownFolderItem, ShellLink, SIGDN, SIGDN_NORMALDISPLAY,
            SIGDN_PARENTRELATIVEPARSING, SLGP_RAWPATH,
        },
    },
};
use winreg::{
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
    RegKey,
};

static INDEX: RwLock<Option<Arc<Vec<App>>>> = RwLock::new(None);
enum Scan {
    Changed,
    Full(Option<flume::Sender<()>>),
}
static REQUESTS: OnceLock<flume::Sender<Scan>> = OnceLock::new();

pub fn snapshot() -> Arc<Vec<App>> {
    INDEX
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}
pub fn refresh() -> bool {
    REQUESTS
        .get()
        .is_some_and(|tx| tx.try_send(Scan::Full(None)).is_ok())
}

pub async fn rescan() -> Option<Arc<Vec<App>>> {
    let (tx, rx) = flume::bounded(1);
    REQUESTS.get()?.try_send(Scan::Full(Some(tx))).ok()?;
    rx.recv_async().await.ok()?;
    Some(snapshot())
}

pub fn start() {
    let (tx, rx) = flume::bounded(16);
    let _ = REQUESTS.set(tx.clone());
    if std::thread::Builder::new()
        .name("orbit-catalog".into())
        .spawn(move || {
            // SAFETY: the entire scan and all COM release calls occur on this dedicated thread.
            if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
                return;
            }
            let roots: Vec<_> = ["APPDATA", "ProgramData"]
                .into_iter()
                .filter_map(env::var_os)
                .map(|p| PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs"))
                .filter(|p| local(p))
                .collect();
            let mut watcher =
                notify::recommended_watcher(move |_: notify::Result<notify::Event>| {
                    let _ = tx.try_send(Scan::Changed);
                })
                .ok();
            if let Some(w) = watcher.as_mut() {
                for path in &roots {
                    let _ = w.watch(path, RecursiveMode::Recursive);
                }
            }
            let mut extra = vec![];
            let mut full = true;
            let mut waiting: Vec<flume::Sender<()>> = Vec::new();
            loop {
                if full {
                    let mut next = app_paths();
                    next.extend(packaged_apps());
                    extra = next;
                }
                let mut entries = vec![];
                for root in &roots {
                    walk(root, &mut entries, 0);
                }
                entries.extend_from_slice(&extra);
                *INDEX.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(entries));
                for reply in waiting.drain(..) {
                    let _ = reply.try_send(());
                }
                let Ok(request) = rx.recv() else { break };
                full = false;
                let mut next = Some(request);
                while let Some(request) = next {
                    if let Scan::Full(reply) = request {
                        full = true;
                        waiting.extend(reply);
                    }
                    next = if full {
                        rx.try_recv().ok()
                    } else {
                        rx.recv_timeout(Duration::from_secs(2)).ok()
                    };
                }
            }
            unsafe { CoUninitialize() };
        })
        .is_err()
    {
        tracing::warn!("catalog worker unavailable");
    }
}

fn local(path: &Path) -> bool {
    matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
        && path.is_absolute()
}

fn walk(dir: &Path, out: &mut Vec<App>, depth: u8) {
    use std::os::windows::fs::MetadataExt;
    if depth > 20 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = path.symlink_metadata() else {
            continue;
        };
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            continue;
        }
        if meta.is_dir() {
            walk(&path, out, depth + 1);
            continue;
        }
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(launch) = path.to_str() else {
            continue;
        };
        if let Ok(resolved) = shortcut(launch) {
            let (resolved, _) = data_logic::config::expand_known_vars(
                &resolved,
                Some(&crate::native_launch::ProcessEnv),
            );
            if resolved.to_ascii_lowercase().ends_with(".exe") && local(Path::new(&resolved)) {
                out.push(App {
                    name: name.into(),
                    launch: launch.into(),
                    resolved,
                    packaged: false,
                });
            }
        }
    }
}

fn shortcut(path: &str) -> windows::core::Result<String> {
    // SAFETY: load link metadata only. Do not call Resolve, invoke a target or show UI.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        file.Load(&HSTRING::from(path), STGM_READ)?;
        let mut target = [0u16; 32768];
        link.GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
        let end = target.iter().position(|c| *c == 0).unwrap_or(target.len());
        Ok(String::from_utf16_lossy(&target[..end]))
    }
}

fn app_paths() -> Vec<App> {
    let mut out = vec![];
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let Ok(keys) = RegKey::predef(hive)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\App Paths")
        else {
            continue;
        };
        for key in keys.enum_keys().flatten() {
            let Ok(raw) = keys
                .open_subkey(&key)
                .and_then(|k| k.get_value::<String, _>(""))
            else {
                continue;
            };
            let Ok(launch) = literal_path(raw.trim_matches('"')) else {
                continue;
            };
            if local(Path::new(&launch))
                && launch.to_ascii_lowercase().ends_with(".exe")
                && Path::new(&launch).is_file()
            {
                out.push(App {
                    name: key.trim_end_matches(".exe").into(),
                    resolved: launch.clone(),
                    launch,
                    packaged: false,
                });
            }
        }
    }
    out
}

fn display(item: &IShellItem, kind: SIGDN) -> Option<String> {
    // SAFETY: Shell allocates the result with the COM task allocator.
    unsafe {
        let name = item.GetDisplayName(kind).ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0.cast()));
        text
    }
}

fn packaged_apps() -> Vec<App> {
    let mut out = Vec::new();
    // SAFETY: enumerate AppsFolder on this STA only. Each Next writes at most one item.
    unsafe {
        let Ok(folder) =
            SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, Default::default(), None)
        else {
            return out;
        };
        let Ok(items): windows::core::Result<IEnumShellItems> =
            folder.BindToHandler(None, &BHID_EnumItems)
        else {
            return out;
        };
        loop {
            let mut batch = [None];
            if items.Next(&mut batch, None).is_err() {
                break;
            }
            let Some(item) = batch[0].take() else { break };
            let Some(launch) = display(&item, SIGDN_PARENTRELATIVEPARSING)
                .filter(|s| s.contains('!') && !s.contains(['\\', '/']))
            else {
                continue;
            };
            if let Some(name) = display(&item, SIGDN_NORMALDISPLAY) {
                out.push(App {
                    name,
                    resolved: launch.clone(),
                    launch,
                    packaged: true,
                });
            }
        }
    }
    out
}
