use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult};
use crate::ids::{AcceptanceId, AssetId, DraftId, JobId, PlanId, ProjectId, RevisionId, SceneId};
use serde::{Deserialize, Serialize};

pub const CHECK_RULE_SET_VERSION: &str = "v096-check-v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckScope {
    Composition,
    Assets,
    Policy,
    Jobs,
    Delivery,
    Drafts,
    Analysis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckPhase {
    Editing,
    PreProduction,
    PostProduction,
    Review,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckSeverity {
    Error,
    Warning,
    Info,
}

/// Coverage is deliberately separate from severity. A scope that was not
/// executed, is unavailable, is not applicable or has no generated delivery
/// yet must never be presented as "no issues / passed".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckCoverage {
    Executed,
    NotExecuted,
    Unavailable,
    NotApplicable,
    NotGenerated,
    Stale,
}

/// Stable, addressable target. IDs are identifiers owned by the referenced
/// aggregate, never list indices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "target", rename_all = "snake_case")]
pub enum CheckTarget {
    Project {
        project_id: ProjectId,
    },
    Revision {
        revision_id: RevisionId,
    },
    Scene {
        revision_id: RevisionId,
        scene_id: SceneId,
    },
    Layer {
        revision_id: RevisionId,
        scene_id: SceneId,
        layer_id: String,
    },
    Asset {
        asset_id: AssetId,
        content_hash: ContentHash,
    },
    Draft {
        draft_id: DraftId,
    },
    Plan {
        plan_id: PlanId,
    },
    Job {
        job_id: JobId,
    },
    Acceptance {
        acceptance_id: AcceptanceId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckIssue {
    pub issue_id: String,
    pub rule_id: String,
    pub rule_version: String,
    pub scope: CheckScope,
    pub phase: CheckPhase,
    pub severity: CheckSeverity,
    pub target: CheckTarget,
    pub message: String,
    #[serde(default)]
    pub evidence_refs: Vec<ContentHash>,
    #[serde(default)]
    pub suggestion: Option<String>,
    pub missing_evidence: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CheckCounts {
    pub error: u32,
    pub warning: u32,
    pub info: u32,
    pub total: u32,
    pub blocking: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckScopeStatus {
    pub scope: CheckScope,
    pub coverage: CheckCoverage,
    #[serde(default)]
    pub reason: Option<String>,
    pub issue_count: u32,
}

/// Rebuildable, read-only projection over checkers, plans, jobs and delivery
/// records. It never owns acceptance state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckSnapshot {
    pub snapshot_id: String,
    pub workspace_id: crate::ids::WorkspaceId,
    pub project_id: ProjectId,
    pub revision_id: RevisionId,
    pub head_revision_id: RevisionId,
    pub stale: bool,
    #[serde(default)]
    pub stale_reason: Option<String>,
    pub rule_set_version: String,
    pub input_digest: ContentHash,
    pub generated_at_ms: i64,
    pub scopes: Vec<CheckScopeStatus>,
    pub issues: Vec<CheckIssue>,
    pub counts: CheckCounts,
    #[serde(default)]
    pub draft_issues: Vec<CheckIssue>,
    pub draft_counts: CheckCounts,
    pub complete: bool,
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListChecksRequest {
    pub workspace_id: crate::ids::WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    #[serde(default)]
    pub revision_id: Option<RevisionId>,
    #[serde(default)]
    pub scopes: Vec<CheckScope>,
}

impl ListChecksRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation("check actor must not be empty"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecheckRequest {
    pub workspace_id: crate::ids::WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    #[serde(default)]
    pub revision_id: Option<RevisionId>,
    #[serde(default)]
    pub scopes: Vec<CheckScope>,
}

impl RecheckRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation("recheck actor must not be empty"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckIssueDisposition {
    Present,
    Resolved,
    Stale,
    TargetMissing,
}

/// Re-evaluates one issue by stable target instead of trusting a list index
/// from an earlier snapshot. The caller must state the target it is opening.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevalidateCheckIssueRequest {
    pub workspace_id: crate::ids::WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    #[serde(default)]
    pub revision_id: Option<RevisionId>,
    pub issue_id: String,
    pub target: CheckTarget,
}

impl RevalidateCheckIssueRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation(
                "check detail actor must not be empty",
            ));
        }
        if self.issue_id.trim().is_empty() {
            return Err(CoreError::validation("check issue id must not be empty"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckIssueRevalidation {
    pub issue_id: String,
    pub target: CheckTarget,
    pub revision_id: RevisionId,
    pub head_revision_id: RevisionId,
    pub disposition: CheckIssueDisposition,
    #[serde(default)]
    pub issue: Option<CheckIssue>,
    pub target_exists: bool,
    pub stale: bool,
    pub snapshot_id: String,
    pub rule_set_version: String,
    pub rechecked_at_ms: i64,
}
