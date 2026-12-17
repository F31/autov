use crate::compiler::{
    compile_import, compile_local_import, compile_probe, compile_production_with_packs,
    ProductionCompileInput,
};
use crate::component_packs;
use crate::ids::{job_id_for, plan_id_for_hash};
use crate::policy::{budget_entry_id_for_job, consume_grant_use, AuthorizationCheck};
use crate::transaction::within_transaction;
use autov_contracts::capability::{FileSource, LocalImportRequest, SourceFetchRequest};
use autov_contracts::composition::{Composition, LayerContent};
use autov_contracts::content::{
    AssetKind, ContentHash, DatasetSnapshot, MAX_DATASET_SNAPSHOT_BYTES,
};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::events::{EventEnvelope, EVENT_SCHEMA_VERSION, JOB_QUEUED_EVENT};
use autov_contracts::ids::{GrantId, PlanId, ProjectId, RevisionId, WorkspaceId};
use autov_contracts::job::{Job, JobKind, JobProgress, JobState};
use autov_contracts::plan::{
    EffectKind, NodeParameters, PlanBody, PlanContract, PlanEnvelope, PlanScope,
};
use autov_contracts::policy::{AuthorizationAction, BudgetEntry, BudgetState};
use autov_contracts::ports::{BlobStore, UnitOfWork};
use autov_contracts::project::validate_idempotency_key;
use std::collections::{BTreeMap, BTreeSet};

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

/// Resolves the requested (or current head) revision, loads the reviewed
/// component packs and pinned dataset snapshots needed by that revision,
/// compiles with the pure M0 production compiler and stores the resulting
/// immutable plan.
pub fn create_production_plan(
    uow: &mut dyn UnitOfWork,
    blobs: &dyn BlobStore,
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
    let packs = component_packs::manifests_for_composition(uow, &revision.composition)?;
    let datasets = resolve_component_datasets(uow, blobs, &revision.composition)?;
    let contract = compile_production_with_packs(&project, &revision, input, &packs, &datasets)?;
    let render_composition = contract
        .graph
        .nodes
        .iter()
        .find_map(|node| match &node.parameters {
            NodeParameters::RenderScene2D { spec } => Some(&spec.composition),
            _ => None,
        })
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::Internal,
                "compiled production plan is missing its 2D render node",
            )
            .with_stage("plan.production")
        })?;
    validate_production_asset_representations(uow, render_composition)?;
    create_plan(uow, contract)
}

fn resolve_component_datasets(
    uow: &mut dyn UnitOfWork,
    blobs: &dyn BlobStore,
    composition: &Composition,
) -> CoreResult<BTreeMap<ContentHash, DatasetSnapshot>> {
    if composition
        .components
        .iter()
        .all(|instance| instance.data_ref.is_none())
    {
        return Ok(BTreeMap::new());
    }
    let hashes = within_transaction(uow, |repositories| {
        let mut hashes = BTreeSet::new();
        for instance in &composition.components {
            let Some(data_ref) = &instance.data_ref else {
                continue;
            };
            let asset = repositories
                .content()
                .get_asset(&data_ref.asset_id)?
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::MissingInput,
                        format!(
                            "component instance {} data_ref asset {} is missing",
                            instance.instance_id, data_ref.asset_id
                        ),
                    )
                    .with_stage("plan.production.assets")
                })?;
            if asset.kind != AssetKind::DatasetAsset {
                return Err(CoreError::validation(format!(
                    "component instance {} data_ref {} must reference a DatasetAsset",
                    instance.instance_id, data_ref.asset_id
                ))
                .with_stage("plan.production.assets"));
            }
            if asset.content_hash != data_ref.content_hash {
                return Err(CoreError::validation(format!(
                    "component instance {} data_ref {} hash does not match its asset",
                    instance.instance_id, data_ref.asset_id
                ))
                .with_stage("plan.production.assets"));
            }
            let representations = repositories
                .content()
                .list_representations(&data_ref.asset_id)?;
            let production_ready = representations.iter().any(|representation| {
                representation
                    .representation_kind
                    .production_input_allowed()
                    && representation.content_hash == data_ref.content_hash
            });
            if !production_ready {
                return Err(CoreError::validation(format!(
                    "component dataset {} requires an Original or Mezzanine representation",
                    data_ref.asset_id
                ))
                .with_stage("plan.production.assets"));
            }
            hashes.insert(data_ref.content_hash.clone());
        }
        Ok(hashes)
    })?;
    let mut datasets = BTreeMap::new();
    for hash in hashes {
        let bytes = blobs.read(&hash, MAX_DATASET_SNAPSHOT_BYTES)?;
        let snapshot: DatasetSnapshot = serde_json::from_slice(&bytes).map_err(|error| {
            CoreError::new(
                ErrorCode::ValidationFailed,
                format!(
                    "component dataset snapshot {} is not valid JSON: {error}",
                    hash.as_str()
                ),
            )
            .with_stage("plan.production.datasets")
            .with_details(serde_json::json!({ "reason": "dataset_snapshot_invalid" }))
        })?;
        snapshot.validate().map_err(|error| {
            CoreError::new(
                error.code,
                format!(
                    "component dataset snapshot {} is invalid: {}",
                    hash.as_str(),
                    error.message
                ),
            )
            .with_stage("plan.production.datasets")
            .with_details(
                error
                    .details
                    .unwrap_or_else(|| serde_json::json!({ "reason": "dataset_snapshot_invalid" })),
            )
        })?;
        datasets.insert(hash, snapshot);
    }
    Ok(datasets)
}

fn validate_production_asset_representations(
    uow: &mut dyn UnitOfWork,
    composition: &Composition,
) -> CoreResult<()> {
    within_transaction(uow, |repositories| {
        for scene in &composition.scenes {
            for layer in &scene.layers {
                let LayerContent::Image(image) = &layer.content else {
                    continue;
                };
                let asset = repositories
                    .content()
                    .get_asset(&image.asset.asset_id)?
                    .ok_or_else(|| {
                        CoreError::new(
                            ErrorCode::MissingInput,
                            format!(
                                "image layer {} references missing asset {}",
                                layer.id, image.asset.asset_id
                            ),
                        )
                    })?;
                if asset.content_hash != image.asset.content_hash {
                    return Err(CoreError::validation(format!(
                        "image layer {} asset {} hash mismatch",
                        layer.id, image.asset.asset_id
                    )));
                }
                let representations = repositories
                    .content()
                    .list_representations(&image.asset.asset_id)?;
                let production_ready = representations.iter().any(|representation| {
                    representation
                        .representation_kind
                        .production_input_allowed()
                        && representation.content_hash == image.asset.content_hash
                });
                if !production_ready {
                    return Err(CoreError::validation(format!(
                        "production image layer {} asset {} requires an Original or Mezzanine representation",
                        layer.id, image.asset.asset_id
                    ))
                    .with_stage("plan.production.assets"));
                }
            }
        }
        Ok(())
    })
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

/// Compiles and stores a workspace OperationPlan for one authorized direct-link
/// import. Selection of purpose/rights belongs to the Host's trusted local
/// entry point; this use case validates and freezes the resulting contract.
pub fn create_import_plan(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    request: &SourceFetchRequest,
) -> CoreResult<PlanEnvelope> {
    let contract = compile_import(workspace_id, request)?;
    create_plan(uow, contract)
}

/// Compiles and stores a workspace OperationPlan for one explicitly selected
/// local file import. The Plan captures the source fingerprint and rights
/// confirmation; it does not open the file or create project facts.
pub fn create_local_import_plan(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    request: &LocalImportRequest,
) -> CoreResult<PlanEnvelope> {
    let contract = compile_local_import(workspace_id, request)?;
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
    grant_ids: &[GrantId],
    now_ms: i64,
) -> CoreResult<StartJobResult> {
    start_job_inner(
        uow,
        plan_id,
        actor,
        idempotency_key,
        grant_ids,
        now_ms,
        None,
    )
}

/// Typed start entry point for a PreparationPlan.
pub fn start_preparation(
    uow: &mut dyn UnitOfWork,
    plan_id: &PlanId,
    actor: &str,
    idempotency_key: &str,
    grant_ids: &[GrantId],
    now_ms: i64,
) -> CoreResult<StartJobResult> {
    start_job_inner(
        uow,
        plan_id,
        actor,
        idempotency_key,
        grant_ids,
        now_ms,
        Some(JobKind::Preparation),
    )
}

/// Typed start entry point for a ProductionPlan.
pub fn start_production(
    uow: &mut dyn UnitOfWork,
    plan_id: &PlanId,
    actor: &str,
    idempotency_key: &str,
    grant_ids: &[GrantId],
    now_ms: i64,
) -> CoreResult<StartJobResult> {
    start_job_inner(
        uow,
        plan_id,
        actor,
        idempotency_key,
        grant_ids,
        now_ms,
        Some(JobKind::Production),
    )
}

fn start_job_inner(
    uow: &mut dyn UnitOfWork,
    plan_id: &PlanId,
    actor: &str,
    idempotency_key: &str,
    grant_ids: &[GrantId],
    now_ms: i64,
    expected_kind: Option<JobKind>,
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
        let kind = match &plan.contract.body {
            PlanBody::Operation(_) => JobKind::Operation,
            PlanBody::Preparation(_) => JobKind::Preparation,
            PlanBody::Production(_) => JobKind::Production,
        };
        if let Some(expected_kind) = expected_kind {
            if kind != expected_kind {
                return Err(CoreError::validation(format!(
                    "start_{} requires a {:?} plan",
                    match expected_kind {
                        JobKind::Preparation => "preparation",
                        JobKind::Production => "production",
                        JobKind::Operation => "operation",
                    },
                    expected_kind
                )));
            }
        }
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
        authorize_start_grants(repositories, &plan, actor, grant_ids, &job_id, now_ms)?;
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
        let event = EventEnvelope {
            event_id: format!("job-{}-queued-{}", job.job_id, job.aggregate_version),
            event_type: JOB_QUEUED_EVENT.to_owned(),
            schema_version: EVENT_SCHEMA_VERSION,
            aggregate_type: "job".to_owned(),
            aggregate_id: job.job_id.as_str().to_owned(),
            aggregate_version: job.aggregate_version,
            occurred_at_ms: now_ms,
            actor: actor.to_owned(),
            run_context: None,
            causation_id: None,
            correlation_id: None,
            payload_ref: None,
        };
        event.validate()?;
        repositories.outbox().insert_event(&event)?;
        Ok(StartJobResult { job, created: true })
    })
}

pub fn required_authorization_actions(contract: &PlanContract) -> BTreeSet<AuthorizationAction> {
    let mut actions = BTreeSet::new();
    for effect in &contract.effects {
        match effect {
            EffectKind::LocalCompute | EffectKind::LocalFileWrite => {}
            EffectKind::Export => {
                actions.insert(AuthorizationAction::Export);
            }
            EffectKind::Network => {
                actions.insert(AuthorizationAction::Network);
            }
            EffectKind::Paid => {
                actions.insert(AuthorizationAction::Paid);
            }
        }
    }
    if !contract.approved_data_destinations.is_empty() {
        actions.insert(AuthorizationAction::Network);
    }
    if contract.cost_upper_bound > 0 {
        actions.insert(AuthorizationAction::Paid);
    }
    actions
}

fn authorize_start_grants(
    repositories: &mut dyn autov_contracts::ports::Repositories,
    plan: &PlanEnvelope,
    actor: &str,
    grant_ids: &[GrantId],
    job_id: &autov_contracts::ids::JobId,
    now_ms: i64,
) -> CoreResult<()> {
    let required_actions = required_authorization_actions(&plan.contract);
    if required_actions.is_empty() {
        if !grant_ids.is_empty() {
            return Err(CoreError::validation(
                "plan requires no approval grant; unexpected grant_ids were supplied",
            ));
        }
        return Ok(());
    }
    if grant_ids.is_empty() {
        return Err(CoreError::authorization_required(
            "non-local or charged plans require an ApprovalGrant",
        ));
    }
    let mut grants_by_action: BTreeMap<AuthorizationAction, GrantId> = BTreeMap::new();
    for grant_id in grant_ids {
        let grant = repositories
            .policy()
            .get_grant(grant_id)?
            .ok_or_else(|| CoreError::not_found(format!("grant {grant_id} not found")))?;
        if !required_actions.contains(&grant.action) {
            return Err(CoreError::validation(
                "requirement grant action is not required by this plan",
            ));
        }
        if grants_by_action
            .insert(grant.action, grant_id.clone())
            .is_some()
        {
            return Err(CoreError::validation(
                "only one grant per required action may be supplied",
            ));
        }
    }
    let mut budget_grant_id: Option<GrantId> = None;
    let policy_epoch = repositories
        .policy()
        .policy_epoch(plan.contract.scope.workspace_id())?;
    for action in &required_actions {
        let grant_id = grants_by_action.get(action).ok_or_else(|| {
            CoreError::authorization_required(format!(
                "missing ApprovalGrant for required action {action:?}"
            ))
        })?;
        let check = AuthorizationCheck {
            workspace_id: plan.contract.scope.workspace_id().clone(),
            project_id: plan.contract.scope.project_id().cloned(),
            actor: actor.to_owned(),
            action: *action,
            plan_hash: plan.canonical_plan_hash.clone(),
            agent_run_id: None,
            cost: plan.contract.cost_upper_bound,
            destinations: plan.contract.approved_data_destinations.clone(),
            data_classes: BTreeSet::new(),
            now_ms,
            policy_epoch,
        };
        consume_grant_use(repositories, grant_id, &check)?;
        if budget_grant_id.is_none() || *action == AuthorizationAction::Paid {
            budget_grant_id = Some(grant_id.clone());
        }
    }
    let Some(budget_grant_id) = budget_grant_id else {
        return Err(CoreError::new(
            ErrorCode::Internal,
            "required authorization actions were not consumed",
        ));
    };
    let entry = BudgetEntry {
        entry_id: budget_entry_id_for_job(job_id, &plan.canonical_plan_hash),
        grant_id: budget_grant_id,
        plan_hash: plan.canonical_plan_hash.clone(),
        amount: plan.contract.cost_upper_bound,
        state: BudgetState::Reserved,
        created_at_ms: now_ms,
    };
    repositories.policy().insert_budget_entry(&entry)?;
    Ok(())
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
