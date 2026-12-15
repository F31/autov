//! Single-writer workspace ownership for the G06 reliability spike.
//!
//! Ownership is enforced with an OS byte-range lock on `.autov/host.lock`
//! (`File::try_lock`, which uses `LockFileEx` on Windows). The OS owns the
//! lock for the lifetime of the open handle, so the mere existence of the lock
//! file is never treated as proof of a live host. The owning host increments a
//! persisted instance epoch in `.autov/workspace.sqlite`; lease operations are
//! fenced on that epoch so a previous host instance cannot mutate job state.

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

const HOST_LOCK_FILE_NAME: &str = "host.lock";
const WORKSPACE_DATABASE_FILE_NAME: &str = "workspace.sqlite";
pub(crate) const WORKSPACE_STATE_DIR_NAME: &str = ".autov";
const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub enum HostError {
    Io(io::Error),
    WorkspaceLocked { lock_path: PathBuf },
    Sqlite(rusqlite::Error),
    InvalidWorkspace(&'static str),
    CorruptHostState(&'static str),
    EpochOverflow,
}

impl fmt::Display for HostError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "workspace io error: {error}"),
            Self::WorkspaceLocked { lock_path } => write!(
                formatter,
                "workspace host lock is held by another owner: {}",
                lock_path.display()
            ),
            Self::Sqlite(error) => write!(formatter, "sqlite error: {error}"),
            Self::InvalidWorkspace(field) => write!(formatter, "invalid workspace input: {field}"),
            Self::CorruptHostState(field) => write!(formatter, "corrupt host state: {field}"),
            Self::EpochOverflow => formatter.write_str("workspace host epoch overflow"),
        }
    }
}

impl std::error::Error for HostError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Sqlite(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for HostError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<rusqlite::Error> for HostError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite(value)
    }
}

/// Returns the root of the isolated workspace. Callers must create the
/// directory or let [`WorkspaceHost::open`] create it.
pub fn workspace_database_path(workspace_dir: &Path) -> PathBuf {
    workspace_dir
        .join(WORKSPACE_STATE_DIR_NAME)
        .join(WORKSPACE_DATABASE_FILE_NAME)
}

/// Opens a connection to the workspace database with the harness connection
/// settings (busy timeout and foreign-key enforcement) applied.
pub fn open_workspace_connection(workspace_dir: &Path) -> Result<Connection, HostError> {
    let connection = Connection::open(workspace_database_path(workspace_dir))?;
    configure_connection(&connection)?;
    Ok(connection)
}

fn configure_connection(connection: &Connection) -> rusqlite::Result<()> {
    connection.busy_timeout(SQLITE_BUSY_TIMEOUT)?;
    connection.execute_batch("PRAGMA foreign_keys = ON;")?;
    Ok(())
}

/// Creates the workspace host metadata table if it does not exist.
pub fn initialize_host_schema(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS workspace_host (
            singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
            epoch INTEGER NOT NULL CHECK (epoch >= 1),
            instance_id TEXT NOT NULL,
            pid INTEGER NOT NULL CHECK (pid >= 0),
            started_at_ms INTEGER NOT NULL CHECK (started_at_ms >= 0)
        );
        ",
    )
}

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
            .map_err(HostError::Io)?;
        match file.try_lock() {
            Ok(()) => Ok(Self { file }),
            Err(TryLockError::WouldBlock) => Err(HostError::WorkspaceLocked {
                lock_path: lock_path.to_path_buf(),
            }),
            Err(TryLockError::Error(error)) => Err(HostError::Io(error)),
        }
    }
}

impl Drop for HostLock {
    fn drop(&mut self) {
        // Closing the handle also releases the lock. The explicit unlock makes
        // the handoff intent reviewable; a failure here must not panic.
        let _ = self.file.unlock();
    }
}

/// An active single-writer host for one workspace directory.
///
/// The OS lock is held until this value is dropped or the process exits. The
/// `epoch` and `instance_id` identify this host instance in the workspace
/// database. The lock file itself is intentionally left in place after
/// release: it carries no ownership signal, and deleting it while another
/// process could be racing to lock it would create a split-brain path.
#[derive(Debug)]
pub struct WorkspaceHost {
    _lock: HostLock,
    workspace_dir: PathBuf,
    database_path: PathBuf,
    epoch: u64,
    instance_id: String,
}

impl WorkspaceHost {
    /// Acquires the workspace host lock and starts a new host instance.
    ///
    /// On success the persisted epoch is incremented exactly once. A second
    /// live owner gets [`HostError::WorkspaceLocked`] and must not mutate the
    /// workspace database.
    pub fn open(workspace_dir: &Path) -> Result<Self, HostError> {
        if workspace_dir.as_os_str().is_empty() {
            return Err(HostError::InvalidWorkspace("workspace_dir"));
        }
        let workspace_dir = workspace_dir.to_path_buf();
        fs::create_dir_all(&workspace_dir)?;
        let state_dir = workspace_dir.join(WORKSPACE_STATE_DIR_NAME);
        fs::create_dir_all(&state_dir)?;

        let lock_path = state_dir.join(HOST_LOCK_FILE_NAME);
        let lock = HostLock::try_acquire(&lock_path)?;

        let database_path = state_dir.join(WORKSPACE_DATABASE_FILE_NAME);
        let mut connection = Connection::open(&database_path)?;
        configure_connection(&connection)?;
        initialize_host_schema(&connection)?;
        crate::lease::initialize_lease_schema(&connection)?;
        crate::blob::initialize_blob_schema(&connection)?;

        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous_epoch: Option<i64> = transaction
            .query_row(
                "SELECT epoch FROM workspace_host WHERE singleton = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let previous_epoch = match previous_epoch {
            Some(value) => u64::try_from(value)
                .map_err(|_| HostError::CorruptHostState("workspace_host.epoch"))?,
            None => 0,
        };
        let epoch = previous_epoch
            .checked_add(1)
            .ok_or(HostError::EpochOverflow)?;
        let epoch_i64 = i64::try_from(epoch).map_err(|_| HostError::EpochOverflow)?;
        let pid = i64::from(std::process::id());
        let started_at_ms = i64::try_from(crate::unix_time_ms())
            .map_err(|_| HostError::CorruptHostState("started_at_ms"))?;
        let instance_id = format!("host-{epoch}-{pid}");
        transaction.execute(
            "INSERT INTO workspace_host (singleton, epoch, instance_id, pid, started_at_ms)
             VALUES (1, ?1, ?2, ?3, ?4)
             ON CONFLICT(singleton) DO UPDATE SET
                 epoch = excluded.epoch,
                 instance_id = excluded.instance_id,
                 pid = excluded.pid,
                 started_at_ms = excluded.started_at_ms",
            params![epoch_i64, instance_id, pid, started_at_ms],
        )?;
        transaction.commit()?;

        Ok(Self {
            _lock: lock,
            workspace_dir,
            database_path,
            epoch,
            instance_id,
        })
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn instance_id(&self) -> &str {
        &self.instance_id
    }

    pub fn workspace_dir(&self) -> &Path {
        &self.workspace_dir
    }

    pub fn database_path(&self) -> &Path {
        &self.database_path
    }
}
