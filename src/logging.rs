//! Only Orbit Hub events enter the bounded queue. Disk IO and stderr belong
//! to the writer thread, including when the smoke script redirects stderr.
use data_logic::config::LogLevel;
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU8, Ordering},
        mpsc::{self, SyncSender},
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};
use tracing_subscriber::{filter::dynamic_filter_fn, prelude::*};

static LEVEL: AtomicU8 = AtomicU8::new(3);
pub fn level(level: LogLevel) {
    LEVEL.store(
        match level {
            LogLevel::Error => 1,
            LogLevel::Warn => 2,
            LogLevel::Info => 3,
            LogLevel::Debug => 4,
        },
        Ordering::Relaxed,
    );
}
struct Queue(SyncSender<Option<Vec<u8>>>);
impl Write for Queue {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let _ = self.0.try_send(Some(buf.to_vec()));
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub struct Guard {
    sender: SyncSender<Option<Vec<u8>>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.sender.send(None);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub fn start(dir: PathBuf) -> io::Result<Guard> {
    let (sender, rx) = mpsc::sync_channel::<Option<Vec<u8>>>(1024);
    let worker = thread::Builder::new()
        .name("orbit-logs".into())
        .spawn(move || {
            let mut log = Rolling::default();
            let day = || {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
                    / 86400
            };
            let _ = log.rotate(&dir, day(), 0);
            while let Ok(Some(line)) = rx.recv() {
                let _ = io::stderr().write_all(&line);
                if log.append(&dir, day(), &line).is_err() {
                    eprintln!("OrbitHub: local log unavailable");
                }
            }
        })?;
    let guard = Guard {
        sender: sender.clone(),
        worker: Some(worker),
    };
    let layer = tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_writer(move || Queue(sender.clone()))
        .with_filter(dynamic_filter_fn(|m, _| {
            m.target().starts_with("OrbitHub::")
                && *m.level()
                    <= match LEVEL.load(Ordering::Relaxed) {
                        1 => tracing::Level::ERROR,
                        2 => tracing::Level::WARN,
                        3 => tracing::Level::INFO,
                        _ => tracing::Level::DEBUG,
                    }
        }));
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(layer))
        .map_err(io::Error::other)?;
    Ok(guard)
}

const SEGMENT: u64 = 1_000_000;
const LIMIT: u64 = 10 * SEGMENT;
#[derive(Default)]
struct Rolling {
    day: u64,
    size: u64,
    total: u64,
    file: Option<fs::File>,
}
fn segment(path: &Path) -> Option<(u64, u64)> {
    let (day, n) = path
        .file_name()?
        .to_str()?
        .strip_prefix("orbit-")?
        .strip_suffix(".log")?
        .split_once('-')?;
    Some((day.parse().ok()?, n.parse().ok()?))
}
impl Rolling {
    fn rotate(&mut self, dir: &Path, day: u64, incoming: u64) -> io::Result<()> {
        self.file = None;
        fs::create_dir_all(dir)?;
        let mut files = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if let Some(key) = segment(&path) {
                if entry.file_type()?.is_file() {
                    files.push((key, path, entry.metadata()?.len()));
                }
            }
        }
        files.sort_by_key(|f| f.0);
        self.total = files.iter().map(|f| f.2).sum();
        let mut index = 0;
        self.size = 0;
        for ((date, n), path, size) in files {
            if day.saturating_sub(date) >= 7 || self.total + incoming > LIMIT {
                fs::remove_file(path)?;
                self.total -= size;
            } else if date == day {
                (index, self.size) = if size + incoming <= SEGMENT {
                    (n, size)
                } else {
                    (n.saturating_add(1), 0)
                };
            }
        }
        let path = dir.join(format!("orbit-{day}-{index}.log"));
        if path.is_symlink() {
            return Err(io::Error::other("invalid log path"));
        }
        self.file = Some(OpenOptions::new().create(true).append(true).open(path)?);
        self.day = day;
        Ok(())
    }
    fn append(&mut self, dir: &Path, day: u64, line: &[u8]) -> io::Result<()> {
        let len = line.len() as u64;
        if len > SEGMENT {
            return Ok(());
        }
        if self.file.is_none()
            || self.day != day
            || self.size + len > SEGMENT
            || self.total + len > LIMIT
        {
            self.rotate(dir, day, len)?;
        }
        if let Some(file) = &mut self.file {
            file.write_all(line)?;
            self.size += len;
            self.total += len;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_filters_dependencies_and_tracks_level_changes() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let guard = start(dir.path().to_owned())?;
        let emit = |value: u8| tracing::info!("sample={value}");
        emit(1);
        level(LogLevel::Warn);
        emit(2);
        tracing::warn!(target:"dependency","private");
        level(LogLevel::Info);
        emit(3);
        drop(guard);
        let path = fs::read_dir(dir.path())?.next().unwrap()?.path();
        let text = fs::read_to_string(path)?;
        assert!(text.contains("sample=1") && text.contains("sample=3"));
        assert!(!text.contains("private") && !text.contains("sample=2"));
        Ok(())
    }

    #[test]
    fn rolls_by_age_and_total_size_without_touching_other_files() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path();
        let mut log = Rolling::default();
        fs::write(path.join("other.log"), "keep")?;
        log.append(path, 1, b"old")?;
        log.append(path, 7, b"recent")?;
        assert!(path.join("orbit-1-0.log").exists());
        log.append(path, 8, b"new")?;
        assert!(!path.join("orbit-1-0.log").exists());
        assert!(path.join("orbit-7-0.log").exists());
        for _ in 0..11 {
            log.append(path, 8, &vec![1; SEGMENT as usize])?;
        }
        assert_eq!(log.total, LIMIT);
        assert_eq!(fs::read_dir(path)?.count(), 11);
        assert_eq!(fs::read(path.join("other.log"))?, b"keep");
        Ok(())
    }
}
