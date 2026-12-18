//! session.lock / clean-exit / safe-mode decision logic (pure logic).
//!
//! Phase 1a target: decide whether Win takeover is enabled this session given
//! the lock file state, boot/session identity, and clean-exit marker, per
//! DECISIONS crash-safety rules and docs/SECURITY.md. File IO is behind a trait
//! so tests run hermetically on Linux (no real filesystem side effects).
//!
//! # Algorithm
//!
//! At startup ([`SessionGuard::start`]):
//!
//! 1. Read `session.lock` and the clean-exit marker through [`LockStore`].
//! 2. No lock → clean start. A leftover clean-exit marker (crash between writing
//!    the marker and deleting the lock) is removed; a fresh lock is written.
//! 3. Lock + clean-exit marker → the previous shutdown was graceful. Both
//!    artifacts are cleared and a fresh lock is written.
//! 4. Lock without marker from the same boot and session → the previous process
//!    exited abnormally. The consecutive-abnormal-exit counter is incremented
//!    (saturating) and persisted in the new lock; takeover starts in
//!    [`TakeoverState::SafeMode`] and is only re-enabled manually. Two or more
//!    consecutive abnormal exits report [`SafeModeReason::RepeatedAbnormalExit`]
//!    and stay disabled until the user re-enables takeover.
//! 5. Lock without marker from another boot or session → stale lock, ignored and
//!    replaced.
//! 6. Esc held during startup → takeover starts disabled for this session
//!    ([`SafeModeReason::EscHeld`]) even when the start is otherwise clean. A
//!    detected abnormal exit takes priority in the reported reason.
//!
//! On a graceful shutdown ([`SessionGuard::end_clean`]) the clean-exit marker is
//! written **before** the lock is deleted, so a crash in between still counts as
//! a clean exit on the next start. Any store failure aborts the shutdown step
//! with a typed [`SessionLockError`]; the caller must fail closed (do not
//! install the hook) when startup fails.
//!
//! # Assumptions (docs do not pin these down)
//!
//! - The consecutive-abnormal-exit counter is persisted as an extra field of
//!   `session.lock`. The docs only name PID + sessionId + bootTime; the counter
//!   is internal bookkeeping needed to implement "two consecutive abnormal
//!   exits" (docs/ARCHITECTURE.md §4.1 rule 8).
//! - "Two consecutive abnormal exits stay disabled until manually enabled"
//!   applies within the current session: safe mode is never lifted by
//!   self-heal/resume, only by [`SessionGuard::enable_takeover`]. A real clean
//!   exit deletes the lock, which resets the counter for the next start.
//! - The abnormal-exit decision compares `session_id` + `boot_time` only; the
//!   PID may legitimately be reused, so it is not part of the comparison.

use std::fmt;

/// Identity of the running OS session, recorded in `session.lock`.
///
/// Per DECISIONS T-003 the lock records PID + sessionId + bootTime. Only
/// `session_id` and `boot_time` identify the session; the PID is informational.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionIdentity {
    /// Process id of the process that wrote the lock.
    pub pid: u32,
    /// Windows terminal-services session id (`ProcessIdToSessionId`).
    pub session_id: u32,
    /// Opaque boot identity (e.g. boot time); equal values mean the same boot.
    pub boot_time: u64,
}

impl SessionIdentity {
    /// Build a session identity.
    #[must_use]
    pub const fn new(pid: u32, session_id: u32, boot_time: u64) -> Self {
        Self {
            pid,
            session_id,
            boot_time,
        }
    }

    /// Whether both identities refer to the same boot and session.
    #[must_use]
    pub const fn same_session(&self, other: &Self) -> bool {
        self.session_id == other.session_id && self.boot_time == other.boot_time
    }
}

/// Contents of `session.lock` as written by the process that created it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionLock {
    /// The session that wrote the lock.
    pub identity: SessionIdentity,
    /// Consecutive abnormal exits observed up to and including that session.
    pub consecutive_abnormal_exits: u8,
}

impl SessionLock {
    /// Build a lock record.
    #[must_use]
    pub const fn new(identity: SessionIdentity, consecutive_abnormal_exits: u8) -> Self {
        Self {
            identity,
            consecutive_abnormal_exits,
        }
    }

    /// A lock record for a session with no observed abnormal exits.
    #[must_use]
    pub const fn fresh(identity: SessionIdentity) -> Self {
        Self::new(identity, 0)
    }
}

/// Why the lock store failed to read or write.
#[derive(Debug, thiserror::Error)]
pub enum LockStoreError {
    /// The real file-based implementation maps OS errors here.
    #[error("session lock store I/O failed: {0}")]
    Io(#[from] std::io::Error),
    /// The persisted data is unreadable or truncated.
    #[error("session lock store data is malformed: {0}")]
    Malformed(String),
}

/// Artifact touched during a session-lock operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LockOperation {
    /// Read `session.lock`.
    ReadLock,
    /// Write `session.lock`.
    WriteLock,
    /// Delete `session.lock`.
    RemoveLock,
    /// Read the clean-exit marker.
    ReadCleanExitMarker,
    /// Write the clean-exit marker.
    WriteCleanExitMarker,
    /// Delete the clean-exit marker.
    RemoveCleanExitMarker,
}

impl LockOperation {
    const fn as_str(self) -> &'static str {
        match self {
            Self::ReadLock => "read session.lock",
            Self::WriteLock => "write session.lock",
            Self::RemoveLock => "remove session.lock",
            Self::ReadCleanExitMarker => "read the clean-exit marker",
            Self::WriteCleanExitMarker => "write the clean-exit marker",
            Self::RemoveCleanExitMarker => "remove the clean-exit marker",
        }
    }
}

impl fmt::Display for LockOperation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A failed session-lock store operation, with enough context to log it.
#[derive(Debug, thiserror::Error)]
#[error("session lock: failed to {operation}: {source}")]
pub struct SessionLockError {
    /// Which artifact operation failed.
    pub operation: LockOperation,
    /// Underlying store failure.
    #[source]
    pub source: LockStoreError,
}

impl SessionLockError {
    fn new(operation: LockOperation, source: LockStoreError) -> Self {
        Self { operation, source }
    }
}

/// Persistence boundary for the session lock and clean-exit marker.
///
/// The application stores these files per interactive session in `src/session.rs`.
/// Tests use an in-memory implementation.
pub trait LockStore {
    /// Read the previous `session.lock`, if one exists.
    ///
    /// # Errors
    ///
    /// Returns [`LockStoreError`] if the lock cannot be read or parsed.
    fn read_lock(&mut self) -> Result<Option<SessionLock>, LockStoreError>;

    /// Overwrite `session.lock` with this session's record.
    ///
    /// # Errors
    ///
    /// Returns [`LockStoreError`] if the lock cannot be written.
    fn write_lock(&mut self, lock: &SessionLock) -> Result<(), LockStoreError>;

    /// Delete `session.lock`. Missing files are not an error.
    ///
    /// # Errors
    ///
    /// Returns [`LockStoreError`] if the lock exists but cannot be deleted.
    fn remove_lock(&mut self) -> Result<(), LockStoreError>;

    /// Whether the clean-exit marker exists.
    ///
    /// # Errors
    ///
    /// Returns [`LockStoreError`] if the marker cannot be inspected.
    fn clean_exit_marker(&mut self) -> Result<bool, LockStoreError>;

    /// Write the clean-exit marker.
    ///
    /// # Errors
    ///
    /// Returns [`LockStoreError`] if the marker cannot be written.
    fn write_clean_exit_marker(&mut self) -> Result<(), LockStoreError>;

    /// Delete the clean-exit marker. A missing marker is not an error.
    ///
    /// # Errors
    ///
    /// Returns [`LockStoreError`] if the marker exists but cannot be deleted.
    fn remove_clean_exit_marker(&mut self) -> Result<(), LockStoreError>;
}

/// Why Win takeover starts disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SafeModeReason {
    /// The previous process exited without writing the clean-exit marker.
    AbnormalExit {
        /// Consecutive abnormal exits, including the one just detected.
        consecutive_abnormal_exits: u8,
    },
    /// Two or more consecutive abnormal exits; takeover stays disabled until the
    /// user re-enables it.
    RepeatedAbnormalExit {
        /// Consecutive abnormal exits, including the one just detected.
        consecutive_abnormal_exits: u8,
    },
    /// Esc was held during startup; the user skipped takeover for this session.
    EscHeld,
}

impl SafeModeReason {
    /// The consecutive-abnormal-exit count behind this reason, if any.
    #[must_use]
    pub const fn consecutive_abnormal_exits(self) -> Option<u8> {
        match self {
            Self::AbnormalExit {
                consecutive_abnormal_exits,
            }
            | Self::RepeatedAbnormalExit {
                consecutive_abnormal_exits,
            } => Some(consecutive_abnormal_exits),
            Self::EscHeld => None,
        }
    }
}

/// Runtime Win-takeover state for this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum TakeoverState {
    /// The hook may be installed.
    #[default]
    Enabled,
    /// The user paused takeover from the tray/hotkey; not a safety fallback.
    Paused,
    /// Win takeover is disabled after an abnormality or an Esc skip. Only a
    /// manual [`SessionGuard::enable_takeover`] lifts this state.
    SafeMode(SafeModeReason),
}

impl TakeoverState {
    /// Whether takeover is currently allowed.
    #[must_use]
    pub const fn is_enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }

    /// Whether this is the automatic safety fallback (as opposed to a pause).
    #[must_use]
    pub const fn is_safe_mode(self) -> bool {
        matches!(self, Self::SafeMode(_))
    }
}

/// What happened during [`SessionGuard::start`], for logging and the tray toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartupReport {
    /// Takeover state decided for this session.
    pub takeover: TakeoverState,
    /// A `session.lock` from a previous process existed.
    pub had_lock: bool,
    /// The clean-exit marker was present.
    pub clean_exit_found: bool,
    /// The previous process exited abnormally (same boot and session, no marker).
    pub abnormal_exit_detected: bool,
    /// Consecutive abnormal exits including the one just detected (0 when none).
    pub consecutive_abnormal_exits: u8,
    /// Esc was held during startup.
    pub esc_held: bool,
}

/// Owns this session's lock and the Win-takeover state derived from it.
///
/// Dropping the guard without calling [`SessionGuard::end_clean`] intentionally
/// leaves `session.lock` behind: that is exactly how the next start detects a
/// crash.
#[derive(Debug)]
pub struct SessionGuard<S: LockStore> {
    store: S,
    identity: SessionIdentity,
    takeover: TakeoverState,
    consecutive_abnormal_exits: u8,
    ended_cleanly: bool,
}

impl<S: LockStore> SessionGuard<S> {
    /// Perform the startup lock protocol and return the guard plus a report.
    ///
    /// `esc_held` must be `true` when the user held Esc during startup (skip
    /// takeover this session).
    ///
    /// # Errors
    ///
    /// Returns [`SessionLockError`] when any store operation fails. The caller
    /// must treat that as "takeover disabled" (fail closed) and log the error.
    pub fn start(
        mut store: S,
        identity: SessionIdentity,
        esc_held: bool,
    ) -> Result<(Self, StartupReport), SessionLockError> {
        let previous = store
            .read_lock()
            .map_err(|source| SessionLockError::new(LockOperation::ReadLock, source))?;
        let clean_exit_found = store
            .clean_exit_marker()
            .map_err(|source| SessionLockError::new(LockOperation::ReadCleanExitMarker, source))?;

        let mut abnormal_exit_detected = false;
        let mut consecutive_abnormal_exits = 0u8;

        match previous {
            None => {
                // Leftover marker without a lock: clean up, then start fresh.
                if clean_exit_found {
                    store.remove_clean_exit_marker().map_err(|source| {
                        SessionLockError::new(LockOperation::RemoveCleanExitMarker, source)
                    })?;
                }
            }
            Some(lock) => {
                if clean_exit_found {
                    // Graceful shutdown that did not finish deleting the lock.
                    store.remove_lock().map_err(|source| {
                        SessionLockError::new(LockOperation::RemoveLock, source)
                    })?;
                    store.remove_clean_exit_marker().map_err(|source| {
                        SessionLockError::new(LockOperation::RemoveCleanExitMarker, source)
                    })?;
                } else if lock.identity.same_session(&identity) {
                    // Same boot and session without a clean exit: abnormal exit.
                    abnormal_exit_detected = true;
                    consecutive_abnormal_exits = lock.consecutive_abnormal_exits.saturating_add(1);
                } else {
                    // Stale lock from a previous boot or session: replace it.
                    store.remove_lock().map_err(|source| {
                        SessionLockError::new(LockOperation::RemoveLock, source)
                    })?;
                }
            }
        }

        let new_lock = SessionLock::new(identity, consecutive_abnormal_exits);
        store
            .write_lock(&new_lock)
            .map_err(|source| SessionLockError::new(LockOperation::WriteLock, source))?;

        let takeover = if abnormal_exit_detected {
            if consecutive_abnormal_exits >= 2 {
                TakeoverState::SafeMode(SafeModeReason::RepeatedAbnormalExit {
                    consecutive_abnormal_exits,
                })
            } else {
                TakeoverState::SafeMode(SafeModeReason::AbnormalExit {
                    consecutive_abnormal_exits,
                })
            }
        } else if esc_held {
            TakeoverState::SafeMode(SafeModeReason::EscHeld)
        } else {
            TakeoverState::Enabled
        };

        let report = StartupReport {
            takeover,
            had_lock: previous.is_some(),
            clean_exit_found,
            abnormal_exit_detected,
            consecutive_abnormal_exits,
            esc_held,
        };

        Ok((
            Self {
                store,
                identity,
                takeover,
                consecutive_abnormal_exits,
                ended_cleanly: false,
            },
            report,
        ))
    }

    /// The identity this session wrote to `session.lock`.
    #[must_use]
    pub const fn identity(&self) -> SessionIdentity {
        self.identity
    }

    /// Current takeover state.
    #[must_use]
    pub const fn takeover(&self) -> TakeoverState {
        self.takeover
    }

    /// Whether the hook may be installed right now.
    #[must_use]
    pub const fn is_takeover_enabled(&self) -> bool {
        self.takeover.is_enabled()
    }

    /// Consecutive abnormal exits recorded in this session's lock.
    #[must_use]
    pub const fn consecutive_abnormal_exits(&self) -> u8 {
        self.consecutive_abnormal_exits
    }

    /// Pause takeover from the tray/hotkey (only from [`TakeoverState::Enabled`]).
    pub fn pause(&mut self) {
        if matches!(self.takeover, TakeoverState::Enabled) {
            self.takeover = TakeoverState::Paused;
        }
    }

    /// Resume a user pause. Safe mode is intentionally *not* lifted here.
    pub fn resume(&mut self) {
        if matches!(self.takeover, TakeoverState::Paused) {
            self.takeover = TakeoverState::Enabled;
        }
    }

    /// Manual re-enable after safe mode (tray "re-enable" action). Clears every
    /// disabled state; the persisted abnormal-exit counter is left untouched so a
    /// crash after re-enabling still counts as consecutive.
    pub fn enable_takeover(&mut self) {
        self.takeover = TakeoverState::Enabled;
    }

    /// Graceful shutdown/logoff/update-restart: write the clean-exit marker, then
    /// delete the lock.
    ///
    /// The marker is written first so a crash between the two operations is
    /// still treated as a clean exit. The method is idempotent; after a failure
    /// it may be retried.
    ///
    /// # Errors
    ///
    /// Returns [`SessionLockError`] if the marker cannot be written (the lock is
    /// left in place) or the lock cannot be deleted (the marker stays behind so
    /// the next start still sees a clean shutdown).
    pub fn end_clean(&mut self) -> Result<(), SessionLockError> {
        if self.ended_cleanly {
            return Ok(());
        }
        self.store
            .write_clean_exit_marker()
            .map_err(|source| SessionLockError::new(LockOperation::WriteCleanExitMarker, source))?;
        self.store
            .remove_lock()
            .map_err(|source| SessionLockError::new(LockOperation::RemoveLock, source))?;
        self.ended_cleanly = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOT_TIME: u64 = 1_700_000_000;
    const SESSION_ID: u32 = 3;

    fn identity(pid: u32) -> SessionIdentity {
        SessionIdentity::new(pid, SESSION_ID, BOOT_TIME)
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Op {
        ReadLock,
        WriteLock,
        RemoveLock,
        ReadMarker,
        WriteMarker,
        RemoveMarker,
    }

    #[derive(Debug, Default)]
    struct StoreData {
        lock: Option<SessionLock>,
        clean_exit: bool,
        ops: Vec<Op>,
        fail_on: Option<Op>,
    }

    /// In-memory `LockStore` (hermetic, no filesystem).
    #[derive(Debug, Clone, Default)]
    struct MemoryLockStore {
        data: std::rc::Rc<std::cell::RefCell<StoreData>>,
    }

    impl MemoryLockStore {
        fn new() -> Self {
            Self::default()
        }

        fn with_lock(lock: SessionLock) -> Self {
            let store = Self::new();
            store.seed_lock(lock);
            store
        }

        fn with_clean_exit() -> Self {
            let store = Self::new();
            store.seed_clean_exit();
            store
        }

        fn seed_lock(&self, lock: SessionLock) {
            self.data.borrow_mut().lock = Some(lock);
        }

        fn seed_clean_exit(&self) {
            self.data.borrow_mut().clean_exit = true;
        }

        fn fail_on(&self, op: Op) {
            self.data.borrow_mut().fail_on = Some(op);
        }

        fn clear_failure(&self) {
            self.data.borrow_mut().fail_on = None;
        }

        fn lock(&self) -> Option<SessionLock> {
            self.data.borrow().lock
        }

        fn clean_exit(&self) -> bool {
            self.data.borrow().clean_exit
        }

        fn ops(&self) -> Vec<Op> {
            self.data.borrow().ops.clone()
        }

        fn check(&self, op: Op) -> Result<(), LockStoreError> {
            let mut data = self.data.borrow_mut();
            data.ops.push(op);
            if data.fail_on == Some(op) {
                return Err(LockStoreError::Malformed(format!(
                    "injected {op:?} failure"
                )));
            }
            Ok(())
        }
    }

    impl LockStore for MemoryLockStore {
        fn read_lock(&mut self) -> Result<Option<SessionLock>, LockStoreError> {
            self.check(Op::ReadLock)?;
            Ok(self.data.borrow().lock)
        }

        fn write_lock(&mut self, lock: &SessionLock) -> Result<(), LockStoreError> {
            self.check(Op::WriteLock)?;
            self.data.borrow_mut().lock = Some(*lock);
            Ok(())
        }

        fn remove_lock(&mut self) -> Result<(), LockStoreError> {
            self.check(Op::RemoveLock)?;
            self.data.borrow_mut().lock = None;
            Ok(())
        }

        fn clean_exit_marker(&mut self) -> Result<bool, LockStoreError> {
            self.check(Op::ReadMarker)?;
            Ok(self.data.borrow().clean_exit)
        }

        fn write_clean_exit_marker(&mut self) -> Result<(), LockStoreError> {
            self.check(Op::WriteMarker)?;
            self.data.borrow_mut().clean_exit = true;
            Ok(())
        }

        fn remove_clean_exit_marker(&mut self) -> Result<(), LockStoreError> {
            self.check(Op::RemoveMarker)?;
            self.data.borrow_mut().clean_exit = false;
            Ok(())
        }
    }

    fn start(
        store: &MemoryLockStore,
        pid: u32,
        esc_held: bool,
    ) -> Result<(SessionGuard<MemoryLockStore>, StartupReport), SessionLockError> {
        SessionGuard::start(store.clone(), identity(pid), esc_held)
    }

    fn start_ok(
        store: &MemoryLockStore,
        pid: u32,
        esc_held: bool,
    ) -> (SessionGuard<MemoryLockStore>, StartupReport) {
        start(store, pid, esc_held).expect("start must succeed with the in-memory store")
    }

    #[test]
    fn fresh_start_enables_takeover() {
        let store = MemoryLockStore::new();
        let (guard, report) = start_ok(&store, 100, false);
        assert_eq!(guard.takeover(), TakeoverState::Enabled);
        assert!(guard.is_takeover_enabled());
        assert_eq!(guard.identity(), identity(100));
        assert_eq!(guard.consecutive_abnormal_exits(), 0);
        assert_eq!(
            report,
            StartupReport {
                takeover: TakeoverState::Enabled,
                had_lock: false,
                clean_exit_found: false,
                abnormal_exit_detected: false,
                consecutive_abnormal_exits: 0,
                esc_held: false,
            }
        );
        assert_eq!(store.lock(), Some(SessionLock::fresh(identity(100))));
        assert!(!store.clean_exit());
        assert_eq!(
            store.ops(),
            vec![Op::ReadLock, Op::ReadMarker, Op::WriteLock]
        );
    }

    #[test]
    fn abnormal_exit_disables_takeover() {
        let store = MemoryLockStore::with_lock(SessionLock::fresh(identity(99)));
        let (guard, report) = start_ok(&store, 100, false);
        assert!(report.abnormal_exit_detected);
        assert!(report.had_lock);
        assert!(!report.clean_exit_found);
        assert_eq!(report.consecutive_abnormal_exits, 1);
        assert_eq!(
            guard.takeover(),
            TakeoverState::SafeMode(SafeModeReason::AbnormalExit {
                consecutive_abnormal_exits: 1
            })
        );
        assert!(guard.takeover().is_safe_mode());
        assert_eq!(store.lock(), Some(SessionLock::new(identity(100), 1)));
        // The abnormal path must not delete the old lock before overwriting it.
        assert!(!store.ops().contains(&Op::RemoveLock));
    }

    #[test]
    fn second_consecutive_abnormal_exit_keeps_takeover_disabled() {
        let store = MemoryLockStore::with_lock(SessionLock::new(identity(98), 1));
        let (guard, report) = start_ok(&store, 100, false);
        assert_eq!(report.consecutive_abnormal_exits, 2);
        assert_eq!(
            guard.takeover(),
            TakeoverState::SafeMode(SafeModeReason::RepeatedAbnormalExit {
                consecutive_abnormal_exits: 2
            })
        );
        assert_eq!(store.lock(), Some(SessionLock::new(identity(100), 2)));
    }

    #[test]
    fn abnormal_streak_saturates() {
        let store = MemoryLockStore::with_lock(SessionLock::new(identity(98), u8::MAX));
        let (guard, report) = start_ok(&store, 100, false);
        assert_eq!(report.consecutive_abnormal_exits, u8::MAX);
        assert_eq!(
            guard.takeover(),
            TakeoverState::SafeMode(SafeModeReason::RepeatedAbnormalExit {
                consecutive_abnormal_exits: u8::MAX
            })
        );
        assert_eq!(store.lock(), Some(SessionLock::new(identity(100), u8::MAX)));
    }

    #[test]
    fn clean_exit_marker_makes_an_existing_lock_clean() {
        let store = MemoryLockStore::with_lock(SessionLock::new(identity(99), 1));
        store.seed_clean_exit();
        let (guard, report) = start_ok(&store, 100, false);
        assert!(report.clean_exit_found);
        assert!(!report.abnormal_exit_detected);
        assert_eq!(report.consecutive_abnormal_exits, 0);
        assert_eq!(guard.takeover(), TakeoverState::Enabled);
        assert_eq!(store.lock(), Some(SessionLock::fresh(identity(100))));
        assert!(!store.clean_exit());
        assert_eq!(
            store.ops(),
            vec![
                Op::ReadLock,
                Op::ReadMarker,
                Op::RemoveLock,
                Op::RemoveMarker,
                Op::WriteLock,
            ]
        );
    }

    #[test]
    fn stale_lock_from_another_boot_is_ignored() {
        let other_boot = SessionIdentity::new(99, SESSION_ID, BOOT_TIME + 1);
        let store = MemoryLockStore::with_lock(SessionLock::new(other_boot, 5));
        let (guard, report) = start_ok(&store, 100, false);
        assert!(report.had_lock);
        assert!(!report.abnormal_exit_detected);
        assert_eq!(report.consecutive_abnormal_exits, 0);
        assert_eq!(guard.takeover(), TakeoverState::Enabled);
        assert_eq!(store.lock(), Some(SessionLock::fresh(identity(100))));
    }

    #[test]
    fn stale_lock_from_another_session_is_ignored() {
        let other_session = SessionIdentity::new(99, SESSION_ID + 1, BOOT_TIME);
        let store = MemoryLockStore::with_lock(SessionLock::new(other_session, 5));
        let (guard, report) = start_ok(&store, 100, false);
        assert!(report.had_lock);
        assert!(!report.abnormal_exit_detected);
        assert_eq!(guard.takeover(), TakeoverState::Enabled);
        assert_eq!(store.lock(), Some(SessionLock::fresh(identity(100))));
    }

    #[test]
    fn leftover_clean_exit_marker_without_lock_is_removed() {
        let store = MemoryLockStore::with_clean_exit();
        let (guard, report) = start_ok(&store, 100, false);
        assert!(report.clean_exit_found);
        assert!(!report.had_lock);
        assert!(!report.abnormal_exit_detected);
        assert_eq!(guard.takeover(), TakeoverState::Enabled);
        assert!(!store.clean_exit());
        assert_eq!(
            store.ops(),
            vec![
                Op::ReadLock,
                Op::ReadMarker,
                Op::RemoveMarker,
                Op::WriteLock
            ]
        );
    }

    #[test]
    fn esc_held_skips_takeover_but_still_writes_the_lock() {
        let store = MemoryLockStore::new();
        let (guard, report) = start_ok(&store, 100, true);
        assert!(report.esc_held);
        assert_eq!(
            guard.takeover(),
            TakeoverState::SafeMode(SafeModeReason::EscHeld)
        );
        assert!(guard.takeover().is_safe_mode());
        assert_eq!(store.lock(), Some(SessionLock::fresh(identity(100))));
    }

    #[test]
    fn abnormal_exit_priority_over_esc() {
        let store = MemoryLockStore::with_lock(SessionLock::fresh(identity(99)));
        let (guard, report) = start_ok(&store, 100, true);
        assert!(report.esc_held);
        assert!(report.abnormal_exit_detected);
        assert_eq!(
            guard.takeover(),
            TakeoverState::SafeMode(SafeModeReason::AbnormalExit {
                consecutive_abnormal_exits: 1
            })
        );
    }

    #[test]
    fn manual_enable_lifts_safe_mode() {
        let store = MemoryLockStore::with_lock(SessionLock::fresh(identity(99)));
        let (mut guard, _) = start_ok(&store, 100, false);
        assert!(guard.takeover().is_safe_mode());
        guard.enable_takeover();
        assert_eq!(guard.takeover(), TakeoverState::Enabled);
        assert!(guard.is_takeover_enabled());
        // Idempotent.
        guard.enable_takeover();
        assert_eq!(guard.takeover(), TakeoverState::Enabled);
    }

    #[test]
    fn pause_and_resume_round_trip() {
        let store = MemoryLockStore::new();
        let (mut guard, _) = start_ok(&store, 100, false);
        guard.pause();
        assert_eq!(guard.takeover(), TakeoverState::Paused);
        assert!(!guard.is_takeover_enabled());
        guard.pause();
        assert_eq!(guard.takeover(), TakeoverState::Paused);
        guard.resume();
        assert_eq!(guard.takeover(), TakeoverState::Enabled);
        guard.resume();
        assert_eq!(guard.takeover(), TakeoverState::Enabled);
    }

    #[test]
    fn resume_does_not_lift_safe_mode() {
        let store = MemoryLockStore::new();
        let (mut guard, _) = start_ok(&store, 100, true);
        assert!(guard.takeover().is_safe_mode());
        guard.pause();
        assert!(guard.takeover().is_safe_mode());
        guard.resume();
        assert!(
            guard.takeover().is_safe_mode(),
            "resume must not lift the safety fallback"
        );
    }

    #[test]
    fn clean_end_writes_marker_before_removing_the_lock() {
        let store = MemoryLockStore::new();
        let (mut guard, _) = start_ok(&store, 100, false);
        guard.end_clean().expect("clean end must succeed");
        assert_eq!(store.lock(), None);
        assert!(store.clean_exit());
        let ops = store.ops();
        let write_marker = ops
            .iter()
            .position(|op| *op == Op::WriteMarker)
            .expect("marker must be written");
        let remove_lock = ops
            .iter()
            .position(|op| *op == Op::RemoveLock)
            .expect("lock must be removed");
        assert!(
            write_marker < remove_lock,
            "clean-exit marker must be written before the lock is deleted: {ops:?}"
        );
    }

    #[test]
    fn clean_end_is_idempotent() {
        let store = MemoryLockStore::new();
        let (mut guard, _) = start_ok(&store, 100, false);
        guard.end_clean().expect("first clean end");
        guard.end_clean().expect("second clean end");
        assert!(store.clean_exit());
        assert_eq!(store.lock(), None);
    }

    #[test]
    fn clean_end_marker_failure_keeps_the_lock() {
        let store = MemoryLockStore::new();
        let (mut guard, _) = start_ok(&store, 100, false);
        store.fail_on(Op::WriteMarker);
        let error = guard.end_clean().expect_err("marker failure must surface");
        assert_eq!(error.operation, LockOperation::WriteCleanExitMarker);
        assert_eq!(
            store.lock(),
            Some(SessionLock::fresh(identity(100))),
            "the lock must stay when the marker cannot be written"
        );
        assert!(!store.clean_exit());
    }

    #[test]
    fn clean_end_can_be_retried_after_a_failure() {
        let store = MemoryLockStore::new();
        let (mut guard, _) = start_ok(&store, 100, false);
        store.fail_on(Op::WriteMarker);
        assert!(guard.end_clean().is_err());
        assert!(store.lock().is_some());
        store.clear_failure();
        guard.end_clean().expect("retry must succeed");
        assert!(store.clean_exit());
        assert_eq!(store.lock(), None);
    }

    #[test]
    fn clean_end_remove_lock_failure_keeps_the_marker() {
        let store = MemoryLockStore::new();
        let (mut guard, _) = start_ok(&store, 100, false);
        store.fail_on(Op::RemoveLock);
        let error = guard
            .end_clean()
            .expect_err("remove-lock failure must surface");
        assert_eq!(error.operation, LockOperation::RemoveLock);
        assert!(store.clean_exit());
        assert!(store.lock().is_some());
        // The next start must still treat the session as clean.
        store.clear_failure();
        let (next_guard, report) = start_ok(&store, 101, false);
        assert!(report.clean_exit_found);
        assert_eq!(next_guard.takeover(), TakeoverState::Enabled);
    }

    #[test]
    fn start_read_lock_failure_is_reported() {
        let store = MemoryLockStore::new();
        store.fail_on(Op::ReadLock);
        let error = start(&store, 100, false).expect_err("read failure must surface");
        assert_eq!(error.operation, LockOperation::ReadLock);
    }

    #[test]
    fn start_read_marker_failure_is_reported() {
        let store = MemoryLockStore::new();
        store.fail_on(Op::ReadMarker);
        let error = start(&store, 100, false).expect_err("marker read failure must surface");
        assert_eq!(error.operation, LockOperation::ReadCleanExitMarker);
    }

    #[test]
    fn start_write_lock_failure_is_reported() {
        let store = MemoryLockStore::new();
        store.fail_on(Op::WriteLock);
        let error = start(&store, 100, false).expect_err("write failure must surface");
        assert_eq!(error.operation, LockOperation::WriteLock);
    }

    #[test]
    fn startup_cleanup_failures_are_reported() {
        let store = MemoryLockStore::with_clean_exit();
        store.fail_on(Op::RemoveMarker);
        let error = start(&store, 100, false).expect_err("cleanup failure must surface");
        assert_eq!(error.operation, LockOperation::RemoveCleanExitMarker);

        let store = MemoryLockStore::with_lock(SessionLock::fresh(identity(99)));
        store.seed_clean_exit();
        store.fail_on(Op::RemoveLock);
        let error = start(&store, 100, false).expect_err("cleanup failure must surface");
        assert_eq!(error.operation, LockOperation::RemoveLock);

        let other_boot = SessionIdentity::new(99, SESSION_ID, BOOT_TIME + 1);
        let store = MemoryLockStore::with_lock(SessionLock::new(other_boot, 0));
        store.fail_on(Op::RemoveLock);
        let error = start(&store, 100, false).expect_err("stale cleanup failure must surface");
        assert_eq!(error.operation, LockOperation::RemoveLock);
    }

    #[test]
    fn crash_clean_restart_cycle_recovers() {
        // First run: clean start, then the process "crashes" (guard dropped
        // without end_clean, lock left behind).
        let store = MemoryLockStore::new();
        {
            let (_guard, report) = start_ok(&store, 100, false);
            assert_eq!(report.takeover, TakeoverState::Enabled);
        }
        assert!(store.lock().is_some());

        // Second run: abnormal exit detected, safe mode.
        {
            let (mut guard, report) = start_ok(&store, 200, false);
            assert_eq!(report.consecutive_abnormal_exits, 1);
            assert!(guard.takeover().is_safe_mode());
            guard.enable_takeover();
            assert!(guard.takeover().is_enabled());
            guard.end_clean().expect("graceful shutdown");
        }
        assert_eq!(store.lock(), None);
        assert!(store.clean_exit());

        // Third run: the clean exit reset the abnormal streak.
        let (guard, report) = start_ok(&store, 300, false);
        assert_eq!(report.consecutive_abnormal_exits, 0);
        assert!(!report.abnormal_exit_detected);
        assert_eq!(guard.takeover(), TakeoverState::Enabled);
    }

    #[test]
    fn crash_after_manual_enable_counts_as_consecutive() {
        let store = MemoryLockStore::with_lock(SessionLock::fresh(identity(99)));
        {
            let (mut guard, _) = start_ok(&store, 100, false);
            guard.enable_takeover();
            // No end_clean: the process crashes again after re-enabling.
        }
        let (guard, report) = start_ok(&store, 200, false);
        assert_eq!(report.consecutive_abnormal_exits, 2);
        assert_eq!(
            guard.takeover(),
            TakeoverState::SafeMode(SafeModeReason::RepeatedAbnormalExit {
                consecutive_abnormal_exits: 2
            })
        );
    }

    #[test]
    fn identity_comparison_ignores_pid() {
        assert!(identity(1).same_session(&identity(2)));
        assert!(!SessionIdentity::new(1, 4, BOOT_TIME).same_session(&identity(1)));
        assert!(!SessionIdentity::new(1, SESSION_ID, BOOT_TIME + 1).same_session(&identity(1)));
        assert_eq!(
            SafeModeReason::AbnormalExit {
                consecutive_abnormal_exits: 1
            }
            .consecutive_abnormal_exits(),
            Some(1)
        );
        assert_eq!(SafeModeReason::EscHeld.consecutive_abnormal_exits(), None);
        assert!(!TakeoverState::Enabled.is_safe_mode());
        assert!(!TakeoverState::Paused.is_enabled());
    }
}
