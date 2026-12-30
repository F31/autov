use crate::transaction::within_transaction;
use autov_contracts::agent_run::{AgentRunRecord, AgentRunStepRequest};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::ProjectId;
use autov_contracts::ports::UnitOfWork;

pub fn create_agent_run(
    uow: &mut dyn UnitOfWork,
    run: &AgentRunRecord,
) -> CoreResult<AgentRunRecord> {
    run.validate()?;
    within_transaction(uow, |repositories| {
        repositories.agent_activity().insert_agent_run(run)
    })?;
    Ok(run.clone())
}

pub fn get_agent_run(uow: &mut dyn UnitOfWork, run_id: &str) -> CoreResult<Option<AgentRunRecord>> {
    within_transaction(uow, |repositories| {
        repositories.agent_activity().get_agent_run(run_id)
    })
}

pub fn update_agent_run(
    uow: &mut dyn UnitOfWork,
    run: &AgentRunRecord,
) -> CoreResult<AgentRunRecord> {
    run.validate()?;
    within_transaction(uow, |repositories| {
        repositories.agent_activity().update_agent_run(run)
    })?;
    Ok(run.clone())
}

pub fn list_agent_runs_for_project(
    uow: &mut dyn UnitOfWork,
    project_id: &ProjectId,
) -> CoreResult<Vec<AgentRunRecord>> {
    within_transaction(uow, |repositories| {
        repositories
            .agent_activity()
            .list_agent_runs_for_project(project_id)
    })
}

pub fn record_agent_run_step(
    uow: &mut dyn UnitOfWork,
    request: &AgentRunStepRequest,
    now_ms: i64,
) -> CoreResult<AgentRunRecord> {
    if request.run_id.trim().is_empty() {
        return Err(CoreError::validation("agent run step requires a run id"));
    }
    let mut run = get_agent_run(uow, &request.run_id)?.ok_or_else(|| {
        CoreError::not_found(format!("agent run {} was not found", request.run_id))
    })?;
    run.record_step(
        request.succeeded,
        request.elapsed_delta_ms,
        request.cost_delta_units,
        now_ms,
    )?;
    update_agent_run(uow, &run)
}

pub fn resume_agent_run_after_reload(
    uow: &mut dyn UnitOfWork,
    run_id: &str,
    now_ms: i64,
) -> CoreResult<AgentRunRecord> {
    let mut run = get_agent_run(uow, run_id)?
        .ok_or_else(|| CoreError::not_found(format!("agent run {run_id} was not found")))?;
    let project = within_transaction(uow, |repositories| {
        repositories.projects().get_project(&run.project_id)
    })?
    .ok_or_else(|| {
        CoreError::not_found(format!(
            "agent run {} project {} was not found",
            run.run_id, run.project_id
        ))
    })?;
    if project.head_revision_id != run.revision_id {
        return Err(CoreError::new(
            ErrorCode::RevisionConflict,
            format!(
                "agent run {} references revision {} but project head is {}",
                run.run_id, run.revision_id, project.head_revision_id
            ),
        )
        .with_stage("agent_run.reload")
        .with_suggestion(
            "reload the current revision, authorization and job state before resuming the agent run",
        ));
    }
    ensure_agent_run_authorized_jobs(
        uow,
        &run,
        &project,
        "agent_run.reload",
        "reload the current authorization and job state before resuming the agent run",
    )?;
    run.resume_after_reload(now_ms)?;
    update_agent_run(uow, &run)
}

pub fn ensure_agent_run_authorized_jobs(
    uow: &mut dyn UnitOfWork,
    run: &AgentRunRecord,
    project: &autov_contracts::project::Project,
    stage: &str,
    suggestion: &str,
) -> CoreResult<()> {
    for job_id in &run.authorized_job_ids {
        let job = within_transaction(uow, |repositories| repositories.jobs().get_job(job_id))?;
        let Some(job) = job else {
            return Err(CoreError::not_found(format!(
                "agent run {} authorized job {} was not found",
                run.run_id, job_id
            ))
            .with_stage(stage)
            .with_suggestion(suggestion));
        };
        let plan = within_transaction(uow, |repositories| {
            repositories.plans().get_plan(&job.plan_id)
        })?;
        let Some(plan) = plan else {
            return Err(CoreError::not_found(format!(
                "agent run {} authorized job {} plan {} was not found",
                run.run_id, job_id, job.plan_id
            ))
            .with_stage(stage)
            .with_suggestion(suggestion));
        };
        plan.verify_hash()?;
        if job.plan_hash != plan.canonical_plan_hash {
            return Err(CoreError::new(
                ErrorCode::PlanStructure,
                format!(
                    "agent run {} authorized job {} plan hash does not match the stored plan",
                    run.run_id, job_id
                ),
            )
            .with_stage(stage)
            .with_suggestion(suggestion));
        }
        if plan.contract.scope.workspace_id() != &project.workspace_id
            || plan.contract.scope.project_id() != Some(&run.project_id)
        {
            return Err(CoreError::new(
                ErrorCode::AuthorizationRequired,
                format!(
                    "agent run {} authorized job {} is outside the run project scope",
                    run.run_id, job_id
                ),
            )
            .with_stage(stage)
            .with_suggestion(suggestion));
        }
    }
    Ok(())
}
