use autov_contracts::ids::JobId;
use autov_contracts::mcp::{
    mcp_catalog_has_duplicate_names, mcp_high_level_tool_catalog, McpJobPollingHandle, McpTaskMode,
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
fn mcp_default_job_polling_handle_uses_job_id_contract() {
    let job_id = JobId::new("job-mcp-polling").expect("job id");
    let handle = McpJobPollingHandle::polling(job_id.clone());
    assert_eq!(handle.job_id, job_id);
    assert_eq!(handle.task_mode, McpTaskMode::JobIdPolling);
    assert_eq!(handle.poll_after_ms, 1_000);
    assert_eq!(handle.query_tool, "get_job");
    assert_eq!(handle.result_tool, "get_job_result");
}
