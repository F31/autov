use crate::content::{ArtifactRef, ContentHash};
use crate::error::{CoreError, CoreResult};
use crate::ids::{JobId, LeaseId, NodeId, PlanId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Operation,
    Preparation,
    Production,
}

/// Job state machine. Only the job component may write these transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running,
    Verifying,
    Succeeded,
    InputRequired,
    Reconciling,
    RetryWait,
    Failed,
    Cancelling,
    Cancelled,
}

impl JobState {
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }

    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Queued, Self::Running | Self::Cancelled)
                | (
                    Self::Running,
                    Self::Verifying
                        | Self::InputRequired
                        | Self::Reconciling
                        | Self::RetryWait
                        | Self::Failed
                        | Self::Cancelling
                )
                | (
                    Self::Verifying,
                    Self::Succeeded | Self::Failed | Self::Cancelling
                )
                | (Self::InputRequired, Self::Queued | Self::Cancelled)
                | (
                    Self::Reconciling,
                    Self::Queued | Self::Failed | Self::Verifying | Self::Cancelled
                )
                | (Self::RetryWait, Self::Queued | Self::Cancelled)
                | (Self::Cancelling, Self::Cancelled | Self::Reconciling)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttemptState {
    Claimed,
    Running,
    Verifying,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobProgress {
    pub completed_nodes: u32,
    pub total_nodes: u32,
    #[serde(default)]
    pub phase: Option<String>,
    #[serde(default)]
    pub indeterminate: bool,
}

impl Default for JobProgress {
    fn default() -> Self {
        Self {
            completed_nodes: 0,
            total_nodes: 0,
            phase: None,
            indeterminate: true,
        }
    }
}

impl JobProgress {
    pub fn validate(&self) -> CoreResult<()> {
        if self.total_nodes > 0 && self.completed_nodes > self.total_nodes {
            return Err(CoreError::validation(
                "job progress cannot exceed total nodes",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub job_id: JobId,
    pub plan_id: PlanId,
    pub plan_hash: ContentHash,
    pub kind: JobKind,
    pub state: JobState,
    pub progress: JobProgress,
    pub cancel_requested: bool,
    pub aggregate_version: u64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    #[serde(default)]
    pub terminal_reason: Option<String>,
}

impl Job {
    pub fn validate(&self) -> CoreResult<()> {
        self.progress.validate()?;
        if self.state.is_terminal() && self.terminal_reason.is_none() {
            return Err(CoreError::validation(
                "terminal jobs must carry a terminal_reason",
            ));
        }
        Ok(())
    }

    /// Applies a state transition to this in-memory value and returns the
    /// previous state. Persistence must still perform a CAS on
    /// `aggregate_version` and the lease epoch in the same transaction.
    pub fn transition(&mut self, next: JobState) -> CoreResult<JobState> {
        let previous = self.state;
        if !previous.can_transition_to(next) {
            return Err(CoreError::new(
                crate::error::ErrorCode::JobTerminal,
                format!("invalid job transition {previous:?} -> {next:?}"),
            ));
        }
        self.state = next;
        self.aggregate_version = self.aggregate_version.saturating_add(1);
        if next == JobState::Cancelling {
            self.cancel_requested = true;
        }
        Ok(previous)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteOperationState {
    Submitted,
    Succeeded,
    Failed,
    Unknown,
}

impl RemoteOperationState {
    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (
                Self::Submitted,
                Self::Succeeded | Self::Failed | Self::Unknown
            ) | (Self::Unknown, Self::Succeeded | Self::Failed)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteOperationResolution {
    Retry,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemoteOperation {
    pub operation_id: String,
    pub job_id: JobId,
    pub plan_node_id: NodeId,
    pub attempt_no: u32,
    pub lease_epoch: u64,
    pub provider: String,
    pub request_fingerprint: ContentHash,
    #[serde(default)]
    pub provider_task_id: Option<String>,
    pub state: RemoteOperationState,
    pub budget_entry_id: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    #[serde(default)]
    pub resolved_at_ms: Option<i64>,
    #[serde(default)]
    pub error: Option<CoreError>,
}

impl RemoteOperation {
    pub fn validate(&self) -> CoreResult<()> {
        if self.operation_id.trim().is_empty() {
            return Err(CoreError::validation(
                "remote operation id must not be empty",
            ));
        }
        if self.attempt_no == 0 {
            return Err(CoreError::validation(
                "remote operation attempt number must be positive",
            ));
        }
        if self.provider.trim().is_empty() {
            return Err(CoreError::validation(
                "remote operation provider must not be empty",
            ));
        }
        if self.budget_entry_id.trim().is_empty() {
            return Err(CoreError::validation(
                "remote operation budget entry id must not be empty",
            ));
        }
        if self.created_at_ms <= 0 || self.updated_at_ms < self.created_at_ms {
            return Err(CoreError::validation(
                "remote operation timestamps are invalid",
            ));
        }
        if self
            .provider_task_id
            .as_deref()
            .is_some_and(|task_id| task_id.trim().is_empty())
        {
            return Err(CoreError::validation(
                "remote provider task id must not be empty",
            ));
        }
        let resolved = matches!(
            self.state,
            RemoteOperationState::Succeeded | RemoteOperationState::Failed
        );
        if resolved != self.resolved_at_ms.is_some() {
            return Err(CoreError::validation(
                "remote operation resolved timestamp must match terminal state",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobNodeAttempt {
    pub job_id: JobId,
    pub plan_node_id: NodeId,
    pub attempt_no: u32,
    pub state: AttemptState,
    pub lease_epoch: u64,
    #[serde(default)]
    pub lease_ref: Option<LeaseId>,
    #[serde(default)]
    pub checkpoint_ref: Option<ContentHash>,
    #[serde(default)]
    pub result_refs: Vec<ArtifactRef>,
    #[serde(default)]
    pub error: Option<CoreError>,
    #[serde(default)]
    pub started_at_ms: Option<i64>,
    #[serde(default)]
    pub ended_at_ms: Option<i64>,
}

impl JobNodeAttempt {
    pub fn validate(&self) -> CoreResult<()> {
        if self.attempt_no == 0 {
            return Err(CoreError::validation("attempt numbers start at 1"));
        }
        if self.lease_epoch == 0 {
            return Err(CoreError::validation("lease epochs start at 1"));
        }
        if matches!(
            self.state,
            AttemptState::Succeeded | AttemptState::Failed | AttemptState::Cancelled
        ) && self.ended_at_ms.is_none()
        {
            return Err(CoreError::validation(
                "terminal attempts need an ended_at_ms",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lease {
    pub lease_id: LeaseId,
    pub job_id: JobId,
    pub plan_node_id: NodeId,
    pub attempt_no: u32,
    pub lease_epoch: u64,
    pub expires_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseFence {
    pub job_id: JobId,
    pub plan_node_id: NodeId,
    pub attempt_no: u32,
    pub lease_epoch: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CancelOutcome {
    Requested,
    AlreadyCancelled,
    AlreadyTerminal,
}

/// Runtime observations recorded by the job component. These fields are
/// deliberately absent from the immutable `PlanContract`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionRecord {
    pub job_id: JobId,
    pub plan_hash: ContentHash,
    pub node_id: NodeId,
    pub attempt_no: u32,
    pub lease_epoch: u64,
    pub actual_provider: String,
    pub actual_route: String,
    pub actual_cache_hit: bool,
    #[serde(default)]
    pub input_output_hashes: Vec<ContentHash>,
    #[serde(default)]
    pub actual_duration_ms: Option<u64>,
    #[serde(default)]
    pub resource_use: Option<String>,
    #[serde(default)]
    pub billed_or_unknown_cost: i64,
    #[serde(default)]
    pub cost_unknown: bool,
    #[serde(default)]
    pub diagnostic_refs: Vec<ContentHash>,
    #[serde(default)]
    pub observed_dependencies: Vec<crate::plan::DependencyRef>,
    #[serde(default)]
    pub cache_undeclared: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttemptOutcome {
    Succeeded,
    Failed,
    Cancelled,
    StaleEpoch,
}

/// Runtime node output reference. Paths are never part of the immutable plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeResult {
    pub job_id: JobId,
    pub plan_node_id: NodeId,
    pub attempt_no: u32,
    pub lease_epoch: u64,
    pub artifacts: Vec<ArtifactRef>,
    #[serde(default)]
    pub metadata: Option<serde_json::Value>,
}
