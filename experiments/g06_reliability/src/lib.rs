//! G06 reliability spike.
//!
//! This crate is an isolated S0 experiment. It validates SQLite transaction,
//! CAS and idempotency semantics; it is not the production storage layer and
//! must never be referenced by production crates.

pub mod blob;
#[cfg(windows)]
pub mod ipc;
pub mod lease;
#[cfg(windows)]
pub mod process;
pub mod workspace;

pub use blob::{
    blob_hash, blob_quarantine_dir, blob_staging_dir, blob_store_dir, commit_blob_artifact,
    initialize_blob_schema, install_staged_blob, installed_blob_path, record_blob_intent,
    recover_blob_store, stage_blob, staged_blob_path, ArtifactDamage, BlobError, DamagedArtifact,
    RecoveryReport, StagedBlob,
};
#[cfg(windows)]
pub use ipc::{
    current_user_sid, evaluate_handshake, owner_only_sddl, workspace_pipe_name, HandshakeRejection,
    HandshakeRequest, HandshakeResponse, IpcError, PipeClient, PipeServer,
    HANDSHAKE_PROTOCOL_VERSION,
};
pub use lease::{
    cancel_job, claim_node_attempt, create_job_with_node, heartbeat, initialize_lease_schema,
    submit_attempt_result, AttemptState, CancelOutcome, ClaimedLease, JobState, LeaseError,
    LeaseRenewal, LeaseToken, NodeState, SubmitOutcome,
};
#[cfg(windows)]
pub use process::{process_is_running, wait_for_process_exit, JobObject, ProcessError};
pub use workspace::{
    initialize_host_schema, open_workspace_connection, workspace_database_path, HostError,
    WorkspaceHost,
};

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

/// Wall-clock milliseconds since the Unix epoch, saturating instead of panicking.
pub fn unix_time_ms() -> u64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    u64::try_from(millis).unwrap_or(u64::MAX)
}

/// Request to append one revision through a single database transaction.
#[derive(Debug, Clone, Copy)]
pub struct ApplyRevision<'a> {
    pub project_id: &'a str,
    pub idempotency_scope: &'a str,
    pub idempotency_key: &'a str,
    pub request_hash: &'a str,
    pub base_revision: u64,
    pub content_hash: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyOutcome {
    Applied { revision: u64 },
    Replayed { revision: u64 },
}

#[derive(Debug)]
pub enum HarnessError {
    Sqlite(rusqlite::Error),
    InvalidInput(&'static str),
    IdempotencyConflict,
    StaleBase { current_head: u64 },
    RevisionOverflow,
}

impl fmt::Display for HarnessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(error) => write!(f, "sqlite error: {error}"),
            Self::InvalidInput(field) => write!(f, "invalid input: {field}"),
            Self::IdempotencyConflict => {
                f.write_str("idempotency key reused with different request")
            }
            Self::StaleBase { current_head } => {
                write!(f, "stale base revision; current head is {current_head}")
            }
            Self::RevisionOverflow => f.write_str("revision number overflow"),
        }
    }
}

impl std::error::Error for HarnessError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for HarnessError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite(value)
    }
}

struct StoredRequest {
    request_hash: String,
    revision_no: i64,
}

/// Creates the minimal schema used by the reliability spike.
pub fn initialize_schema(connection: &Connection) -> Result<(), HarnessError> {
    connection.execute_batch(
        "
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS projects (
            project_id TEXT PRIMARY KEY,
            head_revision INTEGER NOT NULL DEFAULT 0 CHECK (head_revision >= 0)
        );

        CREATE TABLE IF NOT EXISTS revisions (
            project_id TEXT NOT NULL,
            revision_no INTEGER NOT NULL CHECK (revision_no > 0),
            parent_revision INTEGER NOT NULL CHECK (parent_revision >= 0),
            content_hash TEXT NOT NULL,
            PRIMARY KEY (project_id, revision_no),
            FOREIGN KEY (project_id) REFERENCES projects(project_id)
        );

        CREATE TABLE IF NOT EXISTS idempotency (
            scope TEXT NOT NULL,
            key TEXT NOT NULL,
            request_hash TEXT NOT NULL,
            revision_no INTEGER NOT NULL CHECK (revision_no > 0),
            PRIMARY KEY (scope, key)
        );
        ",
    )?;
    Ok(())
}

/// Appends one revision in a single `BEGIN IMMEDIATE` transaction.
///
/// The idempotency lookup happens before the CAS check, so replaying a request
/// after the head moved forward returns the original result instead of a
/// stale-base error. Any failure drops the transaction and rolls back every
/// write made by this call.
pub fn apply_revision(
    connection: &mut Connection,
    request: &ApplyRevision<'_>,
) -> Result<ApplyOutcome, HarnessError> {
    validate_request(request)?;

    let base_revision = to_i64(request.base_revision, "base_revision")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;

    let existing = transaction
        .query_row(
            "SELECT request_hash, revision_no
             FROM idempotency
             WHERE scope = ?1 AND key = ?2",
            params![request.idempotency_scope, request.idempotency_key],
            |row| {
                Ok(StoredRequest {
                    request_hash: row.get(0)?,
                    revision_no: row.get(1)?,
                })
            },
        )
        .optional()?;

    if let Some(existing) = existing {
        if existing.request_hash != request.request_hash {
            return Err(HarnessError::IdempotencyConflict);
        }
        transaction.commit()?;
        return Ok(ApplyOutcome::Replayed {
            revision: from_i64(existing.revision_no)?,
        });
    }

    transaction.execute(
        "INSERT OR IGNORE INTO projects (project_id, head_revision) VALUES (?1, 0)",
        params![request.project_id],
    )?;

    let current_head: i64 = transaction.query_row(
        "SELECT head_revision FROM projects WHERE project_id = ?1",
        params![request.project_id],
        |row| row.get(0),
    )?;

    if current_head != base_revision {
        return Err(HarnessError::StaleBase {
            current_head: from_i64(current_head)?,
        });
    }

    let new_revision = current_head
        .checked_add(1)
        .ok_or(HarnessError::RevisionOverflow)?;

    transaction.execute(
        "INSERT INTO revisions (project_id, revision_no, parent_revision, content_hash)
         VALUES (?1, ?2, ?3, ?4)",
        params![
            request.project_id,
            new_revision,
            current_head,
            request.content_hash
        ],
    )?;

    let updated = transaction.execute(
        "UPDATE projects
         SET head_revision = ?1
         WHERE project_id = ?2 AND head_revision = ?3",
        params![new_revision, request.project_id, base_revision],
    )?;

    if updated != 1 {
        return Err(HarnessError::StaleBase {
            current_head: from_i64(current_head)?,
        });
    }

    transaction.execute(
        "INSERT INTO idempotency (scope, key, request_hash, revision_no)
         VALUES (?1, ?2, ?3, ?4)",
        params![
            request.idempotency_scope,
            request.idempotency_key,
            request.request_hash,
            new_revision
        ],
    )?;

    transaction.commit()?;
    Ok(ApplyOutcome::Applied {
        revision: from_i64(new_revision)?,
    })
}

fn validate_request(request: &ApplyRevision<'_>) -> Result<(), HarnessError> {
    if request.project_id.trim().is_empty() {
        return Err(HarnessError::InvalidInput("project_id"));
    }
    if request.idempotency_scope.trim().is_empty() {
        return Err(HarnessError::InvalidInput("idempotency_scope"));
    }
    if request.idempotency_key.trim().is_empty() {
        return Err(HarnessError::InvalidInput("idempotency_key"));
    }
    if request.request_hash.trim().is_empty() {
        return Err(HarnessError::InvalidInput("request_hash"));
    }
    if request.content_hash.trim().is_empty() {
        return Err(HarnessError::InvalidInput("content_hash"));
    }
    Ok(())
}

fn to_i64(value: u64, field: &'static str) -> Result<i64, HarnessError> {
    i64::try_from(value).map_err(|_| HarnessError::InvalidInput(field))
}

fn from_i64(value: i64) -> Result<u64, HarnessError> {
    u64::try_from(value).map_err(|_| HarnessError::RevisionOverflow)
}
