//! Minimal ToolGateway guards shared by external tool transports and the Host.
//!
//! This is the first slice of task 10.4: it centralizes which Host requests
//! require the trusted local approval/import channel and rejects those through
//! the MCP tool entry before dispatch. AgentRun scheduling, locks and full
//! tool-loop auditing remain separate follow-up work.

use crate::agent_run::{AgentRunRecord, AgentRunStatus};
use crate::api::HostRequest;
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::mcp::McpToolCall;

/// Requests that only the trusted local approval/import channel may perform.
///
/// MCP and Agent tool calls must not issue or change approvals, protected
/// settings, content retention or policy epochs.
pub fn request_requires_trusted_approver(request: &HostRequest) -> bool {
    matches!(
        request,
        HostRequest::IssueApprovalGrant(_)
            | HostRequest::RevokeApprovalGrant { .. }
            | HostRequest::CreateImportPlan(_)
            | HostRequest::CreateLocalImportPlan(_)
            | HostRequest::RegisterKnowledgePack(_)
            | HostRequest::RegisterComponentPack(_)
            | HostRequest::SetComponentPackLifecycle(_)
            | HostRequest::InstallHostSkill(_)
            | HostRequest::SetHostSkillLifecycle(_)
            | HostRequest::UpdateWorkspaceSettings(_)
            | HostRequest::StoreAnalysisArtifact(_)
            | HostRequest::RegisterPackDocument(_)
            | HostRequest::RevokeKnowledgeEntry(_)
            | HostRequest::AddContentRetentionRoot(_)
            | HostRequest::RemoveContentRetentionRoot(_)
            | HostRequest::ExecuteContentGc(_)
            | HostRequest::AdvancePolicyEpoch { .. }
            | HostRequest::RecordAcceptanceReview(_)
            | HostRequest::ExportArtifact(_)
            | HostRequest::ProbeCapabilities
    )
}

/// Validates one external MCP high-level tool call and returns the explicit
/// Host request it would dispatch.
///
/// The tool name/arguments still go through the stable catalog mapping and
/// typed argument validation. Requests that require the trusted local
/// approval channel are rejected here, before the Host dispatch.
pub fn authorize_mcp_tool_call(call: &McpToolCall) -> CoreResult<HostRequest> {
    let request = call.to_host_request()?;
    if request_requires_trusted_approver(&request) {
        return Err(CoreError::new(
            ErrorCode::AuthorizationRequired,
            format!(
                "tool {} requires the trusted local approval channel",
                call.name
            ),
        )
        .with_stage("tool_gateway")
        .with_suggestion(
            "use the trusted local approval channel; MCP and Agent tools cannot issue approvals or change protected settings",
        ));
    }
    Ok(request)
}

/// Agent-facing tool gateway: validates the high-level tool call and requires
/// the supplied AgentRun to still be running.
///
/// The caller must pass the freshly reloaded run record; this guard never
/// resumes or cancels a run and never authorizes an approval mutation.
pub fn authorize_agent_tool_call(
    call: &McpToolCall,
    run: &AgentRunRecord,
) -> CoreResult<HostRequest> {
    if run.status != AgentRunStatus::Running {
        return Err(CoreError::validation("agent run is not running")
            .with_stage("tool_gateway")
            .with_suggestion("start or resume the agent run before calling tools"));
    }
    authorize_mcp_tool_call(call)
}
