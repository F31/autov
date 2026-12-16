use crate::content::ContentHash;
use crate::error::{CoreError, CoreResult};
use crate::ids::{GrantId, PlanId, ProjectId, WorkspaceId};
use crate::plan::ResourceLimits;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const INITIAL_POLICY_EPOCH: u64 = 1;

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

impl AuthorizationAction {
    /// Actions that may run locally without an explicit grant. Exporting to
    /// user paths, overwriting, network access, paid calls and publication
    /// still require a grant.
    pub const fn is_local_default(self) -> bool {
        matches!(self, Self::LocalCompute | Self::LocalFileWrite)
    }
}

/// Readable pre-authorization presets. A tier is not itself an authorization:
/// a higher tier never substitutes for a specific ApprovalGrant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorizationTier {
    LocalSafe,
    LocalProfessional,
    ControlledCloud,
    ConfirmEveryStep,
}

impl AuthorizationTier {
    pub const fn minimum_for(action: AuthorizationAction) -> Self {
        match action {
            AuthorizationAction::LocalCompute | AuthorizationAction::LocalFileWrite => {
                Self::LocalSafe
            }
            AuthorizationAction::Export
            | AuthorizationAction::Overwrite
            | AuthorizationAction::ModelCall => Self::LocalProfessional,
            AuthorizationAction::Network | AuthorizationAction::Paid => Self::ControlledCloud,
            AuthorizationAction::Publish | AuthorizationAction::Irreversible => {
                Self::ConfirmEveryStep
            }
        }
    }
}

/// Request-side provenance. Only trusted user channels and preconfigured
/// local policy may be converted into an ApprovalGrant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalOrigin {
    TrustedLocalUserUi,
    PreconfiguredLocalPolicy,
    Agent,
    Mcp,
    Skill,
    Knowledge,
    Template,
}

impl ApprovalOrigin {
    pub const fn is_trusted(self) -> bool {
        matches!(
            self,
            Self::TrustedLocalUserUi | Self::PreconfiguredLocalPolicy
        )
    }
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
        // A consumed grant may legitimately reach zero uses; issuance
        // validation rejects zero so only consumption can produce it.
        if self.revoked && self.revoked_at_ms.is_none() {
            return Err(CoreError::validation(
                "revoked grants need a revocation timestamp",
            ));
        }
        Ok(())
    }
}

/// Read-only association between a Plan and the grants currently available for
/// it. It explains approval coverage; grant validation remains authoritative
/// on every consumption.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalSnapshot {
    pub snapshot_id: String,
    pub plan_id: PlanId,
    pub plan_hash: ContentHash,
    pub policy_epoch: u64,
    pub required_actions: BTreeSet<AuthorizationAction>,
    #[serde(default)]
    pub grants: Vec<ApprovalGrant>,
    #[serde(default)]
    pub missing_actions: BTreeSet<AuthorizationAction>,
    pub complete: bool,
    pub captured_at_ms: i64,
}

impl ApprovalSnapshot {
    pub fn validate(&self) -> CoreResult<()> {
        if self.snapshot_id.trim().is_empty() {
            return Err(CoreError::validation(
                "approval snapshot needs a non-empty id",
            ));
        }
        if self.policy_epoch == 0 {
            return Err(CoreError::validation(
                "approval snapshot policy epoch must be positive",
            ));
        }
        if self.captured_at_ms <= 0 {
            return Err(CoreError::validation(
                "approval snapshot timestamp must be positive",
            ));
        }
        for grant in &self.grants {
            grant.validate()?;
        }
        if self.complete != self.missing_actions.is_empty() {
            return Err(CoreError::validation(
                "approval snapshot completeness does not match missing actions",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantIssueRequest {
    pub grant_id: GrantId,
    pub workspace_id: WorkspaceId,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    pub actor: String,
    pub action: AuthorizationAction,
    pub origin: ApprovalOrigin,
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
}

impl GrantIssueRequest {
    pub fn into_grant(self) -> CoreResult<ApprovalGrant> {
        if !self.origin.is_trusted() {
            return Err(CoreError::authorization_required(
                "only a trusted local user channel or preconfigured local policy may issue grants",
            ));
        }
        if self.remaining_uses == 0 {
            return Err(CoreError::validation(
                "a newly issued grant must allow at least one use",
            ));
        }
        let issuer = match self.origin {
            ApprovalOrigin::TrustedLocalUserUi => GrantIssuer::TrustedLocalUser,
            ApprovalOrigin::PreconfiguredLocalPolicy => GrantIssuer::PreconfiguredLocalPolicy,
            _ => {
                return Err(CoreError::authorization_required(
                    "untrusted origin cannot issue a grant",
                ))
            }
        };
        let grant = ApprovalGrant {
            grant_id: self.grant_id,
            workspace_id: self.workspace_id,
            project_id: self.project_id,
            actor: self.actor,
            action: self.action,
            issuer,
            plan_id: self.plan_id,
            plan_hash: self.plan_hash,
            agent_run_id: self.agent_run_id,
            data_classes: self.data_classes,
            destinations: self.destinations,
            cost_upper_bound: self.cost_upper_bound,
            resource_limits: self.resource_limits,
            issued_at_ms: self.issued_at_ms,
            expires_at_ms: self.expires_at_ms,
            policy_epoch: self.policy_epoch,
            remaining_uses: self.remaining_uses,
            revoked: false,
            revoked_at_ms: None,
        };
        grant.validate()?;
        Ok(grant)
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
