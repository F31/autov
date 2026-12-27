use autov_contracts::ids::JobId;
use autov_contracts::content::ContentHash;
use autov_contracts::mcp::{
    mcp_catalog_has_duplicate_names, mcp_high_level_tool_catalog, McpJobPollingHandle,
    McpResourceReference, McpTaskMode, McpToolOutcome,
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
    assert!(tools.iter().any(|tool| tool.name == "start_production" && tool.returns_job));
    assert!(tools.iter().any(|tool| tool.name == "get_job"));
    assert!(tools.iter().any(|tool| tool.name == "get_job_result"));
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
    assert_eq!(value["error"]["suggestion"], "use the trusted local approval channel");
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
