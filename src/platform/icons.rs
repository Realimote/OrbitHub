//! A bounded queue keeps Shell handlers and website IO off the render thread.
use super::{codec, Key, Pixels};
use crate::{launch, native_launch::ProcessEnv, runtime};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, sync::OnceLock, time::Duration};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
#[path = "shell_icon.rs"]
mod shell_icon;

struct Job {
    key: Key,
    refresh: bool,
    reply: flume::Sender<Option<Pixels>>,
}

fn site(url: &str, refresh: bool) -> Option<Pixels> {
    let dir = runtime::icon_dir()?;
    let path = dir.join(format!("{:x}.ico", Sha256::digest(url.as_bytes())));
    if !refresh {
        return codec::decode(fs::read(path).ok()?);
    }
    if !runtime::snapshot().config.settings.search.favicons {
        return None;
    }
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .proxy(None)
            .https_only(url.starts_with("https://"))
            .max_redirects(3)
            .timeout_global(Some(Duration::from_secs(3)))
            .build(),
    );
    let mut response = agent.get(url).call().ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }
    let data = response
        .body_mut()
        .with_config()
        .limit(8 * 1024 * 1024)
        .read_to_vec()
        .ok()?;
    let pixels = codec::decode(data.clone())?;
    if fs::create_dir_all(dir).is_ok() {
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, data).is_ok() {
            let _ = fs::rename(tmp, path);
        }
    }
    Some(pixels)
}

fn shell(path: &str) -> Option<Pixels> {
    let (value, _) = data_logic::config::expand_known_vars(path, Some(&ProcessEnv));
    let path = launch::literal_path(&value).ok()?;
    if path.starts_with('\\') {
        return None;
    }
    shell_icon::extract_icon(Path::new(&path)).1
}

fn queue(download: bool) -> flume::Sender<Job> {
    let (tx, rx) = flume::bounded::<Job>(64);
    let _ = std::thread::Builder::new()
        .name(
            if download {
                "orbit-favicon"
            } else {
                "orbit-icons"
            }
            .into(),
        )
        .spawn(move || {
            // SAFETY: Shell interfaces are acquired and released on this worker only.
            if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
                return;
            }
            while let Ok(job) = rx.recv() {
                if job.reply.is_disconnected() {
                    continue;
                }
                let pixels = match job.key {
                    Key::Site(url) => site(&url, job.refresh),
                    Key::Shell(path) => shell(&path),
                };
                let _ = job.reply.send(pixels.and_then(Pixels::for_tile));
            }
            unsafe { CoUninitialize() };
        });
    tx
}
pub async fn load(key: Key, refresh: bool) -> Option<Pixels> {
    static REQUESTS: [OnceLock<flume::Sender<Job>>; 2] = [OnceLock::new(), OnceLock::new()];
    let tx = REQUESTS[usize::from(refresh)].get_or_init(|| queue(refresh));
    let (reply, rx) = flume::bounded(1);
    tx.send_async(Job {
        key,
        refresh,
        reply,
    })
    .await
    .ok()?;
    rx.recv_async().await.ok()?
}
