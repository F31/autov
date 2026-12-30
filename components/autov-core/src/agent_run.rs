use crate::transaction::within_transaction;
use autov_contracts::agent_run::{AgentRunRecord, AgentRunStepRequest};
use autov_contracts::error::{CoreError, CoreResult};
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
