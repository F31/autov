use crate::transaction::within_transaction;
use autov_contracts::agent_run::AgentRunRecord;
use autov_contracts::error::CoreResult;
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
