use crate::agent_run::get_agent_run;
use crate::transaction::within_transaction;
use autov_contracts::api::HostRequest;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::mcp::McpToolCall;
use autov_contracts::ports::UnitOfWork;
use autov_contracts::tool_gateway::authorize_agent_tool_call;

/// Reloads the run-context inputs before admitting an agent tool call.
///
/// The caller supplies only the run id; the project head revision and the
/// authorized job ids are reloaded from the current database state. A stale
/// revision or missing authorized job is rejected with a suggestion to reload
/// the context. Approval mutations remain rejected by the contract guard.
pub fn reload_and_authorize_agent_tool_call(
    uow: &mut dyn UnitOfWork,
    run_id: &str,
    call: &McpToolCall,
) -> CoreResult<HostRequest> {
    let run = get_agent_run(uow, run_id)?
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
        .with_stage("tool_gateway")
        .with_suggestion(
            "reload the current revision, authorization and job state before calling tools",
        ));
    }
    for job_id in &run.authorized_job_ids {
        let job = within_transaction(uow, |repositories| repositories.jobs().get_job(job_id))?;
        if job.is_none() {
            return Err(CoreError::not_found(format!(
                "agent run {} authorized job {} was not found",
                run.run_id, job_id
            ))
            .with_stage("tool_gateway")
            .with_suggestion(
                "reload the current authorization and job state before calling tools",
            ));
        }
    }
    authorize_agent_tool_call(call, &run)
}
