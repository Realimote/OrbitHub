//! Hermetic in-memory mocks used by the crate's tests only.
//!
//! No real filesystem, clock, environment or network is touched.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use crate::config::lifecycle::{Clock, FileMeta, FileSystem};
use crate::config::schema::Shell;
use crate::config::validate::{Environment, PathProbe, ShellProbe};

/// In-memory filesystem with deterministic mtimes and an operation log.
#[derive(Debug, Default)]
pub(crate) struct MemFs {
    files: RefCell<BTreeMap<PathBuf, Vec<u8>>>,
    mtimes: RefCell<BTreeMap<PathBuf, u64>>,
    directories: RefCell<BTreeSet<PathBuf>>,
    next_mtime: Cell<u64>,
    ops: RefCell<Vec<String>>,
    /// When true, every read fails with an IO error.
    pub(crate) fail_reads: Cell<bool>,
}

impl MemFs {
    /// A fresh, empty filesystem.
    pub(crate) fn new() -> Self {
        let fs = Self::default();
        fs.next_mtime.set(1_000);
        fs
    }

    /// Insert a file as if it already existed on disk.
    pub(crate) fn put(&self, path: impl Into<PathBuf>, contents: impl Into<Vec<u8>>) {
        let path = path.into();
        let mtime = self.bump_mtime();
        self.files
            .borrow_mut()
            .insert(path.clone(), contents.into());
        self.mtimes.borrow_mut().insert(path, mtime);
    }

    /// Read back a file from the mock.
    pub(crate) fn get(&self, path: impl AsRef<Path>) -> Option<Vec<u8>> {
        self.files.borrow().get(path.as_ref()).cloned()
    }

    /// Every recorded operation, in order.
    pub(crate) fn ops(&self) -> Vec<String> {
        self.ops.borrow().clone()
    }

    /// Recorded operations whose name (before `:`) matches `name`.
    pub(crate) fn ops_named(&self, name: &str) -> Vec<String> {
        self.ops
            .borrow()
            .iter()
            .filter(|op| op.starts_with(&format!("{name}:")))
            .cloned()
            .collect()
    }

    fn bump_mtime(&self) -> u64 {
        let now = self.next_mtime.get();
        self.next_mtime.set(now + 1);
        now
    }

    fn record(&self, op: String) {
        self.ops.borrow_mut().push(op);
    }
}

impl FileSystem for MemFs {
    fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
        self.record(format!("read:{}", path.display()));
        if self.fail_reads.get() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "mock read failure",
            ));
        }
        Ok(self.files.borrow().get(path).cloned())
    }

    fn write(&self, path: &Path, contents: &[u8]) -> io::Result<()> {
        self.record(format!("write:{}", path.display()));
        let mtime = self.bump_mtime();
        self.files
            .borrow_mut()
            .insert(path.to_path_buf(), contents.to_vec());
        self.mtimes.borrow_mut().insert(path.to_path_buf(), mtime);
        Ok(())
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.record(format!("rename:{}->{}", from.display(), to.display()));
        let Some(bytes) = self.files.borrow_mut().remove(from) else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "mock rename source missing",
            ));
        };
        let mtime = self.mtimes.borrow_mut().remove(from).unwrap_or(0);
        self.files.borrow_mut().insert(to.to_path_buf(), bytes);
        self.mtimes.borrow_mut().insert(to.to_path_buf(), mtime);
        Ok(())
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.record(format!("remove:{}", path.display()));
        self.files.borrow_mut().remove(path);
        self.mtimes.borrow_mut().remove(path);
        Ok(())
    }

    fn list_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        self.record(format!("list:{}", path.display()));
        Ok(self
            .files
            .borrow()
            .keys()
            .filter(|candidate| candidate.parent() == Some(path))
            .cloned()
            .collect())
    }

    fn metadata(&self, path: &Path) -> io::Result<Option<FileMeta>> {
        self.record(format!("metadata:{}", path.display()));
        let files = self.files.borrow();
        let Some(bytes) = files.get(path) else {
            return Ok(None);
        };
        let modified_ms = self.mtimes.borrow().get(path).copied().unwrap_or(0);
        Ok(Some(FileMeta {
            size: bytes.len() as u64,
            modified_ms,
        }))
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.record(format!("mkdir:{}", path.display()));
        let mut current = Some(path);
        while let Some(dir) = current {
            if dir.as_os_str().is_empty() {
                break;
            }
            self.directories.borrow_mut().insert(dir.to_path_buf());
            current = dir.parent();
        }
        Ok(())
    }
}

impl PathProbe for MemFs {
    fn exists(&self, path: &str) -> bool {
        let path = Path::new(path);
        self.files.borrow().contains_key(path) || self.directories.borrow().contains(path)
    }
}

/// Deterministic injected clock.
#[derive(Debug)]
pub(crate) struct FakeClock {
    now: Cell<u64>,
}

impl FakeClock {
    pub(crate) fn new(start_ms: u64) -> Self {
        Self {
            now: Cell::new(start_ms),
        }
    }

    pub(crate) fn advance(&self, delta_ms: u64) {
        self.now.set(self.now.get() + delta_ms);
    }
}

impl Clock for FakeClock {
    fn now_millis(&self) -> u64 {
        self.now.get()
    }
}

/// Fixed environment for `%VAR%` expansion.
#[derive(Debug, Default)]
pub(crate) struct FakeEnv {
    vars: Vec<(String, String)>,
}

impl FakeEnv {
    pub(crate) fn new(vars: &[(&str, &str)]) -> Self {
        Self {
            vars: vars
                .iter()
                .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
                .collect(),
        }
    }
}

impl Environment for FakeEnv {
    fn var(&self, name: &str) -> Option<String> {
        self.vars
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
    }
}

/// Fixed shell availability.
#[derive(Debug, Default)]
pub(crate) struct FakeShells {
    available: Vec<Shell>,
}

impl FakeShells {
    pub(crate) fn new(available: &[Shell]) -> Self {
        Self {
            available: available.to_vec(),
        }
    }
}

impl ShellProbe for FakeShells {
    fn is_available(&self, shell: Shell) -> bool {
        self.available.contains(&shell)
    }
}

/// Deterministic UUID generator producing valid UUID-shaped, unique ids.
#[derive(Debug)]
pub(crate) struct SeqUuidGen {
    next: u64,
}

impl SeqUuidGen {
    pub(crate) fn new(start: u64) -> Self {
        Self { next: start }
    }
}

impl crate::config::lifecycle::UuidGenerator for SeqUuidGen {
    fn generate(&mut self) -> String {
        self.next += 1;
        format!(
            "{:08x}-0000-4000-8000-{:012x}",
            self.next & 0xffff_ffff,
            self.next
        )
    }
}
