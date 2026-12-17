use crate::transaction::within_transaction;
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{GrantId, JobId, ProjectId, WorkspaceId};
use autov_contracts::policy::{
    ApprovalGrant, AuthorizationAction, BudgetEntry, BudgetState, GrantIssueRequest, PolicyDecision,
};
use autov_contracts::ports::{Repositories, UnitOfWork};
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub struct AuthorizationCheck {
    pub workspace_id: WorkspaceId,
    pub project_id: Option<ProjectId>,
    pub actor: String,
    pub action: AuthorizationAction,
    pub plan_hash: ContentHash,
    pub agent_run_id: Option<String>,
    pub cost: i64,
    pub destinations: BTreeSet<String>,
    pub data_classes: BTreeSet<String>,
    pub now_ms: i64,
    pub policy_epoch: u64,
}

/// Trusted issuance only: the request carries request-side provenance and
/// conversion rejects Agent/MCP/Skill/Knowledge/Template origins.
pub fn issue_grant(
    uow: &mut dyn UnitOfWork,
    request: GrantIssueRequest,
) -> CoreResult<ApprovalGrant> {
    let grant = request.into_grant()?;
    within_transaction(uow, |repositories| {
        let current_epoch = repositories.policy().policy_epoch(&grant.workspace_id)?;
        if grant.policy_epoch != current_epoch {
            return Err(CoreError::new(
                ErrorCode::PolicyEpochStale,
                format!(
                    "grant policy epoch {} does not match current epoch {}",
                    grant.policy_epoch, current_epoch
                ),
            ));
        }
        repositories.policy().insert_grant(&grant)
    })?;
    Ok(grant)
}

pub fn current_policy_epoch(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
) -> CoreResult<u64> {
    within_transaction(uow, |repositories| {
        repositories.policy().policy_epoch(workspace_id)
    })
}

pub fn advance_policy_epoch(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    expected_epoch: u64,
) -> CoreResult<u64> {
    if expected_epoch == 0 {
        return Err(CoreError::validation(
            "expected policy epoch must be positive",
        ));
    }
    let next_epoch = expected_epoch
        .checked_add(1)
        .ok_or_else(|| CoreError::validation("policy epoch cannot be advanced beyond u64"))?;
    within_transaction(uow, |repositories| {
        if !repositories
            .policy()
            .advance_policy_epoch(workspace_id, expected_epoch, next_epoch)?
        {
            return Err(CoreError::new(
                ErrorCode::PolicyEpochStale,
                "policy epoch changed; reload before advancing",
            ));
        }
        Ok(next_epoch)
    })
}

/// Pure authorization decision for one action. Local compute and managed
/// workspace writes are local defaults; every other action requires a grant.
pub fn authorize_action(
    check: &AuthorizationCheck,
    grant: Option<&ApprovalGrant>,
) -> PolicyDecision {
    if check.action.is_local_default() {
        return PolicyDecision::allow(None);
    }
    let Some(grant) = grant else {
        return PolicyDecision::deny(CoreError::authorization_required(
            "this action requires an explicit ApprovalGrant",
        ));
    };
    authorize_grant(grant, check)
}

pub fn authorize_grant(grant: &ApprovalGrant, check: &AuthorizationCheck) -> PolicyDecision {
    if grant.action != check.action {
        return PolicyDecision::deny(CoreError::authorization_required(
            "grant action does not match the requested action",
        ));
    }
    if grant.actor != check.actor || grant.workspace_id != check.workspace_id {
        return PolicyDecision::deny(CoreError::authorization_required(
            "grant identity/workspace does not match the caller",
        ));
    }
    if grant.project_id != check.project_id {
        return PolicyDecision::deny(CoreError::authorization_required(
            "grant project scope does not match the request",
        ));
    }
    let bound_to_plan = grant
        .plan_hash
        .as_ref()
        .is_some_and(|hash| hash == &check.plan_hash);
    let bound_to_agent_run = grant
        .agent_run_id
        .as_ref()
        .zip(check.agent_run_id.as_ref())
        .is_some_and(|(left, right)| left == right);
    if !bound_to_plan && !bound_to_agent_run {
        return PolicyDecision::deny(CoreError::authorization_required(
            "grant is not bound to the requested plan or AgentRun",
        ));
    }
    if !check.data_classes.is_subset(&grant.data_classes) {
        return PolicyDecision::deny(CoreError::authorization_required(
            "requested data classes exceed the grant scope",
        ));
    }
    if !check.destinations.is_subset(&grant.destinations) {
        return PolicyDecision::deny(CoreError::authorization_required(
            "requested destinations exceed the grant scope",
        ));
    }
    if check.cost < 0 || check.cost > grant.cost_upper_bound {
        return PolicyDecision::deny(CoreError::new(
            ErrorCode::BudgetExceeded,
            "requested cost exceeds the grant upper bound",
        ));
    }
    if grant.policy_epoch != check.policy_epoch {
        return PolicyDecision::deny(CoreError::new(
            ErrorCode::PolicyEpochStale,
            "grant belongs to an older policy epoch",
        ));
    }
    if grant.revoked {
        return PolicyDecision::deny(CoreError::new(
            ErrorCode::AuthorizationRevoked,
            "grant has been revoked",
        ));
    }
    if grant
        .expires_at_ms
        .is_some_and(|expires| check.now_ms > expires)
    {
        return PolicyDecision::deny(CoreError::new(
            ErrorCode::AuthorizationExpired,
            "grant has expired",
        ));
    }
    if check.now_ms < grant.issued_at_ms {
        return PolicyDecision::deny(CoreError::authorization_required("grant is not yet valid"));
    }
    if grant.remaining_uses == 0 {
        return PolicyDecision::deny(CoreError::new(
            ErrorCode::AuthorizationExhausted,
            "grant has no remaining uses",
        ));
    }
    PolicyDecision::allow(Some(grant.grant_id.clone()))
}

/// Atomically validates a grant, decrements its remaining uses and records a
/// reserved budget entry. SQLite `BEGIN IMMEDIATE` serializes concurrent
/// consumers; only the transactions that see remaining uses may succeed.
pub fn consume_grant(
    uow: &mut dyn UnitOfWork,
    grant_id: &GrantId,
    check: &AuthorizationCheck,
) -> CoreResult<BudgetEntry> {
    within_transaction(uow, |repositories| {
        let (grant, remaining_before) = consume_grant_use(repositories, grant_id, check)?;
        let entry = BudgetEntry {
            entry_id: format!(
                "budget-{}-{}-{remaining_before}",
                grant.grant_id,
                &check.plan_hash.as_str()[..16]
            ),
            grant_id: grant.grant_id.clone(),
            plan_hash: check.plan_hash.clone(),
            amount: check.cost,
            state: BudgetState::Reserved,
            created_at_ms: check.now_ms,
        };
        repositories.policy().insert_budget_entry(&entry)?;
        Ok(entry)
    })
}

/// Consumes one grant use inside an existing Unit of Work transaction and
/// returns the updated grant plus its pre-consumption remaining-use count.
pub(crate) fn consume_grant_use(
    repositories: &mut dyn Repositories,
    grant_id: &GrantId,
    check: &AuthorizationCheck,
) -> CoreResult<(ApprovalGrant, u32)> {
    if check.cost < 0 {
        return Err(CoreError::validation(
            "authorization cost must not be negative",
        ));
    }
    let mut grant = repositories
        .policy()
        .get_grant(grant_id)?
        .ok_or_else(|| CoreError::not_found(format!("grant {grant_id} not found")))?;
    let decision = authorize_grant(&grant, check);
    if !decision.allowed {
        return Err(decision
            .error
            .unwrap_or_else(|| CoreError::authorization_required("grant authorization failed")));
    }
    let remaining_before = grant.remaining_uses;
    grant.remaining_uses = remaining_before.saturating_sub(1);
    repositories.policy().update_grant(&grant)?;
    Ok((grant, remaining_before))
}

pub fn revoke_grant(
    uow: &mut dyn UnitOfWork,
    grant_id: &GrantId,
    now_ms: i64,
) -> CoreResult<ApprovalGrant> {
    within_transaction(uow, |repositories| {
        let mut grant = repositories
            .policy()
            .get_grant(grant_id)?
            .ok_or_else(|| CoreError::not_found(format!("grant {grant_id} not found")))?;
        if !grant.revoked {
            grant.revoked = true;
            grant.revoked_at_ms = Some(now_ms);
            repositories.policy().update_grant(&grant)?;
        }
        Ok(grant)
    })
}

pub fn mark_budget_unknown(uow: &mut dyn UnitOfWork, entry_id: &str) -> CoreResult<BudgetEntry> {
    transition_budget(uow, entry_id, BudgetState::Unknown)
}

pub fn commit_budget(uow: &mut dyn UnitOfWork, entry_id: &str) -> CoreResult<BudgetEntry> {
    transition_budget(uow, entry_id, BudgetState::Committed)
}

pub fn release_budget(uow: &mut dyn UnitOfWork, entry_id: &str) -> CoreResult<BudgetEntry> {
    transition_budget(uow, entry_id, BudgetState::Released)
}

fn transition_budget(
    uow: &mut dyn UnitOfWork,
    entry_id: &str,
    next: BudgetState,
) -> CoreResult<BudgetEntry> {
    within_transaction(uow, |repositories| {
        transition_budget_in_repositories(repositories, entry_id, next)
    })
}

pub(crate) fn transition_budget_in_repositories(
    repositories: &mut dyn Repositories,
    entry_id: &str,
    next: BudgetState,
) -> CoreResult<BudgetEntry> {
    let mut entry = repositories
        .policy()
        .get_budget_entry(entry_id)?
        .ok_or_else(|| CoreError::not_found(format!("budget entry {entry_id} not found")))?;
    let allowed = matches!(
        (entry.state, next),
        (
            BudgetState::Reserved,
            BudgetState::Committed | BudgetState::Released | BudgetState::Unknown
        ) | (
            BudgetState::Unknown,
            BudgetState::Committed | BudgetState::Released | BudgetState::Unknown
        )
    );
    if !allowed {
        return Err(CoreError::validation(format!(
            "invalid budget transition {:?} -> {:?}",
            entry.state, next
        )));
    }
    entry.state = next;
    repositories.policy().update_budget_entry(&entry)?;
    Ok(entry)
}

pub(crate) fn budget_entry_id_for_job(job_id: &JobId, plan_hash: &ContentHash) -> String {
    format!("budget-{}-{}", job_id, &plan_hash.as_str()[..16])
}
