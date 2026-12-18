//! Session storage. Keep the owner file locked across marker/lock renames.
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::PathBuf;

use platform_logic::session_lock::{LockStore, LockStoreError, SessionIdentity, SessionLock};

pub struct Files {
    root: PathBuf,
    _owner: File,
    boot_ms: u64,
}

impl Files {
    pub fn open(root: PathBuf, boot_ms: u64) -> io::Result<Self> {
        fs::create_dir_all(&root)?;
        let owner = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("owner"))?;
        owner.try_lock()?;
        Ok(Self {
            root,
            _owner: owner,
            boot_ms,
        })
    }

    fn remove(&self, name: &str) -> Result<(), LockStoreError> {
        match fs::remove_file(self.root.join(name)) {
            Err(err) if err.kind() != ErrorKind::NotFound => Err(err.into()),
            _ => Ok(()),
        }
    }

    fn replace(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let tmp = self.root.join("pending");
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(tmp, self.root.join(name))
    }
}

impl LockStore for Files {
    fn read_lock(&mut self) -> Result<Option<SessionLock>, LockStoreError> {
        let bytes = match fs::read(self.root.join("session.lock")) {
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            result => result?,
        };
        let malformed = || LockStoreError::Malformed("invalid session lock".into());
        let mut fields = std::str::from_utf8(&bytes)
            .map_err(|_| malformed())?
            .split_whitespace();
        let mut next = || fields.next().ok_or_else(malformed);
        let pid = next()?.parse().map_err(|_| malformed())?;
        let id = next()?.parse().map_err(|_| malformed())?;
        let mut boot: u64 = next()?.parse().map_err(|_| malformed())?;
        let count = next()?.parse().map_err(|_| malformed())?;
        if fields.next().is_some() {
            return Err(malformed());
        }
        // Wall clock minus Windows uptime is approximate. Absorb tick granularity.
        if boot.abs_diff(self.boot_ms) <= 2000 {
            boot = self.boot_ms;
        }
        Ok(Some(SessionLock::new(
            SessionIdentity::new(pid, id, boot),
            count,
        )))
    }

    fn write_lock(&mut self, lock: &SessionLock) -> Result<(), LockStoreError> {
        let id = lock.identity;
        let line = format!(
            "{} {} {} {}\n",
            id.pid, id.session_id, id.boot_time, lock.consecutive_abnormal_exits
        );
        Ok(self.replace("session.lock", line.as_bytes())?)
    }

    fn remove_lock(&mut self) -> Result<(), LockStoreError> {
        self.remove("session.lock")
    }

    fn clean_exit_marker(&mut self) -> Result<bool, LockStoreError> {
        Ok(self.root.join("clean-exit").try_exists()?)
    }

    fn write_clean_exit_marker(&mut self) -> Result<(), LockStoreError> {
        Ok(self.replace("clean-exit", b"clean\n")?)
    }

    fn remove_clean_exit_marker(&mut self) -> Result<(), LockStoreError> {
        self.remove("clean-exit")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform_logic::session_lock::SessionGuard;

    #[test]
    fn independent_owner_crash_restart_clean_and_malformed_lock(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!(
            "gpui-session-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&root)?;
        let open = |boot| Files::open(root.clone(), boot);
        let id = |boot| SessionIdentity::new(42, 1, boot);
        let (session, _) = SessionGuard::start(open(10000)?, id(10000), false)?;
        assert!(open(10000).is_err());
        drop(session);
        let (mut session, report) = SessionGuard::start(open(10016)?, id(10016), false)?;
        assert!(report.takeover.is_safe_mode());
        assert!(report.had_lock && report.abnormal_exit_detected && !report.clean_exit_found);
        assert_eq!(report.consecutive_abnormal_exits, 1);
        session.enable_takeover();
        assert!(session.is_takeover_enabled());
        session.end_clean()?;
        drop(session);
        assert!(!root.join("session.lock").exists());
        let (session, report) = SessionGuard::start(open(10020)?, id(10020), false)?;
        assert!(report.clean_exit_found && report.takeover.is_enabled());
        assert!(!report.abnormal_exit_detected && !report.had_lock);
        assert_eq!(report.consecutive_abnormal_exits, 0);
        drop(session);
        let (session, report) = SessionGuard::start(open(90000)?, id(90000), false)?;
        assert!(report.takeover.is_enabled());
        drop(session);
        fs::write(root.join("session.lock"), b"bad lock")?;
        assert!(SessionGuard::start(open(90000)?, id(90000), false).is_err());
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
