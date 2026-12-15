//! Lease, heartbeat and epoch fencing for the G06 reliability spike.
//!
//! This is an isolated experiment, not the production Job state machine. It
//! intentionally implements only the fencing slice that can be verified with
//! real SQLite transactions: a job has nodes, a node has attempts, and every
//! attempt is granted a lease identified by `(job_id, plan_node_id,
//! attempt_no, lease_epoch, host_epoch)`. Heartbeats extend the lease; result
//! submission, cancellation and reclaim atomically check the current owner.

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl JobState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    fn from_db(value: &str) -> Result<Self, LeaseError> {
        match value {
            "queued" => Ok(Self::Queued),
            "running" => Ok(Self::Running),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            _ => Err(LeaseError::CorruptState("jobs.state")),
        }
    }

    fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeState {
    Pending,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl NodeState {
    fn from_db(value: &str) -> Result<Self, LeaseError> {
        match value {
            "pending" => Ok(Self::Pending),
            "running" => Ok(Self::Running),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            _ => Err(LeaseError::CorruptState("job_nodes.state")),
        }
    }

    fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptState {
    Running,
    Succeeded,
    Failed,
    Cancelled,
    Expired,
}

impl AttemptState {
    fn from_db(value: &str) -> Result<Self, LeaseError> {
        match value {
            "running" => Ok(Self::Running),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            "expired" => Ok(Self::Expired),
            _ => Err(LeaseError::CorruptState("job_attempts.state")),
        }
    }
}

/// Identity of an issued lease. The lease expiry is read from the database so
/// a heartbeat cannot be bypassed by replaying a token with an older expiry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseToken {
    pub job_id: String,
    pub plan_node_id: String,
    pub attempt_no: u64,
    pub lease_epoch: u64,
    pub host_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimedLease {
    pub token: LeaseToken,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseRenewal {
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitOutcome {
    Committed {
        job_state: JobState,
        attempt_no: u64,
    },
    AlreadySucceeded {
        attempt_no: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CancelOutcome {
    Cancelled { previous_state: JobState },
    AlreadyTerminal { state: JobState },
}

#[derive(Debug)]
pub enum LeaseError {
    Sqlite(rusqlite::Error),
    InvalidInput(&'static str),
    CorruptState(&'static str),
    NoActiveHost,
    OldHostEpoch {
        supplied: u64,
        current: u64,
    },
    JobNotFound,
    NodeNotFound,
    JobCancelled,
    JobAlreadyTerminal {
        state: JobState,
    },
    NodeAlreadyTerminal {
        state: NodeState,
    },
    LeaseStillActive {
        expires_at_ms: u64,
    },
    LeaseSuperseded {
        current_attempt_no: u64,
        current_lease_epoch: u64,
    },
    LeaseExpired {
        expired_at_ms: u64,
    },
    LeaseRevoked,
    ResultConflict {
        existing_hash: String,
    },
    Overflow(&'static str),
}

impl LeaseError {
    /// Stable experiment code used by the process-level helper and reports.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Sqlite(_) => "sqlite",
            Self::InvalidInput(_) => "invalid_input",
            Self::CorruptState(_) => "corrupt_state",
            Self::NoActiveHost => "no_active_host",
            Self::OldHostEpoch { .. } => "old_host_epoch",
            Self::JobNotFound => "job_not_found",
            Self::NodeNotFound => "node_not_found",
            Self::JobCancelled => "job_cancelled",
            Self::JobAlreadyTerminal { .. } => "job_already_terminal",
            Self::NodeAlreadyTerminal { .. } => "node_already_terminal",
            Self::LeaseStillActive { .. } => "lease_still_active",
            Self::LeaseSuperseded { .. } => "lease_superseded",
            Self::LeaseExpired { .. } => "lease_expired",
            Self::LeaseRevoked => "lease_revoked",
            Self::ResultConflict { .. } => "result_conflict",
            Self::Overflow(_) => "overflow",
        }
    }
}

impl fmt::Display for LeaseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(error) => write!(formatter, "sqlite error: {error}"),
            Self::InvalidInput(field) => write!(formatter, "invalid input: {field}"),
            Self::CorruptState(field) => write!(formatter, "corrupt stored state: {field}"),
            Self::NoActiveHost => formatter.write_str("workspace has no active host instance"),
            Self::OldHostEpoch { supplied, current } => write!(
                formatter,
                "host epoch mismatch: supplied {supplied}, current {current}"
            ),
            Self::JobNotFound => formatter.write_str("job not found"),
            Self::NodeNotFound => formatter.write_str("job node not found"),
            Self::JobCancelled => formatter.write_str("job is cancelled"),
            Self::JobAlreadyTerminal { state } => {
                write!(formatter, "job is already terminal: {}", state.as_str())
            }
            Self::NodeAlreadyTerminal { state } => {
                write!(formatter, "node is already terminal: {state:?}")
            }
            Self::LeaseStillActive { expires_at_ms } => {
                write!(formatter, "lease is still active until {expires_at_ms}")
            }
            Self::LeaseSuperseded {
                current_attempt_no,
                current_lease_epoch,
            } => write!(
                formatter,
                "lease was superseded by attempt {current_attempt_no} epoch {current_lease_epoch}"
            ),
            Self::LeaseExpired { expired_at_ms } => {
                write!(formatter, "lease expired at {expired_at_ms}")
            }
            Self::LeaseRevoked => formatter.write_str("lease is no longer running"),
            Self::ResultConflict { existing_hash } => {
                write!(
                    formatter,
                    "attempt already committed result {existing_hash}"
                )
            }
            Self::Overflow(field) => write!(formatter, "numeric overflow: {field}"),
        }
    }
}

impl std::error::Error for LeaseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for LeaseError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite(value)
    }
}

/// Creates the minimal job/attempt/lease schema used by the reliability spike.
pub fn initialize_lease_schema(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS jobs (
            job_id TEXT PRIMARY KEY,
            state TEXT NOT NULL CHECK (state IN ('queued', 'running', 'succeeded', 'failed', 'cancelled')),
            cancel_requested INTEGER NOT NULL DEFAULT 0 CHECK (cancel_requested IN (0, 1)),
            aggregate_version INTEGER NOT NULL DEFAULT 1 CHECK (aggregate_version >= 1)
        );

        CREATE TABLE IF NOT EXISTS job_nodes (
            job_id TEXT NOT NULL,
            plan_node_id TEXT NOT NULL,
            state TEXT NOT NULL CHECK (state IN ('pending', 'running', 'succeeded', 'failed', 'cancelled')),
            current_attempt_no INTEGER NOT NULL DEFAULT 0 CHECK (current_attempt_no >= 0),
            current_lease_epoch INTEGER NOT NULL DEFAULT 0 CHECK (current_lease_epoch >= 0),
            PRIMARY KEY (job_id, plan_node_id),
            FOREIGN KEY (job_id) REFERENCES jobs(job_id)
        );

        CREATE TABLE IF NOT EXISTS job_attempts (
            job_id TEXT NOT NULL,
            plan_node_id TEXT NOT NULL,
            attempt_no INTEGER NOT NULL CHECK (attempt_no >= 1),
            state TEXT NOT NULL CHECK (state IN ('running', 'succeeded', 'failed', 'cancelled', 'expired')),
            host_epoch INTEGER NOT NULL CHECK (host_epoch >= 1),
            lease_epoch INTEGER NOT NULL CHECK (lease_epoch >= 1),
            expires_at_ms INTEGER NOT NULL CHECK (expires_at_ms >= 0),
            result_hash TEXT,
            PRIMARY KEY (job_id, plan_node_id, attempt_no),
            FOREIGN KEY (job_id, plan_node_id) REFERENCES job_nodes(job_id, plan_node_id)
        );
        ",
    )
}

struct JobRecord {
    state: JobState,
    cancel_requested: bool,
}

struct NodeRecord {
    state: NodeState,
    current_attempt_no: u64,
    current_lease_epoch: u64,
}

struct AttemptRecord {
    state: AttemptState,
    host_epoch: u64,
    expires_at_ms: u64,
    result_hash: Option<String>,
}

/// Creates one job with one pending node. The caller must be the active host.
pub fn create_job_with_node(
    connection: &mut Connection,
    host_epoch: u64,
    job_id: &str,
    plan_node_id: &str,
) -> Result<(), LeaseError> {
    validate_id(job_id, "job_id")?;
    validate_id(plan_node_id, "plan_node_id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure_host_epoch(&transaction, host_epoch)?;
    transaction.execute(
        "INSERT INTO jobs (job_id, state, cancel_requested, aggregate_version)
         VALUES (?1, 'queued', 0, 1)",
        params![job_id],
    )?;
    transaction.execute(
        "INSERT INTO job_nodes
             (job_id, plan_node_id, state, current_attempt_no, current_lease_epoch)
         VALUES (?1, ?2, 'pending', 0, 0)",
        params![job_id, plan_node_id],
    )?;
    transaction.commit()?;
    Ok(())
}

/// Claims the node for a new attempt, issuing a lease with a higher lease epoch.
///
/// A node can be claimed when it is pending or when its current lease has
/// expired or belongs to a previous host instance. Otherwise the active lease
/// is reported instead of being silently overwritten.
pub fn claim_node_attempt(
    connection: &mut Connection,
    host_epoch: u64,
    job_id: &str,
    plan_node_id: &str,
    now_ms: u64,
    ttl_ms: u64,
) -> Result<ClaimedLease, LeaseError> {
    validate_id(job_id, "job_id")?;
    validate_id(plan_node_id, "plan_node_id")?;
    if ttl_ms == 0 {
        return Err(LeaseError::InvalidInput("ttl_ms"));
    }
    let host_epoch_i64 = to_i64(host_epoch, "host_epoch")?;
    let expires_at_ms = now_ms
        .checked_add(ttl_ms)
        .ok_or(LeaseError::Overflow("lease_expires_at_ms"))?;
    let expires_at_i64 = to_i64(expires_at_ms, "lease_expires_at_ms")?;

    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure_host_epoch(&transaction, host_epoch)?;
    let job = load_job(&transaction, job_id)?;
    if job.cancel_requested || job.state == JobState::Cancelled {
        return Err(LeaseError::JobCancelled);
    }
    if job.state.is_terminal() {
        return Err(LeaseError::JobAlreadyTerminal { state: job.state });
    }
    let node = load_node(&transaction, job_id, plan_node_id)?;
    if node.state.is_terminal() {
        return Err(LeaseError::NodeAlreadyTerminal { state: node.state });
    }

    let previous_attempt_no_i64 = to_i64(node.current_attempt_no, "attempt_no")?;
    let previous_lease_epoch_i64 = to_i64(node.current_lease_epoch, "lease_epoch")?;
    if node.state == NodeState::Running {
        let previous = load_attempt(&transaction, job_id, plan_node_id, node.current_attempt_no)?;
        if previous.state == AttemptState::Running
            && previous.expires_at_ms > now_ms
            && previous.host_epoch == host_epoch
        {
            return Err(LeaseError::LeaseStillActive {
                expires_at_ms: previous.expires_at_ms,
            });
        }
        if previous.state == AttemptState::Running {
            transaction.execute(
                "UPDATE job_attempts SET state = 'expired'
                 WHERE job_id = ?1 AND plan_node_id = ?2 AND attempt_no = ?3
                   AND state = 'running'",
                params![job_id, plan_node_id, previous_attempt_no_i64],
            )?;
        }
    }

    let attempt_no = node
        .current_attempt_no
        .checked_add(1)
        .ok_or(LeaseError::Overflow("attempt_no"))?;
    let lease_epoch = node
        .current_lease_epoch
        .checked_add(1)
        .ok_or(LeaseError::Overflow("lease_epoch"))?;
    let attempt_no_i64 = to_i64(attempt_no, "attempt_no")?;
    let lease_epoch_i64 = to_i64(lease_epoch, "lease_epoch")?;

    transaction.execute(
        "INSERT INTO job_attempts
             (job_id, plan_node_id, attempt_no, state, host_epoch, lease_epoch,
              expires_at_ms, result_hash)
         VALUES (?1, ?2, ?3, 'running', ?4, ?5, ?6, NULL)",
        params![
            job_id,
            plan_node_id,
            attempt_no_i64,
            host_epoch_i64,
            lease_epoch_i64,
            expires_at_i64
        ],
    )?;
    let updated = transaction.execute(
        "UPDATE job_nodes
         SET state = 'running', current_attempt_no = ?1, current_lease_epoch = ?2
         WHERE job_id = ?3 AND plan_node_id = ?4
           AND current_attempt_no = ?5 AND current_lease_epoch = ?6",
        params![
            attempt_no_i64,
            lease_epoch_i64,
            job_id,
            plan_node_id,
            previous_attempt_no_i64,
            previous_lease_epoch_i64
        ],
    )?;
    if updated != 1 {
        return Err(LeaseError::LeaseSuperseded {
            current_attempt_no: node.current_attempt_no,
            current_lease_epoch: node.current_lease_epoch,
        });
    }
    if job.state == JobState::Queued {
        transaction.execute(
            "UPDATE jobs SET state = 'running', aggregate_version = aggregate_version + 1
             WHERE job_id = ?1 AND state = 'queued' AND cancel_requested = 0",
            params![job_id],
        )?;
    }
    transaction.commit()?;
    Ok(ClaimedLease {
        token: LeaseToken {
            job_id: job_id.to_string(),
            plan_node_id: plan_node_id.to_string(),
            attempt_no,
            lease_epoch,
            host_epoch,
        },
        expires_at_ms,
    })
}

/// Extends a live lease only for the current attempt, lease epoch and host.
pub fn heartbeat(
    connection: &mut Connection,
    token: &LeaseToken,
    now_ms: u64,
    ttl_ms: u64,
) -> Result<LeaseRenewal, LeaseError> {
    validate_token(token)?;
    if ttl_ms == 0 {
        return Err(LeaseError::InvalidInput("ttl_ms"));
    }
    let expires_at_ms = now_ms
        .checked_add(ttl_ms)
        .ok_or(LeaseError::Overflow("lease_expires_at_ms"))?;
    let expires_at_i64 = to_i64(expires_at_ms, "lease_expires_at_ms")?;

    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure_host_epoch(&transaction, token.host_epoch)?;
    let job = load_job(&transaction, &token.job_id)?;
    if job.cancel_requested || job.state == JobState::Cancelled {
        return Err(LeaseError::JobCancelled);
    }
    if job.state.is_terminal() {
        return Err(LeaseError::JobAlreadyTerminal { state: job.state });
    }
    let node = load_node(&transaction, &token.job_id, &token.plan_node_id)?;
    ensure_token_current(&node, token)?;
    let attempt = load_attempt(
        &transaction,
        &token.job_id,
        &token.plan_node_id,
        token.attempt_no,
    )?;
    if attempt.state != AttemptState::Running {
        return Err(LeaseError::LeaseRevoked);
    }
    if attempt.expires_at_ms <= now_ms {
        return Err(LeaseError::LeaseExpired {
            expired_at_ms: attempt.expires_at_ms,
        });
    }

    let attempt_no_i64 = to_i64(token.attempt_no, "attempt_no")?;
    let lease_epoch_i64 = to_i64(token.lease_epoch, "lease_epoch")?;
    let host_epoch_i64 = to_i64(token.host_epoch, "host_epoch")?;
    let updated = transaction.execute(
        "UPDATE job_attempts SET expires_at_ms = ?1
         WHERE job_id = ?2 AND plan_node_id = ?3 AND attempt_no = ?4
           AND lease_epoch = ?5 AND host_epoch = ?6 AND state = 'running'",
        params![
            expires_at_i64,
            token.job_id,
            token.plan_node_id,
            attempt_no_i64,
            lease_epoch_i64,
            host_epoch_i64
        ],
    )?;
    if updated != 1 {
        return Err(LeaseError::LeaseSuperseded {
            current_attempt_no: node.current_attempt_no,
            current_lease_epoch: node.current_lease_epoch,
        });
    }
    transaction.commit()?;
    Ok(LeaseRenewal { expires_at_ms })
}

/// Commits a worker result proposal for the current lease in one transaction.
///
/// The job becomes `succeeded` only when every node is succeeded. A stale
/// attempt, expired lease, cancelled job or old host epoch is rejected without
/// changing the committed result.
pub fn submit_attempt_result(
    connection: &mut Connection,
    token: &LeaseToken,
    now_ms: u64,
    result_hash: &str,
) -> Result<SubmitOutcome, LeaseError> {
    validate_token(token)?;
    if result_hash.trim().is_empty() {
        return Err(LeaseError::InvalidInput("result_hash"));
    }

    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure_host_epoch(&transaction, token.host_epoch)?;
    let job = load_job(&transaction, &token.job_id)?;
    if job.cancel_requested || job.state == JobState::Cancelled {
        return Err(LeaseError::JobCancelled);
    }
    let node = load_node(&transaction, &token.job_id, &token.plan_node_id)?;
    ensure_token_current(&node, token)?;
    let attempt = load_attempt(
        &transaction,
        &token.job_id,
        &token.plan_node_id,
        token.attempt_no,
    )?;
    if attempt.state == AttemptState::Succeeded {
        return match attempt.result_hash {
            Some(existing) if existing == result_hash => Ok(SubmitOutcome::AlreadySucceeded {
                attempt_no: token.attempt_no,
            }),
            Some(existing) => Err(LeaseError::ResultConflict {
                existing_hash: existing,
            }),
            None => Err(LeaseError::CorruptState("job_attempts.result_hash")),
        };
    }
    if job.state.is_terminal() {
        return Err(LeaseError::JobAlreadyTerminal { state: job.state });
    }
    if attempt.state != AttemptState::Running {
        return Err(LeaseError::LeaseRevoked);
    }
    if attempt.expires_at_ms <= now_ms {
        return Err(LeaseError::LeaseExpired {
            expired_at_ms: attempt.expires_at_ms,
        });
    }

    let attempt_no_i64 = to_i64(token.attempt_no, "attempt_no")?;
    let lease_epoch_i64 = to_i64(token.lease_epoch, "lease_epoch")?;
    let host_epoch_i64 = to_i64(token.host_epoch, "host_epoch")?;
    let updated_attempt = transaction.execute(
        "UPDATE job_attempts SET state = 'succeeded', result_hash = ?1
         WHERE job_id = ?2 AND plan_node_id = ?3 AND attempt_no = ?4
           AND lease_epoch = ?5 AND host_epoch = ?6 AND state = 'running'",
        params![
            result_hash,
            token.job_id,
            token.plan_node_id,
            attempt_no_i64,
            lease_epoch_i64,
            host_epoch_i64
        ],
    )?;
    if updated_attempt != 1 {
        return Err(LeaseError::LeaseSuperseded {
            current_attempt_no: node.current_attempt_no,
            current_lease_epoch: node.current_lease_epoch,
        });
    }
    let updated_node = transaction.execute(
        "UPDATE job_nodes SET state = 'succeeded'
         WHERE job_id = ?1 AND plan_node_id = ?2
           AND current_attempt_no = ?3 AND current_lease_epoch = ?4",
        params![
            token.job_id,
            token.plan_node_id,
            attempt_no_i64,
            lease_epoch_i64
        ],
    )?;
    if updated_node != 1 {
        return Err(LeaseError::LeaseSuperseded {
            current_attempt_no: node.current_attempt_no,
            current_lease_epoch: node.current_lease_epoch,
        });
    }
    let remaining: i64 = transaction.query_row(
        "SELECT COUNT(*) FROM job_nodes WHERE job_id = ?1 AND state != 'succeeded'",
        params![token.job_id],
        |row| row.get(0),
    )?;
    let new_job_state = if remaining == 0 {
        JobState::Succeeded
    } else {
        JobState::Running
    };
    let updated_job = transaction.execute(
        "UPDATE jobs SET state = ?1, aggregate_version = aggregate_version + 1
         WHERE job_id = ?2 AND state IN ('queued', 'running')",
        params![new_job_state.as_str(), token.job_id],
    )?;
    if updated_job != 1 {
        return Err(LeaseError::JobAlreadyTerminal { state: job.state });
    }
    transaction.commit()?;
    Ok(SubmitOutcome::Committed {
        job_state: new_job_state,
        attempt_no: token.attempt_no,
    })
}

/// Cancels a non-terminal job. Cancellation and result submission both run in
/// `BEGIN IMMEDIATE` transactions, so exactly one of them determines the final
/// terminal state and an already-terminal job is never regressed.
pub fn cancel_job(
    connection: &mut Connection,
    host_epoch: u64,
    job_id: &str,
) -> Result<CancelOutcome, LeaseError> {
    validate_id(job_id, "job_id")?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure_host_epoch(&transaction, host_epoch)?;
    let job = load_job(&transaction, job_id)?;
    if job.state.is_terminal() {
        return Ok(CancelOutcome::AlreadyTerminal { state: job.state });
    }
    let updated = transaction.execute(
        "UPDATE jobs
         SET state = 'cancelled', cancel_requested = 1,
             aggregate_version = aggregate_version + 1
         WHERE job_id = ?1 AND state IN ('queued', 'running')",
        params![job_id],
    )?;
    if updated != 1 {
        return Err(LeaseError::JobAlreadyTerminal { state: job.state });
    }
    transaction.execute(
        "UPDATE job_attempts SET state = 'cancelled'
         WHERE job_id = ?1 AND state = 'running'",
        params![job_id],
    )?;
    transaction.execute(
        "UPDATE job_nodes SET state = 'cancelled'
         WHERE job_id = ?1 AND state IN ('pending', 'running')",
        params![job_id],
    )?;
    transaction.commit()?;
    Ok(CancelOutcome::Cancelled {
        previous_state: job.state,
    })
}

fn validate_id(value: &str, field: &'static str) -> Result<(), LeaseError> {
    if value.trim().is_empty() {
        return Err(LeaseError::InvalidInput(field));
    }
    Ok(())
}

fn validate_token(token: &LeaseToken) -> Result<(), LeaseError> {
    validate_id(&token.job_id, "job_id")?;
    validate_id(&token.plan_node_id, "plan_node_id")?;
    if token.attempt_no == 0 {
        return Err(LeaseError::InvalidInput("attempt_no"));
    }
    if token.lease_epoch == 0 {
        return Err(LeaseError::InvalidInput("lease_epoch"));
    }
    if token.host_epoch == 0 {
        return Err(LeaseError::InvalidInput("host_epoch"));
    }
    Ok(())
}

fn ensure_host_epoch(transaction: &Transaction<'_>, supplied: u64) -> Result<(), LeaseError> {
    let current: Option<i64> = transaction
        .query_row(
            "SELECT epoch FROM workspace_host WHERE singleton = 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    let current = current.ok_or(LeaseError::NoActiveHost)?;
    let current =
        u64::try_from(current).map_err(|_| LeaseError::CorruptState("workspace_host.epoch"))?;
    if current != supplied {
        return Err(LeaseError::OldHostEpoch { supplied, current });
    }
    Ok(())
}

fn ensure_token_current(node: &NodeRecord, token: &LeaseToken) -> Result<(), LeaseError> {
    if node.current_attempt_no != token.attempt_no || node.current_lease_epoch != token.lease_epoch
    {
        return Err(LeaseError::LeaseSuperseded {
            current_attempt_no: node.current_attempt_no,
            current_lease_epoch: node.current_lease_epoch,
        });
    }
    Ok(())
}

fn load_job(transaction: &Transaction<'_>, job_id: &str) -> Result<JobRecord, LeaseError> {
    let row = transaction
        .query_row(
            "SELECT state, cancel_requested FROM jobs WHERE job_id = ?1",
            params![job_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()?;
    let (state, cancel_requested) = row.ok_or(LeaseError::JobNotFound)?;
    let state = JobState::from_db(&state)?;
    let cancel_requested = match cancel_requested {
        0 => false,
        1 => true,
        _ => return Err(LeaseError::CorruptState("jobs.cancel_requested")),
    };
    Ok(JobRecord {
        state,
        cancel_requested,
    })
}

fn load_node(
    transaction: &Transaction<'_>,
    job_id: &str,
    plan_node_id: &str,
) -> Result<NodeRecord, LeaseError> {
    let row = transaction
        .query_row(
            "SELECT state, current_attempt_no, current_lease_epoch
             FROM job_nodes WHERE job_id = ?1 AND plan_node_id = ?2",
            params![job_id, plan_node_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            },
        )
        .optional()?;
    let (state, attempt_no, lease_epoch) = row.ok_or(LeaseError::NodeNotFound)?;
    Ok(NodeRecord {
        state: NodeState::from_db(&state)?,
        current_attempt_no: from_i64(attempt_no, "job_nodes.current_attempt_no")?,
        current_lease_epoch: from_i64(lease_epoch, "job_nodes.current_lease_epoch")?,
    })
}

fn load_attempt(
    transaction: &Transaction<'_>,
    job_id: &str,
    plan_node_id: &str,
    attempt_no: u64,
) -> Result<AttemptRecord, LeaseError> {
    let attempt_no_i64 = to_i64(attempt_no, "attempt_no")?;
    let row = transaction
        .query_row(
            "SELECT state, host_epoch, expires_at_ms, result_hash
             FROM job_attempts
             WHERE job_id = ?1 AND plan_node_id = ?2 AND attempt_no = ?3",
            params![job_id, plan_node_id, attempt_no_i64],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            },
        )
        .optional()?;
    let (state, host_epoch, expires_at_ms, result_hash) =
        row.ok_or(LeaseError::CorruptState("job_attempts"))?;
    Ok(AttemptRecord {
        state: AttemptState::from_db(&state)?,
        host_epoch: from_i64(host_epoch, "job_attempts.host_epoch")?,
        expires_at_ms: from_i64(expires_at_ms, "job_attempts.expires_at_ms")?,
        result_hash,
    })
}

fn to_i64(value: u64, field: &'static str) -> Result<i64, LeaseError> {
    i64::try_from(value).map_err(|_| LeaseError::InvalidInput(field))
}

fn from_i64(value: i64, field: &'static str) -> Result<u64, LeaseError> {
    u64::try_from(value).map_err(|_| LeaseError::CorruptState(field))
}
