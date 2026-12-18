use serde::{Deserialize, Serialize};
use std::fmt;

/// Stable structured error codes shared by the application contract and the
/// host IPC boundary. New codes may be added; existing codes must not change
/// meaning within a schema version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidInput,
    ValidationFailed,
    NotFound,
    AlreadyExists,
    RevisionConflict,
    ProjectReadOnly,
    ProjectBusy,
    ProjectMetadataConflict,
    DraftConflict,
    TargetMissing,
    StaleProposal,
    TargetLocked,
    IdempotencyConflict,
    UnsupportedSchemaVersion,
    PlanStructure,
    InvalidPlanScope,
    PlanLimitReached,
    UnsupportedCapability,
    MissingInput,
    AuthorizationRequired,
    AuthorizationExpired,
    AuthorizationRevoked,
    AuthorizationExhausted,
    BudgetExceeded,
    PolicyEpochStale,
    LeaseFenced,
    LeaseExpired,
    JobTerminal,
    Cancelled,
    WorkerFailed,
    RemoteTimeout,
    Io,
    Database,
    BlobMissing,
    BlobCorrupt,
    HostAlreadyRunning,
    HostUnavailable,
    ProtocolMismatch,
    StaleEpoch,
    WorkspaceMismatch,
    UnsupportedOperation,
    Internal,
}

impl ErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid_input",
            Self::ValidationFailed => "validation_failed",
            Self::NotFound => "not_found",
            Self::AlreadyExists => "already_exists",
            Self::RevisionConflict => "revision_conflict",
            Self::ProjectReadOnly => "project_read_only",
            Self::ProjectBusy => "project_busy",
            Self::ProjectMetadataConflict => "project_metadata_conflict",
            Self::DraftConflict => "draft_conflict",
            Self::TargetMissing => "target_missing",
            Self::StaleProposal => "stale_proposal",
            Self::TargetLocked => "target_locked",
            Self::IdempotencyConflict => "idempotency_conflict",
            Self::UnsupportedSchemaVersion => "unsupported_schema_version",
            Self::PlanStructure => "plan_structure",
            Self::InvalidPlanScope => "invalid_plan_scope",
            Self::PlanLimitReached => "plan_limit_reached",
            Self::UnsupportedCapability => "unsupported_capability",
            Self::MissingInput => "missing_input",
            Self::AuthorizationRequired => "authorization_required",
            Self::AuthorizationExpired => "authorization_expired",
            Self::AuthorizationRevoked => "authorization_revoked",
            Self::AuthorizationExhausted => "authorization_exhausted",
            Self::BudgetExceeded => "budget_exceeded",
            Self::PolicyEpochStale => "policy_epoch_stale",
            Self::LeaseFenced => "lease_fenced",
            Self::LeaseExpired => "lease_expired",
            Self::JobTerminal => "job_terminal",
            Self::Cancelled => "cancelled",
            Self::WorkerFailed => "worker_failed",
            Self::RemoteTimeout => "remote_timeout",
            Self::Io => "io",
            Self::Database => "database",
            Self::BlobMissing => "blob_missing",
            Self::BlobCorrupt => "blob_corrupt",
            Self::HostAlreadyRunning => "host_already_running",
            Self::HostUnavailable => "host_unavailable",
            Self::ProtocolMismatch => "protocol_mismatch",
            Self::StaleEpoch => "stale_epoch",
            Self::WorkspaceMismatch => "workspace_mismatch",
            Self::UnsupportedOperation => "unsupported_operation",
            Self::Internal => "internal",
        }
    }

    /// Whether a client may retry the same operation without changing input.
    pub const fn default_retryable(self) -> bool {
        matches!(
            self,
            Self::HostUnavailable
                | Self::LeaseExpired
                | Self::LeaseFenced
                | Self::Io
                | Self::Database
        )
    }
}

/// Structured application error. User-facing errors carry a code, stage,
/// retryability, explanation and optional suggestion. Raw diagnostics belong in
/// `details` and must not contain secrets or private content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoreError {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
}

impl CoreError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retryable: code.default_retryable(),
            stage: None,
            details: None,
            suggestion: None,
        }
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidInput, message)
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ValidationFailed, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn revision_conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::RevisionConflict, message)
    }

    pub fn idempotency_conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::IdempotencyConflict, message)
    }

    pub fn authorization_required(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::AuthorizationRequired, message)
    }

    pub fn with_stage(mut self, stage: impl Into<String>) -> Self {
        self.stage = Some(stage.into());
        self
    }

    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = Some(details);
        self
    }

    pub fn with_suggestion(mut self, suggestion: impl Into<String>) -> Self {
        self.suggestion = Some(suggestion.into());
        self
    }

    pub fn with_retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code.as_str(), self.message)?;
        if let Some(stage) = &self.stage {
            write!(formatter, " (stage: {stage})")?;
        }
        Ok(())
    }
}

impl std::error::Error for CoreError {}

pub type CoreResult<T> = Result<T, CoreError>;
