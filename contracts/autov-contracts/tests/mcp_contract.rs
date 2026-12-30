use autov_contracts::content::ContentHash;
use autov_contracts::ids::JobId;
use autov_contracts::mcp::{
    mcp_catalog_has_duplicate_names, mcp_high_level_tool_catalog, McpJobPollingHandle,
    McpResourceReference, McpTaskMode, McpToolCall, McpToolOutcome, MCP_MAX_TOOL_ARGUMENT_BYTES,
};

#[test]
fn mcp_tool_catalog_is_stable_high_level_and_has_no_inspect_or_execute_escape() {
    let tools = mcp_high_level_tool_catalog();
    assert!(!tools.is_empty());
    assert!(!mcp_catalog_has_duplicate_names(&tools));
    for tool in &tools {
        assert!(!tool.name.trim().is_empty());
        assert!(!tool.summary.trim().is_empty());
        assert!(!tool.name.eq_ignore_ascii_case("inspect"));
        assert!(!tool.name.eq_ignore_ascii_case("execute"));
        assert!(!tool.name.contains("execute"));
        assert!(!tool.name.contains("inspect"));
    }
    assert!(tools
        .iter()
        .any(|tool| tool.name == "start_production" && tool.returns_job));
    assert!(tools.iter().any(|tool| tool.name == "get_job"));
    assert!(tools.iter().any(|tool| tool.name == "get_job_result"));
}

#[test]
fn mcp_tool_calls_reject_large_inline_arguments_and_self_authorization_names() {
    let huge = McpToolCall {
        name: "get_job".to_owned(),
        arguments: serde_json::json!({
            "job_id": "job-large",
            "inline_media": "x".repeat(MCP_MAX_TOOL_ARGUMENT_BYTES)
        }),
    };
    let error = huge
        .to_host_request()
        .expect_err("large inline media must be rejected");
    assert_eq!(error.code, autov_contracts::error::ErrorCode::InvalidInput);
    assert!(error
        .suggestion
        .as_deref()
        .is_some_and(|suggestion| suggestion.contains("reference")));
    for name in [
        "issue_approval_grant",
        "request_plan_approval",
        "revoke_approval_grant",
        "advance_policy_epoch",
    ] {
        let error = McpToolCall {
            name: name.to_owned(),
            arguments: serde_json::json!({}),
        }
        .to_host_request()
        .expect_err("MCP cannot self-authorize");
        assert_eq!(
            error.code,
            autov_contracts::error::ErrorCode::UnsupportedOperation
        );
    }
}

#[test]
fn mcp_tool_calls_map_only_to_explicit_high_level_host_requests() {
    let job_id = JobId::new("job-mcp-call").expect("job id");
    let get_job = McpToolCall {
        name: "get_job".to_owned(),
        arguments: serde_json::json!({ "job_id": job_id.as_str() }),
    }
    .to_host_request()
    .expect("get_job maps");
    assert!(matches!(
        get_job,
        autov_contracts::api::HostRequest::GetJob { .. }
    ));

    let get_result = McpToolCall {
        name: "get_job_result".to_owned(),
        arguments: serde_json::json!({ "job_id": job_id.as_str() }),
    }
    .to_host_request()
    .expect("get_job_result maps");
    assert!(matches!(
        get_result,
        autov_contracts::api::HostRequest::GetJobResult { .. }
    ));

    let candidates = McpToolCall {
        name: "find_recipe_candidates".to_owned(),
        arguments: serde_json::json!({
            "scenario_tags": ["training"],
            "available_inputs": ["script"],
            "available_features": ["2d"]
        }),
    }
    .to_host_request()
    .expect("find_recipe_candidates maps");
    assert!(matches!(
        candidates,
        autov_contracts::api::HostRequest::FindRecipeCandidates(_)
    ));
    let selection = McpToolCall {
        name: "select_recipe".to_owned(),
        arguments: serde_json::json!({
            "actor_id": "mcp-agent",
            "scenario_tags": ["training"],
            "available_inputs": ["script"],
            "available_features": ["2d"]
        }),
    }
    .to_host_request()
    .expect("select_recipe maps");
    assert!(matches!(
        selection,
        autov_contracts::api::HostRequest::SelectRecipe(_)
    ));
    let recipe_plan = McpToolCall {
        name: "plan_recipe".to_owned(),
        arguments: serde_json::json!({
            "workspace_id": "default",
            "project_id": "recipe-mcp-project",
            "actor_id": "mcp-agent",
            "base_revision_id": "recipe-mcp-base",
            "scenario_tags": ["training"],
            "available_inputs": ["script"],
            "available_features": ["2d"]
        }),
    }
    .to_host_request()
    .expect("plan_recipe maps");
    assert!(matches!(
        recipe_plan,
        autov_contracts::api::HostRequest::PlanRecipe(_)
    ));
    let preparation = McpToolCall {
        name: "recipe_preparation_requirements".to_owned(),
        arguments: serde_json::json!({
            "recipe_id": "recipe.training.explainer",
            "version": "1.0.0",
            "available_inputs": ["script"],
            "available_features": ["2d"]
        }),
    }
    .to_host_request()
    .expect("recipe_preparation_requirements maps");
    assert!(matches!(
        preparation,
        autov_contracts::api::HostRequest::RecipePreparation(_)
    ));
    let slots = McpToolCall {
        name: "resolve_recipe_slots".to_owned(),
        arguments: serde_json::json!({
            "recipe_id": "recipe.training.explainer",
            "version": "1.0.0",
            "assignments": []
        }),
    }
    .to_host_request()
    .expect("resolve_recipe_slots maps");
    assert!(matches!(
        slots,
        autov_contracts::api::HostRequest::ResolveRecipeSlots(_)
    ));
    let recipe_proposal = McpToolCall {
        name: "preview_recipe_proposal".to_owned(),
        arguments: serde_json::json!({
            "workspace_id": "default",
            "project_id": "recipe-mcp-project",
            "actor_id": "mcp-agent",
            "base_revision_id": "recipe-mcp-base",
            "recipe_id": "recipe.training.explainer",
            "recipe_version": "1.0.0",
            "slot_assignments": []
        }),
    }
    .to_host_request()
    .expect("preview_recipe_proposal maps");
    assert!(matches!(
        recipe_proposal,
        autov_contracts::api::HostRequest::PreviewRecipeProposal(_)
    ));
    let component_semantic = McpToolCall {
        name: "resolve_component_semantic_target".to_owned(),
        arguments: serde_json::json!({
            "query": {
                "revision_id": "semantic-revision",
                "scope": { "kind": "component", "instance_id": "semantic-instance" },
                "key": { "kind": "slot", "name": "title" },
                "contract_version": {
                    "kind": "component_pack",
                    "pack_id": "pack-semantic",
                    "version": "1.0.0",
                    "hash": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                },
                "selection": { "kind": "single" }
            }
        }),
    }
    .to_host_request()
    .expect("resolve_component_semantic_target maps");
    assert!(matches!(
        component_semantic,
        autov_contracts::api::HostRequest::ResolveComponentSemanticTarget(_)
    ));
    let semantic_versions = McpToolCall {
        name: "compare_component_semantic_versions".to_owned(),
        arguments: serde_json::json!({
            "pack_id": "pack-semantic",
            "from_version": "1.0.0",
            "to_version": "1.1.0"
        }),
    }
    .to_host_request()
    .expect("compare_component_semantic_versions maps");
    assert!(matches!(
        semantic_versions,
        autov_contracts::api::HostRequest::CompareComponentSemanticVersions(_)
    ));

    let start = McpToolCall {
        name: "start_production".to_owned(),
        arguments: serde_json::json!({
            "plan_id": "plan-mcp-call",
            "actor": "external-agent",
            "idempotency_key": "mcp-call-1",
            "grant_ids": []
        }),
    }
    .to_host_request()
    .expect("start_production maps");
    assert!(matches!(
        start,
        autov_contracts::api::HostRequest::StartProduction(_)
    ));

    for escape in ["inspect", "execute", "unknown_tool"] {
        let error = McpToolCall {
            name: escape.to_owned(),
            arguments: serde_json::json!({}),
        }
        .to_host_request()
        .expect_err("unmapped tool must be rejected");
        assert_eq!(
            error.code,
            autov_contracts::error::ErrorCode::UnsupportedOperation
        );
    }

    for mapped in [
        "list_projects",
        "resume_project",
        "create_project",
        "save_draft",
        "preview_change",
        "find_recipe_candidates",
        "select_recipe",
        "plan_recipe",
        "recipe_preparation_requirements",
        "resolve_recipe_slots",
        "preview_recipe_proposal",
        "adopt_proposal",
        "apply_commands",
        "list_checks",
        "recheck",
        "build_context_bundle",
        "resolve_semantic_target",
        "resolve_component_semantic_target",
        "compare_component_semantic_versions",
        "get_job_observation",
        "get_acceptance_observation",
        "get_import_observation",
        "get_execution_observation",
        "get_preview_observation",
        "get_issue_observation",
        "get_artifact_observation",
        "get_observation_detail",
        "create_probe_plan",
        "create_production_plan",
        "start_job",
        "create_media_op_plan",
        "create_import_plan",
        "create_local_import_plan",
        "get_plan",
        "get_revision",
        "cancel_job",
        "list_project_jobs",
        "get_approval_snapshot",
        "create_acceptance_report",
        "get_acceptance_report",
        "get_artifact_reference",
        "get_capability_disclosure",
        "list_user_preferences",
        "save_user_preference",
        "delete_user_preference",
        "get_experience_statistics",
    ] {
        let error = McpToolCall {
            name: mapped.to_owned(),
            arguments: serde_json::Value::Null,
        }
        .to_host_request()
        .expect_err("non-object arguments must fail validation");
        assert_eq!(
            error.code,
            autov_contracts::error::ErrorCode::ValidationFailed,
            "{mapped} should be a mapped tool with typed argument validation"
        );
    }
}

#[test]
fn mcp_outcomes_keep_resource_references_scoped_and_job_handles_standard() {
    let job_id = JobId::new("job-mcp-outcome").expect("job id");
    let job = McpToolOutcome::Job {
        handle: McpJobPollingHandle::polling(job_id.clone()),
    };
    let value = serde_json::to_value(&job).expect("serialize job outcome");
    assert_eq!(value["kind"], "job");
    assert_eq!(value["handle"]["task_mode"], "job_id_polling");
    assert_eq!(value["handle"]["query_tool"], "get_job");
    assert_eq!(value["handle"]["result_tool"], "get_job_result");

    let resource = McpToolOutcome::Resource {
        reference: McpResourceReference {
            uri: "autov://artifact/sha256-fixture".to_owned(),
            media_type: Some("video/mp4".to_owned()),
            content_hash: Some(ContentHash::from_bytes(b"fixture-media")),
            byte_len: Some(1024 * 1024),
            next_cursor: Some("page-1".to_owned()),
        },
    };
    let value = serde_json::to_value(&resource).expect("serialize resource outcome");
    assert_eq!(value["kind"], "resource");
    assert_eq!(value["reference"]["uri"], "autov://artifact/sha256-fixture");
    assert_eq!(value["reference"]["next_cursor"], "page-1");
    assert!(value["reference"].get("data").is_none());
    assert!(value["reference"].get("bytes").is_none());

    let error = McpToolOutcome::Error {
        error: autov_contracts::error::CoreError::new(
            autov_contracts::error::ErrorCode::AuthorizationRequired,
            "approval required",
        )
        .with_suggestion("use the trusted local approval channel"),
    };
    let value = serde_json::to_value(&error).expect("serialize error outcome");
    assert_eq!(value["kind"], "error");
    assert_eq!(value["error"]["code"], "authorization_required");
    assert_eq!(value["error"]["retryable"], false);
    assert_eq!(
        value["error"]["suggestion"],
        "use the trusted local approval channel"
    );
}

#[test]
fn mcp_default_job_polling_handle_uses_job_id_contract() {
    let job_id = JobId::new("job-mcp-polling").expect("job id");
    let handle = McpJobPollingHandle::polling(job_id.clone());
    assert_eq!(handle.job_id, job_id);
    assert_eq!(handle.task_mode, McpTaskMode::JobIdPolling);
    assert_eq!(handle.poll_after_ms, 1_000);
    assert_eq!(handle.query_tool, "get_job");
    assert_eq!(handle.result_tool, "get_job_result");
}

#[test]
fn mcp_user_preference_tools_map_to_explicit_host_requests() {
    let save = McpToolCall {
        name: "save_user_preference".to_owned(),
        arguments: serde_json::json!({
            "preference_id": "pref-1",
            "actor_id": "alice",
            "key": "caption_tone",
            "value": "concise Chinese"
        }),
    }
    .to_host_request()
    .expect("save preference maps");
    assert!(matches!(
        save,
        autov_contracts::api::HostRequest::SaveUserPreference(_)
    ));
    let list = McpToolCall {
        name: "list_user_preferences".to_owned(),
        arguments: serde_json::json!({ "actor_id": "alice" }),
    }
    .to_host_request()
    .expect("list preference maps");
    assert!(matches!(
        list,
        autov_contracts::api::HostRequest::ListUserPreferences(_)
    ));
    let delete = McpToolCall {
        name: "delete_user_preference".to_owned(),
        arguments: serde_json::json!({ "preference_id": "pref-1" }),
    }
    .to_host_request()
    .expect("delete preference maps");
    assert!(matches!(
        delete,
        autov_contracts::api::HostRequest::DeleteUserPreference(_)
    ));
}

#[test]
fn mcp_experience_statistics_tool_maps_to_read_only_host_request() {
    let request = McpToolCall {
        name: "get_experience_statistics".to_owned(),
        arguments: serde_json::json!({ "project_id": "project-experience" }),
    }
    .to_host_request()
    .expect("experience statistics tool maps");
    assert!(matches!(
        request,
        autov_contracts::api::HostRequest::GetExperienceStatistics(_)
    ));
}
