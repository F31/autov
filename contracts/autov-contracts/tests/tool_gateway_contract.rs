use autov_contracts::agent_run::{AgentRunLimits, AgentRunMode, AgentRunRecord};
use autov_contracts::api::HostRequest;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{JobId, ProjectId, RevisionId};
use autov_contracts::mcp::McpToolCall;
use autov_contracts::tool_gateway::{
    authorize_agent_tool_call, authorize_mcp_tool_call, request_requires_trusted_approver,
};

#[test]
fn tool_gateway_allows_read_tools_and_rejects_trusted_approval_mutations() {
    let get_job = McpToolCall {
        name: "get_job".to_owned(),
        arguments: serde_json::json!({ "job_id": "job-gateway" }),
    };
    let request = authorize_mcp_tool_call(&get_job).expect("read tool is allowed");
    assert!(matches!(request, HostRequest::GetJob { .. }));

    let observation = McpToolCall {
        name: "get_job_observation".to_owned(),
        arguments: serde_json::json!({
            "scope": { "actor": "agent", "workspace_id": "default" },
            "job_id": "job-gateway"
        }),
    };
    let request = authorize_mcp_tool_call(&observation).expect("observation tool is allowed");
    assert!(matches!(request, HostRequest::GetJobObservation(_)));

    let recipe_proposal = McpToolCall {
        name: "preview_recipe_proposal".to_owned(),
        arguments: serde_json::json!({
            "workspace_id": "default",
            "project_id": "recipe-gateway-project",
            "actor_id": "agent",
            "base_revision_id": "recipe-gateway-base",
            "recipe_id": "recipe.training.explainer",
            "recipe_version": "1.0.0",
            "slot_assignments": []
        }),
    };
    let request = authorize_mcp_tool_call(&recipe_proposal)
        .expect("recipe proposal preview is a normal proposal tool");
    assert!(matches!(request, HostRequest::PreviewRecipeProposal(_)));

    let import = McpToolCall {
        name: "create_local_import_plan".to_owned(),
        arguments: serde_json::json!({
            "source_path": "C:/tmp/gateway-probe.mp4",
            "purpose": "import_for_editing",
            "access_right_confirmed": true,
            "use_right_confirmed": true,
            "declarant": "agent",
            "max_bytes": 10000000,
            "acquired_at_ms": 1000
        }),
    };
    let error = authorize_mcp_tool_call(&import)
        .expect_err("MCP cannot issue a trusted approval/import request");
    assert_eq!(error.code, ErrorCode::AuthorizationRequired);
    assert_eq!(error.stage.as_deref(), Some("tool_gateway"));
    assert!(error
        .suggestion
        .as_deref()
        .is_some_and(|suggestion| suggestion.contains("trusted local approval channel")));

    let job_id = JobId::new("job-gateway").expect("job id");
    assert!(!request_requires_trusted_approver(&HostRequest::GetJob {
        job_id
    }));
    assert!(request_requires_trusted_approver(
        &HostRequest::ProbeCapabilities
    ));
}

#[test]
fn tool_gateway_rejects_unknown_tools_and_invalid_arguments() {
    for escape in ["execute", "inspect", "unknown_tool"] {
        let error = authorize_mcp_tool_call(&McpToolCall {
            name: escape.to_owned(),
            arguments: serde_json::json!({}),
        })
        .expect_err("unmapped tool must be rejected");
        assert_eq!(error.code, ErrorCode::UnsupportedOperation);
    }
    let error = authorize_mcp_tool_call(&McpToolCall {
        name: "get_job".to_owned(),
        arguments: serde_json::json!({ "job_id": 42 }),
    })
    .expect_err("invalid arguments must fail before dispatch");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn tool_gateway_requires_a_running_agent_run_for_agent_tool_calls() {
    let mut run = AgentRunRecord::new(
        "run-gateway".to_owned(),
        ProjectId::new("project-gateway").expect("project id"),
        RevisionId::new("revision-gateway").expect("revision id"),
        AgentRunMode::Assisted,
        AgentRunLimits {
            max_steps: 10,
            max_elapsed_ms: 10_000,
            max_cost_units: 1_000,
            max_consecutive_failures: 2,
        },
        Vec::new(),
        1_000,
    )
    .expect("agent run");
    let get_job = McpToolCall {
        name: "get_job".to_owned(),
        arguments: serde_json::json!({ "job_id": "job-gateway" }),
    };
    assert!(authorize_agent_tool_call(&get_job, &run).is_ok());
    let approval_call = McpToolCall {
        name: "create_local_import_plan".to_owned(),
        arguments: serde_json::json!({
            "source_path": "C:/tmp/gateway-probe.mp4",
            "purpose": "import_for_editing",
            "access_right_confirmed": true,
            "use_right_confirmed": true,
            "declarant": "agent",
            "max_bytes": 10000000,
            "acquired_at_ms": 1000
        }),
    };
    let error = authorize_agent_tool_call(&approval_call, &run)
        .expect_err("a running agent must not issue approval requests");
    assert_eq!(error.code, ErrorCode::AuthorizationRequired);
    assert_eq!(error.stage.as_deref(), Some("tool_gateway"));
    assert!(error
        .suggestion
        .as_deref()
        .is_some_and(|suggestion| suggestion.contains("trusted local approval channel")));
    run.interrupt(1_100).expect("interrupt run");
    let error =
        authorize_agent_tool_call(&get_job, &run).expect_err("interrupted run must not call tools");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(error.stage.as_deref(), Some("tool_gateway"));
    assert!(error
        .suggestion
        .as_deref()
        .is_some_and(|suggestion| suggestion.contains("resume the agent run")));
    let import = McpToolCall {
        name: "create_local_import_plan".to_owned(),
        arguments: serde_json::json!({
            "source_path": "C:/tmp/gateway-probe.mp4",
            "purpose": "import_for_editing",
            "access_right_confirmed": true,
            "use_right_confirmed": true,
            "declarant": "agent",
            "max_bytes": 10000000,
            "acquired_at_ms": 1000
        }),
    };
    let error =
        authorize_agent_tool_call(&import, &run).expect_err("interrupted run must not call tools");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}
