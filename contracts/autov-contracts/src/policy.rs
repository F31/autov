use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult};
use crate::ids::{GrantId, PlanId, ProjectId, WorkspaceId};
use crate::plan::ResourceLimits;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorizationAction {
    LocalCompute,
    LocalFileWrite,
    Export,
    Overwrite,
    Network,
    Paid,
    Publish,
    ModelCall,
    Irreversible,
}

/// Only trusted local user channels or explicitly preconfigured local policy
/// may issue grants. The type records the provenance; application commands
/// must reject self-issued/agent/MCP origins before reaching this type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantIssuer {
    TrustedLocalUser,
    PreconfiguredLocalPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalGrant {
    pub grant_id: GrantId,
    pub workspace_id: WorkspaceId,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    pub actor: String,
    pub action: AuthorizationAction,
    pub issuer: GrantIssuer,
    #[serde(default)]
    pub plan_id: Option<PlanId>,
    #[serde(default)]
    pub plan_hash: Option<ContentHash>,
    #[serde(default)]
    pub agent_run_id: Option<String>,
    #[serde(default)]
    pub data_classes: BTreeSet<String>,
    #[serde(default)]
    pub destinations: BTreeSet<String>,
    pub cost_upper_bound: i64,
    #[serde(default)]
    pub resource_limits: Option<ResourceLimits>,
    pub issued_at_ms: i64,
    pub expires_at_ms: Option<i64>,
    pub policy_epoch: u64,
    pub remaining_uses: u32,
    pub revoked: bool,
    #[serde(default)]
    pub revoked_at_ms: Option<i64>,
}

impl ApprovalGrant {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor.trim().is_empty() {
            return Err(CoreError::validation("grant actor must not be empty"));
        }
        if self.cost_upper_bound < 0 {
            return Err(CoreError::validation(
                "grant cost upper bound must not be negative",
            ));
        }
        if self.remaining_uses == 0 {
            return Err(CoreError::validation("grant must have at least one use"));
        }
        if self.revoked && self.revoked_at_ms.is_none() {
            return Err(CoreError::validation(
                "revoked grants need a revocation timestamp",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetState {
    Reserved,
    Committed,
    Released,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetEntry {
    pub entry_id: String,
    pub grant_id: GrantId,
    pub plan_hash: ContentHash,
    pub amount: i64,
    pub state: BudgetState,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyDecision {
    pub allowed: bool,
    #[serde(default)]
    pub error: Option<CoreError>,
    #[serde(default)]
    pub grant_id: Option<GrantId>,
}

impl PolicyDecision {
    pub fn allow(grant_id: Option<GrantId>) -> Self {
        Self {
            allowed: true,
            error: None,
            grant_id,
        }
    }

    pub fn deny(error: CoreError) -> Self {
        Self {
            allowed: false,
            error: Some(error),
            grant_id: None,
        }
    }
}
