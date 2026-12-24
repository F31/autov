//! Plan observations: estimates, route explanations, and approval snapshots.
//! These records are derived from an immutable Plan and never participate in
//! Plan identity.

use crate::plan::required_authorization_actions;
use crate::transaction::within_transaction;
use autov_contracts::canonical::sha256_hex;
use autov_contracts::capability::CapabilitySnapshot;
use autov_contracts::error::{CoreError, CoreResult};
use autov_contracts::ids::{PlanId, ProjectId, WorkspaceId};
use autov_contracts::plan::{
    MissingRequirement, NodeParameters, PlanEstimate, RouteDecision, RouteSelection,
};
use autov_contracts::policy::{ApprovalGrant, ApprovalSnapshot};
use autov_contracts::ports::UnitOfWork;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};

const ESTIMATOR_VERSION: &str = "autov-static-estimate-v1";
static OBSERVATION_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub fn refresh_plan_estimate(
    uow: &mut dyn UnitOfWork,
    plan_id: &PlanId,
    now_ms: i64,
) -> CoreResult<PlanEstimate> {
    within_transaction(uow, |repositories| {
        let plan = repositories
            .plans()
            .get_plan(plan_id)?
            .ok_or_else(|| CoreError::not_found(format!("plan {plan_id} was not found")))?;
        plan.verify_hash()?;
        let (duration_ms, duration_warning) = estimate_duration_ms(&plan.contract);
        let mut warnings =
            vec!["static estimate computed from the immutable plan contract".to_owned()];
        if let Some(warning) = duration_warning {
            warnings.push(warning);
        }
        let evidence_refs = BTreeSet::from([
            plan.canonical_plan_hash.clone(),
            plan.contract.relevant_capability_snapshot_hash.clone(),
        ]);
        let mut cache_candidates = Vec::new();
        let manifest = match plan.contract.purpose {
            autov_contracts::plan::PlanPurpose::Preview => {
                crate::segment_cache::manifest_from_plan(&plan)?
            }
            autov_contracts::plan::PlanPurpose::Production => {
                crate::segment_cache::manifest_from_production_plan(&plan)?
            }
            _ => None,
        };
        if let Some(manifest) = manifest {
            cache_candidates.push(autov_contracts::content::ContentHash::new(
                manifest.cache_key()?,
            )?);
        }
        let estimate = PlanEstimate {
            estimate_id: observation_id("estimate", plan_id, now_ms),
            plan_id: plan.plan_id.clone(),
            plan_hash: plan.canonical_plan_hash.clone(),
            observed_at_ms: now_ms,
            estimator_version: ESTIMATOR_VERSION.to_owned(),
            estimated_duration_ms: duration_ms,
            peak_memory_mb: Some(plan.contract.resource_limits.memory_mb),
            cost_estimate: plan.contract.cost_upper_bound,
            cache_candidates,
            confidence: if duration_ms.is_some() { 70 } else { 40 },
            warnings,
            evidence_refs: evidence_refs.into_iter().collect(),
        };
        estimate.validate()?;
        repositories.plans().insert_plan_estimate(&estimate)?;
        Ok(estimate)
    })
}

pub fn list_plan_estimates(
    uow: &mut dyn UnitOfWork,
    plan_id: &PlanId,
) -> CoreResult<Vec<PlanEstimate>> {
    within_transaction(uow, |repositories| {
        repositories.plans().list_plan_estimates(plan_id)
    })
}

pub fn diagnose_plan_route(
    uow: &mut dyn UnitOfWork,
    plan_id: &PlanId,
    available: &CapabilitySnapshot,
    now_ms: i64,
) -> CoreResult<RouteDecision> {
    within_transaction(uow, |repositories| {
        let plan = repositories
            .plans()
            .get_plan(plan_id)?
            .ok_or_else(|| CoreError::not_found(format!("plan {plan_id} was not found")))?;
        plan.verify_hash()?;
        let mut routes = Vec::new();
        let mut missing_requirements = Vec::new();
        let mut warnings = Vec::new();
        for node in &plan.contract.graph.nodes {
            let binding = plan
                .contract
                .node_bindings
                .get(&node.node_id)
                .ok_or_else(|| CoreError::validation("plan node has no binding"))?;
            let capability_available = available
                .capabilities
                .iter()
                .any(|capability| capability.capability_id == node.capability);
            let provider = available
                .provider_builds
                .iter()
                .find(|build| build.provider_id == binding.provider_id);
            let plan_build = plan.contract.provider_builds.get(&binding.provider_id);
            let provider_version_ok =
                provider.is_some_and(|build| build.version == binding.provider_version);
            let provider_build_ok = provider
                .zip(plan_build)
                .is_some_and(|(available, declared)| available.build_hash == declared.build_hash);
            let provider_available = provider_version_ok && provider_build_ok;
            if !capability_available {
                missing_requirements.push(MissingRequirement {
                    node_id: Some(node.node_id.clone()),
                    code: "capability_unavailable".to_owned(),
                    detail: format!(
                        "capability {} is not supported by the current capability snapshot",
                        node.capability.as_str()
                    ),
                });
            }
            if !provider_version_ok {
                missing_requirements.push(MissingRequirement {
                    node_id: Some(node.node_id.clone()),
                    code: "provider_unavailable".to_owned(),
                    detail: format!(
                        "provider {}@{} is not installed or healthy",
                        binding.provider_id, binding.provider_version
                    ),
                });
            } else if !provider_build_ok {
                missing_requirements.push(MissingRequirement {
                    node_id: Some(node.node_id.clone()),
                    code: "provider_build_mismatch".to_owned(),
                    detail: format!(
                        "provider {}@{} is installed with a different build than the plan",
                        binding.provider_id, binding.provider_version
                    ),
                });
            }
            routes.push(RouteSelection {
                node_id: node.node_id.clone(),
                capability: node.capability,
                provider_id: binding.provider_id.clone(),
                provider_version: binding.provider_version.clone(),
                available: capability_available && provider_available,
            });
        }
        for fallback in &plan.contract.fallback_allowlist {
            let available_fallback = available
                .provider_builds
                .iter()
                .any(|build| build.provider_id == fallback.fallback_provider_id);
            if !available_fallback {
                warnings.push(format!(
                    "fallback provider {} for node {} is not available",
                    fallback.fallback_provider_id, fallback.node_id
                ));
            }
        }
        let mut evidence_refs = BTreeSet::from([plan.canonical_plan_hash.clone()]);
        evidence_refs.insert(available.snapshot_hash()?);
        let decision = RouteDecision {
            decision_id: observation_id("route", plan_id, now_ms),
            plan_id: plan.plan_id.clone(),
            plan_hash: plan.canonical_plan_hash.clone(),
            observed_at_ms: now_ms,
            routes,
            missing_requirements,
            warnings,
            evidence_refs: evidence_refs.into_iter().collect(),
        };
        decision.validate()?;
        repositories.plans().insert_route_decision(&decision)?;
        Ok(decision)
    })
}

pub fn list_route_decisions(
    uow: &mut dyn UnitOfWork,
    plan_id: &PlanId,
) -> CoreResult<Vec<RouteDecision>> {
    within_transaction(uow, |repositories| {
        repositories.plans().list_route_decisions(plan_id)
    })
}

pub fn approval_snapshot(
    uow: &mut dyn UnitOfWork,
    plan_id: &PlanId,
    now_ms: i64,
) -> CoreResult<ApprovalSnapshot> {
    within_transaction(uow, |repositories| {
        let plan = repositories
            .plans()
            .get_plan(plan_id)?
            .ok_or_else(|| CoreError::not_found(format!("plan {plan_id} was not found")))?;
        plan.verify_hash()?;
        let workspace_id = plan.contract.scope.workspace_id();
        let policy_epoch = repositories.policy().policy_epoch(workspace_id)?;
        let required_actions = required_authorization_actions(&plan.contract);
        let grants = repositories.policy().list_grants_for_plan(plan_id)?;
        let project_id = plan.contract.scope.project_id();
        let missing_actions = required_actions
            .iter()
            .filter(|action| {
                !grants.iter().any(|grant| {
                    grant_satisfies(
                        grant,
                        action,
                        &plan.canonical_plan_hash,
                        workspace_id,
                        project_id,
                        policy_epoch,
                        now_ms,
                    )
                })
            })
            .copied()
            .collect::<BTreeSet<_>>();
        let snapshot = ApprovalSnapshot {
            snapshot_id: observation_id("approval", plan_id, now_ms),
            plan_id: plan.plan_id.clone(),
            plan_hash: plan.canonical_plan_hash.clone(),
            policy_epoch,
            required_actions: required_actions.into_iter().collect(),
            grants,
            complete: missing_actions.is_empty(),
            missing_actions,
            captured_at_ms: now_ms,
        };
        snapshot.validate()?;
        Ok(snapshot)
    })
}

fn grant_satisfies(
    grant: &ApprovalGrant,
    action: &autov_contracts::policy::AuthorizationAction,
    plan_hash: &autov_contracts::content::ContentHash,
    workspace_id: &WorkspaceId,
    project_id: Option<&ProjectId>,
    policy_epoch: u64,
    now_ms: i64,
) -> bool {
    grant.action == *action
        && &grant.workspace_id == workspace_id
        && grant.project_id.as_ref() == project_id
        && grant.plan_hash.as_ref() == Some(plan_hash)
        && grant.policy_epoch == policy_epoch
        && !grant.revoked
        && grant.remaining_uses > 0
        && grant.issued_at_ms <= now_ms
        && grant.expires_at_ms.is_none_or(|expires| now_ms <= expires)
}

fn estimate_duration_ms(
    contract: &autov_contracts::plan::PlanContract,
) -> (Option<u64>, Option<String>) {
    for node in &contract.graph.nodes {
        if let NodeParameters::RenderScene2D { spec } = &node.parameters {
            let frames = u128::from(spec.frame_range.frame_count);
            let num = u128::from(spec.fps.num);
            let den = u128::from(spec.fps.den);
            if num > 0 {
                if let Some(milliseconds) = frames
                    .checked_mul(den)
                    .and_then(|value| value.checked_mul(1_000))
                    .map(|value| value / num)
                    .and_then(|value| u64::try_from(value).ok())
                {
                    return (Some(milliseconds), None);
                }
            }
            return (
                None,
                Some("duration estimate overflowed the supported range".to_owned()),
            );
        }
    }
    (
        None,
        Some("duration estimate unavailable from the plan graph".to_owned()),
    )
}

fn observation_id(prefix: &str, plan_id: &PlanId, now_ms: i64) -> String {
    let sequence = OBSERVATION_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let raw = format!(
        "{prefix}|{plan_id}|{now_ms}|{}|{sequence}",
        std::process::id()
    );
    let digest = sha256_hex(raw.as_bytes());
    format!("{prefix}-{}", &digest[..24])
}
