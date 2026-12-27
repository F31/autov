use autov_contracts::api::{HostHandshakeRequest, HOST_PROTOCOL_VERSION};
use autov_contracts::ids::WorkspaceId;
use autov_kernel::{ClientConfig, HostClient};
use serde_json::Value;
use std::io::Write;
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
    assert_eq!(responses.len(), 9, "notification must not emit a response");
    assert_eq!(responses[0]["id"], 1);
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(responses[1]["id"], 2);
    assert_eq!(
        responses[1]["result"]["tools"]
            .as_array()
            .expect("tools array")
            .len(),
        26
    );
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
    assert_eq!(post_responses[1]["result"]["isError"], true);
    assert_eq!(
        post_responses[1]["result"]["structuredContent"]["error"]["code"],
        "validation_failed"
    );
    assert_eq!(post_responses[2]["id"], 17);
    assert_eq!(post_responses[2]["result"]["isError"], true);
    assert_eq!(
        post_responses[2]["result"]["structuredContent"]["error"]["code"],
        "authorization_required"
    );
    assert_eq!(
        post_responses[2]["result"]["structuredContent"]["error"]["stage"],
        "host.approval"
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
    let applied_revision_id =
        apply_response["result"]["structuredContent"]["data"]["content"]["revision_id"]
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
        let stdin = applied_revision.stdin.as_mut().expect("applied revision stdin");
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
    let applied_revision_text = String::from_utf8(applied_revision_output.stdout)
        .expect("applied revision stdout utf8");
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
}
