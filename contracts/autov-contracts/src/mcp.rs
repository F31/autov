use crate::ids::JobId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum McpTaskMode {
    JobIdPolling,
    Tasks,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct McpToolDescriptor {
    pub name: String,
    pub summary: String,
    pub mutates: bool,
    pub returns_job: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct McpJobPollingHandle {
    pub job_id: JobId,
    pub task_mode: McpTaskMode,
    pub poll_after_ms: u64,
    pub query_tool: String,
    pub result_tool: String,
}

impl McpJobPollingHandle {
    pub fn polling(job_id: JobId) -> Self {
        Self {
            job_id,
            task_mode: McpTaskMode::JobIdPolling,
            poll_after_ms: 1_000,
            query_tool: "get_job".to_owned(),
            result_tool: "get_job_result".to_owned(),
        }
    }
}

pub fn mcp_high_level_tool_catalog() -> Vec<McpToolDescriptor> {
    vec![
        tool("list_projects", "List projects in the active workspace", false, false),
        tool("resume_project", "Resume a project and inspect its current revision", false, false),
        tool("apply_commands", "Apply reviewed commands as a new revision", true, false),
        tool("list_checks", "List current project checks", false, false),
        tool("recheck", "Re-run current project checks", true, false),
        tool("create_probe_plan", "Create a probe plan for a local media source", true, false),
        tool("create_production_plan", "Create a production plan", true, false),
        tool("create_media_op_plan", "Create a media operation plan", true, false),
        tool("start_production", "Start an approved production job", true, true),
        tool("get_job", "Query a job by id", false, false),
        tool("get_job_result", "Read the result reference for a completed job", false, false),
        tool("get_artifact_reference", "Return a permission-scoped artifact reference instead of inline media", false, false),
        tool("get_capability_disclosure", "Query L0/L1/L2 capability disclosure", false, false),
    ]
}

fn tool(name: &str, summary: &str, mutates: bool, returns_job: bool) -> McpToolDescriptor {
    McpToolDescriptor {
        name: name.to_owned(),
        summary: summary.to_owned(),
        mutates,
        returns_job,
    }
}

pub fn mcp_catalog_has_duplicate_names(tools: &[McpToolDescriptor]) -> bool {
    let mut names = std::collections::BTreeSet::new();
    tools.iter().any(|tool| !names.insert(tool.name.as_str()))
}
