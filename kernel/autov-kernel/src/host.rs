//! Single-writer workspace ownership and durable host instance epoch.
//!
//! Ownership is an OS-level exclusive byte-range lock on `<workspace>/.autov/host.lock`
//! (`File::try_lock`, which uses `LockFileEx` on Windows). The OS releases the lock
//! with the open handle, so a leftover lock file is never treated as proof that a
//! host is alive. A host that acquires the lock increments a durable instance epoch
//! stored under `<workspace>/.autov/instance_epoch`; the epoch is the fencing
//! identity exposed to the IPC handshake.

use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use autov_contracts::error::{CoreError, ErrorCode};

/// Workspace metadata directory owned by the local host.
pub const HOST_STATE_DIR_NAME: &str = ".autov";
/// Lock file whose OS byte-range lock proves a live host owns the workspace.
pub const HOST_LOCK_FILE_NAME: &str = "host.lock";
/// File holding the durable instance epoch as a decimal integer plus newline.
pub const INSTANCE_EPOCH_FILE_NAME: &str = "instance_epoch";

/// Structured failure while acquiring or maintaining workspace ownership.
#[derive(Debug)]
pub enum HostError {
    /// The supplied workspace path is unusable as an input.
    InvalidWorkspace(&'static str),
    /// A filesystem operation failed while reading or preparing host state.
    Io {
        /// Operation that failed.
        operation: &'static str,
        /// Underlying operating system error.
        source: io::Error,
    },
    /// Another live host process holds the OS lock and owns this workspace.
    AlreadyRunning {
        /// Absolute path of the contended lock file.
        lock_path: PathBuf,
    },
    /// The persisted instance epoch cannot be parsed safely.
    CorruptEpoch {
        /// Path of the unreadable epoch file.
        path: PathBuf,
        /// Why the file is considered corrupt.
        reason: &'static str,
    },
    /// Incrementing the epoch would exceed `u64::MAX`.
    EpochOverflow,
}

impl HostError {
    /// Maps the failure to the shared contract error code.
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::InvalidWorkspace(_) => ErrorCode::InvalidInput,
            Self::Io { .. } => ErrorCode::Io,
            Self::AlreadyRunning { .. } => ErrorCode::HostAlreadyRunning,
            Self::CorruptEpoch { .. } => ErrorCode::Io,
            Self::EpochOverflow => ErrorCode::Internal,
        }
    }

    /// Converts this failure into the structured contract error.
    pub fn to_core_error(&self) -> CoreError {
        match self {
            Self::InvalidWorkspace(reason) => {
                CoreError::invalid_input(format!("invalid workspace: {reason}"))
                    .with_stage("host.lock")
            }
            Self::Io { operation, source } => CoreError::new(
                ErrorCode::Io,
                format!("workspace host {operation} failed: {source}"),
            )
            .with_stage("host.lock"),
            Self::AlreadyRunning { lock_path } => CoreError::new(
                ErrorCode::HostAlreadyRunning,
                format!(
                    "workspace host lock is held by another live host: {}",
                    lock_path.display()
                ),
            )
            .with_stage("host.lock")
            .with_suggestion("connect to the running host or wait for it to exit"),
            Self::CorruptEpoch { path, reason } => CoreError::new(
                ErrorCode::Io,
                format!(
                    "workspace instance epoch at {} is corrupt: {reason}",
                    path.display()
                ),
            )
            .with_stage("host.epoch"),
            Self::EpochOverflow => {
                CoreError::new(ErrorCode::Internal, "workspace host epoch overflow")
                    .with_stage("host.epoch")
            }
        }
    }
}

impl fmt::Display for HostError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidWorkspace(reason) => write!(formatter, "invalid workspace: {reason}"),
            Self::Io { operation, source } => write!(formatter, "{operation}: {source}"),
            Self::AlreadyRunning { lock_path } => write!(
                formatter,
                "workspace host lock is held by another live host: {}",
                lock_path.display()
            ),
            Self::CorruptEpoch { path, reason } => write!(
                formatter,
                "workspace instance epoch at {} is corrupt: {reason}",
                path.display()
            ),
            Self::EpochOverflow => formatter.write_str("workspace host epoch overflow"),
        }
    }
}

impl std::error::Error for HostError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Returns the path of the workspace host lock file.
pub fn host_lock_path(workspace_dir: &Path) -> PathBuf {
    workspace_dir
        .join(HOST_STATE_DIR_NAME)
        .join(HOST_LOCK_FILE_NAME)
}

fn io_failure(operation: &'static str, source: io::Error) -> HostError {
    HostError::Io { operation, source }
}

/// Open file handle whose OS-level byte-range lock is held until drop.
#[derive(Debug)]
struct HostLock {
    file: File,
}

impl HostLock {
    fn try_acquire(lock_path: &Path) -> Result<Self, HostError> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(|source| io_failure("open host lock file", source))?;
        match file.try_lock() {
            Ok(()) => Ok(Self { file }),
            Err(TryLockError::WouldBlock) => Err(HostError::AlreadyRunning {
                lock_path: lock_path.to_path_buf(),
            }),
            Err(TryLockError::Error(source)) => Err(io_failure("lock host lock file", source)),
        }
    }
}

impl Drop for HostLock {
    fn drop(&mut self) {
        // Closing the handle releases the lock. The explicit unlock makes the
        // handoff intent reviewable; a failure here must not panic.
        let _ = self.file.unlock();
    }
}

/// An acquired single-writer host session for one workspace.
///
/// The OS lock is held until this value is dropped or the process exits. The
/// lock file itself is intentionally left in place after release: it carries no
/// ownership signal, and deleting it while another process could be racing to
/// lock it would create a split-brain path. A stale lock file without a live
/// holder is recovered by simply locking the file again.
#[derive(Debug)]
pub struct HostSession {
    _lock: HostLock,
    workspace_dir: PathBuf,
    state_dir: PathBuf,
    lock_path: PathBuf,
    epoch_path: PathBuf,
    epoch: u64,
}

impl HostSession {
    /// Acquires the workspace host lock and advances the durable instance epoch.
    ///
    /// The workspace root and its `.autov` metadata directory are created when
    /// missing. On success the persisted epoch is incremented exactly once. A
    /// second live host gets [`HostError::AlreadyRunning`] and does not modify
    /// the epoch.
    pub fn acquire(workspace_dir: &Path) -> Result<Self, HostError> {
        if workspace_dir.as_os_str().is_empty() {
            return Err(HostError::InvalidWorkspace("workspace path is empty"));
        }
        fs::create_dir_all(workspace_dir)
            .map_err(|source| io_failure("create workspace directory", source))?;
        let workspace_dir = fs::canonicalize(workspace_dir)
            .map_err(|source| io_failure("canonicalize workspace directory", source))?;
        let state_dir_path = workspace_dir.join(HOST_STATE_DIR_NAME);
        fs::create_dir_all(&state_dir_path)
            .map_err(|source| io_failure("create host state directory", source))?;
        let state_dir = fs::canonicalize(&state_dir_path)
            .map_err(|source| io_failure("canonicalize host state directory", source))?;
        if !state_dir.starts_with(&workspace_dir) || state_dir == workspace_dir {
            return Err(HostError::InvalidWorkspace(
                "workspace state directory must resolve inside the workspace",
            ));
        }

        let lock_path = state_dir.join(HOST_LOCK_FILE_NAME);
        let lock = HostLock::try_acquire(&lock_path)?;
        let epoch_path = state_dir.join(INSTANCE_EPOCH_FILE_NAME);
        let previous_epoch = read_epoch(&epoch_path)?;
        let epoch = previous_epoch
            .checked_add(1)
            .ok_or(HostError::EpochOverflow)?;
        write_epoch_atomic(&state_dir, &epoch_path, epoch)?;

        Ok(Self {
            _lock: lock,
            workspace_dir,
            state_dir,
            lock_path,
            epoch_path,
            epoch,
        })
    }

    /// The epoch fenced by this host instance.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Canonical workspace root owned by this session.
    pub fn workspace_dir(&self) -> &Path {
        &self.workspace_dir
    }

    /// Workspace metadata directory holding the lock and epoch files.
    pub fn state_dir(&self) -> &Path {
        &self.state_dir
    }

    /// Path of the OS lock file held by this session.
    pub fn lock_path(&self) -> &Path {
        &self.lock_path
    }

    /// Path of the durable instance epoch file.
    pub fn epoch_path(&self) -> &Path {
        &self.epoch_path
    }
}

fn read_epoch(path: &Path) -> Result<u64, HostError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(source) => return Err(io_failure("read instance epoch", source)),
    };
    let trimmed = text.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(HostError::CorruptEpoch {
            path: path.to_path_buf(),
            reason: "expected a decimal integer",
        });
    }
    trimmed.parse::<u64>().map_err(|_| HostError::CorruptEpoch {
        path: path.to_path_buf(),
        reason: "epoch is out of range",
    })
}

fn write_epoch_atomic(state_dir: &Path, epoch_path: &Path, epoch: u64) -> Result<(), HostError> {
    let temporary_path = state_dir.join(format!(
        "{INSTANCE_EPOCH_FILE_NAME}.tmp-{}",
        std::process::id()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&temporary_path)
        .map_err(|source| io_failure("open temporary instance epoch", source))?;
    file.write_all(format!("{epoch}\n").as_bytes())
        .map_err(|source| io_failure("write temporary instance epoch", source))?;
    file.sync_all()
        .map_err(|source| io_failure("sync temporary instance epoch", source))?;
    drop(file);
    fs::rename(&temporary_path, epoch_path)
        .map_err(|source| io_failure("publish instance epoch", source))
}
