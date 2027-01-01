use autov_contracts::api::{HostHandshakeRequest, HOST_PROTOCOL_VERSION};
use autov_contracts::capability::FontResource;
use autov_contracts::component::ComponentSlotValue;
use autov_contracts::component_pack::{
    ComponentDefinition, ComponentPackLicense, ComponentPackManifest, ComponentSlotDefinition,
    ComponentSlotKind, COMPONENT_PACK_SCHEMA_VERSION,
};
use autov_contracts::component_template::{
    ComponentLayerContent, ComponentLayerTemplate, ComponentRectTemplate, ComponentTemplate,
    TemplateNumber,
};
use autov_contracts::composition::{Color, PlacementMode};
use autov_contracts::content::{ArtifactKind, ContentHash};
use autov_contracts::delivery::{
    AcceptanceReport, DeliveryStatus, PolicyStatus, RequiredOutput, ReviewStatus, TechnicalStatus,
};
use autov_contracts::editability::{
    ComponentEditOperation, ComponentEditability, EditabilityLevel,
};
use autov_contracts::ids::{AcceptanceId, JobId, NodeId, PackId, ProjectId, SceneId, WorkspaceId};
use autov_contracts::job::{Job, JobKind, JobProgress, JobState};
use autov_contracts::project::{
    ApplyCommandsRequest, CompositionCommand, CreateProjectRequest, VideoGoalSpec,
};
use autov_contracts::recipe::{RecipeComponentPin, RecipeManifest, RECIPE_SCHEMA_VERSION};
use autov_contracts::time::{Fps, RationalTime};
use autov_core::compiler::ProductionCompileInput;
use autov_core::plan::create_production_plan;
use autov_core::project::{apply_commands, create_project};
use autov_core::transaction::within_transaction;
use autov_infra::{FileBlobStore, SqliteUnitOfWork};
use autov_kernel::{ClientConfig, HostClient};
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("autov-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self { path })
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

struct HostProcess(Child);

impl Drop for HostProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for_host(workspace: &Path) -> Result<HostClient, Box<dyn std::error::Error>> {
    let handshake = HostHandshakeRequest {
        workspace_id: WorkspaceId::default_workspace()?,
        protocol_version: HOST_PROTOCOL_VERSION,
        expected_instance_epoch: None,
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match HostClient::connect(workspace, &handshake, ClientConfig::default()) {
            Ok(client) => return Ok(client),
            Err(error) => {
                if Instant::now() >= deadline {
                    return Err(format!("host did not become ready: {error}").into());
                }
                std::thread::sleep(Duration::from_millis(150));
            }
        }
    }
}

#[test]
fn autov_mcp_stdio_serves_catalog_and_forwards_real_host_calls() {
    let directory = TestDir::new("mcp-stdio").expect("temp dir");
    let probe_source = directory.path.join("probe-source.png");
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("frame_720p.png");
    std::fs::copy(&fixture, &probe_source).expect("copy probe source fixture");
    let host = Command::new(env!("CARGO_BIN_EXE_autov-core-host"))
        .arg("--workspace")
        .arg(&directory.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn autov-core-host");
    let _host = HostProcess(host);
    let connected = wait_for_host(&directory.path).expect("host ready");
    drop(connected);

    let mut mcp = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp");
    {
        let stdin = mcp.stdin.as_mut().expect("mcp stdin");
        let mut lines = vec![
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#.to_owned(),
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.to_owned(),
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.to_owned(),
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_job","arguments":{"job_id":"job-mcp-smoke-missing"}}}"#.to_owned(),
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"execute","arguments":{}}}"#.to_owned(),
            r#"{"jsonrpc":"2.0","id":5,"method":"resources/list"}"#.to_owned(),
            r#"{"jsonrpc":"2.0","id":6,"method":"resources/read","params":{"uri":"autov://capability-registry"}}"#.to_owned(),
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"list_projects","arguments":{"workspace_id":"default","actor_id":"mcp-smoke"}}}"#.to_owned(),
        ];
        lines.push(
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 8,
                "method": "tools/call",
                "params": {
                    "name": "create_probe_plan",
                    "arguments": { "source_path": probe_source.to_string_lossy() }
                }
            })
            .to_string(),
        );
        lines.push(r#"{"jsonrpc":"2.0","id":9,"method":"resources/templates/list"}"#.to_owned());
        lines.push(
            r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"find_recipe_candidates","arguments":{"scenario_tags":["training"],"available_inputs":[],"available_features":["2d"]}}}"#.to_owned(),
        );
        for line in lines {
            writeln!(stdin, "{line}").expect("write mcp request");
        }
    }
    drop(mcp.stdin.take());
    let output = mcp.wait_with_output().expect("mcp output");
    assert!(
        output.status.success(),
        "autov-mcp failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let responses = String::from_utf8(output.stdout)
        .expect("mcp stdout utf8")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("mcp json"))
        .collect::<Vec<_>>();
    assert_eq!(responses.len(), 10, "notification must not emit a response");
    assert_eq!(responses[0]["id"], 1);
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(responses[1]["id"], 2);
    assert_eq!(
        responses[1]["result"]["tools"]
            .as_array()
            .expect("tools array")
            .len(),
        49
    );
    let context_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "build_context_bundle")
        .expect("build_context_bundle tool");
    assert!(context_tool["inputSchema"]["properties"]["token_budget"].is_object());
    assert!(context_tool["inputSchema"]["properties"]["candidates"].is_object());
    let semantic_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "resolve_semantic_target")
        .expect("resolve_semantic_target tool");
    assert!(semantic_tool["inputSchema"]["properties"]["query"].is_object());
    assert!(semantic_tool["inputSchema"]["properties"]["declarations"].is_object());
    let component_semantic_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "resolve_component_semantic_target")
        .expect("resolve_component_semantic_target tool");
    assert!(component_semantic_tool["inputSchema"]["properties"]["query"].is_object());
    let semantic_versions_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "compare_component_semantic_versions")
        .expect("compare_component_semantic_versions tool");
    assert!(semantic_versions_tool["inputSchema"]["properties"]["from_version"].is_object());
    assert!(semantic_versions_tool["inputSchema"]["properties"]["to_version"].is_object());
    let observation_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "get_job_observation")
        .expect("get_job_observation tool");
    assert!(observation_tool["inputSchema"]["properties"]["scope"].is_object());
    assert!(observation_tool["inputSchema"]["properties"]["job_id"].is_object());
    assert!(observation_tool["inputSchema"]["properties"]["max_evidence_refs"].is_object());
    let recipe_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "find_recipe_candidates")
        .expect("find_recipe_candidates tool");
    assert!(recipe_tool["inputSchema"]["properties"]["scenario_tags"].is_object());
    assert!(recipe_tool["inputSchema"]["properties"]["available_features"].is_object());
    let recipe_selection_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "select_recipe")
        .expect("select_recipe tool");
    assert!(recipe_selection_tool["inputSchema"]["properties"]["actor_id"].is_object());
    assert!(recipe_selection_tool["inputSchema"]["properties"]["scenario_tags"].is_object());
    let recipe_plan_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "plan_recipe")
        .expect("plan_recipe tool");
    assert!(recipe_plan_tool["inputSchema"]["properties"]["base_revision_id"].is_object());
    assert!(recipe_plan_tool["inputSchema"]["properties"]["slot_assignments"].is_object());
    let recipe_preparation_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "recipe_preparation_requirements")
        .expect("recipe_preparation_requirements tool");
    assert!(recipe_preparation_tool["inputSchema"]["properties"]["recipe_id"].is_object());
    assert!(recipe_preparation_tool["inputSchema"]["properties"]["available_features"].is_object());
    let recipe_proposal_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "preview_recipe_proposal")
        .expect("preview_recipe_proposal tool");
    assert!(recipe_proposal_tool["inputSchema"]["properties"]["slot_assignments"].is_object());
    assert_eq!(
        recipe_proposal_tool["inputSchema"]["required"][0],
        "workspace_id"
    );
    let acceptance_observation_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "get_acceptance_observation")
        .expect("get_acceptance_observation tool");
    assert!(acceptance_observation_tool["inputSchema"]["properties"]["scope"].is_object());
    assert!(acceptance_observation_tool["inputSchema"]["properties"]["job_id"].is_object());
    assert!(
        acceptance_observation_tool["inputSchema"]["properties"]["max_evidence_refs"].is_object()
    );
    let import_observation_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "get_import_observation")
        .expect("get_import_observation tool");
    assert!(import_observation_tool["inputSchema"]["properties"]["scope"].is_object());
    assert!(import_observation_tool["inputSchema"]["properties"]["job_id"].is_object());
    assert!(import_observation_tool["inputSchema"]["properties"]["max_evidence_refs"].is_object());
    let execution_observation_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "get_execution_observation")
        .expect("get_execution_observation tool");
    assert!(execution_observation_tool["inputSchema"]["properties"]["scope"].is_object());
    assert!(execution_observation_tool["inputSchema"]["properties"]["job_id"].is_object());
    assert!(
        execution_observation_tool["inputSchema"]["properties"]["max_evidence_refs"].is_object()
    );
    let preview_observation_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "get_preview_observation")
        .expect("get_preview_observation tool");
    assert!(preview_observation_tool["inputSchema"]["properties"]["scope"].is_object());
    assert!(preview_observation_tool["inputSchema"]["properties"]["proposal_id"].is_object());
    assert!(preview_observation_tool["inputSchema"]["properties"]["max_evidence_refs"].is_object());
    let issue_observation_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "get_issue_observation")
        .expect("get_issue_observation tool");
    assert!(issue_observation_tool["inputSchema"]["properties"]["scope"].is_object());
    assert!(issue_observation_tool["inputSchema"]["properties"]["revision_id"].is_object());
    assert!(issue_observation_tool["inputSchema"]["properties"]["scopes"].is_object());
    assert!(issue_observation_tool["inputSchema"]["properties"]["max_evidence_refs"].is_object());
    let artifact_observation_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "get_artifact_observation")
        .expect("get_artifact_observation tool");
    assert!(artifact_observation_tool["inputSchema"]["properties"]["scope"].is_object());
    assert!(artifact_observation_tool["inputSchema"]["properties"]["job_id"].is_object());
    assert!(
        artifact_observation_tool["inputSchema"]["properties"]["max_evidence_refs"].is_object()
    );
    let observation_detail_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "get_observation_detail")
        .expect("get_observation_detail tool");
    assert!(observation_detail_tool["inputSchema"]["properties"]["scope"].is_object());
    assert!(observation_detail_tool["inputSchema"]["properties"]["subject_kind"].is_object());
    assert!(observation_detail_tool["inputSchema"]["properties"]["subject_id"].is_object());
    assert!(observation_detail_tool["inputSchema"]["properties"]["revision_id"].is_object());
    assert!(observation_detail_tool["inputSchema"]["properties"]["scopes"].is_object());
    let list_preferences_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "list_user_preferences")
        .expect("list_user_preferences tool");
    assert!(list_preferences_tool["inputSchema"]["properties"]["actor_id"].is_object());
    let save_preference_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "save_user_preference")
        .expect("save_user_preference tool");
    for property in ["preference_id", "actor_id", "key", "value", "enabled"] {
        assert!(save_preference_tool["inputSchema"]["properties"][property].is_object());
    }
    let delete_preference_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "delete_user_preference")
        .expect("delete_user_preference tool");
    assert!(delete_preference_tool["inputSchema"]["properties"]["preference_id"].is_object());
    let experience_statistics_tool = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .find(|tool| tool["name"] == "get_experience_statistics")
        .expect("get_experience_statistics tool");
    assert!(experience_statistics_tool["inputSchema"]["properties"]["project_id"].is_object());
    assert_eq!(responses[2]["id"], 3);
    assert_eq!(responses[2]["result"]["isError"], false);
    assert_eq!(responses[2]["result"]["structuredContent"]["kind"], "data");
    assert_eq!(responses[3]["id"], 4);
    assert_eq!(responses[3]["result"]["isError"], true);
    assert_eq!(
        responses[3]["result"]["structuredContent"]["error"]["code"],
        "unsupported_operation"
    );
    assert_eq!(responses[4]["id"], 5);
    assert_eq!(
        responses[4]["result"]["resources"][0]["uri"],
        "autov://capability-registry"
    );
    assert_eq!(responses[5]["id"], 6);
    let text = responses[5]["result"]["contents"][0]["text"]
        .as_str()
        .expect("resource text");
    assert!(text.contains("\"schema_version\""));
    assert!(!text.contains("base64"));
    assert_eq!(responses[6]["id"], 7);
    assert_eq!(responses[6]["result"]["isError"], false);
    assert_eq!(responses[6]["result"]["structuredContent"]["kind"], "data");
    assert!(responses[6]["result"]["structuredContent"]["data"].is_object());
    assert_eq!(responses[7]["id"], 8);
    assert_eq!(responses[7]["result"]["isError"], false);
    assert_eq!(responses[7]["result"]["structuredContent"]["kind"], "data");
    assert_eq!(
        responses[7]["result"]["structuredContent"]["data"]["response"],
        "plan"
    );
    assert_eq!(responses[8]["id"], 9);
    assert_eq!(
        responses[8]["result"]["resourceTemplates"][0]["uriTemplate"],
        "autov://jobs/{job_id}"
    );
    assert_eq!(responses[9]["id"], 10);
    assert_eq!(responses[9]["result"]["isError"], false);
    assert_eq!(
        responses[9]["result"]["structuredContent"]["data"]["response"],
        "recipe_candidates"
    );
    assert!(responses[9]["result"]["structuredContent"]["data"]["content"].is_array());
    let plan_id = responses[7]["result"]["structuredContent"]["data"]["content"]["plan_id"]
        .as_str()
        .expect("created plan id")
        .to_owned();
    let mut followup = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp followup");
    {
        let stdin = followup.stdin.as_mut().expect("followup stdin");
        for value in [
            serde_json::json!({
                "jsonrpc": "2.0", "id": 11, "method": "tools/call",
                "params": {"name": "get_plan", "arguments": {"plan_id": plan_id}}
            }),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 12, "method": "tools/call",
                "params": {"name": "get_approval_snapshot", "arguments": {"plan_id": plan_id}}
            }),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 13, "method": "tools/call",
                "params": {
                    "name": "start_job",
                    "arguments": {
                        "plan_id": plan_id,
                        "actor": "external-agent",
                        "idempotency_key": "mcp-probe-start-1",
                        "grant_ids": []
                    }
                }
            }),
        ] {
            writeln!(stdin, "{value}").expect("write followup request");
        }
    }
    drop(followup.stdin.take());
    let followup_output = followup.wait_with_output().expect("followup output");
    assert!(
        followup_output.status.success(),
        "autov-mcp followup failed: {}",
        String::from_utf8_lossy(&followup_output.stderr)
    );
    let followup_responses = String::from_utf8(followup_output.stdout)
        .expect("followup stdout utf8")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("followup json"))
        .collect::<Vec<_>>();
    assert_eq!(followup_responses.len(), 3);
    assert_eq!(followup_responses[0]["id"], 11);
    assert_eq!(followup_responses[0]["result"]["isError"], false);
    assert_eq!(
        followup_responses[0]["result"]["structuredContent"]["data"]["response"],
        "plan"
    );
    assert_eq!(
        followup_responses[0]["result"]["structuredContent"]["data"]["content"]["plan_id"],
        plan_id
    );
    assert_eq!(followup_responses[1]["id"], 12);
    assert_eq!(followup_responses[1]["result"]["isError"], false);
    assert_eq!(
        followup_responses[1]["result"]["structuredContent"]["data"]["response"],
        "approval_snapshot"
    );
    assert_eq!(followup_responses[2]["id"], 13);
    assert_eq!(followup_responses[2]["result"]["isError"], false);
    assert_eq!(
        followup_responses[2]["result"]["structuredContent"]["kind"],
        "job"
    );
    assert_eq!(
        followup_responses[2]["result"]["structuredContent"]["handle"]["task_mode"],
        "job_id_polling"
    );
    assert_eq!(
        followup_responses[2]["result"]["structuredContent"]["handle"]["query_tool"],
        "get_job"
    );
    let job_id = followup_responses[2]["result"]["structuredContent"]["handle"]["job_id"]
        .as_str()
        .expect("job id from polling handle")
        .to_owned();
    if std::env::var_os("AUTOV_FFMPEG").is_none() || std::env::var_os("AUTOV_FFPROBE").is_none() {
        return;
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    let terminal_state = loop {
        let mut poll = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
            .arg("--workspace")
            .arg(&directory.path)
            .env("AUTOV_NO_AUTOSTART", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn autov-mcp poll");
        {
            let stdin = poll.stdin.as_mut().expect("poll stdin");
            let request = serde_json::json!({
                "jsonrpc": "2.0", "id": 14, "method": "tools/call",
                "params": {"name": "get_job", "arguments": {"job_id": job_id}}
            });
            writeln!(stdin, "{request}").expect("write poll request");
        }
        drop(poll.stdin.take());
        let poll_output = poll.wait_with_output().expect("poll output");
        assert!(
            poll_output.status.success(),
            "autov-mcp poll failed: {}",
            String::from_utf8_lossy(&poll_output.stderr)
        );
        let poll_text = String::from_utf8(poll_output.stdout).expect("poll stdout utf8");
        let poll_response: Value =
            serde_json::from_str(poll_text.trim()).expect("poll response json");
        assert_eq!(poll_response["result"]["isError"], false);
        assert_eq!(poll_response["result"]["structuredContent"]["kind"], "data");
        assert_eq!(
            poll_response["result"]["structuredContent"]["data"]["response"],
            "job"
        );
        let state = poll_response["result"]["structuredContent"]["data"]["content"]["state"]
            .as_str()
            .expect("job state")
            .to_owned();
        if matches!(state.as_str(), "succeeded" | "failed" | "cancelled") {
            break state;
        }
        if Instant::now() >= deadline {
            panic!("probe job did not reach terminal state; last={state}");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(terminal_state, "succeeded");
    let mut post = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp post-job");
    {
        let stdin = post.stdin.as_mut().expect("post stdin");
        for value in [
            serde_json::json!({
                "jsonrpc": "2.0", "id": 15, "method": "tools/call",
                "params": {"name": "get_job_result", "arguments": {"job_id": job_id}}
            }),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 16, "method": "tools/call",
                "params": {"name": "create_acceptance_report", "arguments": {"job_id": job_id}}
            }),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 17, "method": "tools/call",
                "params": {
                    "name": "create_local_import_plan",
                    "arguments": {
                        "source_path": probe_source.to_string_lossy(),
                        "purpose": "import_for_editing",
                        "access_right_confirmed": true,
                        "use_right_confirmed": true,
                        "declarant": "mcp-smoke",
                        "max_bytes": 10000000,
                        "acquired_at_ms": 1000
                    }
                }
            }),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 18, "method": "tools/call",
                "params": {
                    "name": "create_project",
                    "arguments": {
                        "workspace_id": "default",
                        "name": "MCP created project",
                        "goal": {
                            "title": "MCP goal",
                            "description": "created through autov-mcp"
                        },
                        "actor": "mcp-smoke"
                    }
                }
            }),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 24, "method": "tools/call",
                "params": {"name": "cancel_job", "arguments": {"job_id": job_id}}
            }),
        ] {
            writeln!(stdin, "{value}").expect("write post-job request");
        }
    }
    drop(post.stdin.take());
    let post_output = post.wait_with_output().expect("post-job output");
    assert!(
        post_output.status.success(),
        "autov-mcp post-job failed: {}",
        String::from_utf8_lossy(&post_output.stderr)
    );
    let post_responses = String::from_utf8(post_output.stdout)
        .expect("post-job stdout utf8")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("post-job json"))
        .collect::<Vec<_>>();
    assert_eq!(post_responses.len(), 5);
    assert_eq!(post_responses[0]["id"], 15);
    assert_eq!(post_responses[0]["result"]["isError"], false);
    assert_eq!(
        post_responses[0]["result"]["structuredContent"]["data"]["response"],
        "job_result"
    );
    assert_eq!(post_responses[1]["id"], 16);
    assert_eq!(post_responses[1]["result"]["isError"], false);
    assert_eq!(
        post_responses[1]["result"]["structuredContent"]["data"]["response"],
        "acceptance_report"
    );
    assert_eq!(
        post_responses[1]["result"]["structuredContent"]["data"]["content"]["technical_status"],
        "passed"
    );
    assert_eq!(post_responses[2]["id"], 17);
    assert_eq!(post_responses[2]["result"]["isError"], true);
    assert_eq!(
        post_responses[2]["result"]["structuredContent"]["error"]["code"],
        "authorization_required"
    );
    assert_eq!(
        post_responses[2]["result"]["structuredContent"]["error"]["stage"],
        "tool_gateway"
    );
    assert_eq!(post_responses[3]["id"], 18);
    assert_eq!(post_responses[3]["result"]["isError"], false);
    assert_eq!(
        post_responses[3]["result"]["structuredContent"]["data"]["response"],
        "project_created"
    );
    assert_eq!(post_responses[4]["id"], 24);
    assert_eq!(post_responses[4]["result"]["isError"], false);
    assert_eq!(
        post_responses[4]["result"]["structuredContent"]["data"]["response"],
        "cancel"
    );
    assert_eq!(
        post_responses[4]["result"]["structuredContent"]["data"]["content"],
        "already_terminal"
    );
    let project_id = post_responses[3]["result"]["structuredContent"]["data"]["content"]["project"]
        ["project_id"]
        .as_str()
        .expect("created project id")
        .to_owned();
    let base_revision_id = post_responses[3]["result"]["structuredContent"]["data"]["content"]
        ["initial_revision"]["revision_id"]
        .as_str()
        .expect("initial revision id")
        .to_owned();
    let mut draft = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp draft");
    {
        let stdin = draft.stdin.as_mut().expect("draft stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 19, "method": "tools/call",
            "params": {
                "name": "save_draft",
                "arguments": {
                    "workspace_id": "default",
                    "project_id": project_id,
                    "actor_id": "mcp-smoke",
                    "kind": "script",
                    "target": {"kind": "project_root"},
                    "base_revision_id": base_revision_id,
                    "expected_seq": 0,
                    "payload": {"text": "MCP draft"},
                    "request_key": "mcp-draft-1"
                }
            }
        });
        writeln!(stdin, "{request}").expect("write draft request");
    }
    drop(draft.stdin.take());
    let draft_output = draft.wait_with_output().expect("draft output");
    assert!(
        draft_output.status.success(),
        "autov-mcp draft failed: {}",
        String::from_utf8_lossy(&draft_output.stderr)
    );
    let draft_text = String::from_utf8(draft_output.stdout).expect("draft stdout utf8");
    let draft_response: Value =
        serde_json::from_str(draft_text.trim()).expect("draft response json");
    assert_eq!(draft_response["id"], 19);
    assert_eq!(draft_response["result"]["isError"], false);
    assert_eq!(
        draft_response["result"]["structuredContent"]["data"]["response"],
        "draft_saved"
    );
    let mut preview = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp preview");
    {
        let stdin = preview.stdin.as_mut().expect("preview stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 20, "method": "tools/call",
            "params": {
                "name": "preview_change",
                "arguments": {
                    "workspace_id": "default",
                    "project_id": project_id,
                    "actor_id": "mcp-smoke",
                    "base_revision_id": base_revision_id,
                    "targets": [{"kind": "project_root"}],
                    "input_drafts": [],
                    "commands": [{
                        "command": "set_canvas",
                        "width": 1280,
                        "height": 720,
                        "background": {"r": 0, "g": 0, "b": 0, "a": 255}
                    }]
                }
            }
        });
        writeln!(stdin, "{request}").expect("write preview request");
    }
    drop(preview.stdin.take());
    let preview_output = preview.wait_with_output().expect("preview output");
    assert!(
        preview_output.status.success(),
        "autov-mcp preview failed: {}",
        String::from_utf8_lossy(&preview_output.stderr)
    );
    let preview_text = String::from_utf8(preview_output.stdout).expect("preview stdout utf8");
    let preview_response: Value =
        serde_json::from_str(preview_text.trim()).expect("preview response json");
    assert_eq!(preview_response["id"], 20);
    assert_eq!(preview_response["result"]["isError"], false);
    assert_eq!(
        preview_response["result"]["structuredContent"]["data"]["response"],
        "proposal_preview"
    );
    let proposal_id = preview_response["result"]["structuredContent"]["data"]["content"]
        ["proposal_id"]
        .as_str()
        .expect("proposal id")
        .to_owned();
    let mut adopt = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp adopt");
    {
        let stdin = adopt.stdin.as_mut().expect("adopt stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 21, "method": "tools/call",
            "params": {
                "name": "adopt_proposal",
                "arguments": {
                    "workspace_id": "default",
                    "project_id": project_id,
                    "actor_id": "mcp-smoke",
                    "proposal_id": proposal_id,
                    "expected_base_revision_id": base_revision_id,
                    "expected_input_drafts": [],
                    "idempotency_key": "mcp-adopt-1"
                }
            }
        });
        writeln!(stdin, "{request}").expect("write adopt request");
    }
    drop(adopt.stdin.take());
    let adopt_output = adopt.wait_with_output().expect("adopt output");
    assert!(
        adopt_output.status.success(),
        "autov-mcp adopt failed: {}",
        String::from_utf8_lossy(&adopt_output.stderr)
    );
    let adopt_text = String::from_utf8(adopt_output.stdout).expect("adopt stdout utf8");
    let adopt_response: Value =
        serde_json::from_str(adopt_text.trim()).expect("adopt response json");
    assert_eq!(adopt_response["id"], 21);
    assert_eq!(adopt_response["result"]["isError"], false);
    assert_eq!(
        adopt_response["result"]["structuredContent"]["data"]["response"],
        "proposal_adopted"
    );
    let new_revision_id = adopt_response["result"]["structuredContent"]["data"]["content"]
        ["revision"]["revision_id"]
        .as_str()
        .expect("adopted revision id")
        .to_owned();
    assert_ne!(new_revision_id, base_revision_id);
    let mut resume = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp resume");
    {
        let stdin = resume.stdin.as_mut().expect("resume stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 22, "method": "tools/call",
            "params": {
                "name": "resume_project",
                "arguments": {
                    "workspace_id": "default",
                    "project_id": project_id,
                    "actor_id": "mcp-smoke"
                }
            }
        });
        writeln!(stdin, "{request}").expect("write resume request");
    }
    drop(resume.stdin.take());
    let resume_output = resume.wait_with_output().expect("resume output");
    assert!(
        resume_output.status.success(),
        "autov-mcp resume failed: {}",
        String::from_utf8_lossy(&resume_output.stderr)
    );
    let resume_text = String::from_utf8(resume_output.stdout).expect("resume stdout utf8");
    let resume_response: Value =
        serde_json::from_str(resume_text.trim()).expect("resume response json");
    assert_eq!(resume_response["id"], 22);
    assert_eq!(resume_response["result"]["isError"], false);
    assert_eq!(
        resume_response["result"]["structuredContent"]["data"]["response"],
        "project_card"
    );
    assert_eq!(
        resume_response["result"]["structuredContent"]["data"]["content"]["project"]
            ["head_revision_id"],
        new_revision_id
    );
    let mut revision = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp revision");
    {
        let stdin = revision.stdin.as_mut().expect("revision stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 23, "method": "tools/call",
            "params": {
                "name": "get_revision",
                "arguments": {"revision_id": new_revision_id}
            }
        });
        writeln!(stdin, "{request}").expect("write revision request");
    }
    drop(revision.stdin.take());
    let revision_output = revision.wait_with_output().expect("revision output");
    assert!(
        revision_output.status.success(),
        "autov-mcp revision failed: {}",
        String::from_utf8_lossy(&revision_output.stderr)
    );
    let revision_text = String::from_utf8(revision_output.stdout).expect("revision stdout utf8");
    let revision_response: Value =
        serde_json::from_str(revision_text.trim()).expect("revision response json");
    assert_eq!(revision_response["id"], 23);
    assert_eq!(revision_response["result"]["isError"], false);
    assert_eq!(
        revision_response["result"]["structuredContent"]["data"]["response"],
        "revision"
    );
    assert_eq!(
        revision_response["result"]["structuredContent"]["data"]["content"]["composition"]
            ["canvas"]["width"],
        1280
    );
    assert_eq!(
        revision_response["result"]["structuredContent"]["data"]["content"]["composition"]
            ["canvas"]["height"],
        720
    );
    let mut apply = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp apply");
    {
        let stdin = apply.stdin.as_mut().expect("apply stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 25, "method": "tools/call",
            "params": {
                "name": "apply_commands",
                "arguments": {
                    "project_id": project_id,
                    "base_revision_id": new_revision_id,
                    "idempotency_key": "mcp-apply-1",
                    "actor": "mcp-smoke",
                    "commands": [{
                        "command": "set_canvas",
                        "width": 1920,
                        "height": 1080,
                        "background": {"r": 0, "g": 0, "b": 0, "a": 255}
                    }]
                }
            }
        });
        writeln!(stdin, "{request}").expect("write apply request");
    }
    drop(apply.stdin.take());
    let apply_output = apply.wait_with_output().expect("apply output");
    assert!(
        apply_output.status.success(),
        "autov-mcp apply failed: {}",
        String::from_utf8_lossy(&apply_output.stderr)
    );
    let apply_text = String::from_utf8(apply_output.stdout).expect("apply stdout utf8");
    let apply_response: Value =
        serde_json::from_str(apply_text.trim()).expect("apply response json");
    assert_eq!(apply_response["id"], 25);
    assert_eq!(apply_response["result"]["isError"], false);
    assert_eq!(
        apply_response["result"]["structuredContent"]["data"]["response"],
        "commands_applied"
    );
    let applied_revision_id = apply_response["result"]["structuredContent"]["data"]["content"]
        ["revision_id"]
        .as_str()
        .expect("revision id after apply_commands")
        .to_owned();
    let mut applied_revision = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp applied revision");
    {
        let stdin = applied_revision
            .stdin
            .as_mut()
            .expect("applied revision stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 26, "method": "tools/call",
            "params": {
                "name": "get_revision",
                "arguments": {"revision_id": applied_revision_id}
            }
        });
        writeln!(stdin, "{request}").expect("write applied revision request");
    }
    drop(applied_revision.stdin.take());
    let applied_revision_output = applied_revision
        .wait_with_output()
        .expect("applied revision output");
    assert!(
        applied_revision_output.status.success(),
        "autov-mcp applied revision failed: {}",
        String::from_utf8_lossy(&applied_revision_output.stderr)
    );
    let applied_revision_text =
        String::from_utf8(applied_revision_output.stdout).expect("applied revision stdout utf8");
    let applied_revision_response: Value =
        serde_json::from_str(applied_revision_text.trim()).expect("applied revision response json");
    assert_eq!(applied_revision_response["id"], 26);
    assert_eq!(applied_revision_response["result"]["isError"], false);
    assert_eq!(
        applied_revision_response["result"]["structuredContent"]["data"]["response"],
        "revision"
    );
    assert_eq!(
        applied_revision_response["result"]["structuredContent"]["data"]["content"]["composition"]
            ["canvas"]["width"],
        1920
    );
    assert_eq!(
        applied_revision_response["result"]["structuredContent"]["data"]["content"]["composition"]
            ["canvas"]["height"],
        1080
    );
    let mut add_scene = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp add scene");
    {
        let stdin = add_scene.stdin.as_mut().expect("add scene stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 27, "method": "tools/call",
            "params": {
                "name": "apply_commands",
                "arguments": {
                    "project_id": project_id,
                    "base_revision_id": applied_revision_id,
                    "idempotency_key": "mcp-add-scene-1",
                    "actor": "mcp-smoke",
                    "commands": [{
                        "command": "add_scene",
                        "scene_id": "scene-mcp",
                        "duration": {"ticks": 1, "timebase_num": 1, "timebase_den": 1}
                    }]
                }
            }
        });
        writeln!(stdin, "{request}").expect("write add scene request");
    }
    drop(add_scene.stdin.take());
    let add_scene_output = add_scene.wait_with_output().expect("add scene output");
    assert!(
        add_scene_output.status.success(),
        "autov-mcp add scene failed: {}",
        String::from_utf8_lossy(&add_scene_output.stderr)
    );
    let add_scene_text = String::from_utf8(add_scene_output.stdout).expect("add scene stdout utf8");
    let add_scene_response: Value =
        serde_json::from_str(add_scene_text.trim()).expect("add scene response json");
    assert_eq!(add_scene_response["id"], 27);
    assert_eq!(add_scene_response["result"]["isError"], false);
    assert_eq!(
        add_scene_response["result"]["structuredContent"]["data"]["response"],
        "commands_applied"
    );
    let scene_revision_id = add_scene_response["result"]["structuredContent"]["data"]["content"]
        ["revision_id"]
        .as_str()
        .expect("revision id after add scene")
        .to_owned();
    let mut place_scene = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp place scene");
    {
        let stdin = place_scene.stdin.as_mut().expect("place scene stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 29, "method": "tools/call",
            "params": {
                "name": "apply_commands",
                "arguments": {
                    "project_id": project_id,
                    "base_revision_id": scene_revision_id,
                    "idempotency_key": "mcp-place-scene-1",
                    "actor": "mcp-smoke",
                    "commands": [{
                        "command": "set_primary_placement",
                        "placement": {
                            "mode": "sequential",
                            "ordered_refs": ["scene-mcp"],
                            "constraints": []
                        }
                    }]
                }
            }
        });
        writeln!(stdin, "{request}").expect("write place scene request");
    }
    drop(place_scene.stdin.take());
    let place_scene_output = place_scene.wait_with_output().expect("place scene output");
    assert!(
        place_scene_output.status.success(),
        "autov-mcp place scene failed: {}",
        String::from_utf8_lossy(&place_scene_output.stderr)
    );
    let place_scene_text =
        String::from_utf8(place_scene_output.stdout).expect("place scene stdout utf8");
    let place_scene_response: Value =
        serde_json::from_str(place_scene_text.trim()).expect("place scene response json");
    assert_eq!(place_scene_response["id"], 29);
    assert_eq!(place_scene_response["result"]["isError"], false);
    assert_eq!(
        place_scene_response["result"]["structuredContent"]["data"]["response"],
        "commands_applied"
    );
    let placed_revision_id = place_scene_response["result"]["structuredContent"]["data"]["content"]
        ["revision_id"]
        .as_str()
        .expect("revision id after place scene")
        .to_owned();
    let font_path = "C:/Windows/Fonts/segoeui.ttf";
    let font_bytes = std::fs::read(font_path).expect("read system font");
    let font_hash = serde_json::to_value(autov_contracts::content::ContentHash::from_bytes(
        &font_bytes,
    ))
    .expect("font hash json");
    let mut production_plan = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp production plan");
    {
        let stdin = production_plan
            .stdin
            .as_mut()
            .expect("production plan stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 28, "method": "tools/call",
            "params": {
                "name": "create_production_plan",
                "arguments": {
                    "project_id": project_id,
                    "revision_id": placed_revision_id,
                    "fps": {"num": 30, "den": 1},
                    "fonts": [{"family": "Segoe UI", "path": font_path, "sha256": font_hash}]
                }
            }
        });
        writeln!(stdin, "{request}").expect("write production plan request");
    }
    drop(production_plan.stdin.take());
    let production_plan_output = production_plan
        .wait_with_output()
        .expect("production plan output");
    assert!(
        production_plan_output.status.success(),
        "autov-mcp production plan failed: {}",
        String::from_utf8_lossy(&production_plan_output.stderr)
    );
    let production_plan_text =
        String::from_utf8(production_plan_output.stdout).expect("production plan stdout utf8");
    let production_plan_response: Value =
        serde_json::from_str(production_plan_text.trim()).expect("production plan response json");
    assert_eq!(production_plan_response["id"], 28);
    assert_eq!(production_plan_response["result"]["isError"], false);
    assert_eq!(
        production_plan_response["result"]["structuredContent"]["data"]["response"],
        "plan"
    );
    let production_plan_id = production_plan_response["result"]["structuredContent"]["data"]
        ["content"]["plan_id"]
        .as_str()
        .expect("production plan id")
        .to_owned();
    let mut start_production = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp start production");
    let mut start_stdin = start_production
        .stdin
        .take()
        .expect("start production stdin");
    let mut start_stdout = BufReader::new(
        start_production
            .stdout
            .take()
            .expect("start production stdout"),
    );
    let request = serde_json::json!({
        "jsonrpc": "2.0", "id": 30, "method": "tools/call",
        "params": {
            "name": "start_production",
            "arguments": {
                "plan_id": production_plan_id,
                "actor": "external-agent",
                "idempotency_key": "mcp-production-1",
                "grant_ids": []
            }
        }
    });
    writeln!(start_stdin, "{request}").expect("write start production request");
    start_stdin.flush().expect("flush start production request");
    let mut start_line = String::new();
    start_stdout
        .read_line(&mut start_line)
        .expect("read start production response");
    let start_production_response: Value =
        serde_json::from_str(start_line.trim()).expect("start production response json");
    assert_eq!(start_production_response["id"], 30);
    assert_eq!(start_production_response["result"]["isError"], false);
    assert_eq!(
        start_production_response["result"]["structuredContent"]["kind"],
        "job"
    );
    let production_job_id = start_production_response["result"]["structuredContent"]["handle"]
        ["job_id"]
        .as_str()
        .expect("production job id")
        .to_owned();
    start_production
        .kill()
        .expect("abruptly terminate autov-mcp client");
    let killed_status = start_production.wait().expect("wait for killed mcp client");
    assert!(
        !killed_status.success(),
        "abruptly killed autov-mcp must not report success"
    );
    drop(start_stdin);
    drop(start_stdout);
    let production_deadline = Instant::now() + Duration::from_secs(120);
    let production_terminal_state = loop {
        let mut production_poll = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
            .arg("--workspace")
            .arg(&directory.path)
            .env("AUTOV_NO_AUTOSTART", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn autov-mcp production poll");
        {
            let stdin = production_poll
                .stdin
                .as_mut()
                .expect("production poll stdin");
            let request = serde_json::json!({
                "jsonrpc": "2.0", "id": 31, "method": "tools/call",
                "params": {"name": "get_job", "arguments": {"job_id": production_job_id}}
            });
            writeln!(stdin, "{request}").expect("write production poll request");
        }
        drop(production_poll.stdin.take());
        let poll_output = production_poll
            .wait_with_output()
            .expect("production poll output");
        assert!(
            poll_output.status.success(),
            "autov-mcp production poll failed: {}",
            String::from_utf8_lossy(&poll_output.stderr)
        );
        let poll_text = String::from_utf8(poll_output.stdout).expect("production poll stdout utf8");
        let poll_response: Value =
            serde_json::from_str(poll_text.trim()).expect("production poll response json");
        assert_eq!(poll_response["result"]["isError"], false);
        let state = poll_response["result"]["structuredContent"]["data"]["content"]["state"]
            .as_str()
            .expect("production job state")
            .to_owned();
        if matches!(state.as_str(), "succeeded" | "failed" | "cancelled") {
            break state;
        }
        if Instant::now() >= production_deadline {
            panic!("production job did not reach terminal state; last={state}");
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    assert_eq!(production_terminal_state, "succeeded");
    let mut production_result = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp production result");
    {
        let stdin = production_result
            .stdin
            .as_mut()
            .expect("production result stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 32, "method": "tools/call",
            "params": {"name": "get_job_result", "arguments": {"job_id": production_job_id}}
        });
        writeln!(stdin, "{request}").expect("write production result request");
    }
    drop(production_result.stdin.take());
    let production_result_output = production_result
        .wait_with_output()
        .expect("production result output");
    assert!(
        production_result_output.status.success(),
        "autov-mcp production result failed: {}",
        String::from_utf8_lossy(&production_result_output.stderr)
    );
    let production_result_text =
        String::from_utf8(production_result_output.stdout).expect("production result stdout utf8");
    let production_result_response: Value = serde_json::from_str(production_result_text.trim())
        .expect("production result response json");
    assert_eq!(production_result_response["id"], 32);
    assert_eq!(production_result_response["result"]["isError"], false);
    assert_eq!(
        production_result_response["result"]["structuredContent"]["data"]["response"],
        "job_result"
    );
    let artifacts = production_result_response["result"]["structuredContent"]["data"]["content"]
        ["artifacts"]
        .as_array()
        .expect("job result artifacts");
    assert!(
        !artifacts.is_empty(),
        "production job must produce an artifact"
    );
    let mut acceptance = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp production acceptance");
    {
        let stdin = acceptance.stdin.as_mut().expect("acceptance stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 33, "method": "tools/call",
            "params": {"name": "create_acceptance_report", "arguments": {"job_id": production_job_id}}
        });
        writeln!(stdin, "{request}").expect("write acceptance request");
    }
    drop(acceptance.stdin.take());
    let acceptance_output = acceptance.wait_with_output().expect("acceptance output");
    assert!(
        acceptance_output.status.success(),
        "autov-mcp acceptance failed: {}",
        String::from_utf8_lossy(&acceptance_output.stderr)
    );
    let acceptance_text =
        String::from_utf8(acceptance_output.stdout).expect("acceptance stdout utf8");
    let acceptance_response: Value =
        serde_json::from_str(acceptance_text.trim()).expect("acceptance response json");
    assert_eq!(acceptance_response["id"], 33);
    assert_eq!(acceptance_response["result"]["isError"], false);
    assert_eq!(
        acceptance_response["result"]["structuredContent"]["data"]["response"],
        "acceptance_report"
    );
    let mut get_acceptance = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp get acceptance");
    {
        let stdin = get_acceptance.stdin.as_mut().expect("get acceptance stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 34, "method": "tools/call",
            "params": {"name": "get_acceptance_report", "arguments": {"job_id": production_job_id}}
        });
        writeln!(stdin, "{request}").expect("write get acceptance request");
    }
    drop(get_acceptance.stdin.take());
    let get_acceptance_output = get_acceptance
        .wait_with_output()
        .expect("get acceptance output");
    assert!(
        get_acceptance_output.status.success(),
        "autov-mcp get acceptance failed: {}",
        String::from_utf8_lossy(&get_acceptance_output.stderr)
    );
    let get_acceptance_text =
        String::from_utf8(get_acceptance_output.stdout).expect("get acceptance stdout utf8");
    let get_acceptance_response: Value =
        serde_json::from_str(get_acceptance_text.trim()).expect("get acceptance response json");
    assert_eq!(get_acceptance_response["id"], 34);
    assert_eq!(get_acceptance_response["result"]["isError"], false);
    assert_eq!(
        get_acceptance_response["result"]["structuredContent"]["data"]["response"],
        "acceptance_report"
    );
    assert!(get_acceptance_response["result"]["structuredContent"]["data"]["content"].is_object());
    let mut list_jobs = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp list jobs");
    {
        let stdin = list_jobs.stdin.as_mut().expect("list jobs stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 35, "method": "tools/call",
            "params": {
                "name": "list_project_jobs",
                "arguments": {"workspace_id": "default", "project_id": project_id}
            }
        });
        writeln!(stdin, "{request}").expect("write list jobs request");
    }
    drop(list_jobs.stdin.take());
    let list_jobs_output = list_jobs.wait_with_output().expect("list jobs output");
    assert!(
        list_jobs_output.status.success(),
        "autov-mcp list jobs failed: {}",
        String::from_utf8_lossy(&list_jobs_output.stderr)
    );
    let list_jobs_text = String::from_utf8(list_jobs_output.stdout).expect("list jobs stdout utf8");
    let list_jobs_response: Value =
        serde_json::from_str(list_jobs_text.trim()).expect("list jobs response json");
    assert_eq!(list_jobs_response["id"], 35);
    assert_eq!(list_jobs_response["result"]["isError"], false);
    assert_eq!(
        list_jobs_response["result"]["structuredContent"]["data"]["response"],
        "jobs"
    );
    let jobs = list_jobs_response["result"]["structuredContent"]["data"]["content"]
        .as_array()
        .expect("jobs array");
    assert!(jobs.iter().any(|job| job["job_id"] == production_job_id));
    let mut job_resource = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp job resource");
    {
        let stdin = job_resource.stdin.as_mut().expect("job resource stdin");
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": 36, "method": "resources/read",
            "params": {"uri": format!("autov://jobs/{production_job_id}")}
        });
        writeln!(stdin, "{request}").expect("write job resource request");
    }
    drop(job_resource.stdin.take());
    let job_resource_output = job_resource
        .wait_with_output()
        .expect("job resource output");
    assert!(
        job_resource_output.status.success(),
        "autov-mcp job resource failed: {}",
        String::from_utf8_lossy(&job_resource_output.stderr)
    );
    let job_resource_text =
        String::from_utf8(job_resource_output.stdout).expect("job resource stdout utf8");
    let job_resource_response: Value =
        serde_json::from_str(job_resource_text.trim()).expect("job resource response json");
    assert_eq!(job_resource_response["id"], 36);
    let job_resource_content = job_resource_response["result"]["contents"][0]["text"]
        .as_str()
        .expect("job resource text");
    let job_resource: Value =
        serde_json::from_str(job_resource_content).expect("job resource json");
    assert_eq!(job_resource["job_id"], production_job_id);
    assert_eq!(job_resource["state"], "succeeded");
}

#[test]
fn autov_mcp_stdio_serves_progressive_capability_disclosure() {
    let directory = TestDir::new("mcp-disclosure").expect("temp dir");
    let host = Command::new(env!("CARGO_BIN_EXE_autov-core-host"))
        .arg("--workspace")
        .arg(&directory.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn autov-core-host");
    let _host = HostProcess(host);
    let connected = wait_for_host(&directory.path).expect("host ready");
    drop(connected);

    let mut mcp = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp");
    {
        let stdin = mcp.stdin.as_mut().expect("mcp stdin");
        let stale_build_hash = "0".repeat(64);
        let messages = [
            serde_json::json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": "2025-06-18"}
            }),
            serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": {
                    "name": "get_capability_disclosure",
                    "arguments": {"capability_id": "media_probe", "level": "l0"}
                }
            }),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 3, "method": "tools/call",
                "params": {
                    "name": "get_capability_disclosure",
                    "arguments": {"capability_id": "media_probe", "level": "l1"}
                }
            }),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 4, "method": "tools/call",
                "params": {
                    "name": "get_capability_disclosure",
                    "arguments": {"capability_id": "media_probe", "level": "l2"}
                }
            }),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 5, "method": "tools/call",
                "params": {
                    "name": "get_capability_disclosure",
                    "arguments": {
                        "capability_id": "media_probe",
                        "level": "l1",
                        "expected_version": "stale-version"
                    }
                }
            }),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 6, "method": "tools/call",
                "params": {
                    "name": "get_capability_disclosure",
                    "arguments": {
                        "capability_id": "media_probe",
                        "level": "l1",
                        "expected_build_hash": stale_build_hash
                    }
                }
            }),
        ];
        for message in messages {
            writeln!(stdin, "{message}").expect("write mcp request");
        }
    }
    drop(mcp.stdin.take());
    let output = mcp.wait_with_output().expect("mcp output");
    assert!(
        output.status.success(),
        "autov-mcp failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let responses = String::from_utf8(output.stdout)
        .expect("mcp stdout utf8")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("mcp json"))
        .collect::<Vec<_>>();
    assert_eq!(responses.len(), 6, "notification must not emit a response");
    assert_eq!(responses[0]["id"], 1);

    let l0 = &responses[1];
    assert_eq!(l0["result"]["isError"], false);
    assert_eq!(l0["result"]["structuredContent"]["kind"], "data");
    assert_eq!(
        l0["result"]["structuredContent"]["data"]["response"],
        "capability_disclosure"
    );
    let l0_content = &l0["result"]["structuredContent"]["data"]["content"];
    assert_eq!(l0_content["body"]["level"], "l0");
    assert!(l0_content["body"]["purpose"].is_string());
    assert!(l0_content["body"].get("full_schema").is_none());
    assert!(l0_content["body"].get("reviewed_recipes").is_none());

    let l1 = &responses[2];
    assert_eq!(l1["result"]["isError"], false);
    let l1_content = &l1["result"]["structuredContent"]["data"]["content"];
    assert_eq!(l1_content["body"]["level"], "l1");
    assert!(l1_content["body"]["summary"].is_string());
    assert!(l1_content["body"]["input_type"].is_string());
    assert!(l1_content["body"]["output_type"].is_string());
    assert!(l1_content["body"]["reviewed_recipes"].is_array());
    assert_eq!(l1_content["body"]["reviewed_recipes_truncated"], false);

    let l2 = &responses[3];
    assert_eq!(l2["result"]["isError"], false);
    let l2_content = &l2["result"]["structuredContent"]["data"]["content"];
    assert_eq!(l2_content["body"]["level"], "l2");
    assert!(l2_content["body"]["full_schema"].is_object());
    assert!(l2_content["body"]["full_schema"]["properties"].is_object());

    let stale = &responses[4];
    assert_eq!(stale["result"]["isError"], true);
    let stale_build = &responses[5];
    assert_eq!(stale_build["result"]["isError"], true);

    let version = l1_content["contract"]["version"]
        .as_str()
        .expect("l1 contract version")
        .to_owned();
    let build_hash = l1_content["contract"]["build_hash"]
        .as_str()
        .expect("l1 contract build hash")
        .to_owned();
    let mut mcp = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp for contract refetch");
    {
        let stdin = mcp.stdin.as_mut().expect("mcp stdin");
        for message in [
            serde_json::json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": "2025-06-18"}
            }),
            serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": {
                    "name": "get_capability_disclosure",
                    "arguments": {
                        "capability_id": "media_probe",
                        "level": "l1",
                        "expected_version": version.clone(),
                        "expected_build_hash": build_hash.clone()
                    }
                }
            }),
        ] {
            writeln!(stdin, "{message}").expect("write mcp refetch request");
        }
    }
    drop(mcp.stdin.take());
    let output = mcp.wait_with_output().expect("mcp refetch output");
    assert!(
        output.status.success(),
        "autov-mcp refetch failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let refetched = String::from_utf8(output.stdout)
        .expect("mcp refetch stdout utf8")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("mcp refetch json"))
        .collect::<Vec<_>>();
    assert_eq!(refetched.len(), 2);
    let refetched_result = &refetched[1]["result"];
    assert_eq!(refetched_result["isError"], false);
    let refetched_content = &refetched_result["structuredContent"]["data"]["content"];
    assert_eq!(refetched_content["body"]["level"], "l1");
    assert_eq!(refetched_content["contract"]["version"], version);
    assert_eq!(refetched_content["contract"]["build_hash"], build_hash);
}

#[test]
fn autov_mcp_l1_discloses_registered_recipe_slots() {
    let directory = TestDir::new("mcp-l1-recipes").expect("temp dir");
    {
        let host = Command::new(env!("CARGO_BIN_EXE_autov-core-host"))
            .arg("--workspace")
            .arg(&directory.path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn autov-core-host for workspace init");
        let _host = HostProcess(host);
        let connected = wait_for_host(&directory.path).expect("host ready");
        drop(connected);
    }

    let pack = ComponentPackManifest {
        schema_version: COMPONENT_PACK_SCHEMA_VERSION,
        pack_id: PackId::new("pack.mcp.slots").expect("pack id"),
        version: "1.0.0".to_owned(),
        license: ComponentPackLicense {
            identifier: "Apache-2.0".to_owned(),
            notice: Some("MCP disclosure test pack".to_owned()),
        },
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![ComponentDefinition {
            component_id: "card".to_owned(),
            stable_subobjects: vec!["card".to_owned()],
            semantics: Vec::new(),
            slots: vec![ComponentSlotDefinition {
                name: "title".to_owned(),
                kind: ComponentSlotKind::Text,
                required: true,
                max_text_bytes: Some(32),
                minimum: None,
                maximum: None,
                unit: None,
                default: Some(ComponentSlotValue::Text {
                    text: "Untitled".to_owned(),
                }),
            }],
            template: ComponentTemplate {
                layers: vec![ComponentLayerTemplate {
                    subobject_id: "card".to_owned(),
                    parent: None,
                    transform: Default::default(),
                    opacity: TemplateNumber::Literal { value: 1.0 },
                    content: ComponentLayerContent::Rect(ComponentRectTemplate {
                        width: TemplateNumber::Literal { value: 320.0 },
                        height: TemplateNumber::Literal { value: 180.0 },
                        color: Color::opaque(12, 20, 32),
                        corner_radius: 8.0,
                    }),
                }],
                animations: Vec::new(),
                dataset: None,
            },
            editability: Some(ComponentEditability {
                levels: BTreeSet::from([EditabilityLevel::E2]),
                operations: BTreeSet::from([ComponentEditOperation::SetSlot]),
            }),
            illustration: None,
            styles: Vec::new(),
            animation_intents: Vec::new(),
            required_features: BTreeSet::new(),
        }],
    };
    let recipe = RecipeManifest {
        schema_version: RECIPE_SCHEMA_VERSION,
        recipe_id: "recipe.mcp.slots".to_owned(),
        version: "1.0.0".to_owned(),
        title: "MCP slot recipe".to_owned(),
        summary: "Recipe disclosed through real MCP stdio".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: BTreeSet::from(["2d".to_owned()]),
        components: vec![RecipeComponentPin {
            pack_id: pack.pack_id.clone(),
            version: pack.version.clone(),
            component_id: "card".to_owned(),
        }],
        scenes: Vec::new(),
        optional_branches: Vec::new(),
        prerequisites: Vec::new(),
    };
    let database = directory.path.join(".autov").join("autov.db");
    assert!(
        database.is_file(),
        "host must initialize workspace database"
    );
    {
        let mut uow = SqliteUnitOfWork::open(&database).expect("open workspace db");
        autov_core::component_packs::register_component_pack(
            &mut uow,
            pack,
            "review:mcp-pack@1",
            1_000_000,
        )
        .expect("register component pack");
        autov_core::pack_documents::register_recipe(
            &mut uow,
            &recipe,
            "review:mcp-recipe@1",
            1_000_000,
        )
        .expect("register recipe");
    }

    let host = Command::new(env!("CARGO_BIN_EXE_autov-core-host"))
        .arg("--workspace")
        .arg(&directory.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn autov-core-host");
    let _host = HostProcess(host);
    let connected = wait_for_host(&directory.path).expect("host ready after seeding");
    drop(connected);

    let mut mcp = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp");
    {
        let stdin = mcp.stdin.as_mut().expect("mcp stdin");
        for message in [
            serde_json::json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": "2025-06-18"}
            }),
            serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": {
                    "name": "get_capability_disclosure",
                    "arguments": {"capability_id": "media_probe", "level": "l1"}
                }
            }),
        ] {
            writeln!(stdin, "{message}").expect("write mcp request");
        }
    }
    drop(mcp.stdin.take());
    let output = mcp.wait_with_output().expect("mcp output");
    assert!(
        output.status.success(),
        "autov-mcp failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let responses = String::from_utf8(output.stdout)
        .expect("mcp stdout utf8")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("mcp json"))
        .collect::<Vec<_>>();
    assert_eq!(responses.len(), 2);
    assert_eq!(responses[1]["result"]["isError"], false);
    let content = &responses[1]["result"]["structuredContent"]["data"]["content"];
    assert_eq!(content["body"]["level"], "l1");
    assert_eq!(content["body"]["reviewed_recipes_truncated"], false);
    let recipes = content["body"]["reviewed_recipes"]
        .as_array()
        .expect("reviewed recipes array");
    let disclosed = recipes
        .iter()
        .find(|recipe| recipe["recipe_id"] == "recipe.mcp.slots")
        .expect("registered recipe must be disclosed through MCP");
    assert_eq!(disclosed["available"], true);
    let slots = disclosed["slots"].as_array().expect("slot array");
    let title = slots
        .iter()
        .find(|slot| slot["slot_name"] == "title")
        .expect("title slot must be disclosed");
    assert_eq!(title["component_id"], "card");
    assert_eq!(title["kind"], "text");
    assert_eq!(title["required"], true);
    assert_eq!(title["has_default"], true);
    assert_eq!(title["max_text_bytes"], 32);
}

#[test]
fn autov_mcp_acceptance_observation_truncates_evidence_without_hiding_blocking_review(
) -> Result<(), Box<dyn std::error::Error>> {
    let directory = TestDir::new("mcp-observation-truncate")?;
    {
        let host = Command::new(env!("CARGO_BIN_EXE_autov-core-host"))
            .arg("--workspace")
            .arg(&directory.path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn autov-core-host for workspace init");
        let _host = HostProcess(host);
        let connected = wait_for_host(&directory.path).expect("host ready");
        drop(connected);
    }

    let workspace_id = WorkspaceId::default_workspace()?;
    let project_id = ProjectId::new("mcp-observation-project")?;
    let scene_id = SceneId::new("mcp-observation-scene")?;
    let job_id = JobId::new("mcp-observation-job")?;
    let database = directory.path.join(".autov").join("autov.db");
    assert!(
        database.is_file(),
        "host must initialize workspace database"
    );
    {
        let mut uow = SqliteUnitOfWork::open(&database)?;
        let created = create_project(
            &mut uow,
            &CreateProjectRequest {
                workspace_id: workspace_id.clone(),
                project_id: Some(project_id.clone()),
                name: "MCP observation project".to_owned(),
                goal: VideoGoalSpec::new("MCP observation project"),
                initial_composition: None,
                actor: "mcp-observation".to_owned(),
            },
            1_000,
        )?;
        let applied = apply_commands(
            &mut uow,
            &ApplyCommandsRequest {
                project_id: project_id.clone(),
                base_revision_id: created.initial_revision.revision_id.clone(),
                idempotency_key: "mcp-observation-scene".to_owned(),
                commands: vec![
                    CompositionCommand::AddScene {
                        scene_id: scene_id.clone(),
                        duration: RationalTime::new(1, 1, 1)?,
                    },
                    CompositionCommand::SetPrimaryPlacement {
                        placement: PlacementMode::Sequential {
                            ordered_refs: vec![scene_id],
                            constraints: Vec::new(),
                        },
                    },
                ],
                actor: "mcp-observation".to_owned(),
            },
            1_100,
        )?;
        let blobs = FileBlobStore::open(directory.path.join(".autov"))?;
        let plan = create_production_plan(
            &mut uow,
            &blobs,
            &project_id,
            Some(&applied.revision_id),
            &ProductionCompileInput {
                fps: Fps::new(30, 1)?,
                fonts: vec![FontResource {
                    family: "Noto Sans SC".to_owned(),
                    path: "unused.ttf".to_owned(),
                    sha256: ContentHash::from_bytes(b"font"),
                }],
                video_codec: None,
                audio_sample_rate: None,
            },
        )?;
        let report = AcceptanceReport {
            acceptance_id: AcceptanceId::new("mcp-observation-acceptance")?,
            job_id: job_id.clone(),
            plan_id: plan.plan_id.clone(),
            plan_hash: plan.canonical_plan_hash.clone(),
            project_id: Some(project_id.clone()),
            revision_id: Some(applied.revision_id),
            goal: None,
            required_outputs: vec![RequiredOutput {
                node_id: NodeId::new("mcp-observation-output")?,
                media_type: "video/mp4".to_owned(),
                artifact_kind: ArtifactKind::RenderedVideo,
                satisfied: false,
                artifacts: Vec::new(),
            }],
            technical_status: TechnicalStatus::Failed,
            policy_status: PolicyStatus::Missing,
            review_status: ReviewStatus::Pending,
            delivery_status: DeliveryStatus::Blocked,
            losses: Vec::new(),
            warnings: Vec::new(),
            evidence_refs: vec![ContentHash::from_bytes(b"mcp-observation-evidence")],
            review: None,
            created_at_ms: 1_000,
            updated_at_ms: 1_100,
        };
        within_transaction(&mut uow, |repositories| {
            repositories.jobs().insert_job(&Job {
                job_id: job_id.clone(),
                plan_id: plan.plan_id.clone(),
                plan_hash: plan.canonical_plan_hash.clone(),
                kind: JobKind::Production,
                state: JobState::Failed,
                progress: JobProgress::default(),
                cancel_requested: false,
                aggregate_version: 1,
                created_at_ms: 1_000,
                updated_at_ms: 1_100,
                terminal_reason: Some("failed".to_owned()),
            })?;
            repositories.delivery().insert_acceptance_report(&report)
        })?;
    }

    let host = Command::new(env!("CARGO_BIN_EXE_autov-core-host"))
        .arg("--workspace")
        .arg(&directory.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn autov-core-host after seeding");
    let _host = HostProcess(host);
    let connected = wait_for_host(&directory.path).expect("host ready after seeding");
    drop(connected);

    let mut mcp = Command::new(env!("CARGO_BIN_EXE_autov-mcp"))
        .arg("--workspace")
        .arg(&directory.path)
        .env("AUTOV_NO_AUTOSTART", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn autov-mcp");
    {
        let stdin = mcp.stdin.as_mut().expect("mcp stdin");
        for message in [
            serde_json::json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": "2025-06-18"}
            }),
            serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            serde_json::json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": {
                    "name": "get_acceptance_observation",
                    "arguments": {
                        "scope": {
                            "actor": "mcp-observation",
                            "workspace_id": workspace_id.as_str(),
                            "project_id": project_id.as_str()
                        },
                        "job_id": job_id.as_str(),
                        "max_evidence_refs": 0
                    }
                }
            }),
        ] {
            writeln!(stdin, "{message}").expect("write mcp request");
        }
    }
    drop(mcp.stdin.take());
    let output = mcp.wait_with_output().expect("mcp output");
    assert!(
        output.status.success(),
        "autov-mcp failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let responses = String::from_utf8(output.stdout)
        .expect("mcp stdout utf8")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("mcp json"))
        .collect::<Vec<_>>();
    assert_eq!(responses.len(), 2);
    let result = &responses[1]["result"];
    assert_eq!(result["isError"], false);
    let data = &result["structuredContent"]["data"];
    assert_eq!(data["response"], "acceptance_observation");
    let observation = &data["content"];
    assert_eq!(observation["subject_id"], "mcp-observation-acceptance");
    assert_eq!(observation["truncated"], true);
    assert_eq!(observation["omitted_count"], 1);
    assert!(observation["evidence_refs"]
        .as_array()
        .expect("evidence refs")
        .is_empty());
    assert_eq!(
        observation["full_report_ref"],
        "autov://acceptance-reports/mcp-observation-acceptance"
    );
    assert_eq!(observation["domain_status"], "blocked");
    assert_eq!(observation["review_state"], "pending");
    let blocking = observation["blocking_issues"]
        .as_array()
        .expect("blocking issues");
    assert!(blocking
        .iter()
        .any(|issue| issue["code"] == "technical_failed"));
    assert!(blocking
        .iter()
        .any(|issue| issue["code"] == "policy_missing"));
    assert!(observation["authorization_gaps"]
        .as_array()
        .expect("authorization gaps")
        .contains(&Value::String("policy_missing".to_owned())));
    assert!(observation["unchecked_gaps"]
        .as_array()
        .expect("unchecked gaps")
        .contains(&Value::String(
            "required_output_unsatisfied:video/mp4".to_owned()
        )));
    Ok(())
}
