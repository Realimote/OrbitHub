use crate::Pixels;
#[path = "../../../../src/platform/shell_icon.rs"]
mod shell_icon;
use shell_icon::extract_icon;
use std::collections::VecDeque;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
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
