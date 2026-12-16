use crate::compiler::{compile_probe, compile_production, ProductionCompileInput};
use crate::ids::{job_id_for, plan_id_for_hash};
use crate::transaction::within_transaction;
use autov_contracts::capability::FileSource;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{PlanId, ProjectId, RevisionId, WorkspaceId};
use autov_contracts::job::{Job, JobKind, JobProgress, JobState};
use autov_contracts::plan::{EffectKind, PlanBody, PlanContract, PlanEnvelope, PlanScope};
use autov_contracts::ports::UnitOfWork;
use autov_contracts::project::validate_idempotency_key;

#[derive(Debug, Clone, PartialEq)]
pub struct StartJobResult {
    pub job: Job,
    pub created: bool,
}

/// Persists a validated PlanContract under a deterministic plan id derived
/// from its canonical hash. Re-creating the exact same contract is idempotent.
pub fn create_plan(uow: &mut dyn UnitOfWork, contract: PlanContract) -> CoreResult<PlanEnvelope> {
    contract.validate()?;
    let hash = contract.canonical_hash()?;
    let plan_id = plan_id_for_hash(hash.as_str())?;
    let envelope = PlanEnvelope::new(plan_id.clone(), contract)?;
    within_transaction(uow, |repositories| {
        if let Some(existing) = repositories.plans().get_plan(&plan_id)? {
            if existing.canonical_plan_hash != envelope.canonical_plan_hash {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    "plan id collision with a different plan hash",
                ));
            }
            return Ok(existing);
        }
        validate_plan_scope(repositories, &envelope.contract)?;
        repositories.plans().insert_plan(&envelope)?;
        Ok(envelope)
    })
}

pub fn get_plan(uow: &mut dyn UnitOfWork, plan_id: &PlanId) -> CoreResult<Option<PlanEnvelope>> {
    within_transaction(uow, |repositories| repositories.plans().get_plan(plan_id))
}

/// Resolves the requested (or current head) revision, compiles it with the
/// pure M0 production compiler and stores the resulting immutable plan.
pub fn create_production_plan(
    uow: &mut dyn UnitOfWork,
    project_id: &ProjectId,
    revision_id: Option<&RevisionId>,
    input: &ProductionCompileInput,
) -> CoreResult<PlanEnvelope> {
    let project = crate::project::get_project(uow, project_id)?
        .ok_or_else(|| CoreError::not_found(format!("project {project_id} not found")))?;
    let selected_revision_id = revision_id
        .cloned()
        .unwrap_or_else(|| project.head_revision_id.clone());
    let revision = crate::project::get_revision(uow, &selected_revision_id)?.ok_or_else(|| {
        CoreError::not_found(format!("revision {selected_revision_id} not found"))
    })?;
    let contract = compile_production(&project, &revision, input)?;
    create_plan(uow, contract)
}

/// Compiles and stores a workspace OperationPlan for a local media probe.
pub fn create_probe_plan(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    source: FileSource,
) -> CoreResult<PlanEnvelope> {
    let contract = compile_probe(workspace_id, &source)?;
    create_plan(uow, contract)
}

/// Starts a job for an already persisted plan. The deterministic job id
/// (workspace/project, actor, idempotency key) makes repeated starts return
/// the same Job. Different parameters under the same key are rejected.
pub fn start_job(
    uow: &mut dyn UnitOfWork,
    plan_id: &PlanId,
    actor: &str,
    idempotency_key: &str,
    now_ms: i64,
) -> CoreResult<StartJobResult> {
    if actor.trim().is_empty() {
        return Err(CoreError::validation("job actor must not be empty"));
    }
    validate_idempotency_key(idempotency_key)?;
    within_transaction(uow, |repositories| {
        let plan = repositories
            .plans()
            .get_plan(plan_id)?
            .ok_or_else(|| CoreError::not_found(format!("plan {plan_id} not found")))?;
        plan.verify_hash()?;
        let workspace_id = plan.contract.scope.workspace_id().as_str();
        let project_id = plan
            .contract
            .scope
            .project_id()
            .map(|id| id.as_str().to_owned());
        let job_id = job_id_for(workspace_id, project_id.as_deref(), actor, idempotency_key)?;
        if let Some(existing) = repositories.jobs().get_job(&job_id)? {
            if existing.plan_id == plan.plan_id && existing.plan_hash == plan.canonical_plan_hash {
                return Ok(StartJobResult {
                    job: existing,
                    created: false,
                });
            }
            return Err(CoreError::idempotency_conflict(
                "job idempotency key was reused for a different plan",
            ));
        }
        ensure_local_m0_authorized(&plan.contract)?;
        let kind = match &plan.contract.body {
            PlanBody::Operation(_) => JobKind::Operation,
            PlanBody::Preparation(_) => JobKind::Preparation,
            PlanBody::Production(_) => JobKind::Production,
        };
        let total_nodes = u32::try_from(plan.contract.graph.nodes.len()).map_err(|_| {
            CoreError::new(ErrorCode::PlanLimitReached, "plan node count exceeds u32")
        })?;
        let job = Job {
            job_id: job_id.clone(),
            plan_id: plan.plan_id.clone(),
            plan_hash: plan.canonical_plan_hash.clone(),
            kind,
            state: JobState::Queued,
            progress: JobProgress {
                completed_nodes: 0,
                total_nodes,
                phase: None,
                indeterminate: false,
            },
            cancel_requested: false,
            aggregate_version: 1,
            created_at_ms: now_ms,
            updated_at_ms: now_ms,
            terminal_reason: None,
        };
        job.validate()?;
        repositories.jobs().insert_job(&job)?;
        Ok(StartJobResult { job, created: true })
    })
}

fn validate_plan_scope(
    repositories: &mut dyn autov_contracts::ports::Repositories,
    contract: &PlanContract,
) -> CoreResult<()> {
    match &contract.scope {
        PlanScope::Workspace { .. } => {
            if matches!(contract.body, PlanBody::Production(_)) {
                return Err(CoreError::new(
                    ErrorCode::InvalidPlanScope,
                    "Production plan requires Project scope",
                ));
            }
            if let PlanBody::Preparation(spec) = &contract.body {
                if spec.adoption_target_base_revision.is_some() {
                    return Err(CoreError::new(
                        ErrorCode::InvalidPlanScope,
                        "adoption-target preparation requires Project scope",
                    ));
                }
            }
        }
        PlanScope::Project {
            workspace_id,
            project_id,
        } => {
            let project = repositories
                .projects()
                .get_project(project_id)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::InvalidPlanScope,
                        format!("project {project_id} does not exist"),
                    )
                })?;
            if &project.workspace_id != workspace_id {
                return Err(CoreError::new(
                    ErrorCode::InvalidPlanScope,
                    "plan workspace does not match project workspace",
                ));
            }
            match &contract.body {
                PlanBody::Production(spec) => {
                    let revision = repositories
                        .revisions()
                        .get_revision(&spec.revision_id)?
                        .ok_or_else(|| {
                            CoreError::new(
                                ErrorCode::InvalidPlanScope,
                                format!("production revision {} does not exist", spec.revision_id),
                            )
                        })?;
                    if &revision.project_id != project_id {
                        return Err(CoreError::new(
                            ErrorCode::InvalidPlanScope,
                            "production revision belongs to another project",
                        ));
                    }
                }
                PlanBody::Preparation(spec) => {
                    if let Some(base_revision_id) = &spec.adoption_target_base_revision {
                        let revision = repositories
                            .revisions()
                            .get_revision(base_revision_id)?
                            .ok_or_else(|| {
                                CoreError::new(
                                    ErrorCode::InvalidPlanScope,
                                    format!(
                                        "adoption target revision {base_revision_id} does not exist"
                                    ),
                                )
                            })?;
                        if &revision.project_id != project_id {
                            return Err(CoreError::new(
                                ErrorCode::InvalidPlanScope,
                                "adoption target revision belongs to another project",
                            ));
                        }
                    }
                }
                PlanBody::Operation(_) => {}
            }
        }
    }
    Ok(())
}

fn ensure_local_m0_authorized(contract: &PlanContract) -> CoreResult<()> {
    let only_local_effects = contract.effects.iter().all(|effect| {
        matches!(
            effect,
            EffectKind::LocalCompute | EffectKind::LocalFileWrite
        )
    });
    if !only_local_effects
        || !contract.approved_data_destinations.is_empty()
        || contract.cost_upper_bound != 0
    {
        return Err(CoreError::authorization_required(
            "M0 job start currently permits only local compute/local file write plans \
             with zero external cost and no external destinations",
        ));
    }
    Ok(())
}
